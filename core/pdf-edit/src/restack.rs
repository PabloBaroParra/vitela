//! Restacking page content (#762 "Bring forward and send backward"): moving
//! items up or down the order a page paints them in, which is the order they
//! stack in — later on top.
//!
//! Nothing on the page moves and nothing else is repainted. Each member's
//! operators are taken out where they are — a text run keeps its advance, as
//! a deletion does — and painted again elsewhere in the stream as a
//! self-contained piece: `q`, every clip the item was painted under replayed
//! at its own transform, the item's CTM, the state it was painted under
//! (`gs`, colours, line and text parameters), the operators, `Q`.
//!
//! # Where the pieces go
//!
//! - **Forward**: past the next item above the selection that overlaps a
//!   member, so the selection now covers it.
//! - **Backward**: under the next item below that overlaps one.
//! - **To front**: after everything the page paints.
//! - **To back**: before everything.
//!
//! A piece can only go where the state it would inherit is one it can put
//! right: outside a text object and outside marked content, under no clip and
//! no `gs` the member was not itself painted under (a clip cannot be widened
//! and an alpha cannot be undone). Forward takes the first such place after
//! the overlapping item and backward the last one before it, which may pass
//! items that do not overlap; to front closes whatever the page leaves open
//! with a `q … Q` around its content when it has to.
//!
//! # What is refused
//!
//! [`RestackRefusal`] names it: a member inside a form xobject (its operators
//! belong to a stream other pages may paint), inside marked content (a tagged
//! PDF's structure points at it, or optional content hides it), under a clip
//! text made (it cannot be replayed apart from that text), or shown with `"`
//! (which sets the spacing of what follows). And a restack that would change
//! nothing — nothing overlaps it above, it is already in front — says so.
//!
//! This crate's own underline and strike lines travel with their run, and so
//! does its background, still behind it. That one may be painted before a `gs`
//! or a clip its run is under, and then no place under those will do for it.

mod beneath;

use std::ops::Range;

use lopdf::{Document, ObjectId};
use pdf_document::{Rect, Restack};

use crate::edit::{
    apply_edits, format_number, own_page_stream, removal, resolve_image, resolve_text_run,
    scope_resources, splice,
};
use crate::error::EditError;
use crate::insert::{append_to_content, prepend_to_content};
use crate::parse::interpreter::{LocatedContent, PageStream};
use crate::parse::lexer::{tokenize, Operand, SpannedOperation};
use crate::parse::matrix::Matrix;
use crate::parse::{read_located_content, FormStep};
use crate::path::resolve_path;
use crate::restyle::{background, decoration};
use crate::selection::Selection;
pub(crate) use beneath::place_beneath;

/// Why a selection cannot be restacked the way asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestackRefusal {
    /// Forward: no item above the selection overlaps it.
    NothingAbove,
    /// Backward: no item below the selection overlaps it.
    NothingBelow,
    /// To front: nothing is painted above it.
    AlreadyFront,
    /// To back: nothing is painted under it.
    AlreadyBack,
    /// A member is painted inside a form xobject.
    InForm,
    /// A member is inside marked content (`BMC`/`BDC` … `EMC`).
    MarkedContent,
    /// A member is clipped by a text clip.
    TextClip,
    /// A member is shown with `"`.
    SpacingOperator,
}

impl RestackRefusal {
    /// Whether this refuses only the direction asked, not the selection.
    pub fn is_no_op(self) -> bool {
        matches!(
            self,
            Self::NothingAbove | Self::NothingBelow | Self::AlreadyFront | Self::AlreadyBack
        )
    }
}

impl std::fmt::Display for RestackRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NothingAbove => "nothing above it overlaps it",
            Self::NothingBelow => "nothing below it overlaps it",
            Self::AlreadyFront => "it is already in front",
            Self::AlreadyBack => "it is already at the back",
            Self::InForm => "it is painted inside a form xobject",
            Self::MarkedContent => {
                "it belongs to marked content, which a tagged document's structure or \
                 its optional content points at"
            }
            Self::TextClip => "it is clipped by text, which cannot be repainted apart from it",
            Self::SpacingOperator => {
                "it is shown with the \" operator, which also sets the spacing of the text after it"
            }
        })
    }
}

/// What each of [`Restack::ALL`] would do to a selection, in that order:
/// `Ok` where it would change the page, the refusal where not.
pub type RestackOffer = [Result<(), RestackRefusal>; 4];

/// Whether each restack is possible for `selection` on `page_object`, as
/// [`restack_selection`] would decide it — without writing anything.
///
/// An error is a selection this page does not hold as named (stale ids, an
/// item a pending edit changed): the caller does not know, and should let the
/// edit itself decide.
pub fn restack_offer(
    document: &Document,
    page_object: ObjectId,
    selection: &Selection,
) -> Result<RestackOffer, EditError> {
    let located = read_located_content(document, page_object)?;
    let walk = Walk::of(document, page_object, &located.streams)?;
    match plan_members(&located, &walk, selection)? {
        Err(refusal) => Ok([Err(refusal); 4]),
        Ok(members) => {
            let order = PaintOrder::of(&located, &members);
            Ok(Restack::ALL.map(|to| order.target(to).map(|_| ())))
        }
    }
}

/// Restacks every member of `selection` to `to`, keeping their own order.
///
/// Members are named as [`crate::read_page_object_content`] reads them from
/// these bytes, on one page. Refused whole with
/// [`EditError::NotRestackable`] for anything [`RestackRefusal`] names.
pub fn restack_selection(
    document: &mut Document,
    page_object: ObjectId,
    selection: &Selection,
    to: Restack,
) -> Result<(), EditError> {
    let located = read_located_content(document, page_object)?;
    let walk = Walk::of(document, page_object, &located.streams)?;
    let members = plan_members(&located, &walk, selection)?.map_err(EditError::NotRestackable)?;
    let order = PaintOrder::of(&located, &members);
    let target = order.target(to).map_err(EditError::NotRestackable)?;
    let start = || walk.boundaries.first().cloned().map(Place::At);
    let destination = match target {
        Target::After(at) => walk.first_valid_from(at, &members).map(Place::At),
        // The page's first boundary is its initial state, which is always
        // one a piece can be written in.
        Target::Before(at) => walk
            .last_valid_until(at, &members)
            .map(Place::At)
            .or_else(start),
        Target::Start => start(),
        Target::End => None,
    }
    .unwrap_or_else(|| {
        let end = walk.boundaries.last().cloned();
        match end.filter(|end| walk.valid(end, &members)) {
            Some(end) => Place::Append(end.ctm),
            None => Place::Wrapped,
        }
    });

    let mut edits: Vec<Vec<(Range<usize>, Vec<u8>)>> = vec![Vec::new(); located.streams.len()];
    for member in &members {
        // Spaced: the operators around it may have had none between them.
        let left = [b" ", member.removal.as_slice(), b" "].concat();
        edits[member.stream_index].push((member.span.clone(), left));
    }
    let pieces = |ctm: Matrix| -> Result<Vec<u8>, EditError> { assemble(&walk, &members, ctm) };
    let mut appended = None;
    match &destination {
        Place::At(boundary) => {
            let piece = pieces(boundary.ctm)?;
            edits[boundary.stream_index].push((boundary.offset..boundary.offset, piece));
        }
        Place::Append(ctm) => appended = Some(pieces(*ctm)?),
        Place::Wrapped => {
            // A `Q` with nothing to restore did nothing; inside the wrap it
            // would close it.
            for (stream_index, span) in &walk.stray_restores {
                edits[*stream_index].push((span.clone(), b" ".to_vec()));
            }
            // One `Q` for every `q` the page leaves open, and one for the
            // `q` put in front of it.
            let mut closed = b"\n".to_vec();
            for _ in 0..=walk.end_depth {
                closed.extend_from_slice(b"Q ");
            }
            closed.extend_from_slice(&pieces(Matrix::IDENTITY)?);
            appended = Some(closed);
        }
    }

    for (stream_index, stream_edits) in edits.into_iter().enumerate() {
        if stream_edits.is_empty() {
            continue;
        }
        let stream = &located.streams[stream_index];
        let bytes = apply_edits(&stream.bytes, stream_edits)?;
        let destination = own_page_stream(document, page_object, stream_index, stream.object_id)?;
        splice(document, destination, stream, 0..stream.bytes.len(), &bytes)?;
    }
    if matches!(destination, Place::Wrapped) {
        prepend_to_content(document, page_object, b"q\n")?;
    }
    if let Some(operators) = appended {
        append_to_content(document, page_object, &operators)?;
    }
    Ok(())
}

/// Where the pieces are written.
enum Place {
    /// Inserted into a stream, at a boundary whose state they can put right.
    At(Boundary),
    /// In a stream of their own after the page's, which ends under `ctm`.
    Append(Matrix),
    /// The same, after the page's content was closed into a `q … Q` of its
    /// own: it leaves a clip or a `gs` open that a piece could not undo.
    Wrapped,
}

/// The members' pieces, in paint order, for a place whose CTM is `ctm`.
fn assemble(walk: &Walk, members: &[Member], ctm: Matrix) -> Result<Vec<u8>, EditError> {
    let collapsed = || EditError::MalformedContent {
        reason: "the place content is restacked to has a transform that collapses to zero area"
            .to_string(),
        offset: 0,
    };
    let mut out = format!(
        "\nq {}\n",
        exact_operator(ctm.invert().ok_or_else(collapsed)?)
    )
    .into_bytes();
    for member in members {
        out.extend_from_slice(b"q ");
        // From here on the CTM is `current` (identity, after the line above).
        let mut current = Matrix::IDENTITY;
        for clip in walk.clips_of(member.state.clip) {
            if !replay(clip, &mut current, &mut out)? {
                return Err(EditError::NotRestackable(RestackRefusal::TextClip));
            }
        }
        out.extend_from_slice(DEFAULT_LINE_STATE);
        // A soft mask lies where the CTM was when `gs` set it, so the state
        // goes under that transform and the operators under the item's.
        let masked = member.state.mask.unwrap_or(member.ctm);
        out.extend_from_slice(relative(masked, current)?.as_bytes());
        out.push(b' ');
        out.extend_from_slice(&member.paint_state);
        if member.state.mask.is_some() {
            out.extend_from_slice(relative(member.ctm, masked)?.as_bytes());
            out.push(b' ');
        }
        out.extend_from_slice(&member.body);
        out.extend_from_slice(b" Q\n");
    }
    out.extend_from_slice(b"Q\n");
    Ok(out)
}

/// Clips to `clip` again where the CTM is `current`, which becomes the clip's
/// own. `false` for a clip text made, which cannot be.
fn replay(clip: &Clip, current: &mut Matrix, out: &mut Vec<u8>) -> Result<bool, EditError> {
    let Clip::Path { ctm, operators } = clip else {
        return Ok(false);
    };
    out.extend_from_slice(relative(*ctm, *current)?.as_bytes());
    out.push(b' ');
    out.extend_from_slice(operators);
    out.push(b' ');
    *current = *ctm;
    Ok(true)
}

/// The `cm` taking the CTM from `current` to `to`.
fn relative(to: Matrix, current: Matrix) -> Result<String, EditError> {
    let inverse = current
        .invert()
        .ok_or_else(|| EditError::MalformedContent {
            reason: "a clip is drawn under a transform that collapses to zero area".to_string(),
            offset: 0,
        })?;
    Ok(exact_operator(to.then(inverse)))
}

/// `matrix` as a `cm` with every digit it has. The usual nine decimals are
/// too few for one that cancels another: the item would land far enough off
/// for an edit that names it by its box not to find it again.
pub(crate) fn exact_operator(matrix: Matrix) -> String {
    let Matrix { a, b, c, d, e, f } = matrix;
    format!("{a:.15} {b:.15} {c:.15} {d:.15} {e:.15} {f:.15} cm")
}

/// The line parameters a fresh graphics state has, set before a member's own:
/// the place a piece lands may have changed them, and the member's paint
/// state only repeats the ones its own stream set.
const DEFAULT_LINE_STATE: &[u8] = b"1 w 0 J 0 j 10 M [] 0 d ";

/// One item being restacked: where its operators are, what they become
/// there, and what repaints it.
struct Member {
    stream_index: usize,
    span: Range<usize>,
    removal: Vec<u8>,
    /// The CTM it was painted under.
    ctm: Matrix,
    /// The operators that set the state it was painted under.
    paint_state: Vec<u8>,
    /// Its own operators, painted under `ctm`.
    body: Vec<u8>,
    /// A line or a background this crate drew for a run, which is painted at
    /// the page's end or somewhere before the run.
    is_line: bool,
    /// The state its operators start in.
    state: Boundary,
}

/// The members of `selection`, in paint order, or why one cannot be
/// restacked at all. An item the page does not hold as named is an error.
fn plan_members(
    located: &LocatedContent,
    walk: &Walk,
    selection: &Selection,
) -> Result<Result<Vec<Member>, RestackRefusal>, EditError> {
    if selection.is_empty() {
        return Err(EditError::ItemNotFound(pdf_document::ContentItemId(0)));
    }
    let lines = decoration::find(located);
    let boxes = background::all(located);
    let mut members: Vec<Member> = Vec::new();
    let add_line = |members: &mut Vec<Member>, line: &decoration::Found<()>| {
        if members
            .iter()
            .any(|member| member.stream_index == line.stream_index && member.span == line.span)
        {
            return Ok(());
        }
        let state = walk.at(line.stream_index, line.span.start);
        let bytes = located.streams[line.stream_index].bytes[line.span.clone()].to_vec();
        members.push(Member {
            stream_index: line.stream_index,
            span: line.span.clone(),
            removal: Vec::new(),
            ctm: state.ctm,
            paint_state: walk.states_of(state.gs),
            body: bytes,
            is_line: true,
            state,
        });
        Ok::<(), EditError>(())
    };

    // Those over one background go together: it would hide the others.
    let mut targets = Vec::new();
    for run in &selection.runs {
        let target = resolve_text_run(located, run)?;
        targets.push(target);
        if let Some((_, range)) = background::behind(located, &boxes, target) {
            targets.extend(&located.text_runs[range]);
        }
    }
    targets.sort_by_key(|target| target.run.id.0);
    targets.dedup_by_key(|target| target.run.id);
    for target in targets {
        if !target.form_path.is_empty() {
            return Ok(Err(RestackRefusal::InForm));
        }
        if target.operator == "\"" {
            return Ok(Err(RestackRefusal::SpacingOperator));
        }
        let placement = target.placement;
        let stream = &located.streams[target.stream_index];
        let operand = &stream.bytes[target.operand_span.clone()];
        let show = if target.operator == "TJ" { "TJ" } else { "Tj" };
        let state = walk.at(target.stream_index, target.operation_span.start);
        if state.render_mode >= 4.0 {
            return Ok(Err(RestackRefusal::TextClip));
        }
        let mut body = Vec::new();
        body.extend_from_slice(
            format!(
                "BT /{} {} Tf {} {} {} {} {} {} Tm ",
                name_token(&target.run.resource_font_name),
                format_number(placement.font_size),
                format_number(placement.text_matrix.a),
                format_number(placement.text_matrix.b),
                format_number(placement.text_matrix.c),
                format_number(placement.text_matrix.d),
                format_number(placement.text_matrix.e),
                format_number(placement.text_matrix.f),
            )
            .as_bytes(),
        );
        body.extend_from_slice(operand);
        body.extend_from_slice(format!(" {show} ET").as_bytes());
        members.push(Member {
            stream_index: target.stream_index,
            span: target.operation_span.clone(),
            removal: removal(target),
            ctm: placement.ctm,
            paint_state: target.paint_state.clone(),
            body,
            is_line: false,
            state,
        });
        for line in decoration::of_run(&lines, target) {
            add_line(&mut members, &line.untyped())?;
        }
        if let Some(own) = background::of_run(&boxes, target) {
            add_line(&mut members, own)?;
        }
    }

    for image in &selection.images {
        let target = resolve_image(located, image)?;
        if !target.form_path.is_empty() {
            return Ok(Err(RestackRefusal::InForm));
        }
        // Verbatim, `Do` or inline image: its name stays as the file wrote it.
        let stream = &located.streams[target.stream_index];
        let body = stream.bytes[target.operation_span.clone()].to_vec();
        members.push(Member {
            stream_index: target.stream_index,
            span: target.operation_span.clone(),
            removal: Vec::new(),
            ctm: target.ctm_at_paint,
            paint_state: target.paint_state.clone(),
            body,
            is_line: false,
            state: walk.at(target.stream_index, target.operation_span.start),
        });
    }

    for path in &selection.paths {
        let target = resolve_path(located, path)?;
        if !target.form_path.is_empty() {
            return Ok(Err(RestackRefusal::InForm));
        }
        // A line this crate drew under a run is restacked whole.
        if let Some(line) = lines.iter().find(|line| {
            line.stream_index == target.stream_index
                && line.span.contains(&target.operation_span.start)
        }) {
            add_line(&mut members, &line.untyped())?;
            continue;
        }
        // So is the background of a run that is a member.
        if members.iter().any(|member| {
            member.stream_index == target.stream_index
                && member.span.contains(&target.operation_span.start)
        }) {
            continue;
        }
        let body =
            crate::parse::path::rewrite(&target.segments, Matrix::IDENTITY, &target.paint_operator);
        members.push(Member {
            stream_index: target.stream_index,
            span: target.operation_span.clone(),
            removal: Vec::new(),
            ctm: target.ctm,
            paint_state: target.paint_state.clone(),
            body,
            is_line: false,
            state: walk.at(target.stream_index, target.operation_span.start),
        });
    }

    for member in &members {
        if member.state.marked > 0 {
            return Ok(Err(RestackRefusal::MarkedContent));
        }
        if walk
            .clips_of(member.state.clip)
            .iter()
            .any(|clip| matches!(clip, Clip::Text))
        {
            return Ok(Err(RestackRefusal::TextClip));
        }
    }
    members.sort_by_key(|member| (member.stream_index, member.span.start));
    members.dedup_by(|later, earlier| {
        later.stream_index == earlier.stream_index && later.span == earlier.span
    });
    Ok(Ok(members))
}

/// Where a restack sends the members, before a valid place is picked.
enum Target {
    /// The first place at or after this one.
    After((usize, usize)),
    /// The last place at or before this one.
    Before((usize, usize)),
    Start,
    End,
}

/// One item the page paints: `(start, end, bbox, is_member)`, where it
/// starts and ends as `(stream, offset)`.
type Painted = ((usize, usize), (usize, usize), Rect, bool);

/// Every item the page paints, in order, with which ones are members.
struct PaintOrder {
    /// Sorted by start.
    items: Vec<Painted>,
    member_boxes: Vec<Rect>,
    /// Where the members start, leaving out what was drawn for a run.
    member_starts: Vec<(usize, usize)>,
}

impl PaintOrder {
    fn of(located: &LocatedContent, members: &[Member]) -> Self {
        let is_member = |stream_index: usize, start: usize| {
            members
                .iter()
                .any(|member| member.stream_index == stream_index && member.span.contains(&start))
        };
        let mut items = Vec::new();
        let mut member_boxes = Vec::new();
        let mut push =
            |form_path: &[FormStep], stream_index: usize, span: &Range<usize>, bbox: Rect| {
                let (stream_index, span) = painted_at(form_path, stream_index, span);
                let member = form_path.is_empty() && is_member(stream_index, span.start);
                if member {
                    member_boxes.push(bbox);
                }
                items.push((
                    (stream_index, span.start),
                    (stream_index, span.end),
                    bbox,
                    member,
                ));
            };
        for run in &located.text_runs {
            push(
                &run.form_path,
                run.stream_index,
                &run.operation_span,
                run.run.bbox,
            );
        }
        for image in &located.images {
            push(
                &image.form_path,
                image.stream_index,
                &image.operation_span,
                image.item.bbox,
            );
        }
        for path in &located.paths {
            push(
                &path.form_path,
                path.stream_index,
                &path.operation_span,
                path.item.bbox,
            );
        }
        items.sort_by_key(|item| item.0);
        let only_lines = members.iter().all(|member| member.is_line);
        Self {
            items,
            member_boxes,
            member_starts: members
                .iter()
                .filter(|member| only_lines || !member.is_line)
                .map(|member| (member.stream_index, member.span.start))
                .collect(),
        }
    }

    fn overlaps_a_member(&self, bbox: Rect) -> bool {
        self.member_boxes
            .iter()
            .any(|member| touches(*member, bbox))
    }

    fn target(&self, to: Restack) -> Result<Target, RestackRefusal> {
        let first = self.member_starts.iter().copied().min();
        let last = self.member_starts.iter().copied().max();
        let (Some(first), Some(last)) = (first, last) else {
            return Err(RestackRefusal::AlreadyFront);
        };
        let others = || self.items.iter().filter(|item| !item.3);
        match to {
            Restack::Forward => others()
                .find(|item| item.0 > last && self.overlaps_a_member(item.2))
                .map(|item| Target::After(item.1))
                .ok_or(RestackRefusal::NothingAbove),
            Restack::Backward => others()
                .rev()
                .find(|item| item.0 < first && self.overlaps_a_member(item.2))
                .map(|item| Target::Before(item.0))
                .ok_or(RestackRefusal::NothingBelow),
            Restack::ToFront => others()
                .any(|item| item.0 > first)
                .then_some(Target::End)
                .ok_or(RestackRefusal::AlreadyFront),
            Restack::ToBack => others()
                .any(|item| item.0 < last)
                .then_some(Target::Start)
                .ok_or(RestackRefusal::AlreadyBack),
        }
    }
}

/// Where on the page an item is painted: one inside a form, where the form is.
fn painted_at(
    form_path: &[FormStep],
    stream_index: usize,
    span: &Range<usize>,
) -> (usize, Range<usize>) {
    match form_path.first() {
        Some(step) => (step.stream_index, step.operation_span.clone()),
        None => (stream_index, span.clone()),
    }
}

/// Whether two boxes share a point, edges included: a hairline rule has no
/// height and still covers what it crosses.
fn touches(a: Rect, b: Rect) -> bool {
    a.x <= b.x + b.width && b.x <= a.x + a.width && a.y <= b.y + b.height && b.y <= a.y + a.height
}

/// A clip in effect, as it can be replayed.
#[derive(Debug, Clone)]
enum Clip {
    /// A path clip: its construction operators, `W`/`W*` and `n`, under `ctm`.
    Path { ctm: Matrix, operators: Vec<u8> },
    /// A clip text made (render modes 4–7).
    Text,
}

/// The state at one place between two operations of a page stream — the
/// part of it a piece written there inherits.
#[derive(Debug, Clone)]
struct Boundary {
    stream_index: usize,
    offset: usize,
    ctm: Matrix,
    /// The innermost clip in effect, as a node of [`Walk::clips`].
    clip: Option<usize>,
    /// The last `gs` in effect, as a node of [`Walk::states`].
    gs: Option<usize>,
    /// The CTM the last `gs` with an `/SMask` ran under.
    mask: Option<Matrix>,
    render_mode: f64,
    in_text: bool,
    in_path: bool,
    marked: u32,
    /// How deep in marked content the outermost layer (`/OC`) is; 0 for none.
    optional: u32,
}

/// The page's top-level operators walked once, keeping the state at every
/// boundary between two of them. Clips and `gs` dictionaries are chains of
/// nodes, so each boundary holds two indices rather than a copy of a list.
struct Walk {
    boundaries: Vec<Boundary>,
    /// How many `q` the page leaves without a `Q`.
    end_depth: usize,
    /// Every `Q` that had no `q` to restore, by stream.
    stray_restores: Vec<(usize, Range<usize>)>,
    /// Every `sh`: it fills the clip, and is no item of the page.
    shadings: Vec<(usize, usize)>,
    /// Every `Do`, with the name it draws.
    drawn: Vec<((usize, usize), String)>,
    /// `(parent, clip)`.
    clips: Vec<(Option<usize>, Clip)>,
    /// `(parent, gs operator)`.
    states: Vec<(Option<usize>, Vec<u8>)>,
}

/// The graphics state `q` saves.
#[derive(Clone, Copy)]
struct Saved {
    ctm: Matrix,
    clip: Option<usize>,
    gs: Option<usize>,
    mask: Option<Matrix>,
    render_mode: f64,
}

impl Walk {
    fn of(
        document: &Document,
        page_object: ObjectId,
        streams: &[PageStream],
    ) -> Result<Self, EditError> {
        let resources = scope_resources(document, page_object, &[]);
        let states = document.get_dict_in_dict(&resources, b"ExtGState").ok();
        let sets_mask = |operation: &SpannedOperation| {
            let Some(Operand::Name(name)) = operation.operands.first() else {
                return false;
            };
            states
                .and_then(|states| document.get_dict_in_dict(states, name.as_bytes()).ok())
                .is_some_and(|state| state.has(b"SMask"))
        };
        let mut walk = Walk {
            boundaries: Vec::new(),
            end_depth: 0,
            stray_restores: Vec::new(),
            shadings: Vec::new(),
            drawn: Vec::new(),
            clips: Vec::new(),
            states: Vec::new(),
        };
        let mut state = Saved {
            ctm: Matrix::IDENTITY,
            clip: None,
            gs: None,
            mask: None,
            render_mode: 0.0,
        };
        let mut stack: Vec<Saved> = Vec::new();
        let mut in_text = false;
        let mut text_clips = false;
        let mut marked: u32 = 0;
        let mut optional: u32 = 0;
        let mut path: Vec<u8> = Vec::new();
        let mut clip_rule: Option<String> = None;

        for (stream_index, stream) in streams.iter().enumerate() {
            for operation in tokenize(&stream.bytes)? {
                walk.boundaries.push(Boundary {
                    stream_index,
                    offset: operation.span.start,
                    ctm: state.ctm,
                    clip: state.clip,
                    gs: state.gs,
                    mask: state.mask,
                    render_mode: state.render_mode,
                    in_text,
                    in_path: !path.is_empty(),
                    marked,
                    optional,
                });
                let verbatim = || stream.bytes[operation.span.clone()].to_vec();
                match operation.operator.as_str() {
                    "q" => stack.push(state),
                    "Q" => {
                        if let Some(saved) = stack.pop() {
                            state = saved;
                        } else {
                            let stray = (stream_index, operation.span.clone());
                            walk.stray_restores.push(stray);
                        }
                    }
                    "cm" => {
                        if let Some(matrix) = matrix_of(&operation) {
                            state.ctm = matrix.then(state.ctm);
                        }
                    }
                    "gs" => {
                        walk.states.push((state.gs, verbatim()));
                        state.gs = Some(walk.states.len() - 1);
                        if sets_mask(&operation) {
                            state.mask = Some(state.ctm);
                        }
                    }
                    "m" | "l" | "c" | "v" | "y" | "h" | "re" => {
                        path.extend_from_slice(&verbatim());
                        path.push(b' ');
                    }
                    "W" | "W*" => clip_rule = Some(operation.operator.clone()),
                    "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "n" => {
                        if let Some(rule) = clip_rule.take() {
                            let mut operators = std::mem::take(&mut path);
                            operators.extend_from_slice(format!("{rule} n").as_bytes());
                            walk.clips.push((
                                state.clip,
                                Clip::Path {
                                    ctm: state.ctm,
                                    operators,
                                },
                            ));
                            state.clip = Some(walk.clips.len() - 1);
                        }
                        path.clear();
                    }
                    "BT" => {
                        in_text = true;
                        text_clips = false;
                    }
                    "ET" => {
                        in_text = false;
                        if text_clips {
                            walk.clips.push((state.clip, Clip::Text));
                            state.clip = Some(walk.clips.len() - 1);
                        }
                    }
                    "Tr" => {
                        if let Some(mode) = operation.operands.first().and_then(Operand::as_f64) {
                            state.render_mode = mode;
                        }
                    }
                    "Tj" | "TJ" | "'" | "\"" => {
                        if state.render_mode >= 4.0 {
                            text_clips = true;
                        }
                    }
                    "sh" => walk.shadings.push((stream_index, operation.span.start)),
                    "Do" => {
                        if let Some(Operand::Name(name)) = operation.operands.first() {
                            let at = (stream_index, operation.span.start);
                            walk.drawn.push((at, name.clone()));
                        }
                    }
                    "BMC" | "BDC" => marked += 1,
                    "EMC" => marked = marked.saturating_sub(1),
                    _ => {}
                }
                if optional == 0 || optional > marked {
                    let tag = operation
                        .operands
                        .first()
                        .filter(|_| operation.operator == "BDC");
                    let layer = matches!(tag, Some(Operand::Name(tag)) if tag == "OC");
                    optional = if layer { marked } else { 0 };
                }
            }
            walk.boundaries.push(Boundary {
                stream_index,
                offset: stream.bytes.len(),
                ctm: state.ctm,
                clip: state.clip,
                gs: state.gs,
                mask: state.mask,
                render_mode: state.render_mode,
                in_text,
                in_path: !path.is_empty(),
                marked,
                optional,
            });
        }
        walk.end_depth = stack.len();
        Ok(walk)
    }

    /// The state at the operation starting at `offset` of `stream_index`.
    fn at(&self, stream_index: usize, offset: usize) -> Boundary {
        let index = self.boundaries.partition_point(|boundary| {
            (boundary.stream_index, boundary.offset) < (stream_index, offset)
        });
        self.boundaries
            .get(index)
            .cloned()
            .unwrap_or_else(|| self.boundaries.last().cloned().expect("a walked page"))
    }

    /// The clips `head` stands for, outermost first.
    fn clips_of(&self, head: Option<usize>) -> Vec<&Clip> {
        let mut chain = Vec::new();
        let mut node = head;
        while let Some(index) = node {
            let (parent, clip) = &self.clips[index];
            chain.push(clip);
            node = *parent;
        }
        chain.reverse();
        chain
    }

    /// The `gs` operators `head` stands for, in order.
    fn states_of(&self, mut head: Option<usize>) -> Vec<u8> {
        let mut operators = Vec::new();
        while let Some(index) = head {
            let (parent, own) = &self.states[index];
            operators = [own, &b" "[..], &operators].concat();
            head = *parent;
        }
        operators
    }

    /// Whether a piece can be written at `boundary` for every member: no open
    /// text object, path or marked content, and no clip or `gs` there that a
    /// member was not painted under itself.
    fn valid(&self, boundary: &Boundary, members: &[Member]) -> bool {
        (members.iter()).all(|member| self.valid_for(boundary, &member.state))
    }

    /// The same for one thing painted in `state`.
    fn valid_for(&self, boundary: &Boundary, state: &Boundary) -> bool {
        !boundary.in_text
            && !boundary.in_path
            && boundary.marked == 0
            && boundary.ctm.invert().is_some()
            && is_ancestor(&self.clips, boundary.clip, state.clip)
            && is_ancestor(&self.states, boundary.gs, state.gs)
    }

    fn first_valid_from(
        &self,
        (stream_index, offset): (usize, usize),
        members: &[Member],
    ) -> Option<Boundary> {
        self.boundaries
            .iter()
            .filter(|boundary| (boundary.stream_index, boundary.offset) >= (stream_index, offset))
            .find(|boundary| self.valid(boundary, members))
            .cloned()
    }

    fn last_valid_until(
        &self,
        (stream_index, offset): (usize, usize),
        members: &[Member],
    ) -> Option<Boundary> {
        self.boundaries
            .iter()
            .rev()
            .filter(|boundary| (boundary.stream_index, boundary.offset) <= (stream_index, offset))
            .find(|boundary| self.valid(boundary, members))
            .cloned()
    }
}

/// The clips and the state a page's own operators are painted under.
pub(crate) struct PageClips(Walk);

impl PageClips {
    pub(crate) fn of(
        document: &Document,
        page_object: ObjectId,
        streams: &[PageStream],
    ) -> Result<Self, EditError> {
        Walk::of(document, page_object, streams).map(Self)
    }

    /// The CTM the operation at `offset` of `stream_index` is painted under,
    /// and the `gs` operators in force there, in order.
    pub(crate) fn state_at(&self, stream_index: usize, offset: usize) -> (Matrix, Vec<u8>) {
        let state = self.0.at(stream_index, offset);
        (state.ctm, self.0.states_of(state.gs))
    }

    /// The clips the operation at `offset` of `stream_index` is painted
    /// under, on the page. `None` unless each is one upright rectangle.
    pub(crate) fn rectangles(&self, stream_index: usize, offset: usize) -> Option<Vec<Rect>> {
        let clip = self.0.at(stream_index, offset).clip;
        (self.0.clips_of(clip).into_iter())
            .map(|clip| match clip {
                Clip::Path { ctm, operators } => rectangle(*ctm, operators),
                Clip::Text => None,
            })
            .collect()
    }
}

/// The path `operators` build under `ctm`, when it is one upright rectangle.
fn rectangle(ctm: Matrix, operators: &[u8]) -> Option<Rect> {
    let mut corners: Vec<(f64, f64)> = Vec::new();
    for operation in tokenize(operators).ok()? {
        let numbers: Vec<f64> = (operation.operands.iter())
            .map(Operand::as_f64)
            .collect::<Option<_>>()?;
        match (operation.operator.as_str(), numbers.as_slice()) {
            ("re", &[x, y, width, height]) if corners.is_empty() => {
                let (right, top) = (x + width, y + height);
                corners.extend([(x, y), (right, y), (right, top), (x, top)]);
            }
            ("m", &[x, y]) if corners.is_empty() => corners.push((x, y)),
            ("l", &[x, y]) if !corners.is_empty() => corners.push((x, y)),
            ("h" | "W" | "W*" | "n", _) => {}
            _ => return None,
        }
    }
    if corners.len() == 5 && corners[0] == corners[4] {
        corners.pop();
    }
    let corners: [(f64, f64); 4] = corners.try_into().ok()?;
    let corners = corners.map(|(x, y)| ctm.apply(x, y));
    let level = |a: (f64, f64), b: (f64, f64)| (a.1 - b.1).abs() < 1e-6;
    let plumb = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-6;
    let [a, b, c, d] = corners;
    let upright = level(a, b) && plumb(b, c) && level(c, d) && plumb(d, a)
        || plumb(a, b) && level(b, c) && plumb(c, d) && level(d, a);
    upright.then(|| Rect {
        x: a.0.min(c.0),
        y: a.1.min(c.1),
        width: (a.0 - c.0).abs(),
        height: (a.1 - c.1).abs(),
    })
}

/// Whether node `outer` is `inner` or one of its ancestors in `nodes` — the
/// list `outer` stands for is a prefix of the one `inner` does.
fn is_ancestor<T>(
    nodes: &[(Option<usize>, T)],
    outer: Option<usize>,
    inner: Option<usize>,
) -> bool {
    let Some(outer) = outer else {
        return true;
    };
    let mut node = inner;
    while let Some(index) = node {
        if index == outer {
            return true;
        }
        node = nodes[index].0;
    }
    false
}

/// `name` as a content stream writes it: whatever is not a regular character
/// becomes `#xx`.
fn name_token(name: &str) -> String {
    name.bytes()
        .map(|byte| match byte {
            b'#' | b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%' => {
                format!("#{byte:02X}")
            }
            b'!'..=b'~' => char::from(byte).to_string(),
            _ => format!("#{byte:02X}"),
        })
        .collect()
}

fn matrix_of(operation: &SpannedOperation) -> Option<Matrix> {
    let values: Vec<f64> = operation
        .operands
        .iter()
        .map(Operand::as_f64)
        .collect::<Option<_>>()?;
    match values.as_slice() {
        [a, b, c, d, e, f] => Some(Matrix::new(*a, *b, *c, *d, *e, *f)),
        _ => None,
    }
}

#[cfg(test)]
#[path = "restack_tests.rs"]
mod tests;

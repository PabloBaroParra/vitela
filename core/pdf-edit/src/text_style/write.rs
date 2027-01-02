//! The bytes of [`set_text_style`].

use std::ops::Range;
use std::rc::Rc;

use lopdf::{Dictionary, Document, ObjectId};
use pdf_document::StyledText;

use super::family::{Face, Names};
use super::fill::{keep_what_fills, restretched};
use super::layout::{arranged, shifts, Placed};
use super::letters;
use super::stretch::{Setting, Shown};
use super::{allowed, place_of, TextChange, TextStyleRefusal, TEXT_SIZES_PT};
use crate::edit::{
    apply_edits, format_number, matrix_operator, own_scope, scope_resources, scope_stream, splice,
};
use crate::error::EditError;
use crate::insert::ensure_standard_font_resource;
use crate::parse::{read_located_content, Blank, LocatedContent, LocatedTextRun, Matrix};
use crate::restyle::decoration::{self, fill_operator, Found, Placement};
use crate::restyle::synthetic::{
    colour_operations, is_stroke_colour, stroke_twin, FILL_AND_STROKE,
};
use crate::restyle::{background, restore_text_matrix};
use crate::style::{colour, visible_size, PaintState};
use crate::transform::same_forms;

/// What happens to one run, by its place in the page's parse.
#[derive(Debug, Clone)]
pub(super) struct Change {
    pub(super) place: usize,
    /// Its new size over the one it has.
    pub(super) factor: f64,
    /// The font it is written in, where that is another.
    pub(super) face: Option<Rc<Face>>,
    /// Its advance at that size and with its new spacing, in text space, and
    /// what of it is before its first letter and after its last.
    pub(super) grown: f64,
    pub(super) blanks: Option<[f64; 2]>,
    /// Its new `Tc`, where that changes.
    pub(super) letter_spacing: Option<f64>,
    /// Its new `Tw`, the same way.
    word_spacing: Option<f64>,
    /// What it shows instead, as a `TJ`: the same letters, in the codes of
    /// another font or with other spaces between the words.
    operand: Option<Vec<u8>>,
    /// How far it moves on the page, where a run before it or a line above
    /// it pushes it along, or its line is put elsewhere.
    pub(super) shift: (f64, f64),
    /// Whether the stroke that thickens it is in the colour of its letters,
    /// and so takes the new one.
    stroke_follows: bool,
}

impl Change {
    /// Has the run show `shown` instead.
    pub(super) fn show(&mut self, shown: &Shown) {
        self.operand = Some(shown.operand());
        self.word_spacing = shown.word_spacing();
    }

    /// `shown`, which `run` shows in its own font, in the one it gets.
    pub(super) fn recoded(&self, run: &LocatedTextRun, shown: &Shown) -> Result<Shown, EditError> {
        let Some(face) = &self.face else {
            return Ok(shown.clone());
        };
        let had = PaintState::read(&run.paint_state).word_spacing;
        let words = shown.word_spacing().unwrap_or(had);
        let size = run.placement.font_size * self.factor;
        (shown.written_in(face, words / size)).ok_or(refused(TextStyleRefusal::LettersMissing))
    }
}

/// Changes every run of `texts` as `asked`. See [`super`] for what stays.
///
/// Whether a text is one that should be arranged is for
/// [`super::arranged_text`] to say when the edit is made, and not asked again
/// here: a stamp the save puts on the page first is not part of the answer.
///
/// All or nothing up to the first write: a run that is not there or cannot
/// take what is asked ([`TextStyleRefusal`]) is refused before anything
/// changes.
pub fn set_text_style(
    document: &mut Document,
    page_object: ObjectId,
    texts: &[StyledText],
    asked: TextChange,
) -> Result<(), EditError> {
    let TextChange { size, fill, .. } = asked;
    if size.is_some_and(|size| !TEXT_SIZES_PT.contains(&size)) {
        return Err(refused(TextStyleRefusal::SizeOutOfRange));
    }
    let mut located = read_located_content(document, page_object)?;
    let mut changes: Vec<Change> = Vec::new();
    for text in texts {
        for change in changes_of(document, page_object, &located, text, asked)? {
            if changes.iter().all(|other| other.place != change.place) {
                changes.push(change);
            }
        }
    }
    // The lines are on the page itself, whatever form their run is in.
    let found = decoration::find(&located);
    let boxes = background::all(&located);
    let lines = lines_of(&located, &boxes, &found, &changes, fill);
    // A colour is of the letters alone.
    let boxes = match asked.reshapes_letters() || asked.arrange.is_some() {
        true => boxes_of(&located, &boxes, &changes),
        false => Vec::new(),
    };
    let on_page = lines.iter().map(|(line, _)| line.stream_index);
    let on_page: Vec<usize> = on_page.chain(boxes.iter().map(|own| own.0)).collect();

    let mut form_written = false;
    for (path_of, stream_index) in streams(&located, &changes, &on_page) {
        let in_form = path_of.is_some_and(|place| !located.text_runs[place].form_path.is_empty());
        if in_form && form_written {
            // Writing a form can copy the one the next is in.
            located = read_located_content(document, page_object)?;
        }
        form_written |= in_form;
        let form_path = path_of
            .map(|place| located.text_runs[place].form_path.clone())
            .unwrap_or_default();
        let stream = scope_stream(document, &located, &form_path, stream_index)?;
        let resources = scope_resources(document, page_object, &form_path);
        let mut names = Names::in_resources(document, &resources);
        let mut edits = Vec::new();
        for change in &changes {
            let run = &located.text_runs[change.place];
            if run.stream_index == stream_index && same_forms(&run.form_path, &form_path) {
                let face = change.face.as_ref();
                let font = face.map(|face| names.name(document, face.base_font));
                edits.push(rewritten(
                    run,
                    &stream.bytes,
                    change,
                    font.as_deref(),
                    fill,
                )?);
            }
        }
        if !in_form {
            for (line, at) in &lines {
                if line.stream_index == stream_index {
                    edits.push(decoration::redrawn(line, &stream.bytes, at, fill));
                }
            }
            let own = boxes.iter().filter(|own| own.0 == stream_index);
            edits.extend(own.map(|(_, span, drawn)| (span.clone(), drawn.clone())));
        }
        let bytes = apply_edits(&stream.bytes, edits)?;
        let scope = own_scope(document, page_object, &form_path, stream_index, &stream)?;
        let whole = 0..stream.bytes.len();
        splice(document, scope.stream_object, &stream, whole, &bytes)?;
        for (base_font, name) in names.given() {
            ensure_standard_font_resource(document, scope.owner, &name, base_font)?;
        }
    }
    Ok(())
}

pub(super) fn refused(refusal: TextStyleRefusal) -> EditError {
    EditError::TextStyleRefused(refusal)
}

/// What a family, a size, a colour and an arrangement change about each run of `text`.
pub(super) fn changes_of(
    document: &Document,
    page_object: ObjectId,
    located: &LocatedContent,
    text: &StyledText,
    asked: TextChange,
) -> Result<Vec<Change>, EditError> {
    let TextChange {
        family,
        size,
        fill,
        letter_spacing,
        arrange,
    } = asked;
    let mut changes: Vec<Change> = Vec::new();
    let mut lines = Vec::new();
    let mut reshaped = false;
    for line in text.lines.iter().filter(|line| !line.is_empty()) {
        let mut placed = Vec::new();
        for item in line {
            let place = place_of(located, item)?;
            let run = &located.text_runs[place];
            let resources = scope_resources(document, page_object, &run.form_path);
            let (sizes, fills) = allowed(document, &resources, located, run);
            if asked.reshapes_letters() || arrange.is_some() {
                sizes.map_err(refused)?;
            }
            if fill.is_some() {
                fills.map_err(refused)?;
            }
            let face = match family {
                Some(family) => {
                    // Read once for the words of a text that are in one font.
                    let same = changes.last().filter(|last| {
                        let last = &located.text_runs[last.place];
                        last.run.resource_font_name == run.run.resource_font_name
                            && same_forms(&last.form_path, &run.form_path)
                    });
                    match same {
                        Some(last) => last.face.clone(),
                        None => Face::of(document, &resources, run, family)?.map(Rc::new),
                    }
                }
                None => None,
            };
            let has = visible_size(&run.placement);
            let factor = match size {
                Some(size) if (size - has).abs() > 1e-9 => size / has,
                _ => 1.0,
            };
            let placement = &run.placement;
            let spaced = match letter_spacing {
                Some(points) => letters::operand(run, points, has * factor)?,
                None => None,
            };
            // What each letter comes further, in text space.
            let more = spaced.map_or(0.0, |spacing| {
                let had = PaintState::read(&run.paint_state).char_spacing;
                (spacing - had) * placement.advance_scale / placement.font_size
            });
            let whole = Blank {
                advance: placement.advance,
                spacing: placement.spacing,
                glyphs: placement.glyphs,
            };
            let becomes = |part: Blank| part.at(factor) + part.glyphs as f64 * more;
            let mut grown = becomes(whole);
            let mut blanks = placement.blanks.map(|blanks| blanks.map(becomes));
            let mut change = Change {
                place,
                factor,
                face,
                grown,
                blanks,
                letter_spacing: spaced,
                word_spacing: None,
                operand: None,
                shift: (0.0, 0.0),
                stroke_follows: false,
            };
            if let Some(face) = change.face.clone() {
                let stream = scope_stream(document, located, &run.form_path, run.stream_index)?;
                let shown = Shown::of(&face.own, &stream.bytes[run.operand_span.clone()])
                    .ok_or(refused(TextStyleRefusal::LettersMissing))?;
                let shown = change.recoded(run, &shown)?;
                (grown, blanks) = shown.measure(Setting::of(run, factor, spaced));
                (change.grown, change.blanks) = (grown, blanks);
                change.show(&shown);
            }
            if spaced.is_some() && grown * placement.advance <= 0.0 {
                return Err(refused(TextStyleRefusal::LetterSpacingOutOfRange));
            }
            reshaped |= factor != 1.0 || spaced.is_some() || change.face.is_some();
            placed.push(Placed {
                transform: placement.text_matrix.then(placement.ctm),
                advance: placement.advance,
                grown,
                blanks: placement
                    .blanks
                    .map(|blanks| blanks.map(|blank| blank.advance)),
                grown_blanks: blanks,
                size: has,
                factor,
            });
            let stroked = PaintState::read(&run.paint_state).render_mode == FILL_AND_STROKE;
            change.stroke_follows = stroked && strokes_in_its_fill(document, &resources, run);
            changes.push(change);
        }
        lines.push(placed);
    }
    let within = match arrange.and_then(|arrange| arrange.align) {
        Some(align) => {
            let page = (document, page_object, located);
            restretched(page, text.anchor, align, &mut lines, &mut changes)?
        }
        None => {
            if reshaped {
                keep_what_fills(document, page_object, located, &mut changes);
            }
            None
        }
    };
    let shifts = match arrange {
        Some(arrange) => Some(
            arranged(&lines, text.anchor, arrange, within)
                .ok_or(refused(TextStyleRefusal::NotOneParagraph))?,
        ),
        None => reshaped.then(|| shifts(&lines, text.anchor)),
    };
    if let Some(shifts) = shifts {
        for (change, shift) in changes.iter_mut().zip(shifts.into_iter().flatten()) {
            change.shift = shift;
        }
    }
    Ok(changes)
}

/// Whether the outline of `run` is in the colour it is filled with.
pub(crate) fn strokes_in_its_fill(
    document: &Document,
    resources: &Dictionary,
    run: &LocatedTextRun,
) -> bool {
    let stroke = colour::stroke_of(document, resources, run);
    stroke == colour::fill_of(document, resources, run)
        && (stroke.is_some() || twins(&run.paint_state))
}

/// Whether the stroke colour is set by the operators that set the fill, two
/// colours of a space nothing here can read being the same only then.
fn twins(paint_state: &[u8]) -> bool {
    let of = |stroke: bool| -> Vec<Vec<u8>> {
        colour_operations(paint_state)
            .into_iter()
            .filter_map(|(operator, bytes)| {
                let operands = bytes[..bytes.len() - operator.len()].to_vec();
                let twin = if stroke {
                    is_stroke_colour(&operator).then_some(operator.as_str())
                } else {
                    stroke_twin(&operator)
                }?;
                Some([operands, twin.as_bytes().to_vec()].concat())
            })
            .collect()
    };
    of(true) == of(false)
}

/// The lines under and through the runs that change, each with what it is
/// drawn from after. One that two runs could claim goes with the first.
fn lines_of<'a>(
    located: &LocatedContent,
    boxes: &[Found<()>],
    found: &'a [Found],
    changes: &[Change],
    fill: Option<[f64; 3]>,
) -> Vec<(&'a Found, Placement)> {
    let mut lines: Vec<(&Found, Placement)> = Vec::new();
    for change in changes {
        let run = &located.text_runs[change.place];
        for line in background::lines_of(boxes, found, run) {
            let taken = |(other, _): &(&Found, Placement)| {
                other.stream_index == line.stream_index && other.span == line.span
            };
            if lines.iter().any(taken) {
                continue;
            }
            let after = changed(run, change).placement;
            let placement = Placement {
                // It is drawn after the correction it has.
                correction: Matrix::IDENTITY,
                ctm: after.ctm,
                text_matrix: after.text_matrix,
                font_size: after.font_size,
                advance: after.advance,
                fill_rgb: fill.unwrap_or_default(),
            };
            lines.push((line, placement));
        }
    }
    lines
}

/// The edit that draws each background of the runs that change around its run,
/// and the stream it is in. One that two runs share goes with the first.
fn boxes_of(
    located: &LocatedContent,
    boxes: &[Found<()>],
    changes: &[Change],
) -> Vec<(usize, Range<usize>, Vec<u8>)> {
    let (mut edits, mut taken) = (Vec::new(), Vec::new());
    for change in changes {
        let own = background::behind(located, boxes, &located.text_runs[change.place]);
        if let Some((own, range)) = own.filter(|own| !taken.contains(&own.0.path)) {
            taken.push(own.path);
            let mut after = located.text_runs[range.clone()].to_vec();
            for change in changes.iter().filter(|own| range.contains(&own.place)) {
                let run = &mut after[change.place - range.start];
                *run = changed(run, change);
            }
            let whole = background::whole(&after);
            let edit = whole.and_then(|whole| background::redrawn(located, own, &whole));
            edits.extend(edit.map(|(span, drawn)| (own.stream_index, span, drawn)));
        }
    }
    edits
}

/// `run` as `change` leaves it. Its rise stays, which no size changes.
fn changed(run: &LocatedTextRun, change: &Change) -> LocatedTextRun {
    let mut after = run.clone();
    let placement = &mut after.placement;
    placement.font_size *= change.factor;
    placement.advance = change.grown;
    if let Some(moved) = moved(run, change.shift) {
        placement.text_matrix = moved;
    }
    after
}

/// Every stream something is written in, by the run that is in it (`None`
/// where only a line or a background is, which are `on_page`) and its index.
fn streams(
    located: &LocatedContent,
    changes: &[Change],
    on_page: &[usize],
) -> Vec<(Option<usize>, usize)> {
    let mut streams: Vec<(Option<usize>, usize)> = Vec::new();
    for change in changes {
        let run = &located.text_runs[change.place];
        let known = streams.iter().any(|(place, index)| {
            place.is_some_and(|place| {
                *index == run.stream_index
                    && same_forms(&located.text_runs[place].form_path, &run.form_path)
            })
        });
        if !known {
            streams.push((Some(change.place), run.stream_index));
        }
    }
    for on_page in on_page {
        let known = streams.iter().any(|(place, index)| {
            index == on_page
                && place.is_none_or(|place| located.text_runs[place].form_path.is_empty())
        });
        if !known {
            streams.push((None, *on_page));
        }
    }
    streams
}

/// The text matrix of `run` moved by `shift` on the page; `None` when it
/// stays, or its page cannot be mapped back.
fn moved(run: &LocatedTextRun, shift: (f64, f64)) -> Option<Matrix> {
    if shift.0.abs() < 1e-9 && shift.1.abs() < 1e-9 {
        return None;
    }
    let placement = &run.placement;
    let back = placement.ctm.invert()?;
    let shifted = Matrix::translate(shift.0, shift.1);
    let moved = (placement.text_matrix.then(placement.ctm))
        .then(shifted)
        .then(back);
    // Only where it is changes: rounding must not lean it.
    Some(Matrix {
        e: moved.e,
        f: moved.f,
        ..placement.text_matrix
    })
}

/// The span of `run`'s show operation in `stream` and what goes there, in
/// `font` where it gets another.
fn rewritten(
    run: &LocatedTextRun,
    stream: &[u8],
    change: &Change,
    font: Option<&str>,
    fill: Option<[f64; 3]>,
) -> Result<(Range<usize>, Vec<u8>), EditError> {
    let span = run.operation_span.clone();
    let resized = change.factor != 1.0;
    let spaced = change.letter_spacing;
    // `"` would set the spacing it had again, and only `TJ` takes an array, so
    // with another of either the run is placed where it is.
    let outright = spaced.is_some() && run.operator == "\"" || change.operand.is_some();
    let moved = moved(run, change.shift).or(outright.then_some(run.placement.text_matrix));
    let (mut before, mut after) = (Vec::new(), Vec::new());
    if let Some(fill) = fill {
        let operator = fill_operator(fill);
        push(&mut before, &operator);
        restore(&mut after, run, |operator| stroke_twin(operator).is_some());
        if change.stroke_follows {
            let numbers = &operator[..operator.len() - 2];
            push(&mut before, &[numbers, b"RG"].concat());
            restore(&mut after, run, is_stroke_colour);
        }
    }
    let placement = &run.placement;
    if resized || font.is_some() {
        let own = run.run.resource_font_name.as_str();
        let select = |font: &str, size: f64| {
            let size = format!(" {} Tf", format_number(size));
            [name_operand(font), size.into_bytes()].concat()
        };
        let size = placement.font_size * change.factor;
        push(&mut before, &select(font.unwrap_or(own), size));
        push(&mut after, &select(own, placement.font_size));
    }
    if resized {
        if let Some(width) = pen_width(run) {
            let scaled = format!("{} w", format_number(width * change.factor));
            push(&mut before, scaled.as_bytes());
            push(&mut after, format!("{} w", format_number(width)).as_bytes());
        }
    }
    let shown = match moved {
        None => [set("Tc", spaced), stream[span.clone()].to_vec()].concat(),
        // Placed outright: a `'` or `"` must not feed a line first, and what
        // `"` sets for the text after it is set by name.
        Some(matrix) => {
            if run.operator == "\"" {
                let state = PaintState::read(&run.paint_state);
                let (words, characters) = (state.word_spacing, state.char_spacing);
                let spacing = format!(
                    "{} Tw {} Tc",
                    format_number(words),
                    format_number(characters)
                );
                push(&mut before, spacing.as_bytes());
            }
            // Before what the run itself is given.
            let mut shown = set("Tc", spaced);
            shown.extend_from_slice(&set("Tw", change.word_spacing));
            shown.extend_from_slice(&matrix_operator(matrix));
            let is_array = change.operand.is_some() || run.operator == "TJ";
            shown.extend_from_slice(match &change.operand {
                Some(operand) => operand,
                None => &stream[run.operand_span.clone()],
            });
            shown.extend_from_slice(if is_array { b" TJ" } else { b" Tj" });
            shown
        }
    };
    push(&mut before, &shown);
    let had = PaintState::read(&run.paint_state);
    after.extend_from_slice(&set("Tc", spaced.map(|_| had.char_spacing)));
    let words = change.word_spacing.map(|_| had.word_spacing);
    after.extend_from_slice(&set("Tw", words));
    if resized || spaced.is_some() || moved.is_some() {
        after.extend_from_slice(&restore_text_matrix(run, placement.advance)?);
    }
    before.extend_from_slice(&after);
    while before.last() == Some(&b' ') {
        before.pop();
    }
    Ok((span, before))
}

/// `value operator`, where there is one to set.
fn set(operator: &str, value: Option<f64>) -> Vec<u8> {
    let operation = |value| format!("{} {operator} ", format_number(value)).into_bytes();
    value.map(operation).unwrap_or_default()
}

fn push(out: &mut Vec<u8>, operation: &[u8]) {
    out.extend_from_slice(operation);
    out.push(b' ');
}

/// The operators of `run`'s own paint state that `wanted` picks, verbatim.
fn restore(out: &mut Vec<u8>, run: &LocatedTextRun, wanted: impl Fn(&str) -> bool) {
    for (operator, bytes) in colour_operations(&run.paint_state) {
        if wanted(&operator) {
            push(out, &bytes);
        }
    }
}

/// How wide the pen is that thickens `run`'s letters; `None` when none does,
/// or a graphics state set it, which is not read here: that stays as wide.
fn pen_width(run: &LocatedTextRun) -> Option<f64> {
    if PaintState::read(&run.paint_state).render_mode != FILL_AND_STROKE {
        return None;
    }
    let operations = colour_operations(&run.paint_state);
    let set = operations.iter().rfind(|(operator, _)| operator == "w");
    match set {
        Some((_, bytes)) => {
            let width = String::from_utf8_lossy(&bytes[..bytes.len() - 1]).into_owned();
            width.trim().parse().ok()
        }
        None if operations.iter().any(|(operator, _)| operator == "gs") => None,
        None => Some(1.0),
    }
}

/// `/Name`, with what a name cannot hold as it is escaped.
fn name_operand(name: &str) -> Vec<u8> {
    let mut out = vec![b'/'];
    for byte in name.bytes() {
        match byte {
            b'!'..=b'~' if !b"#()<>[]{}/%".contains(&byte) => out.push(byte),
            other => out.extend_from_slice(format!("#{other:02X}").as_bytes()),
        }
    }
    out
}

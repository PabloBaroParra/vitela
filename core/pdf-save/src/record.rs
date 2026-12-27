//! How a page-content edit joins the pending queue (B25): folded into the
//! queued edit of the same item, or validated and appended — the one policy
//! every shell records through.
//!
//! This used to live in `pdf-ffi`, so a shell that calls the core directly
//! (`apps/linux-gtk`) had no way to reach it and kept rules of its own. It
//! needs nothing the FFI owns: the `Document`, the untouched bytes the queue
//! was recorded against, and the imported PDFs whose pages it may name.
//!
//! Each entry point leaves the document untouched when it refuses, so a
//! caller can retry after rewriting the base (`pdf-ffi`'s checkpoint).

use pdf_document::{Command, ContentItemId, Document, PageId, Rect, TextRun, TransformItem};
use pdf_manip::LopdfDocument;

use crate::as_written::{AsWritten, Traced};
use crate::bridge::ImportedSources;
use crate::checkpoint::{last_painted_first, names_a_twin, turns_later_edits_to_a_twin};
use crate::content::{
    content_page, is_turned, page_after_pending, validate_content_command,
    validate_content_command_after_pending, validate_pending_content_edits,
};
use crate::error::SaveError;
use crate::inserted_text;
use crate::measured_text::pushes_a_line;
use crate::origin::{on_pending_page, run_lines_of};

mod blank_page;
mod pushed;
mod restyle;
mod text_format;
mod transform;

pub use text_format::record_text_format;

/// Why an edit was not recorded.
#[derive(Debug)]
pub enum RecordError {
    /// The queue cannot take this edit as it stands; the reason is worded
    /// for the reader.
    Refused(String),
    /// The edit names something an edit still in the queue changed, and only
    /// once that is written can it be recorded: by a checkpoint, or where the
    /// session may take none, by a save.
    SaveFirst,
    /// The edit itself does not apply to the page it names.
    Invalid(SaveError),
}

impl From<SaveError> for RecordError {
    fn from(error: SaveError) -> Self {
        Self::Invalid(error)
    }
}

impl std::fmt::Display for RecordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(detail) => f.write_str(detail),
            Self::SaveFirst => f.write_str(
                "There is already an unsaved edit here — save the document before changing \
                 it again.",
            ),
            Self::Invalid(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for RecordError {}

/// Records one page-content edit: folded into the queued edit of the same
/// item when there is one, validated against `base`, then applied.
///
/// An edit of a blank page the session inserted is held to the save's own
/// replay of that page instead (see [`blank_page`]).
pub fn record_content_command(
    document: &mut Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: Command,
) -> Result<(), RecordError> {
    if must_be_written_first(document, base, sources, &command) {
        return Err(save_first());
    }
    blank_page::record(document, command, |document, command| {
        pushed::checked(document, base, sources, command, |document, command| {
            // A mirror, and any edit of an item with one queued, is never
            // folded, and is held to the whole queue already (see
            // `transform`).
            if let Some(recorded) = transform::record(document, base, sources, &command) {
                return recorded;
            }
            keeping_the_queue(document, base, sources, command, |document, command| {
                record_single(document, base, sources, command)
            })
        })
    })
}

/// Whether `command` names an item no save could find in the queue as it
/// stands, or could take another for: then it is not tried at all, since the
/// checks may well pass it and every save after would fail.
fn must_be_written_first(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: &Command,
) -> bool {
    edits_a_repeated_copy(document, command)
        || leaves_its_line_behind(document, base, sources, command)
        || goes_before_the_look_that_has_it(document, base, sources, command)
        || names_a_twin(document, base, sources, command)
}

/// Whether `command` edits the underline or strike of a run on its own by
/// changing an edit queued before a look the run was given: that look would
/// find the line gone and draw another, or find it back and take it off.
fn goes_before_the_look_that_has_it(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: &Command,
) -> bool {
    let entries = document.pending_edits.entries();
    children(command).iter().any(|child| {
        let Some(Target::Path(line, page)) = target(child) else {
            return false;
        };
        let names_it =
            |entry: &Command| (children(entry).iter()).any(|it| target(it) == target(child));
        let Some(changed) = entries.iter().position(names_it) else {
            return false;
        };
        let given: Vec<ContentItemId> = (entries[changed + 1..].iter().flat_map(children))
            .filter_map(|queued| match queued {
                Command::RestyleTextRun { item, .. } if item.page == page => Some(item.id),
                _ => None,
            })
            // A run that goes the same way still has its line where it was.
            .filter(|run| !goes_along(command, child, (*run, page)))
            .collect();
        !given.is_empty()
            && (lines_on(document, base, sources, page).iter())
                .any(|(run, own)| *own == line && run.is_none_or(|run| given.contains(&run)))
    })
}

/// Whether `command` does to `run` what its child `line` does to a shape:
/// takes both off the page, or moves both as far.
fn goes_along(command: &Command, line: &Command, (id, page): (ContentItemId, PageId)) -> bool {
    children(command).iter().any(|child| match (child, line) {
        (Command::RemoveTextRun(run), Command::RemovePath(_)) => (run.id, run.page) == (id, page),
        (
            Command::MoveTextRun { item, to },
            Command::MovePath {
                item: path,
                to: there,
            },
        ) => {
            let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
            (item.id, item.page) == (id, page)
                && near(to.x - item.bbox.x, there.x - path.bbox.x)
                && near(to.y - item.bbox.y, there.y - path.bbox.y)
        }
        _ => false,
    })
}

/// An underline or strike, after the run it is under in the file.
type OwnedLine = (Option<ContentItemId>, ContentItemId);

/// The underlines and strikes `page` has in the file, each with the run it is
/// under there. One that is under none may have been put back under any since.
/// None for a page that does not read, which later checks refuse.
fn lines_on(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    page: PageId,
) -> Vec<OwnedLine> {
    let own = run_lines_of(document, page, base, sources).unwrap_or_default();
    let all = on_pending_page(document, page, base, sources, |mut page| page.lines());
    let mut lines = all.unwrap_or_default();
    lines.retain(|line| own.iter().all(|(_, other)| other != line));
    let own = own.into_iter().map(|(run, line)| (Some(run), line));
    own.chain(lines.into_iter().map(|line| (None, line)))
        .collect()
}

/// Whether `command` moves, removes or restyles a run by changing an edit queued
/// before, while an edit after that one, or in the same step, names the run's
/// underline or strike on its own. A line goes with its run from where it is
/// when the run's edit is written: in that earlier place it may still be
/// somewhere else, and stay on the page, or be taken off before the edit that
/// names it. A look would be given to the run before its line was edited, and
/// say nothing of the one it has or lacks since.
fn leaves_its_line_behind(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: &Command,
) -> bool {
    let entries = document.pending_edits.entries();
    let own: Vec<Target> = children(command).iter().flat_map(targets).collect();
    let mut pages: Vec<(PageId, Vec<OwnedLine>)> = Vec::new();
    children(command).iter().any(|child| {
        let (run, removes) = match child {
            Command::RemoveTextRun(run) => (run, true),
            Command::MoveTextRun { item, .. } => (item, false),
            // A format is never folded, nor is anything into one.
            Command::RestyleTextRun { item, .. } if !command.is_text_format() => (item, false),
            _ => return false,
        };
        let named = target(child);
        let restyles = matches!(child, Command::RestyleTextRun { .. });
        let changed = entries.iter().position(|entry| match entry {
            _ if restyles => {
                let looks = |queued: &Command| {
                    matches!(queued, Command::RestyleTextRun { .. }) && target(queued) == named
                };
                !entry.is_text_format() && children(entry).iter().any(looks)
            }
            Command::Batch(children) => children.iter().any(|child| target(child) == named),
            Command::ReplaceTextRunContent { .. }
            | Command::ReplaceTextRunWithInsertedFont { .. } => removes && target(entry) == named,
            _ => false,
        });
        let Some(changed) = changed else {
            return false;
        };
        // A text style takes the lines of its runs along, wherever they are.
        let apart: Vec<ContentItemId> = (entries[changed..].iter().flat_map(children))
            .filter(|queued| !matches!(queued, Command::SetTextStyle { .. }))
            .flat_map(targets)
            .filter(|target| !own.contains(target))
            .filter_map(|target| match target {
                Target::Path(id, page) if page == run.page => Some(id),
                _ => None,
            })
            .collect();
        if apart.is_empty() {
            return false;
        }
        let at = pages.iter().position(|(page, _)| *page == run.page);
        let at = at.unwrap_or_else(|| {
            pages.push((run.page, lines_on(document, base, sources, run.page)));
            pages.len() - 1
        });
        let mut lines = pages[at].1.iter();
        lines.any(|(of, line)| of.is_none_or(|of| of == run.id) && apart.contains(line))
    })
}

/// Whether `command` names a copy a queued repeat put on a page
/// ([`Command::RepeatContent`]), which its id says: the page's own item under
/// it is edited like any other. The file holds the copy only once the queue
/// is written, and under another name.
fn edits_a_repeated_copy(document: &Document, command: &Command) -> bool {
    let entries = document.pending_edits.entries();
    children(command).iter().flat_map(targets).any(|target| {
        pdf_edit::pending_log_index(target_id(&target))
            .and_then(|index| entries.get(index))
            .is_some_and(|entry| matches!(entry, Command::RepeatContent { .. }))
    })
}

/// How far an edit that was just recorded has been checked.
#[derive(PartialEq)]
enum Checked {
    /// Against its page with every pending edit replayed first.
    WithTheQueue,
    /// Against the page as the file has it.
    Alone,
}

/// Records `command` through `record`, making sure the queue still replays
/// when a restack or a transform is pending on its page. Either names its
/// members at the boxes the queue had put them in, so an edit folded into an
/// earlier entry can leave it nothing to find, and every save after would
/// fail. "Save first" lets the checkpoint write the queue and retry the edit.
///
/// A replay reads the page again for each edit in the queue, so one `record`
/// has done is not done again.
fn keeping_the_queue(
    document: &mut Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: Command,
    record: impl FnOnce(&mut Document, Command) -> Result<Checked, RecordError>,
) -> Result<(), RecordError> {
    let page = children(&command).first().and_then(content_page);
    if !names_shown_boxes_from(document, 0, page) {
        return record(document, command).map(drop);
    }
    let mut probe = document.clone();
    let checked = record(&mut probe, command)?;
    if let (Checked::Alone, Some(page)) = (checked, page) {
        page_after_pending(&probe, base, sources, page).map_err(|_| save_first())?;
    }
    *document = probe;
    Ok(())
}

/// Whether an entry at or after `index` restacks, transforms, crops or
/// resizes content of `page`, and so names it at the boxes the entries before it left it in,
/// or adds text in a font one of them may have put there.
pub(crate) fn names_shown_boxes_from(
    document: &Document,
    index: usize,
    page: Option<PageId>,
) -> bool {
    document.pending_edits.entries()[index..]
        .iter()
        .flat_map(children)
        .any(|entry| {
            matches!(
                entry,
                Command::RestackContent { .. }
                    | Command::TransformContent { .. }
                    | Command::InsertPaintedText { .. }
                    | Command::CropImage { .. }
                    | Command::SetTextStyle { .. }
            ) && content_page(entry) == page
        })
}

/// [`record_content_command`] against the queue as it stands.
fn record_single(
    document: &mut Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    mut core_command: Command,
) -> Result<Checked, RecordError> {
    // It names no item, and its font may be one the queue has still to write.
    if matches!(core_command, Command::InsertPaintedText { .. }) {
        validate_content_command_after_pending(document, base, sources, &core_command)?;
        append(document, core_command)?;
        return Ok(Checked::WithTheQueue);
    }
    // An item inside a queued batch (a block edit, B25 T-207) is edited
    // again through that batch, which keeps the snapshot the file holds.
    let folded = match fold_into_queued_batch(document, &core_command) {
        Ok(folded) => folded,
        // Not the same kind of edit as the batch's child for this item —
        // retyping a run of a moved block, say. It can still follow the
        // batch as its own step if the save could replay it after it.
        Err(refusal) => {
            validate_content_command_after_pending(document, base, sources, &core_command)
                .map_err(|_| refusal)?;
            append(document, core_command)?;
            return Ok(Checked::WithTheQueue);
        }
    };
    if let Some((index, batch)) = folded {
        validate_content_command(document, base, sources, &batch)?;
        if turns_later_edits_to_a_twin(document, base, sources, index, &batch) {
            return Err(save_first());
        }
        keeps_later_edits(document, base, sources, index, &batch)?;
        amend(document, index, batch)?;
        return Ok(Checked::Alone);
    }
    // Bold / italic / underline toggles, and edits of a run that has one
    // queued, follow their own fold rules (see `restyle`).
    if let Some(recorded) = restyle::record(document, base, sources, &core_command) {
        return recorded.map(|()| Checked::Alone);
    }
    let queued = pending_text_amendment_index(document, &core_command)?;
    if let Some(index) = queued {
        // What a caller holds is the run as `read_page_content` reads it
        // now — the queued text edit already applied. The save replays
        // against the untouched bytes, so the fold keeps the snapshot the
        // queued command was built from, including repeated moves.
        core_command = with_queued_item(&document.pending_edits.entries()[index], core_command);
        if let Command::InsertPaintedText { item, paint } = core_command {
            let painted = inserted_text::measured(document, base, sources, item, paint)?;
            amend_painted(document, base, sources, index, painted)?;
            return Ok(Checked::WithTheQueue);
        }
    }
    // Validate before recording, never only at save time — see
    // `validate_content_command` for why a content command recorded
    // unchecked can only fail later, and take every other queued edit down
    // with it.
    validate_content_command(document, base, sources, &core_command)?;
    if queued.is_some_and(|index| {
        turns_later_edits_to_a_twin(document, base, sources, index, &core_command)
    }) {
        return Err(save_first());
    }

    match queued {
        // Retyping, deleting a retyped run or moving again amends its queued
        // command instead of appending another. `EditLog::amend`'s own docs
        // carry the reasoning: a save replays content commands in order
        // against a document it mutates as it goes, so a second command
        // against the same run would resolve against nothing and take the
        // whole save down.
        //
        // A further move, resize or delete of an image or a shape is still a
        // step of its own — the reader drags one and then another of its
        // handles, and takes each back alone. Text keeps folding: a retype is
        // idempotent in its target, so repeated retypes are one step.
        Some(index) if is_geometry_edit(&core_command) => amend_step(document, index, core_command),
        Some(index) => amend(document, index, core_command),
        None => append(document, core_command),
    }?;
    Ok(Checked::Alone)
}

/// Puts `painted` in the place of the entry at `index`, as long as the queue can
/// still be written: its font may be one an entry before it brought, so it is
/// not held to the page alone.
fn amend_painted(
    document: &mut Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    index: usize,
    painted: Command,
) -> Result<(), RecordError> {
    let mut probe = document.clone();
    amend(&mut probe, index, painted.clone())?;
    if validate_pending_content_edits(&probe, base, sources).is_err()
        || turns_later_edits_to_a_twin(document, base, sources, index, &painted)
    {
        return Err(save_first());
    }
    *document = probe;
    Ok(())
}

/// Records a restack ([`Command::RestackContent`]) as one undo step, after
/// checking it against its page as the save will find it: every pending
/// page-content edit replayed first, then this. A restack names its members
/// as the reader sees them, which is where a pending edit may have put them.
///
/// One the page cannot take comes back [`RecordError::Invalid`] — a member
/// the replay does not find (which a checkpoint may still find), or one
/// `pdf_edit::RestackRefusal` names, which [`restack_refusal`] reads back.
/// A restack on a blank page the session inserted is held to the save's own
/// replay of that page.
pub fn record_restack(
    document: &mut Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: Command,
) -> Result<(), RecordError> {
    if !matches!(command, Command::RestackContent { .. }) {
        return Err(unsupported("only a restack is recorded here"));
    }
    if names_a_twin(document, base, sources, &command) {
        return Err(save_first());
    }
    blank_page::record(document, command, |document, command| {
        pushed::checked(document, base, sources, command, |document, command| {
            validate_content_command_after_pending(document, base, sources, &command)?;
            append(document, command)
        })
    })
}

/// What a refused restack was refused for, when `pdf-edit` refused it: a
/// member it cannot repaint elsewhere, or a restack that would change
/// nothing. `None` for any other failure.
pub fn restack_refusal(error: &RecordError) -> Option<pdf_edit::RestackRefusal> {
    match error {
        RecordError::Invalid(SaveError::Edit(pdf_edit::EditError::NotRestackable(refusal))) => {
            Some(*refusal)
        }
        _ => None,
    }
}

/// What a refused mirror or turn was refused for, when `pdf-edit` refused the items
/// or the matrix themselves. `None` for any other failure.
pub fn transform_refusal(error: &RecordError) -> Option<pdf_edit::TransformRefusal> {
    match error {
        RecordError::Invalid(SaveError::Edit(pdf_edit::EditError::NotTransformable(refusal))) => {
            Some(*refusal)
        }
        _ => None,
    }
}

/// What a refused crop was refused for, when `pdf-edit` refused the image or
/// the crop themselves. `None` for any other failure.
pub fn crop_refusal(error: &RecordError) -> Option<pdf_edit::CropRefusal> {
    match error {
        RecordError::Invalid(SaveError::Edit(pdf_edit::EditError::NotCroppable(refusal))) => {
            Some(*refusal)
        }
        _ => None,
    }
}

/// What a refused size or colour was refused for, when `pdf-edit` refused
/// the text itself. `None` for any other failure.
pub fn text_style_refusal(error: &RecordError) -> Option<pdf_edit::TextStyleRefusal> {
    match error {
        RecordError::Invalid(SaveError::Edit(pdf_edit::EditError::TextStyleRefused(refusal))) => {
            Some(*refusal)
        }
        _ => None,
    }
}

/// What a selection's page says of rearranging it, each `None` where that
/// cannot be told.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SelectionOffer {
    /// See [`restack_offer_of`].
    pub restack: Option<pdf_edit::RestackOffer>,
    /// Whether its images and shapes can be mirrored and turned; not asked of
    /// a selection with text in it.
    pub transform: Option<Result<(), pdf_edit::TransformRefusal>>,
    /// How its text looks now and what of that can be changed, for every run
    /// the page paints it with: one written in two fonts for want of a letter
    /// is two. Not asked of a selection with no text in it.
    pub text: Option<Vec<pdf_edit::TextStyleOffer>>,
    /// How its text is arranged, when that is the lines of one paragraph.
    pub paragraph: Option<pdf_edit::ParagraphOffer>,
}

impl SelectionOffer {
    /// With what the page says of the text in it.
    fn with_text(self, text: Option<pdf_edit::TextOffer>) -> Self {
        let (text, paragraph) = text.map(|text| (text.runs, text.paragraph)).unzip();
        Self {
            text,
            paragraph: paragraph.flatten(),
            ..self
        }
    }

    /// With the text of a page the reader sees turned as it is, and its lines
    /// not to be arranged.
    fn on_page(mut self, document: &Document, selection: &pdf_edit::Selection) -> Self {
        let page = selection.runs.first().map(|run| run.page);
        if let Some(paragraph) = self.paragraph.as_mut() {
            if page.is_some_and(|page| is_turned(document, page)) {
                let turned = pdf_edit::TextStyleRefusal::NotLevel;
                paragraph.refusal.get_or_insert(turned);
            }
        }
        self
    }
}

/// Everything a menu asks of `selection`'s page before it opens. The page as
/// the reader sees it is the pending queue written on a copy, so it is made
/// once for all the questions.
pub fn selection_offer_of(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    selection: &pdf_edit::Selection,
) -> SelectionOffer {
    offer_as_written(document, base, sources, selection).on_page(document, selection)
}

fn offer_as_written(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    selection: &pdf_edit::Selection,
) -> SelectionOffer {
    // The page would answer for the other of the two, but for text that the
    // order it is painted in tells.
    let named = pdf_edit::remove_selection(selection);
    if named.is_some_and(|named| names_a_twin(document, base, sources, &named)) {
        let text = |page: &lopdf::Document, object| {
            twin_text_offer(document, base, sources, (page, object), &selection.runs)
        };
        let text = on_written_page(document, base, sources, selection, text).flatten();
        return SelectionOffer::default().with_text(text);
    }
    let offer = on_written_page(document, base, sources, selection, |page, object| {
        let items = pdf_edit::transform_items(selection);
        SelectionOffer {
            restack: pdf_edit::restack_offer(page, object, selection).ok(),
            transform: items.and_then(|items| pdf_edit::transform_offer(page, object, &items).ok()),
            ..SelectionOffer::default()
        }
        .with_text(text_offer(
            document,
            base,
            sources,
            (page, object),
            &selection.runs,
        ))
    });
    offer.unwrap_or_else(|| {
        let text = blank_page_text_offer(document, base, sources, selection);
        SelectionOffer::default().with_text(text)
    })
}

/// [`SelectionOffer::text`] of `runs` on `page`, the page as the save writes
/// it. A run the queue added or retyped goes by another name or box there
/// than the reader is shown, and is looked for by what it says and where.
fn text_offer(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    (page, object): (&lopdf::Document, lopdf::ObjectId),
    runs: &[TextRun],
) -> Option<pdf_edit::TextOffer> {
    let id = runs.first()?.page;
    // A copy still in the queue goes by the name its font has in the clip,
    // which here may be that of the word it was laid over.
    let is_a_copy = |run: &TextRun| crate::checkpoint::is_a_copy(document, run.id);
    if !crate::as_written::has_pushes(document, id) && !runs.iter().any(is_a_copy) {
        if let Ok(offer) = pdf_edit::text_offer(page, object, runs) {
            return Some(offer);
        }
    }
    let runs = runs_as_written(document, base, sources, (page, object), runs)?;
    pdf_edit::text_offer(page, object, &runs).ok()
}

/// [`text_offer`] of runs one of which has another just like it in its place:
/// `None` unless each is told by what is painted before it.
fn twin_text_offer(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    (page, object): (&lopdf::Document, lopdf::ObjectId),
    runs: &[TextRun],
) -> Option<pdf_edit::TextOffer> {
    let id = runs.first()?.page;
    let written = pdf_edit::read_page_object_content(page, object, id).ok()?;
    let backing = (page, object);
    let as_written = AsWritten::new(document, base, sources, id, backing, written.text_runs);
    let runs: Option<Vec<TextRun>> = (runs.iter())
        .map(|run| match as_written.trace(run) {
            Traced::At(found) => Some(found),
            Traced::WhereShown | Traced::Unsure => None,
        })
        .collect();
    pdf_edit::text_offer(page, object, &runs?).ok()
}

/// `runs`, all on one page, as `object` of `page` paints them, the page with
/// the queue written: one written in several fonts is several there.
fn runs_as_written(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    (page, object): (&lopdf::Document, lopdf::ObjectId),
    runs: &[TextRun],
) -> Option<Vec<TextRun>> {
    let id = runs.first()?.page;
    let written = pdf_edit::read_page_object_content(page, object, id).ok()?;
    let as_written = AsWritten::new(
        document,
        base,
        sources,
        id,
        (page, object),
        written.text_runs,
    );
    let found: Vec<Option<TextRun>> = runs.iter().map(|run| as_written.find(run)).collect();
    if let Some(found) = found.iter().cloned().collect::<Option<Vec<_>>>() {
        return Some(found);
    }
    // What is written under another name, or where it is shown: but not where
    // that may be another run like it.
    let runs = (found.into_iter().zip(runs))
        .map(|(found, run)| {
            found.or_else(|| match as_written.trace(run) {
                Traced::At(found) => Some(found),
                Traced::WhereShown => Some(run.clone()),
                Traced::Unsure => None,
            })
        })
        .collect::<Option<Vec<_>>>()?
        .into_iter();
    let named = Command::Batch(runs.map(Command::RemoveTextRun).collect());
    let written = crate::checkpoint::rebind_on_written_page(id, page, object, named)?;
    let runs = children(&written).iter().filter_map(|child| match child {
        Command::RemoveTextRun(run) => Some(run.clone()),
        _ => None,
    });
    Some(runs.collect())
}

/// The underlines and strikes on a page that `command` draws again, moves or
/// takes off because they go with a run it names, as the page is shown. They
/// are shapes of their own to the reader, who may have locked one.
///
/// It takes a copy of the page's document, so it is for when an edit is
/// recorded, and only where the answer matters.
pub fn lines_redrawn_by(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: &Command,
) -> Vec<pdf_document::PathItem> {
    let mut runs: Vec<&TextRun> = Vec::new();
    // A format that gives no more than a look is recorded without its text
    // style, which draws the lines of every run it names, unless the look
    // pushes one of them along (`record_text_format`).
    let only_restyles = text_format::parts(command).is_some_and(|(restyles, style)| {
        !text_format::changes_anything(&style)
            && matches!(
                pushes_a_line(document, base, sources, &restyles, &style),
                Ok(false)
            )
    });
    for child in children(command) {
        match child {
            Command::RemoveTextRun(item) | Command::MoveTextRun { item, .. } => runs.push(item),
            Command::RestyleTextRun { item, from, to }
                if from.underline && !to.underline || from.strike && !to.strike =>
            {
                runs.push(item);
            }
            Command::RestackContent { runs: items, .. } => runs.extend(items),
            Command::SetTextStyle { texts, .. } if !only_restyles => {
                runs.extend(texts.iter().flat_map(|text| text.runs()));
            }
            _ => {}
        }
    }
    let mut pages: Vec<PageId> = runs.iter().map(|run| run.page).collect();
    pages.sort_unstable();
    pages.dedup();
    let lines = pages.into_iter().filter_map(|page| {
        let runs: Vec<&TextRun> = runs
            .iter()
            .copied()
            .filter(|run| run.page == page)
            .collect();
        lines_of_runs(document, base, sources, page, &runs)
    });
    lines.flatten().collect()
}

/// The lines of `runs`, all on `page`, as the page is shown.
fn lines_of_runs(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    page: PageId,
    runs: &[&TextRun],
) -> Option<Vec<pdf_document::PathItem>> {
    let shown = crate::origin::read_pending_page_content_of(document, page, base, sources).ok()?;
    if shown.paths.is_empty() {
        return None;
    }
    let (probe, object) = match page_after_pending(document, base, sources, page).ok()? {
        Some(written) => written,
        None => {
            let (written, object) = crate::origin::written_blank_page(document, page).ok()?;
            (written.as_lopdf().clone(), object)
        }
    };
    let written = pdf_edit::read_page_object_content(&probe, object, page).ok()?;
    let runs: Vec<TextRun> = runs.iter().map(|run| (*run).clone()).collect();
    let runs = runs_as_written(document, base, sources, (&probe, object), &runs)?;
    let places = pdf_edit::text_run_places(&probe, object, &runs).ok()?;
    let there = |bbox: Rect| {
        let mut lines = places
            .lines
            .iter()
            .filter_map(|place| written.paths.get(*place));
        lines.any(|line| {
            [
                line.bbox.x - bbox.x,
                line.bbox.y - bbox.y,
                line.bbox.width - bbox.width,
                line.bbox.height - bbox.height,
            ]
            .iter()
            .all(|apart| apart.abs() < 1e-3)
        })
    };
    let lines = shown.paths.into_iter().filter(|path| there(path.bbox));
    Some(lines.collect())
}

/// [`text_offer`] on a blank page the session inserted, which
/// [`on_shown_page`] has nothing to show of.
fn blank_page_text_offer(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    selection: &pdf_edit::Selection,
) -> Option<pdf_edit::TextOffer> {
    let page = selection.runs.first()?.page;
    if !selection.is_on_one_page() || !crate::origin::is_blank_page(document, page) {
        return None;
    }
    let (written, object) = crate::origin::written_blank_page(document, page).ok()?;
    text_offer(
        document,
        base,
        sources,
        (written.as_lopdf(), object),
        &selection.runs,
    )
}

/// What each of [`pdf_document::Restack::ALL`] would do to `selection` as
/// the reader sees its page — every pending page-content edit on it written
/// first, on a copy, when there is one — or `None` when that cannot be told:
/// a blank page the session inserted, or a member the page does not hold as
/// named (a box a pending edit only estimates). A caller offers every
/// restack then, and lets [`record_restack`] decide.
pub fn restack_offer_of(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    selection: &pdf_edit::Selection,
) -> Option<pdf_edit::RestackOffer> {
    on_shown_page(document, base, sources, selection, |page, object| {
        pdf_edit::restack_offer(page, object, selection).ok()
    })?
}

/// `ask`ed of `selection`'s page as the reader sees it, or `None` where there
/// is no such page to ask: see [`restack_offer_of`].
fn on_shown_page<T>(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    selection: &pdf_edit::Selection,
    ask: impl FnOnce(&lopdf::Document, lopdf::ObjectId) -> T,
) -> Option<T> {
    // The page would answer for the other of the two.
    let named = pdf_edit::remove_selection(selection)?;
    if names_a_twin(document, base, sources, &named) {
        return None;
    }
    on_written_page(document, base, sources, selection, ask)
}

/// [`on_shown_page`], whatever the page holds in the place of `selection`.
fn on_written_page<T>(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    selection: &pdf_edit::Selection,
    ask: impl FnOnce(&lopdf::Document, lopdf::ObjectId) -> T,
) -> Option<T> {
    if selection.is_empty() || !selection.is_on_one_page() {
        return None;
    }
    let page = selection
        .runs
        .first()
        .map(|run| run.page)
        .or_else(|| selection.images.first().map(|image| image.page))
        .or_else(|| selection.paths.first().map(|path| path.page))?;
    let pending_on_page = document
        .pending_edits
        .entries()
        .iter()
        .flat_map(children)
        .any(|entry| crate::content::writes_on(entry, page));
    if pending_on_page {
        let (probe, object) =
            crate::content::page_after_pending(document, base, sources, page).ok()??;
        return Some(ask(&probe, object));
    }
    match crate::origin::page_backing(document, page, base, sources).ok()? {
        crate::origin::PageBacking::Object { document, object } => {
            Some(ask(document.as_lopdf(), object))
        }
        crate::origin::PageBacking::Empty => None,
    }
}

/// An edit of an image's or a shape's place or presence: what
/// [`record_single`] folds into a queued edit as an undo step of its own.
fn is_geometry_edit(command: &Command) -> bool {
    matches!(
        command,
        Command::MoveImage { .. }
            | Command::ResizeImage { .. }
            | Command::RemoveImage { .. }
            | Command::MovePath { .. }
            | Command::ResizePath { .. }
            | Command::RemovePath(_)
    )
}

fn amend_step(document: &mut Document, index: usize, command: Command) -> Result<(), RecordError> {
    if document.pending_edits.amend_step(index, command) {
        Ok(())
    } else {
        Err(unsupported("the pending edit is no longer available"))
    }
}

/// Records one batch (a text block, a selection) as one undo step: folded
/// into the queued batch for the same items, or checked against every
/// pending edit and appended.
///
/// A batch on a blank page the session inserted is held to the save's own
/// replay of that page instead (see [`blank_page`]).
pub fn record_content_batch(
    document: &mut Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: Command,
) -> Result<(), RecordError> {
    if must_be_written_first(document, base, sources, &command) {
        return Err(save_first());
    }
    blank_page::record(document, command, |document, command| {
        pushed::checked(document, base, sources, command, |document, command| {
            keeping_the_queue(document, base, sources, command, |document, command| {
                record_batch(document, base, sources, command)
            })
        })
    })
}

/// [`record_content_batch`] against the queue as it stands.
fn record_batch(
    document: &mut Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: Command,
) -> Result<Checked, RecordError> {
    let command = restyle::in_paint_order(command);
    if strands_inserted_line(document, &command) {
        return Err(save_first());
    }
    match queued_batch(document, &command) {
        // Folded into the queued batch: it keeps the snapshots the file
        // holds, so the untouched page is what it is checked against.
        Ok(Some((index, folded))) => {
            validate_content_command(document, base, sources, &folded)?;
            if turns_later_edits_to_a_twin(document, base, sources, index, &folded) {
                return Err(save_first());
            }
            keeps_later_edits(document, base, sources, index, &folded)?;
            amend(document, index, folded)?;
            Ok(Checked::Alone)
        }
        // A step of its own. Its runs are named as the reader sees them now —
        // where a pending edit moved them, as one retyped them, or as one
        // inserted them — so it is checked against the page as the save will
        // find it, every pending edit replayed first. A refused fold keeps
        // its own reason when that check fails too.
        queued => {
            let checked = validate_content_command_after_pending(document, base, sources, &command);
            match (queued, checked) {
                (Err(refusal), Err(_)) => return Err(refusal),
                (_, Err(error)) => return Err(error.into()),
                _ => {}
            }
            let last = document.pending_edits.entries().len();
            let misled = |command: &Command| {
                turns_later_edits_to_a_twin(document, base, sources, last, command)
            };
            // The order it came in is kept where it does no harm: runs moved
            // are painted in it.
            let command = if misled(&command) {
                let ordered = last_painted_first(command);
                if misled(&ordered) {
                    return Err(save_first());
                }
                validate_content_command_after_pending(document, base, sources, &ordered)
                    .map_err(|_| save_first())?;
                ordered
            } else {
                command
            };
            append(document, command)?;
            Ok(Checked::WithTheQueue)
        }
    }
}

pub(crate) fn append(document: &mut Document, command: Command) -> Result<(), RecordError> {
    // `EditLog::apply` needs `&mut EditLog` and `&mut Document` at once.
    let mut log = std::mem::take(&mut document.pending_edits);
    let applied = log.apply(document, command);
    document.pending_edits = log;
    if applied {
        Ok(())
    } else {
        Err(unsupported(
            "this edit command was rejected against the open document",
        ))
    }
}

fn amend(document: &mut Document, index: usize, command: Command) -> Result<(), RecordError> {
    if document.pending_edits.amend(index, command) {
        Ok(())
    } else {
        Err(unsupported("the pending text edit is no longer available"))
    }
}

/// The queued command `command` should replace rather than follow, if any.
///
/// A replacement or removal of a retyped run folds into that run's pending
/// replacement. The original snapshot is retained for validation and save.
/// Repeated moves retain their original snapshot and only change destination.
/// Synthetic insertion targets amend the insertion itself when retyping or moving.
/// An image moved again folds into its queued move the same way: what the
/// caller holds is the image already at its new place, which the untouched
/// bytes a save replays against do not contain.
/// A path moved, resized or removed after a queued move or resize folds into
/// that geometry edit for the same reason (B25 T-206).
fn pending_text_amendment_index(
    document: &Document,
    command: &Command,
) -> Result<Option<usize>, RecordError> {
    if let Command::MovePath { item, .. }
    | Command::ResizePath { item, .. }
    | Command::RemovePath(item) = command
    {
        return Ok(document.pending_edits.entries().iter().position(|queued| {
            matches!(queued,
                Command::MovePath { item: target, .. } | Command::ResizePath { item: target, .. }
                    if target.id == item.id && target.page == item.page)
        }));
    }
    if let Command::MoveImage { to, .. } | Command::ResizeImage { to, .. } = command {
        if !to.x.is_finite() || !to.y.is_finite() || !to.width.is_finite() || !to.height.is_finite()
        {
            return Err(RecordError::Refused(
                "Image coordinates must be finite.".to_string(),
            ));
        }
    }
    if let Command::MoveImage { item, .. }
    | Command::ResizeImage { item, .. }
    | Command::RemoveImage { item, .. } = command
    {
        return Ok(document.pending_edits.entries().iter().position(|queued| {
            matches!(queued,
                Command::MoveImage { item: target, .. } | Command::ResizeImage { item: target, .. }
                    if target.id == item.id && target.page == item.page)
        }));
    }
    if let Command::MoveTextRun { item, to } = command {
        if !to.x.is_finite() || !to.y.is_finite() {
            return Err(RecordError::Refused(
                "Text coordinates must be finite.".to_string(),
            ));
        }
        if pdf_edit::pending_log_index(item.id).is_some() {
            return pending_insertion_amendment_index(document, item);
        }
        // A replacement's estimated box is not a safe save-time move target.
        // Refused even when a move precedes that replacement.
        if document.pending_edits.entries().iter().any(|queued| {
            matches!(queued,
                Command::ReplaceTextRunContent { item: target, .. }
                    | Command::ReplaceTextRunWithInsertedFont { item: target, .. }
                    if target.id == item.id && target.page == item.page)
        }) {
            return Err(RecordError::Refused(
                "This text has an unsaved edit — save the document before moving it.".to_string(),
            ));
        }
        return Ok(document.pending_edits.entries().iter().position(|queued| {
            matches!(queued, Command::MoveTextRun { item: target, .. }
                if target.id == item.id && target.page == item.page)
        }));
    }
    let item = match command {
        Command::ReplaceTextRunContent { item, .. }
        | Command::ReplaceTextRunWithInsertedFont { item, .. }
        | Command::RemoveTextRun(item) => item,
        _ => return Ok(None),
    };

    if pdf_edit::pending_log_index(item.id).is_some() {
        if matches!(command, Command::ReplaceTextRunContent { .. }) {
            return pending_insertion_amendment_index(document, item);
        }
        // Only reaches the reader when the session cannot checkpoint (see
        // `pdf-ffi`'s `document::checkpoint`); then a save is the way out.
        if matches!(command, Command::RemoveTextRun(_)) {
            return Err(RecordError::Refused(
                "This inserted text is not saved yet — save the document before deleting it."
                    .to_string(),
            ));
        }
        return Err(RecordError::Refused(
            "this pending insertion cannot be edited with that text target".to_string(),
        ));
    }
    if matches!(
        command,
        Command::ReplaceTextRunContent { .. } | Command::ReplaceTextRunWithInsertedFont { .. }
    ) && document.pending_edits.entries().iter().any(|queued| {
        matches!(queued, Command::MoveTextRun { item: target, .. }
                if target.id == item.id && target.page == item.page)
    }) {
        return Err(RecordError::Refused(
            "This text was moved and not yet saved — save and reopen before retyping it."
                .to_string(),
        ));
    }
    Ok(document.pending_edits.entries().iter().position(|queued| {
        matches!(
            queued,
            Command::ReplaceTextRunContent { item: queued_item, .. }
                | Command::ReplaceTextRunWithInsertedFont { item: queued_item, .. }
                if queued_item.id == item.id && queued_item.page == item.page
        )
    }))
}

/// Resolves synthetic targets without letting a reused log slot redirect an edit.
fn pending_insertion_amendment_index(
    document: &Document,
    item: &TextRun,
) -> Result<Option<usize>, RecordError> {
    let index = pdf_edit::pending_log_index(item.id);
    // Text and measured width can differ during typing, but page, resource and
    // placement identify the insertion that the caller originally targeted.
    if let Some(index) = index {
        if matches!(document.pending_edits.entries().get(index),
            Some(Command::InsertTextRun(run) | Command::InsertPaintedText { item: run, .. })
                if run.page == item.page
                    && run.resource_font_name == item.resource_font_name
                    && run.font_kind == item.font_kind
                    && run.bbox.x == item.bbox.x && run.bbox.y == item.bbox.y
                    && run.bbox.height == item.bbox.height)
        {
            return Ok(Some(index));
        }
    }
    Err(RecordError::Refused(
        "this pending insertion cannot be edited with that text target".to_string(),
    ))
}

/// A path edit folded into the queued geometry edit of the same path, keyed
/// to the snapshot the file still holds.
///
/// The caller's item is the path at its pending box, so the destination is
/// read off it: a move keeps that box's size. Two moves stay a move; any
/// resize in the pair makes the fold a resize from the original box straight
/// to the final one, which a move is a special case of. A removal simply
/// replaces the queued edit. Successive edits coalesce into one entry, each
/// still an undo step of its own (`EditLog::amend_step`).
fn with_queued_path(queued: &Command, command: &Command) -> Option<Command> {
    let (Command::MovePath { item: original, .. } | Command::ResizePath { item: original, .. }) =
        queued
    else {
        return None;
    };
    let original = original.clone();
    Some(match command {
        Command::RemovePath(_) => Command::RemovePath(original),
        Command::MovePath { item, to } => {
            let to = pdf_document::annotation::Rect {
                x: to.x,
                y: to.y,
                ..item.bbox
            };
            if matches!(queued, Command::MovePath { .. }) {
                Command::MovePath { item: original, to }
            } else {
                Command::ResizePath { item: original, to }
            }
        }
        Command::ResizePath { to, .. } => Command::ResizePath {
            item: original,
            to: *to,
        },
        _ => return None,
    })
}

/// An image edit folded into the queued geometry edit of the same image,
/// keyed to the snapshot the file still holds — the image twin of
/// [`with_queued_path`].
///
/// A move or a resize carries its whole destination box, so the fold takes
/// it as is. Two moves stay a move; any resize in the pair makes the fold a
/// resize, which a move is a special case of. A removal replaces the queued
/// edit outright, painting operation and all.
fn with_queued_image(queued: &Command, command: &Command) -> Option<Command> {
    let (Command::MoveImage { item: original, .. } | Command::ResizeImage { item: original, .. }) =
        queued
    else {
        return None;
    };
    let item = original.clone();
    Some(match command {
        Command::RemoveImage { source, .. } => Command::RemoveImage {
            item,
            source: source.clone(),
        },
        Command::MoveImage { to, .. } if matches!(queued, Command::MoveImage { .. }) => {
            Command::MoveImage { item, to: *to }
        }
        Command::MoveImage { to, .. } | Command::ResizeImage { to, .. } => {
            Command::ResizeImage { item, to: *to }
        }
        _ => return None,
    })
}

/// `command` carrying `queued`'s run snapshot in place of its own.
///
/// Only called for a pair [`pending_text_amendment_index`] matched: retyping
/// an insertion, replacing/removing a run with a queued replacement, or moving
/// a run or an image with a queued move.
fn with_queued_item(queued: &Command, command: Command) -> Command {
    if let Some(folded) = with_queued_path(queued, &command) {
        return folded;
    }
    if let Some(folded) = with_queued_image(queued, &command) {
        return folded;
    }
    if let (Command::InsertTextRun(run), Command::MoveTextRun { to, .. }) = (queued, &command) {
        return Command::InsertTextRun(TextRun {
            bbox: pdf_document::annotation::Rect {
                x: to.x,
                y: to.y,
                ..run.bbox
            },
            ..run.clone()
        });
    }
    if let Command::InsertPaintedText { item, paint } = queued {
        let (mut item, mut paint) = (item.clone(), paint.clone());
        match command {
            Command::MoveTextRun { to, .. } => {
                paint.ctm.e += to.x - item.bbox.x;
                paint.ctm.f += to.y - item.bbox.y;
            }
            Command::ReplaceTextRunContent { after, .. } => item.text = after,
            other => return other,
        }
        return Command::InsertPaintedText { item, paint };
    }
    if let (Command::MoveTextRun { item, .. }, Command::MoveTextRun { to, .. }) = (queued, &command)
    {
        return Command::MoveTextRun {
            item: item.clone(),
            to: *to,
        };
    }
    if let (Command::InsertTextRun(run), Command::ReplaceTextRunContent { after, .. }) =
        (queued, &command)
    {
        return Command::InsertTextRun(TextRun {
            text: after.clone(),
            ..run.clone()
        });
    }
    let original = match queued {
        Command::ReplaceTextRunContent { item, .. }
        | Command::ReplaceTextRunWithInsertedFont { item, .. } => item.clone(),
        _ => return command,
    };
    match command {
        Command::ReplaceTextRunContent { after, .. } => Command::ReplaceTextRunContent {
            item: original,
            after,
        },
        Command::ReplaceTextRunWithInsertedFont { after, .. } => {
            Command::ReplaceTextRunWithInsertedFont {
                item: original,
                after,
            }
        }
        Command::RemoveTextRun(_) => Command::RemoveTextRun(original),
        other => other,
    }
}

/// What a page-content command edits: the kind of item and which one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Text(ContentItemId, PageId),
    Image(ContentItemId, PageId),
    Path(ContentItemId, PageId),
}

pub fn target(command: &Command) -> Option<Target> {
    Some(match command {
        Command::ReplaceTextRunContent { item, .. }
        | Command::ReplaceTextRunWithInsertedFont { item, .. }
        | Command::MoveTextRun { item, .. }
        | Command::RestyleTextRun { item, .. }
        | Command::RemoveTextRun(item)
        | Command::InsertTextRun(item) => Target::Text(item.id, item.page),
        Command::InsertImage { item, .. }
        | Command::RemoveImage { item, .. }
        | Command::MoveImage { item, .. }
        | Command::ResizeImage { item, .. }
        | Command::CropImage { item, .. }
        | Command::ReplaceImageSource { item, .. } => Target::Image(item.id, item.page),
        Command::MovePath { item, .. }
        | Command::ResizePath { item, .. }
        | Command::RemovePath(item)
        | Command::RestorePath(item) => Target::Path(item.id, item.page),
        _ => return None,
    })
}

/// [`target`] for a command that may name several items: every image and
/// shape a transform takes along, every run of a text style, and otherwise
/// the one item or none.
pub fn targets(command: &Command) -> Vec<Target> {
    match command {
        Command::TransformContent { items, .. } => items
            .iter()
            .map(|item| match item {
                TransformItem::Image(item) => Target::Image(item.id, item.page),
                TransformItem::Path(item) => Target::Path(item.id, item.page),
            })
            .collect(),
        // With the lines that go along: a later edit of one looks for it
        // where this leaves it.
        Command::SetTextStyle { texts, lines, .. } => {
            let runs = texts.iter().flat_map(|text| text.runs());
            runs.map(|run| Target::Text(run.id, run.page))
                .chain((lines.iter()).map(|(line, _)| Target::Path(line.id, line.page)))
                .collect()
        }
        single => target(single).into_iter().collect(),
    }
}

fn children(command: &Command) -> &[Command] {
    match command {
        Command::Batch(children) => children,
        single => std::slice::from_ref(single),
    }
}

/// Where a block edit goes when its runs already have edits queued.
///
/// Every edit is validated, and saved, against the untouched file, so an
/// item a queued edit already changed cannot be named again by what the
/// reader sees now (the T-206 trap). A block edited again **the same way**
/// folds into the queued batch — moved again, or retyped again while the
/// reader keeps typing — keeping the queued originals and taking the new
/// destinations or text, so the pair is one undo step. Anything else
/// touching a queued item is refused with a reason a shell can show; `None`
/// means nothing is queued and the edit is appended.
fn queued_batch(
    document: &Document,
    command: &Command,
) -> Result<Option<(usize, Command)>, RecordError> {
    let wanted: Vec<Target> = children(command).iter().flat_map(targets).collect();
    let entries = document.pending_edits.entries();
    let touched: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            children(entry)
                .iter()
                .flat_map(targets)
                .any(|queued| wanted.contains(&queued))
        })
        .map(|(index, _)| index)
        .collect();
    let [index] = touched[..] else {
        return if touched.is_empty() {
            Ok(None)
        } else {
            Err(save_first())
        };
    };
    // Neither a transform nor an edit after one folds (see `transform`).
    let transformed = |entry| transform::transforms(entry, &wanted);
    if transformed(command) || transformed(&entries[index]) {
        return Err(save_first());
    }
    let (Command::Batch(queued), Command::Batch(next)) = (&entries[index], command) else {
        return Err(save_first());
    };
    // Every new child has to land on a queued child for the same item; the
    // queued children it does not name stay as they were — a retyped block's
    // removed runs stay removed when the run left behind is deleted too.
    let mut folded = queued.clone();
    for child in next {
        let at = queued
            .iter()
            .position(|earlier| target(earlier) == target(child))
            .ok_or_else(save_first)?;
        folded[at] = with_original(child, &queued[at]).ok_or_else(save_first)?;
    }
    Ok(Some((index, Command::Batch(folded))))
}

/// `next` carrying the item snapshot `earlier` was built from, when both are
/// the same kind of text edit or `next` removes the run; `None` otherwise.
///
/// The snapshot is what the untouched file holds, so it is what validation
/// and the save can find. What changes is only what the caller asked for
/// now: the destination of a move, the text of a retype — or, for a removal,
/// that the run is gone, whatever was queued for it before.
fn with_original(next: &Command, earlier: &Command) -> Option<Command> {
    if let Command::RemoveTextRun(_) = next {
        return match earlier {
            Command::MoveTextRun { item, .. }
            | Command::RestyleTextRun { item, .. }
            | Command::RemoveTextRun(item)
            | Command::ReplaceTextRunContent { item, .. }
            | Command::ReplaceTextRunWithInsertedFont { item, .. } => {
                Some(Command::RemoveTextRun(item.clone()))
            }
            _ => None,
        };
    }
    if let Some(folded) = with_original_geometry(next, earlier) {
        return Some(folded);
    }
    if let Some(folded) = restyle::with_original(next, earlier) {
        return Some(folded);
    }
    Some(match (next, earlier) {
        (Command::MoveTextRun { to, .. }, Command::MoveTextRun { item, .. }) => {
            Command::MoveTextRun {
                item: item.clone(),
                to: *to,
            }
        }
        (
            Command::ReplaceTextRunContent { after, .. },
            Command::ReplaceTextRunContent { item, .. },
        ) => Command::ReplaceTextRunContent {
            item: item.clone(),
            after: after.clone(),
        },
        (
            Command::ReplaceTextRunWithInsertedFont { after, .. },
            Command::ReplaceTextRunWithInsertedFont { item, .. },
        ) => Command::ReplaceTextRunWithInsertedFont {
            item: item.clone(),
            after: after.clone(),
        },
        _ => return None,
    })
}

/// The image and path half of [`with_original`], for a selection moved,
/// resized or removed again (T-208, #894): the queued original with the new
/// destination — a resize once either step resized — or the item removed
/// outright.
fn with_original_geometry(next: &Command, earlier: &Command) -> Option<Command> {
    Some(match (next, earlier) {
        (
            Command::RemoveImage { source, .. },
            Command::MoveImage { item, .. }
            | Command::ResizeImage { item, .. }
            | Command::RemoveImage { item, .. },
        ) => Command::RemoveImage {
            item: item.clone(),
            source: source.clone(),
        },
        (Command::MoveImage { to, .. }, Command::MoveImage { item, .. }) => Command::MoveImage {
            item: item.clone(),
            to: *to,
        },
        (
            Command::MoveImage { to, .. } | Command::ResizeImage { to, .. },
            Command::ResizeImage { item, .. },
        )
        | (Command::ResizeImage { to, .. }, Command::MoveImage { item, .. }) => {
            Command::ResizeImage {
                item: item.clone(),
                to: *to,
            }
        }
        (
            Command::RemovePath(_),
            Command::MovePath { item, .. }
            | Command::ResizePath { item, .. }
            | Command::RemovePath(item),
        ) => Command::RemovePath(item.clone()),
        (Command::MovePath { to, .. }, Command::MovePath { item, .. }) => Command::MovePath {
            item: item.clone(),
            to: *to,
        },
        (
            Command::MovePath { to, .. } | Command::ResizePath { to, .. },
            Command::ResizePath { item, .. },
        )
        | (Command::ResizePath { to, .. }, Command::MovePath { item, .. }) => Command::ResizePath {
            item: item.clone(),
            to: *to,
        },
        _ => return None,
    })
}

/// Where a single content edit goes when its item sits inside a queued
/// batch: folded into that batch's child for the same item, when it is the
/// same kind of edit — the first run of a retyped block retyped again, one
/// run of a moved block moved on its own — or refused.
///
/// [`record_content_command`] folds a repeated edit into the queued *single* command; it
/// cannot otherwise reach inside a batch, and without this the edit would
/// fail the base-bytes validation with a reason that says nothing useful.
/// `None` when no batch holds the item.
fn fold_into_queued_batch(
    document: &Document,
    command: &Command,
) -> Result<Option<(usize, Command)>, RecordError> {
    let Some(wanted) = target(command) else {
        return Ok(None);
    };
    for (index, entry) in document.pending_edits.entries().iter().enumerate() {
        let Command::Batch(queued) = entry else {
            continue;
        };
        let Some(at) = queued
            .iter()
            .position(|child| target(child) == Some(wanted))
        else {
            continue;
        };
        let child = with_original(command, &queued[at]).ok_or_else(save_first)?;
        let mut folded = queued.clone();
        folded[at] = child;
        return Ok(Some((index, Command::Batch(folded))));
    }
    Ok(None)
}

/// Refuses `batch` in the place of the entry at `index` when an edit queued
/// after it could not be written any more.
///
/// That edit was checked against what the entry used to write — a retype of a
/// moved block names its first run where the move put it. Only replaying the
/// whole queue says whether it still can be; when it cannot, "save first" is
/// what lets the checkpoint write the queue as it stands and retry the new
/// edit against the result.
fn keeps_later_edits(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    index: usize,
    batch: &Command,
) -> Result<(), RecordError> {
    if !edited_again_later(document, index, batch) {
        return Ok(());
    }
    let mut probe = document.clone();
    if !probe.pending_edits.amend(index, batch.clone())
        || validate_pending_content_edits(&probe, base, sources).is_err()
    {
        return Err(save_first());
    }
    Ok(())
}

/// Whether an entry queued after `index` edits the page `batch` edits: it
/// was checked against what the entry at `index` wrote before an amendment.
fn edited_again_later(document: &Document, index: usize, batch: &Command) -> bool {
    let pages: Vec<PageId> = children(batch)
        .iter()
        .flat_map(targets)
        .map(|target| target_page(&target))
        .collect();
    document.pending_edits.entries()[index + 1..]
        .iter()
        .flat_map(children)
        .flat_map(targets)
        .any(|target| pages.contains(&target_page(&target)))
}

fn target_page(target: &Target) -> PageId {
    match target {
        Target::Text(_, page) | Target::Image(_, page) | Target::Path(_, page) => *page,
    }
}

fn target_id(target: &Target) -> ContentItemId {
    match target {
        Target::Text(id, _) | Target::Image(id, _) | Target::Path(id, _) => *id,
    }
}

/// Whether `command` edits items of a queued batch that inserted a line, yet
/// names none of that entry's pending items: it was built from the runs the
/// file held, so — folded or appended — the inserted line would be kept
/// beside the new text, ghost text on save.
fn strands_inserted_line(document: &Document, command: &Command) -> bool {
    let wanted: Vec<Target> = children(command).iter().filter_map(target).collect();
    let entry_of = |target: &Target| pdf_edit::pending_log_index(target_id(target));
    let inserts = |child: &Command| {
        matches!(
            child,
            Command::InsertTextRun(_)
                | Command::InsertTextRunLike { .. }
                | Command::InsertPaintedText { .. }
        )
    };
    let entries = document.pending_edits.entries();
    entries.iter().enumerate().any(|(index, entry)| {
        let queued = children(entry);
        matches!(entry, Command::Batch(_))
            && queued.iter().any(inserts)
            && queued
                .iter()
                .filter_map(target)
                .any(|t| wanted.contains(&t))
            && !wanted.iter().any(|t| entry_of(t) == Some(index))
    })
}

pub(crate) fn save_first() -> RecordError {
    RecordError::SaveFirst
}

fn unsupported(detail: &str) -> RecordError {
    RecordError::Refused(detail.to_string())
}

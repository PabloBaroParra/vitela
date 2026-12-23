//! Page-content edits at save time (T-156).
//!
//! Batch 21 decision 5: **every page-content edit is structural.** Rewriting
//! a content stream is not something an incremental append can express as a
//! narrow object addition — the page's stream object changes, and so does
//! anything it references — so a document carrying any content command is
//! routed to the full-rewrite writer by [`crate::strategy`], unconditionally.
//!
//! That is also why this module works against `lopdf::Document` rather than
//! [`crate::ObjectSink`]. The sink exists so annotation writing can be shared
//! between the two writers; content editing has only one writer by
//! construction, and an abstraction with a single implementation would be a
//! layer that exists to look symmetrical.
//!
//! ## Signatures
//!
//! A full rewrite invalidates any signature already in the file. That is not
//! new with this batch — it is true of every structural edit — so this module
//! reports it rather than blocking the save: see
//! [`crate::strategy::will_invalidate_signatures`]. The shell surfaces the
//! warning before writing.
//!
//! *Detecting* a signature is not this module's job and never was: it is a
//! question about the PDF object graph, so it lives in
//! `pdf_manip::document_has_signatures` — the one place both sides of an
//! import ask it, the destination here and a source at selection time (see
//! `pdf_manip::signatures`).

use std::collections::hash_map::Entry;
use std::collections::HashMap;

use lopdf::{Document as LopdfDoc, Object, ObjectId};
use pdf_document::{Command, ContentClip, Document, PageId, Rect, TextRun};
use pdf_edit::EditError;

use crate::as_written::AsWritten;
use crate::error::SaveError;

/// Whether `document` carries any page-content edit — the question
/// [`crate::strategy`] asks to decide the writer.
pub fn has_content_edits(document: &Document) -> bool {
    document.pending_edits.entries().iter().any(is_content_edit)
}

fn is_content_edit(command: &Command) -> bool {
    matches!(
        command,
        Command::ReplaceTextRunContent { .. }
            | Command::ReplaceTextRunWithInsertedFont { .. }
            | Command::InsertTextRun(_)
            | Command::InsertTextRunLike { .. }
            | Command::RemoveTextRun(_)
            | Command::MoveTextRun { .. }
            | Command::RestyleTextRun { .. }
            | Command::InsertImage { .. }
            | Command::RemoveImage { .. }
            | Command::MoveImage { .. }
            | Command::ResizeImage { .. }
            | Command::CropImage { .. }
            | Command::ReplaceImageSource { .. }
            | Command::MovePath { .. }
            | Command::ResizePath { .. }
            | Command::RemovePath(_)
            | Command::RestorePath(_)
            | Command::PasteContent { .. }
            | Command::RemovePastedContent { .. }
            | Command::RepeatContent { .. }
            | Command::RemoveRepeatedContent { .. }
            | Command::RestackContent { .. }
            | Command::TransformContent { .. }
            | Command::SetTextStyle { .. }
            | Command::AddWatermark(_)
            | Command::RemoveWatermark(_)
            | Command::Batch(_)
    )
}

/// Why a [`Command::RemoveWatermark`] cannot be written. It is only ever
/// `AddWatermark`'s inverse — undo drops the stamp from the log, so it is
/// never written — and a stamp already in the file is not something this
/// version can find again.
const WATERMARK_REMOVAL_UNSUPPORTED: &str =
    "removing a watermark already in the file is not supported";

/// Why a [`Command::RestorePath`] cannot be written: it is only ever
/// `RemovePath`'s inverse, and undo pops the removal from the log instead.
/// A `PathItem` does not carry the operators that drew it.
const PATH_RESTORE_UNSUPPORTED: &str = "restoring a removed path is not supported";

/// Why a [`Command::RemovePastedContent`] or a
/// [`Command::RemoveRepeatedContent`] cannot be written: each is only ever
/// the inverse of what pasted it, which undo pops from the log instead.
const PASTE_REMOVAL_UNSUPPORTED: &str =
    "removing pasted content already in the file is not supported";

/// Applies every page-content command in `document`'s edit log to `working`,
/// in the order they were made.
///
/// Content commands are inert on the pure model (batch decision 2 — page
/// content is never mirrored into `Document`), so the log **is** the edit and
/// this is where it finally reaches the file. Each command names its target
/// by the item it captured, and `pdf-edit` re-resolves that against the
/// document as it stands at this moment, which is what keeps a batch
/// containing a removal from mis-targeting the commands after it.
///
/// ## Why the page mapping is passed in
///
/// A command carries the `PageId` its item was read from, and a `PageId` is
/// a **stable identity**, not a position: `bridge::populate_document` assigns
/// it from the base document's page order and it survives every deletion,
/// reorder and insertion the model records. By the time this runs, `working`
/// has already had those page ops replayed, so position and `PageId` have
/// parted ways — a save that deletes page 1 and edits text on page 2 would
/// otherwise rewrite whatever slid into slot 2.
///
/// So the caller resolves identities to page objects once
/// ([`crate::bridge::page_object_ids`], against the post-replay document)
/// and this walks the log with that map in hand.
///
/// A command naming a page that is no longer in the document is a
/// contradiction the log allows — edit a page's text, then delete the page —
/// and the deletion wins: there is no page left to write the text on.
pub fn replay_content_edits(
    working: &mut LopdfDoc,
    document: &Document,
    page_objects: &HashMap<PageId, ObjectId>,
) -> Result<(), SaveError> {
    let replay = Replay::over(working);
    for command in document.pending_edits.entries() {
        match command {
            // A batch is one undo step, not one write: its children reach
            // the file one by one, in order, exactly as if each had been
            // recorded on its own.
            Command::Batch(children) => {
                for child in children {
                    replay_item_edit(&replay, working, child, page_objects)?;
                }
                continue;
            }
            Command::AddWatermark(watermark) => {
                // Every named page that survived the batch, in the order the
                // watermark lists them; a deleted one is skipped like any
                // other edit on it. Stamped in one call so a picture is one
                // image object however many pages carry it.
                let pages: Vec<ObjectId> = watermark
                    .pages
                    .iter()
                    .filter_map(|page| page_objects.get(page).copied())
                    .collect();
                pdf_edit::stamp_watermark(working, &pages, watermark)?;
                continue;
            }
            Command::RemoveWatermark(_) => {
                return Err(SaveError::InvalidSaveRequest(WATERMARK_REMOVAL_UNSUPPORTED));
            }
            // In one call too, so its fonts and pictures are written once.
            // Each page still gets a stream of its own, which is what
            // [`Replay`] relies on.
            Command::RepeatContent { clip, places } => {
                let places: Vec<(ObjectId, Rect)> = places
                    .iter()
                    .filter_map(|(page, to)| Some((*page_objects.get(page)?, *to)))
                    .collect();
                if !places.is_empty() {
                    pdf_edit::repeat_clip(working, clip, &places)?;
                }
                continue;
            }
            Command::RemoveRepeatedContent { .. } => {
                return Err(SaveError::InvalidSaveRequest(PASTE_REMOVAL_UNSUPPORTED));
            }
            _ => {}
        }
        replay_item_edit(&replay, working, command, page_objects)?;
    }
    Ok(())
}

/// [`replay_content_edits`] for one page: every pending page-content edit on
/// `page` written into `page_object` of `working`, in log order, exactly as
/// the save writes them there. Edits of every other page are skipped.
pub(crate) fn replay_page_content_edits(
    working: &mut LopdfDoc,
    document: &Document,
    page: PageId,
    page_object: ObjectId,
) -> Result<(), SaveError> {
    replay_content_edits(working, document, &HashMap::from([(page, page_object)]))
}

/// Writes one command that edits a single page's content, skipping anything
/// else and any page deleted since.
fn replay_item_edit(
    replay: &Replay,
    working: &mut LopdfDoc,
    command: &Command,
    page_objects: &HashMap<PageId, ObjectId>,
) -> Result<(), SaveError> {
    let Some(page) = content_page(command) else {
        // Page and annotation commands reach the file through
        // `bridge::replay_page_ops` and `annotations::attach_with_lifted`.
        return Ok(());
    };
    let Some(&page_object) = page_objects.get(&page) else {
        return Ok(()); // the page this edit targeted was deleted in the same batch
    };
    replay.apply(working, command, page_object)
}

/// Dry-runs one page-content command against a throwaway clone of `base`,
/// reporting the error a save would hit — and writing nothing anywhere.
///
/// Exists because the page-content `Command` variants are inert on
/// `Document::apply` (page content is a snapshot, never cached state — see
/// `pdf_document::content`'s module docs). Recording one unchecked means a
/// text run whose font cannot encode the new characters, or an image paint
/// operation `pdf-edit` refuses to rewrite, only surfaces when the *whole*
/// save runs — failing every other queued edit along with it, long after the
/// gesture that caused it.
///
/// Callers therefore validate before recording. The GTK4 shell does this by
/// probing `pdf-edit` directly (`content_edit::command`), which it can only
/// do because it links the core crates; every shell behind the FFI reaches
/// the same gate through `pdf_ffi::apply_edit`, which calls this.
///
/// The target page is resolved through its **origin**
/// ([`crate::origin::page_backing`]), not through a position: a base page is
/// probed inside `base`, an imported one inside the source PDF it will be
/// grafted from, and a blank one has no content to refuse. A positional
/// resolve could not reach an imported page at all — its `PageId` was
/// allocated past every base page's — so the edits this gate is meant to
/// catch early would instead have surfaced at save time, taking every other
/// queued edit with them.
///
/// The probe still runs against the documents as they stand, not as pending
/// page ops would leave them. That is deliberate and matches what the item
/// was read from: `replay_content_edits` is the one that must be exact, and
/// it takes a resolved page map for precisely that reason.
pub fn validate_content_command(
    document: &Document,
    base: &pdf_manip::LopdfDocument,
    sources: crate::bridge::ImportedSources<'_, '_>,
    command: &Command,
) -> Result<(), SaveError> {
    // A watermark is checked without a page: the only things that can stop
    // it are its text, which depends on the face it is painted in, and its
    // picture, which either decodes or does not — nothing a page holds.
    match command {
        Command::AddWatermark(watermark) => return Ok(pdf_edit::check_watermark(watermark)?),
        Command::RemoveWatermark(_) => {
            return Err(SaveError::InvalidSaveRequest(WATERMARK_REMOVAL_UNSUPPORTED))
        }
        Command::Batch(children) => {
            return validate_batch(document, base, sources, children);
        }
        Command::RepeatContent { clip, places } => {
            return validate_repeat(document, base, sources, clip, places);
        }
        Command::RemoveRepeatedContent { .. } => {
            return Err(SaveError::InvalidSaveRequest(PASTE_REMOVAL_UNSUPPORTED))
        }
        _ => {}
    }
    let Some(page) = content_page(command) else {
        return Ok(());
    };

    match crate::origin::page_backing(document, page, base, sources)? {
        // Nothing is painted on a blank page, so nothing about this command
        // can be checked against it — and refusing here would reject an edit
        // the save is equally unable to place. The save's own replay is the
        // gate for that case.
        crate::origin::PageBacking::Empty => Ok(()),
        crate::origin::PageBacking::Object {
            document: backing,
            object,
        } => {
            let mut probe = backing.as_lopdf().clone();
            apply(&mut probe, command, object)
        }
    }
}

/// Checks a repeat without writing it anywhere: with the clip sound, only a
/// page that cannot be read to its end can refuse it, and reading takes no
/// copy of the document for each of what may be hundreds of pages.
fn validate_repeat(
    document: &Document,
    base: &pdf_manip::LopdfDocument,
    sources: crate::bridge::ImportedSources<'_, '_>,
    clip: &ContentClip,
    places: &[(PageId, Rect)],
) -> Result<(), SaveError> {
    pdf_edit::check_clip(clip)?;
    let mut backings = crate::origin::PageBackings::new(document, base, sources);
    for (page, _) in places {
        // See `validate_content_command` for a blank page.
        if let crate::origin::PageBacking::Object { document, object } = backings.of(*page)? {
            pdf_edit::check_page_takes_content(document.as_lopdf(), object)?;
        }
    }
    Ok(())
}

/// Dry-runs a batch's children **in sequence**, each page against one probe
/// that keeps the earlier children's effect — the way the save replays them.
///
/// Probing each child against the untouched page on its own would pass a
/// batch whose second edit only fails once the first has rewritten the
/// stream, and that is the failure this gate exists to move off the save.
fn validate_batch(
    document: &Document,
    base: &pdf_manip::LopdfDocument,
    sources: crate::bridge::ImportedSources<'_, '_>,
    children: &[Command],
) -> Result<(), SaveError> {
    if children.is_empty() || !children.iter().all(Command::is_batchable) {
        return Err(SaveError::InvalidSaveRequest(
            "a batch holds only edits of page content",
        ));
    }
    probe_in_sequence(document, base, sources, &[], children)
}

/// Dry-runs `command` against its page **as the save will find it**: every
/// page-content edit already pending on that page replayed first, in log
/// order, then this one.
///
/// [`validate_content_command`] probes the untouched page, which is right for
/// an edit of something the file holds as it is. It cannot judge an edit of
/// something a pending edit already changed — a run moved, retyped or
/// inserted since the last save — because the snapshot the reader holds names
/// it where the pending edit put it. This gate can: it is the save's own
/// replay, cut short, so an edit it accepts is one the save can write.
pub fn validate_content_command_after_pending(
    document: &Document,
    base: &pdf_manip::LopdfDocument,
    sources: crate::bridge::ImportedSources<'_, '_>,
    command: &Command,
) -> Result<(), SaveError> {
    let commands = match command {
        Command::Batch(children) => children.as_slice(),
        single => std::slice::from_ref(single),
    };
    // A restack is checked here too: it names items as the reader sees them,
    // which may be where a pending edit put them. So do a text style and a
    // crop.
    let checkable = |command: &Command| {
        command.is_batchable()
            || matches!(
                command,
                Command::RestackContent { .. }
                    | Command::SetTextStyle { .. }
                    | Command::CropImage { .. }
            )
    };
    if commands.is_empty() || !commands.iter().all(checkable) {
        return Err(SaveError::InvalidSaveRequest(
            "only edits of page content can be checked against pending edits",
        ));
    }
    let pending: Vec<Command> = document
        .pending_edits
        .entries()
        .iter()
        .flat_map(|entry| match entry {
            Command::Batch(children) => children.clone(),
            single => vec![single.clone()],
        })
        .collect();
    probe_in_sequence(document, base, sources, &pending, commands)
}

/// Dry-runs every pending page-content edit, in log order, against the pages
/// they touch — the save's own replay, writing nothing.
///
/// For a queue that was just amended in the middle: an edit recorded after
/// the amended one was checked against what that one used to write, and only
/// replaying the whole queue says whether it still can be.
pub fn validate_pending_content_edits(
    document: &Document,
    base: &pdf_manip::LopdfDocument,
    sources: crate::bridge::ImportedSources<'_, '_>,
) -> Result<(), SaveError> {
    let pending: Vec<Command> = document
        .pending_edits
        .entries()
        .iter()
        .flat_map(|entry| match entry {
            Command::Batch(children) => children.clone(),
            single => vec![single.clone()],
        })
        .collect();
    probe_in_sequence(document, base, sources, &[], &pending)
}

/// `page` as the save will find it before any further edit: a copy of its
/// backing document with every pending page-content edit on it replayed, in
/// log order, and the page's object there. `None` for a blank page the
/// session inserted, which has no bytes to copy.
pub(crate) fn page_after_pending(
    document: &Document,
    base: &pdf_manip::LopdfDocument,
    sources: crate::bridge::ImportedSources<'_, '_>,
    page: PageId,
) -> Result<Option<(LopdfDoc, ObjectId)>, SaveError> {
    let crate::origin::PageBacking::Object {
        document: backing,
        object,
    } = crate::origin::page_backing(document, page, base, sources)?
    else {
        return Ok(None);
    };
    let mut probe = backing.as_lopdf().clone();
    let replay = Replay::over(&probe);
    for entry in document.pending_edits.entries() {
        let commands = match entry {
            Command::Batch(children) => children.as_slice(),
            single => std::slice::from_ref(single),
        };
        for command in commands {
            replay.apply_on(&mut probe, command, page, object)?;
        }
    }
    Ok(Some((probe, object)))
}

/// Whether the reader sees `page` turned from how its content lies, so that
/// the left of a text on it is not where they would point. Asked when an edit
/// is made and not when it is written: a page can be turned in between.
pub(crate) fn is_turned(document: &Document, page: PageId) -> bool {
    let pages = &mut document.pages.iter();
    pages
        .find(|shown| shown.id == page)
        .is_some_and(|shown| shown.rotation != pdf_document::Rotation::None)
}

/// `command`, a [`Command::SetTextStyle`], with the boxes its runs end up in:
/// it is written on its page as the save will find it, every pending edit
/// replayed first, and the page read again. An error is one the save would
/// hit, so this is its check too.
///
/// Which runs are a text together is told on that page too, whatever the
/// command says: the page shown leaves the text after a retyped run where it
/// was, inside it.
pub(crate) fn with_measured_boxes(
    document: &Document,
    base: &pdf_manip::LopdfDocument,
    sources: crate::bridge::ImportedSources<'_, '_>,
    command: Command,
) -> Result<Command, SaveError> {
    let Some(page) = content_page(&command) else {
        return Ok(command);
    };
    let (mut probe, object) = match page_after_pending(document, base, sources, page)? {
        Some(shown) => shown,
        None => {
            let (written, object) = crate::origin::written_blank_page(document, page)?;
            (written.as_lopdf().clone(), object)
        }
    };
    let Command::SetTextStyle {
        texts,
        size,
        fill,
        letter_spacing,
        arrange,
        ..
    } = command
    else {
        return Ok(command);
    };
    let before = pdf_edit::read_page_object_content(&probe, object, page)?;
    let as_written = AsWritten::new(
        document,
        base,
        sources,
        page,
        (&probe, object),
        before.text_runs.clone(),
    );
    let held = (texts.iter().flat_map(|text| text.runs()))
        .map(|run| as_written.find(run).ok_or(EditError::ItemNotFound(run.id)))
        .collect::<Result<Vec<TextRun>, _>>()?;
    let places = pdf_edit::text_run_places(&probe, object, &held)?;
    let written: Vec<TextRun> = (places.runs.iter())
        .filter_map(|place| before.text_runs.get(*place).cloned())
        .collect();
    let change = pdf_edit::TextChange {
        size,
        fill,
        letter_spacing,
        arrange,
    };
    // A justified paragraph is filled again in the same step, where it can be.
    // On a turned page nothing is arranged.
    let change = if is_turned(document, page) {
        change
    } else {
        pdf_edit::kept_justified(&probe, object, &written, change)?
    };
    let arrange = change.arrange;
    let mut texts = match arrange {
        Some(_) if is_turned(document, page) => {
            let refusal = pdf_edit::TextStyleRefusal::NotLevel;
            return Err(EditError::TextStyleRefused(refusal).into());
        }
        Some(_) => vec![pdf_edit::arranged_text(&probe, object, &written, change)?],
        None if size.is_some() || letter_spacing.is_some() => {
            pdf_edit::sized_texts(&probe, object, &before.text_runs, &written)?
        }
        None => pdf_edit::styled_texts(&before.text_runs, &written),
    };
    let mut order = Vec::new();
    for run in (texts.iter_mut()).flat_map(|text| text.lines.iter_mut().flatten()) {
        let Some(at) = written.iter().position(|other| other.id == run.id) else {
            continue;
        };
        *run = held[at].clone();
        order.push(places.runs[at]);
    }
    let runs = texts.iter().flat_map(|text| text.runs());
    pdf_edit::set_text_style(&mut probe, object, &texts, change)?;
    let after = pdf_edit::read_page_object_content(&probe, object, page)?;
    let boxes = (order.iter().zip(runs))
        .map(|(place, run)| after.text_runs.get(*place).map_or(run.bbox, |run| run.bbox))
        .collect();
    // Only what reshapes text can take `Tw` from it.
    let reshapes = size.is_some() || letter_spacing.is_some() || arrange.is_some();
    let word_spacings = if reshapes {
        let of_page = pdf_edit::word_spacings(&probe, object)?;
        (order.iter())
            .map(|place| of_page.get(*place).copied().unwrap_or_default())
            .collect()
    } else {
        Vec::new()
    };
    Ok(Command::SetTextStyle {
        texts,
        size,
        fill,
        letter_spacing,
        arrange,
        boxes,
        word_spacings,
        lines: (places.lines.iter())
            .filter_map(|place| {
                let line = before.paths.get(*place)?.clone();
                Some((line, after.paths.get(*place)?.bbox))
            })
            .collect(),
    })
}

/// Applies `prelude` and then `commands` to one probe per page `commands`
/// touches, in order. A prelude command on a page `commands` does not touch
/// is skipped: pages do not share content streams once edited, so it cannot
/// change what `commands` resolve against. Watermarks are skipped too — a
/// stamp is appended after everything and names no item. A repeat gets no
/// probe of its own either, for the same reason and because it may name
/// hundreds of pages, but its copy is written on every page that has one:
/// a later command may name it, or be stacked against it.
fn probe_in_sequence(
    document: &Document,
    base: &pdf_manip::LopdfDocument,
    sources: crate::bridge::ImportedSources<'_, '_>,
    prelude: &[Command],
    commands: &[Command],
) -> Result<(), SaveError> {
    let mut probes: HashMap<PageId, (LopdfDoc, ObjectId, Replay)> = HashMap::new();
    for page in commands.iter().filter_map(content_page) {
        if let Entry::Vacant(slot) = probes.entry(page) {
            match crate::origin::page_backing(document, page, base, sources)? {
                // See `validate_content_command`: a blank page has nothing
                // to check against.
                crate::origin::PageBacking::Empty => {}
                crate::origin::PageBacking::Object {
                    document: backing,
                    object,
                } => {
                    let probe = backing.as_lopdf().clone();
                    let replay = Replay::over(&probe);
                    slot.insert((probe, object, replay));
                }
            }
        }
    }
    for command in prelude.iter().chain(commands) {
        if let Command::RepeatContent { places, .. } = command {
            for (page, _) in places {
                if let Some((probe, object, replay)) = probes.get_mut(page) {
                    replay.apply_on(probe, command, *page, *object)?;
                }
            }
            continue;
        }
        let Some(page) = content_page(command) else {
            continue;
        };
        if let Some((probe, object, replay)) = probes.get_mut(&page) {
            replay.apply(probe, command, *object)?;
        }
    }
    Ok(())
}

/// Whether `command` changes what `page` paints: it targets the page, or
/// repeats content onto it among others.
pub(crate) fn writes_on(command: &Command, page: PageId) -> bool {
    content_page(command) == Some(page) || command.pasted_on(page).is_some()
}

/// The one page a content command targets, or `None` if it is not a content
/// command at all, or one that names pages rather than a page
/// ([`writes_on`]).
pub(crate) fn content_page(command: &Command) -> Option<PageId> {
    match command {
        Command::ReplaceTextRunContent { item, .. } => Some(item.page),
        Command::ReplaceTextRunWithInsertedFont { item, .. } => Some(item.page),
        Command::InsertTextRun(run) | Command::RemoveTextRun(run) => Some(run.page),
        Command::MoveTextRun { item, .. }
        | Command::InsertTextRunLike { item, .. }
        | Command::RestyleTextRun { item, .. } => Some(item.page),
        Command::InsertImage { item, .. }
        | Command::RemoveImage { item, .. }
        | Command::MoveImage { item, .. }
        | Command::ResizeImage { item, .. }
        | Command::CropImage { item, .. }
        | Command::ReplaceImageSource { item, .. } => Some(item.page),
        Command::MovePath { item, .. }
        | Command::ResizePath { item, .. }
        | Command::RemovePath(item)
        | Command::RestorePath(item) => Some(item.page),
        Command::PasteContent { page, .. } | Command::RemovePastedContent { page, .. } => {
            Some(*page)
        }
        Command::RestackContent {
            runs,
            images,
            paths,
            ..
        } => runs
            .first()
            .map(|run| run.page)
            .or_else(|| images.first().map(|image| image.page))
            .or_else(|| paths.first().map(|path| path.page)),
        Command::TransformContent { items, .. } => items.first().map(|item| item.page()),
        Command::SetTextStyle { texts, .. } => {
            let mut runs = texts.iter().flat_map(|text| text.runs());
            runs.next().map(|run| run.page)
        }
        _ => None,
    }
}

/// Commands written one after another into one document.
///
/// `pdf-edit` writes a page's stream into a copy of its own at every edit,
/// since it cannot tell a stream only this page paints from one another page
/// shares. The copy before it is then painted by nothing, and a batch of 500
/// moves would hold 500 of them until the save sweeps the file. So each is
/// dropped as soon as the next takes its place.
///
/// Only a stream made since the replay began is dropped, which its number
/// tells: `lopdf` numbers a new object past every one it holds. The file was
/// not written to name such a stream (a broken reference that happens to hit
/// its number goes back to being broken), and an edit only ever names one in
/// the `/Contents` of the page it writes. Out of there, it is out of the
/// document. An edit that put one new stream on two pages would break this.
///
/// The file's own streams are left alone, shared or not, so a page costs one
/// copy of each stream edited and no search for who else uses it.
pub(crate) struct Replay {
    /// The highest object number before the first command.
    held: u32,
}

impl Replay {
    pub(crate) fn over(working: &LopdfDoc) -> Self {
        Self {
            held: working.max_id,
        }
    }

    /// What `command` does to `page`, whose object is `page_object`, and
    /// nothing it does to any other page.
    pub(crate) fn apply_on(
        &self,
        working: &mut LopdfDoc,
        command: &Command,
        page: PageId,
        page_object: ObjectId,
    ) -> Result<(), SaveError> {
        match command {
            Command::RepeatContent { .. } => match command.pasted_on(page) {
                Some((clip, to)) => Ok(pdf_edit::paste_clip(working, page_object, clip, to)?),
                None => Ok(()),
            },
            command if content_page(command) == Some(page) => {
                self.apply(working, command, page_object)
            }
            _ => Ok(()),
        }
    }

    fn apply(
        &self,
        working: &mut LopdfDoc,
        command: &Command,
        page_object: ObjectId,
    ) -> Result<(), SaveError> {
        let before = content_streams(working, page_object);
        apply(working, command, page_object)?;
        let after = content_streams(working, page_object);
        for stream in before {
            if stream.0 > self.held && !after.contains(&stream) {
                // Not `delete_object`, which looks through the whole document
                // for references: there are none.
                working.objects.remove(&stream);
            }
        }
        Ok(())
    }
}

/// The streams `page_object`'s `/Contents` names.
fn content_streams(working: &LopdfDoc, page_object: ObjectId) -> Vec<ObjectId> {
    let contents = working
        .get_dictionary(page_object)
        .and_then(|page| page.get(b"Contents"));
    match contents {
        Ok(Object::Reference(stream)) => vec![*stream],
        Ok(Object::Array(streams)) => streams
            .iter()
            .filter_map(|stream| stream.as_reference().ok())
            .collect(),
        _ => Vec::new(),
    }
}

/// Writes `command` into `page_object` of `working`, as the save's replay
/// writes it.
fn apply(
    working: &mut LopdfDoc,
    command: &Command,
    page_object: ObjectId,
) -> Result<(), SaveError> {
    match command {
        Command::ReplaceTextRunContent { item, after } => {
            pdf_edit::replace_text_run(working, page_object, item, after)?
        }
        Command::ReplaceTextRunWithInsertedFont { item, after } => {
            pdf_edit::replace_text_run_with_inserted_font(working, page_object, item, after)?
        }
        Command::InsertTextRun(run) => pdf_edit::insert_text_run(working, page_object, run)?,
        Command::InsertTextRunLike { item, template } => {
            pdf_edit::insert_text_run_like(working, page_object, item, template)?
        }
        Command::RemoveTextRun(run) => pdf_edit::remove_text_run(working, page_object, run)?,
        Command::MoveTextRun { item, to } => {
            pdf_edit::move_text_run(working, page_object, item, *to)?
        }
        Command::RestyleTextRun { item, from, to } => {
            pdf_edit::restyle_text_run(working, page_object, item, *from, *to)?
        }
        Command::InsertImage { item, source } => {
            pdf_edit::insert_image(working, page_object, item, source.as_deref())?
        }
        Command::RemoveImage { item, .. } => pdf_edit::remove_image(working, page_object, item)?,
        Command::MoveImage { item, to } => pdf_edit::move_image(working, page_object, item, *to)?,
        Command::ResizeImage { item, to } => {
            pdf_edit::resize_image(working, page_object, item, *to)?
        }
        Command::CropImage { item, crop } => {
            pdf_edit::crop_image(working, page_object, item, *crop)?
        }
        Command::MovePath { item, to } => pdf_edit::move_path(working, page_object, item, *to)?,
        Command::ResizePath { item, to } => pdf_edit::resize_path(working, page_object, item, *to)?,
        Command::RemovePath(item) => pdf_edit::remove_path(working, page_object, item)?,
        Command::RestorePath(_) => {
            return Err(SaveError::InvalidSaveRequest(PATH_RESTORE_UNSUPPORTED))
        }
        Command::PasteContent { clip, to, .. } => {
            pdf_edit::paste_clip(working, page_object, clip, *to)?
        }
        Command::RemovePastedContent { .. } => {
            return Err(SaveError::InvalidSaveRequest(PASTE_REMOVAL_UNSUPPORTED))
        }
        Command::ReplaceImageSource { item, after, .. } => {
            pdf_edit::replace_image_source(working, page_object, item, after)?
        }
        Command::RestackContent {
            runs,
            images,
            paths,
            to,
        } => pdf_edit::restack_selection(
            working,
            page_object,
            &pdf_edit::Selection {
                runs: runs.clone(),
                images: images.clone(),
                paths: paths.clone(),
            },
            *to,
        )?,
        Command::TransformContent { items, by } => {
            pdf_edit::transform_content(working, page_object, items, *by)?
        }
        Command::SetTextStyle {
            texts,
            size,
            fill,
            letter_spacing,
            arrange,
            ..
        } => pdf_edit::set_text_style(
            working,
            page_object,
            texts,
            pdf_edit::TextChange {
                size: *size,
                fill: *fill,
                letter_spacing: *letter_spacing,
                arrange: *arrange,
            },
        )?,
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Stream};
    use pdf_document::{
        Annotation, AnnotationId, AnnotationKind, Color, ContentItemId, EditLog, FontKind,
        ImageItem, PageId, Rect, TextRun, Watermark,
    };

    /// A one-page document with a text run and an image, built the way a real
    /// file is: streams as indirect objects, resources on the page.
    fn document_with(content: &[u8]) -> LopdfDoc {
        let mut doc = LopdfDoc::with_version("1.7");
        let pages_id = doc.new_object_id();
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.to_vec()));
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
            "Encoding" => "WinAnsiEncoding",
        });
        let image_id = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => 2,
                "Height" => 2,
                "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8,
            },
            vec![0u8; 12],
        ));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Resources" => dictionary! {
                "Font" => dictionary! { "F1" => font_id },
                "XObject" => dictionary! { "Im1" => image_id },
            },
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Count" => 1,
                "Kids" => vec![page_id.into()],
            }),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);
        doc
    }

    /// The identity -> page object mapping `strategy` resolves once against
    /// the replayed document and hands to the content replay. Built the same
    /// way `bridge::page_object_ids` builds it, on a one-page fixture.
    fn page_map(working: &LopdfDoc) -> HashMap<PageId, ObjectId> {
        working
            .get_pages()
            .into_values()
            .enumerate()
            .map(|(index, object_id)| (PageId(index as u32), object_id))
            .collect()
    }

    fn read_runs(working: &LopdfDoc) -> Vec<TextRun> {
        pdf_edit::read_page_content(working, PageId(0))
            .expect("readable page")
            .text_runs
    }

    fn with_commands(commands: Vec<Command>) -> Document {
        let mut document = Document::default();
        let mut log = EditLog::new();
        for command in commands {
            log.apply(&mut document, command);
        }
        document.pending_edits = log;
        document
    }

    fn sample_run() -> TextRun {
        TextRun {
            id: ContentItemId(0),
            page: PageId(0),
            bbox: Rect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 12.0,
            },
            resource_font_name: "F1".to_string(),
            font_kind: FontKind::Standard14,
            text: "x".to_string(),
        }
    }

    fn sample_image() -> ImageItem {
        ImageItem {
            id: ContentItemId(0),
            page: PageId(0),
            bbox: Rect {
                x: 0.0,
                y: 0.0,
                width: 10.0,
                height: 10.0,
            },
            source: pdf_document::ImageSource::Resource("Im1".to_string()),
        }
    }

    #[test]
    fn a_document_with_no_content_commands_needs_no_content_replay() {
        let document = with_commands(vec![Command::AddAnnotation(Annotation {
            id: AnnotationId(1),
            page: PageId(0),
            kind: AnnotationKind::Highlight {
                comment: None,
                opacity: pdf_document::annotation::Opacity::OPAQUE,
                rect: Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 1.0,
                    height: 1.0,
                },
                color: Color { r: 0, g: 0, b: 0 },
            },
        })]);

        assert!(!has_content_edits(&document));
    }

    #[test]
    fn every_content_command_marks_the_document_as_needing_a_rewrite() {
        for command in [
            Command::ReplaceTextRunContent {
                item: sample_run(),
                after: "y".to_string(),
            },
            Command::InsertTextRun(sample_run()),
            Command::RemoveTextRun(sample_run()),
            Command::InsertImage {
                item: sample_image(),
                source: None,
            },
            Command::RemoveImage {
                item: sample_image(),
                source: None,
            },
            Command::MoveImage {
                item: sample_image(),
                to: sample_image().bbox,
            },
            Command::ResizeImage {
                item: sample_image(),
                to: sample_image().bbox,
            },
            Command::ReplaceImageSource {
                item: sample_image(),
                after: Vec::new(),
            },
        ] {
            assert!(
                has_content_edits(&with_commands(vec![command.clone()])),
                "{command:?} must force a full rewrite"
            );
        }
    }

    #[test]
    fn replaying_a_text_replacement_changes_the_page() {
        let mut working = document_with(b"BT /F1 12 Tf 100 700 Td (Hello) Tj ET");
        let existing = read_runs(&working).remove(0);
        let document = with_commands(vec![Command::ReplaceTextRunContent {
            item: existing,
            after: "Adios".to_string(),
        }]);

        let pages = page_map(&working);
        replay_content_edits(&mut working, &document, &pages).expect("replayable");

        assert_eq!(read_runs(&working)[0].text, "Adios");
    }

    /// The case that decides whether a batch of content commands works at
    /// all: a removal renumbers everything after it, and the next command
    /// still has to reach the run it meant.
    #[test]
    fn a_batch_containing_a_removal_still_targets_the_right_later_run() {
        let mut working = document_with(b"BT /F1 12 Tf 0 700 Td (aaa) Tj (bbb) Tj (ccc) Tj ET");
        let runs = read_runs(&working);
        let document = with_commands(vec![
            Command::RemoveTextRun(runs[1].clone()),
            Command::ReplaceTextRunContent {
                item: runs[2].clone(),
                after: "zzz".to_string(),
            },
        ]);

        let pages = page_map(&working);
        replay_content_edits(&mut working, &document, &pages).expect("replayable");

        let texts: Vec<String> = read_runs(&working).into_iter().map(|r| r.text).collect();
        assert_eq!(texts, vec!["aaa".to_string(), "zzz".to_string()]);
    }

    /// A cut and a paste are two log entries (B25 T-209): the removal goes
    /// through the ordinary replay, the paste writes the clip's own copy of
    /// the run under a fresh font name, where it was asked to land.
    #[test]
    fn replaying_a_cut_and_a_paste_moves_the_run_under_a_fresh_name() {
        let mut working = document_with(b"BT /F1 12 Tf 100 700 Td (Hello) Tj ET");
        let run = read_runs(&working).remove(0);
        let page = pdf_edit::page_object_id(&working, PageId(0)).expect("page");
        let selection = pdf_edit::Selection {
            runs: vec![run.clone()],
            ..pdf_edit::Selection::default()
        };
        let clip = pdf_edit::copy_selection(&working, page, &selection).expect("copied");
        let to = Rect {
            x: 50.0,
            y: 200.0,
            ..clip.bbox
        };

        let mut document = Document::default();
        document.pages.push(pdf_document::Page::blank(
            PageId(0),
            pdf_document::PageSize::A4,
            pdf_document::Orientation::Portrait,
        ));
        let mut log = EditLog::new();
        assert!(log.apply(&mut document, Command::RemoveTextRun(run)));
        assert!(log.apply(
            &mut document,
            Command::PasteContent {
                page: PageId(0),
                clip,
                to,
            }
        ));
        document.pending_edits = log;
        assert!(has_content_edits(&document));

        let pages = page_map(&working);
        replay_content_edits(&mut working, &document, &pages).expect("replayable");

        let runs = read_runs(&working);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].text, "Hello");
        assert_eq!(runs[0].resource_font_name, "VClip1");
        assert!((runs[0].bbox.x - 50.0).abs() < 1e-6);
        assert!((runs[0].bbox.y - 200.0).abs() < 1e-6);
    }

    #[test]
    fn a_recorded_paste_removal_is_refused_rather_than_guessed() {
        let mut working = document_with(b"");
        let command = Command::RemovePastedContent {
            page: PageId(0),
            clip: pdf_document::ContentClip {
                pdf: vec![1],
                bbox: sample_image().bbox,
                from_encrypted: false,
            },
            to: sample_image().bbox,
        };
        let page = pdf_edit::page_object_id(&working, PageId(0)).expect("page");
        assert!(matches!(
            apply(&mut working, &command, page),
            Err(SaveError::InvalidSaveRequest(PASTE_REMOVAL_UNSUPPORTED))
        ));
    }

    /// A batch is one undo step but every child still reaches the file —
    /// the shape a text block retype takes (B25 T-207): the rest of the runs
    /// are removed, then the first gets the whole text.
    #[test]
    fn replaying_a_batch_writes_every_child_in_order() {
        let mut working = document_with(b"BT /F1 12 Tf 0 700 Td (aaa) Tj (bbb) Tj (ccc) Tj ET");
        let runs = read_runs(&working);
        let document = with_commands(vec![Command::Batch(vec![
            Command::RemoveTextRun(runs[1].clone()),
            Command::RemoveTextRun(runs[2].clone()),
            Command::ReplaceTextRunContent {
                item: runs[0].clone(),
                after: "aaabbbccc".to_string(),
            },
        ])]);
        assert_eq!(document.pending_edits.entries().len(), 1);
        assert!(has_content_edits(&document));

        let pages = page_map(&working);
        replay_content_edits(&mut working, &document, &pages).expect("replayable");

        assert_eq!(texts(&working), vec!["aaabbbccc".to_string()]);
    }

    /// Why the order above is the only one that works: a longer first run
    /// pushes the text cursor, so the runs after it are no longer where their
    /// snapshots say, and the replay cannot find them.
    #[test]
    fn retyping_first_moves_the_runs_after_it_out_from_under_their_snapshots() {
        let mut working = document_with(b"BT /F1 12 Tf 0 700 Td (aaa) Tj (bbb) Tj ET");
        let runs = read_runs(&working);
        let document = with_commands(vec![Command::Batch(vec![
            Command::ReplaceTextRunContent {
                item: runs[0].clone(),
                after: "aaabbb".to_string(),
            },
            Command::RemoveTextRun(runs[1].clone()),
        ])]);

        let pages = page_map(&working);
        replay_content_edits(&mut working, &document, &pages)
            .expect_err("the removal no longer finds its run");
    }

    /// The model's view of a one-page file whose page 0 is the base's page 0,
    /// which is what `validate_content_command` resolves against.
    fn base_backed(commands: Vec<Command>) -> Document {
        let mut document = with_commands(commands);
        document.pages.push(pdf_document::Page::base(
            PageId(0),
            0,
            pdf_document::PageSize::Letter,
            pdf_document::Orientation::Portrait,
            pdf_document::Rotation::None,
        ));
        document
    }

    #[test]
    fn a_valid_batch_validates() {
        let working = document_with(b"BT /F1 12 Tf 0 700 Td (aaa) Tj (bbb) Tj ET");
        let runs = read_runs(&working);
        let batch = Command::Batch(vec![
            Command::RemoveTextRun(runs[0].clone()),
            Command::RemoveTextRun(runs[1].clone()),
        ]);
        let base = pdf_manip::LopdfDocument::from_lopdf(working);

        validate_content_command(
            &base_backed(Vec::new()),
            &base,
            crate::bridge::ImportedSources::none(),
            &batch,
        )
        .expect("two independent removals validate");
    }

    /// Each child probed against the untouched page alone would pass this:
    /// the run is there both times. Replayed in order, the second removal
    /// finds nothing — and the gate must say so before the save does.
    #[test]
    fn a_batch_validates_its_children_in_sequence() {
        let working = document_with(b"BT /F1 12 Tf 0 700 Td (aaa) Tj (bbb) Tj ET");
        let run = read_runs(&working).remove(0);
        let batch = Command::Batch(vec![
            Command::RemoveTextRun(run.clone()),
            Command::RemoveTextRun(run),
        ]);
        let base = pdf_manip::LopdfDocument::from_lopdf(working);

        validate_content_command(
            &base_backed(Vec::new()),
            &base,
            crate::bridge::ImportedSources::none(),
            &batch,
        )
        .expect_err("the second removal has nothing left to remove");
    }

    #[test]
    fn replaying_an_image_move_changes_where_it_sits() {
        let mut working = document_with(b"q 100 0 0 50 10 20 cm /Im1 Do Q");
        let existing = pdf_edit::read_page_content(&working, PageId(0))
            .expect("readable page")
            .images
            .remove(0);
        let destination = Rect {
            x: 300.0,
            y: 400.0,
            width: 100.0,
            height: 50.0,
        };
        let document = with_commands(vec![Command::MoveImage {
            item: existing,
            to: destination,
        }]);

        let pages = page_map(&working);
        replay_content_edits(&mut working, &document, &pages).expect("replayable");

        let moved = pdf_edit::read_page_content(&working, PageId(0))
            .expect("readable page")
            .images[0]
            .bbox;
        assert!((moved.x - 300.0).abs() < 1e-6 && (moved.y - 400.0).abs() < 1e-6);
    }

    /// An edit the font cannot express must surface as a save failure, not a
    /// silently skipped command — the user asked for a change that did not
    /// happen, and a save reporting success would be lying.
    #[test]
    fn an_unencodable_replacement_fails_the_replay() {
        let mut working = document_with(b"BT /F1 12 Tf 100 700 Td (Hello) Tj ET");
        let existing = read_runs(&working).remove(0);
        let document = with_commands(vec![Command::ReplaceTextRunContent {
            item: existing,
            after: "日本語".to_string(),
        }]);

        let pages = page_map(&working);
        let error =
            replay_content_edits(&mut working, &document, &pages).expect_err("must not succeed");

        assert!(matches!(error, SaveError::Edit(_)));
    }

    // --- Watermarks -------------------------------------------------------

    /// A watermark names pages the model must hold, so the log it is
    /// recorded into needs a document that has them.
    fn with_pages_and_commands(page_count: u32, commands: Vec<Command>) -> Document {
        let mut document = Document::default();
        for id in 0..page_count {
            document.pages.push(pdf_document::Page::blank(
                PageId(id),
                pdf_document::PageSize::A4,
                pdf_document::Orientation::Portrait,
            ));
        }
        let mut log = EditLog::new();
        for command in commands {
            assert!(log.apply(&mut document, command), "recordable");
        }
        document.pending_edits = log;
        document
    }

    fn texts(working: &LopdfDoc) -> Vec<String> {
        read_runs(working).into_iter().map(|run| run.text).collect()
    }

    #[test]
    fn a_watermark_forces_a_full_rewrite() {
        let document = with_pages_and_commands(
            1,
            vec![Command::AddWatermark(Watermark::diagonal(
                vec![PageId(0)],
                "DRAFT",
            ))],
        );

        assert!(has_content_edits(&document));
    }

    #[test]
    fn replaying_a_watermark_stamps_the_page() {
        let mut working = document_with(b"BT /F1 12 Tf 100 700 Td (Hello) Tj ET");
        let document = with_pages_and_commands(
            1,
            vec![Command::AddWatermark(Watermark::diagonal(
                vec![PageId(0)],
                "DRAFT",
            ))],
        );

        let pages = page_map(&working);
        replay_content_edits(&mut working, &document, &pages).expect("replayable");

        assert_eq!(texts(&working), ["Hello", "DRAFT"]);
    }

    /// The same rule every other content edit follows: a page deleted in the
    /// same batch has nowhere to receive the stamp, and the rest still do.
    #[test]
    fn a_watermark_skips_pages_deleted_in_the_same_batch() {
        let mut working = document_with(b"BT /F1 12 Tf 100 700 Td (Hello) Tj ET");
        let document = with_pages_and_commands(
            2,
            vec![Command::AddWatermark(Watermark::diagonal(
                vec![PageId(1), PageId(0)],
                "DRAFT",
            ))],
        );

        let pages = page_map(&working); // only PageId(0) survived the replay
        replay_content_edits(&mut working, &document, &pages).expect("replayable");

        assert_eq!(texts(&working), ["Hello", "DRAFT"]);
    }

    #[test]
    fn undoing_a_watermark_means_it_is_never_written() {
        let mut working = document_with(b"BT /F1 12 Tf 100 700 Td (Hello) Tj ET");
        let mut document = with_pages_and_commands(
            1,
            vec![Command::AddWatermark(Watermark::diagonal(
                vec![PageId(0)],
                "DRAFT",
            ))],
        );
        let mut log = std::mem::take(&mut document.pending_edits);
        assert!(log.undo(&mut document));
        document.pending_edits = log;

        let pages = page_map(&working);
        replay_content_edits(&mut working, &document, &pages).expect("replayable");

        assert_eq!(texts(&working), ["Hello"]);
        assert!(!has_content_edits(&document));
    }

    /// `RemoveWatermark` exists only as `AddWatermark`'s inverse. One that
    /// reached the log anyway asks for something this writer cannot do —
    /// find a stamp already in the file — and saying so beats a save that
    /// reports success with the watermark still there.
    #[test]
    fn a_recorded_watermark_removal_is_refused_rather_than_ignored() {
        let mut working = document_with(b"BT /F1 12 Tf 100 700 Td (Hello) Tj ET");
        let document = with_pages_and_commands(
            1,
            vec![Command::RemoveWatermark(Watermark::diagonal(
                vec![PageId(0)],
                "DRAFT",
            ))],
        );

        let pages = page_map(&working);
        let error =
            replay_content_edits(&mut working, &document, &pages).expect_err("must not succeed");

        assert!(
            matches!(error, SaveError::InvalidSaveRequest(_)),
            "{error:?}"
        );
    }

    #[test]
    fn an_unencodable_watermark_fails_the_replay() {
        let mut working = document_with(b"BT /F1 12 Tf 100 700 Td (Hello) Tj ET");
        let document = with_pages_and_commands(
            1,
            vec![Command::AddWatermark(Watermark::diagonal(
                vec![PageId(0)],
                "草稿",
            ))],
        );

        let pages = page_map(&working);
        let error =
            replay_content_edits(&mut working, &document, &pages).expect_err("must not succeed");

        assert!(matches!(error, SaveError::Edit(_)), "{error:?}");
    }
}

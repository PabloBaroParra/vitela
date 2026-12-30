//! This session as `pdf_save::checkpoint` sees it.
//!
//! A page-content edit of an item that already has an unsaved edit — a moved
//! run retyped, a retyped run moved — used to be refused with "save and
//! reopen first", because every queued edit is checked against the file as
//! it was opened. The core can now do that save in memory: it writes the
//! queue into a new base, empties it, and retries the edit there. The new
//! base and its bytes become `save_backing`, the one it replaced is kept in
//! `content_checkpoints`, and undo steps back across it one edit at a time.
//!
//! The policy is the core's, shared with every shell behind the FFI. What is
//! here is only how this session's fields are lent to it: [`Live`] borrows
//! the model, the backing, the checkpoints and the groups and locks
//! together, which a `DocumentSession` cannot do through methods of its own.

use std::sync::Arc;

use pdf_document::{Document, PageId};
use pdf_edit::Selection;
use pdf_manip::LopdfDocument;
use pdf_save::tracked::{Saved, Tracked, TrackedSession};
use pdf_save::{CheckpointSession, Checkpoints};

use crate::app::state::{
    ContentSelection, DocumentSession, ImportedSource, SaveBacking, SelectedTextBlock,
};

/// The parts of a session a checkpoint reads and swaps, and the groups and
/// locks that follow their items across it.
pub(crate) struct Live<'s> {
    document: &'s mut Document,
    backing: &'s mut SaveBacking,
    checkpoints: &'s mut Checkpoints<SaveBacking>,
    imported: &'s [ImportedSource],
    tracked: &'s mut Tracked,
}

impl<'s> Live<'s> {
    /// `session`'s model, backing, checkpoints and tracked items, or `None` when it has no
    /// editable model or nothing to save it against.
    pub(crate) fn of(session: &'s mut DocumentSession) -> Option<Self> {
        let DocumentSession {
            document_model,
            save_backing,
            content_checkpoints,
            imported_sources,
            content_tracked,
            ..
        } = session;
        Some(Live {
            document: document_model.as_mut()?,
            backing: save_backing.as_mut()?,
            checkpoints: content_checkpoints,
            imported: imported_sources,
            tracked: content_tracked,
        })
    }

    /// Runs one of `pdf_save::record`'s entry points over the live model,
    /// base and imported PDFs.
    pub(crate) fn record(
        &mut self,
        record: impl FnOnce(
            &mut Document,
            &LopdfDocument,
            pdf_save::ImportedSources<'_, '_>,
        ) -> Result<(), pdf_save::RecordError>,
    ) -> Result<(), pdf_save::RecordError> {
        let sources: Vec<_> = self
            .imported
            .iter()
            .map(|source| (source.id, &source.document))
            .collect();
        record(
            self.document,
            &self.backing.base,
            pdf_save::ImportedSources::new(&sources),
        )
    }

    /// Copies `selection` into a clip through
    /// `pdf_save::checkpoint::copy_selection`: members with an unsaved edit
    /// are copied from the queue written in memory when the session may
    /// checkpoint. Nothing is swapped in.
    pub(crate) fn copy(
        &self,
        selection: &pdf_edit::Selection,
    ) -> Result<pdf_document::ContentClip, pdf_save::RecordError> {
        let sources: Vec<_> = self
            .imported
            .iter()
            .map(|source| (source.id, &source.document))
            .collect();
        pdf_save::checkpoint::copy_selection(
            self,
            pdf_save::ImportedSources::new(&sources),
            selection,
        )
    }

    /// Lifts the groups and locks off the document, as a save wrote it.
    pub(super) fn take_saved(&mut self) -> Saved {
        let sources: Vec<_> = self
            .imported
            .iter()
            .map(|source| (source.id, &source.document))
            .collect();
        pdf_save::tracked::take_saved(
            self.document,
            &self.backing.base,
            pdf_save::ImportedSources::new(&sources),
            self.tracked,
        )
    }

    /// Puts what [`Self::take_saved`] lifted on the document reopened.
    pub(super) fn restore_saved(&mut self, saved: Saved) {
        let sources: Vec<_> = self
            .imported
            .iter()
            .map(|source| (source.id, &source.document))
            .collect();
        pdf_save::tracked::restore_saved(
            saved,
            self.document,
            &self.backing.base,
            pdf_save::ImportedSources::new(&sources),
            self.tracked,
        );
    }
}

impl CheckpointSession for Live<'_> {
    type Base = SaveBacking;

    fn document(&self) -> &Document {
        self.document
    }

    fn document_mut(&mut self) -> &mut Document {
        self.document
    }

    fn base(&self) -> &LopdfDocument {
        &self.backing.base
    }

    fn original_bytes(&self) -> Option<&[u8]> {
        Some(&self.backing.original_bytes)
    }

    fn has_password(&self) -> bool {
        self.backing.password.is_some()
    }

    fn has_imported_sources(&self) -> bool {
        !self.imported.is_empty()
    }

    fn checkpoints(&self) -> &Checkpoints<SaveBacking> {
        self.checkpoints
    }

    fn checkpoints_mut(&mut self) -> &mut Checkpoints<SaveBacking> {
        self.checkpoints
    }

    fn checkpointed_base(&self, base: LopdfDocument, bytes: Vec<u8>) -> SaveBacking {
        SaveBacking {
            base: Arc::new(base),
            original_bytes: Arc::new(bytes),
            // Only an unencrypted file may checkpoint, so this is `None`;
            // carried rather than assumed all the same.
            password: self.backing.password.clone(),
        }
    }

    fn replace_base(&mut self, base: SaveBacking) -> SaveBacking {
        std::mem::replace(self.backing, base)
    }
}

impl TrackedSession for Live<'_> {
    fn shared_base(&self) -> Arc<LopdfDocument> {
        self.backing.base.clone()
    }

    fn tracked_mut(&mut self) -> &mut Tracked {
        self.tracked
    }
}

/// Whether a page-content edit `session` refuses because its item already
/// has an unsaved edit would be written into a new in-memory base and
/// retried instead. `false` means the old rule holds: save and reopen first.
pub(crate) fn may_checkpoint(session: &DocumentSession) -> bool {
    let (Some(document), Some(backing)) = (
        session.document_model.as_ref(),
        session.save_backing.as_ref(),
    ) else {
        return false;
    };
    pdf_save::checkpoint::can_checkpoint(
        document,
        &backing.base,
        true,
        !session.imported_sources.is_empty(),
    )
}

/// Why [`may_checkpoint`] says no for a session whose content edits it
/// would otherwise write into a new base, as a Fluent key: what a "save
/// first" refusal adds so the reader knows why it could not be done in
/// memory this time. `None` when a checkpoint may be taken, or when nothing
/// the reader did explains why not.
pub(crate) fn no_checkpoint_reason(session: &DocumentSession) -> Option<&'static str> {
    if may_checkpoint(session) {
        return None;
    }
    let (document, backing) = (
        session.document_model.as_ref()?,
        session.save_backing.as_ref()?,
    );
    if document.security.is_some() || backing.base.as_lopdf().encryption_state.is_some() {
        Some("edit-save-first-encrypted")
    } else if pdf_manip::document_has_signatures(&backing.base) {
        Some("edit-save-first-signed")
    } else if !session.imported_sources.is_empty() {
        Some("edit-save-first-imported")
    } else if document
        .pending_edits
        .entries()
        .iter()
        .any(|entry| !entry.is_content_edit())
    {
        Some("edit-save-first-other-edits")
    } else {
        None
    }
}

/// Whether `session` has anything to undo, a checkpoint behind included.
pub(crate) fn can_undo(session: &DocumentSession) -> bool {
    session.document_model.as_ref().is_some_and(|document| {
        session
            .content_checkpoints
            .can_undo(&document.pending_edits)
    })
}

/// Whether `session` has anything to redo, a checkpoint ahead included.
pub(crate) fn can_redo(session: &DocumentSession) -> bool {
    session.document_model.as_ref().is_some_and(|document| {
        session
            .content_checkpoints
            .can_redo(&document.pending_edits)
    })
}

/// Forgets every page's parsed content: after the base is swapped, each item
/// read before names the old one — a selected text block's runs, a
/// several-item selection and the hovered item among them.
pub(crate) fn forget_page_content(session: &mut DocumentSession) {
    for page in &mut session.pages {
        page.content = None;
    }
    session.selected_text_block = None;
    session.content_selection = None;
    super::hover::forget(session);
}

/// Finds the selected image or shape again after an undo or redo swapped
/// the base under it.
///
/// Its id is no use across the two bases, and its box only at the moment
/// both show the same page. The session is one step past that: the step may
/// have moved the item, and put a lookalike where it was. So the step is
/// taken back while the item is looked for, and the item then followed
/// through it by its id.
pub(crate) fn reselect_after_step(session: &mut DocumentSession, undo: bool) {
    if !step_log(session, !undo) {
        session.selected_image = None;
        session.selected_path = None;
        return;
    }
    super::image::reselect_after_base_swap(session);
    super::path::reselect_after_base_swap(session);
    step_log(session, undo);
    super::image::reread_selected(session);
    super::path::reread_selected(session);
}

/// Forgets every page's parsed content after recording an edit took a
/// checkpoint, and finds what is selected again, as [`reselect_after_step`]
/// does: the new base showed the same page before that edit was queued on it.
/// What cannot be told is let go of: under the id it had, the next command
/// would name another item.
pub(super) fn reselect_after_checkpoint(session: &mut DocumentSession) {
    let block = session.selected_text_block.take();
    let several = session.content_selection.take();
    forget_page_content(session);
    let Some(document) = session.document_model.as_mut() else {
        return;
    };
    let log = std::mem::take(&mut document.pending_edits);
    super::image::reselect_after_checkpoint(session);
    super::path::reselect_after_base_swap(session);
    let block = block.and_then(|block| {
        let held = Selection {
            runs: super::style_toggles::runs_of(&block.run, &block.block),
            ..Selection::default()
        };
        Some((block.page_index, followed(session, &held)?))
    });
    let several = several
        .and_then(|several| Some((several.page_index, followed(session, &several.members)?)));
    if let Some(document) = session.document_model.as_mut() {
        document.pending_edits = log;
    }
    super::image::reread_selected(session);
    super::path::reread_selected(session);
    session.selected_text_block = block.and_then(|(page_index, held)| {
        let (run, block) = super::model::as_block(reread(session, &held)?.runs);
        Some(SelectedTextBlock {
            page_index,
            run,
            block,
        })
    });
    session.content_selection = several.and_then(|(page_index, held)| {
        let members = reread(session, &held)?;
        Some(ContentSelection {
            page_index,
            members,
        })
    });
}

/// What `held` is on the page a checkpoint wrote, or `None` unless all of it
/// can be told. The queue must be empty, as it was when that was written.
fn followed(session: &DocumentSession, held: &Selection) -> Option<Selection> {
    let content = super::image::pending_content(session, page_of(held)?)?;
    let found = pdf_save::checkpoint::follow_selection(held, &content)?;
    Some(Selection {
        runs: found.runs.into_iter().flatten().collect(),
        images: found.images,
        paths: found.paths,
    })
}

/// `held` as its page shows it now, each item by its id, or `None` when one
/// of them is no longer there.
fn reread(session: &DocumentSession, held: &Selection) -> Option<Selection> {
    let content = super::image::pending_content(session, page_of(held)?)?;
    let runs = held.runs.iter().map(|run| content.text_run(run.id));
    let images = held.images.iter().map(|image| content.image(image.id));
    let paths = held.paths.iter().map(|path| content.path(path.id));
    Some(Selection {
        runs: runs.map(|run| run.cloned()).collect::<Option<_>>()?,
        images: images.map(|image| image.cloned()).collect::<Option<_>>()?,
        paths: paths.map(|path| path.cloned()).collect::<Option<_>>()?,
    })
}

fn page_of(held: &Selection) -> Option<PageId> {
    (held.runs.first().map(|run| run.page))
        .or_else(|| held.images.first().map(|image| image.page))
        .or_else(|| held.paths.first().map(|path| path.page))
}

/// One step of the live queue, back when `undo`. `false` when there is none.
fn step_log(session: &mut DocumentSession, undo: bool) -> bool {
    let Some(document) = session.document_model.as_mut() else {
        return false;
    };
    let mut log = std::mem::take(&mut document.pending_edits);
    let stepped = if undo {
        log.undo(document)
    } else {
        log.redo(document)
    };
    document.pending_edits = log;
    stepped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::content_edit::command::record;
    use crate::app::test_fixtures::{checkpointable_session, saved_runs, shown_runs};
    use pdf_document::{Command, Rect, TextRun};

    fn moved(run: &TextRun, x: f64, y: f64) -> Command {
        Command::MoveTextRun {
            item: run.clone(),
            to: Rect { x, y, ..run.bbox },
        }
    }

    fn retyped(run: &TextRun, after: &str) -> Command {
        Command::ReplaceTextRunContent {
            item: run.clone(),
            after: after.to_string(),
        }
    }

    fn shown(session: &DocumentSession, text: &str) -> TextRun {
        shown_runs(session)
            .into_iter()
            .find(|run| run.text == text)
            .unwrap_or_else(|| panic!("no run shows {text:?}"))
    }

    /// The refusal this replaces: a run moved and not yet saved could not be
    /// retyped until the reader saved and reopened the file.
    #[test]
    fn a_moved_run_is_retyped_without_a_save() {
        let mut session = checkpointable_session(&["Original text"]);
        let original = shown(&session, "Original text");
        record(&mut session, moved(&original, 80.0, 90.0)).expect("the move records");
        assert!(may_checkpoint(&session));

        let after_move = shown(&session, "Original text");
        record(&mut session, retyped(&after_move, "Changed")).expect("the retype checkpoints");

        assert_eq!(session.content_checkpoints.generation(), 1);
        let entries = session
            .document_model
            .as_ref()
            .expect("a model")
            .pending_edits
            .entries();
        assert_eq!(entries.len(), 1, "the move went into the new base");
        let written = saved_runs(&session);
        assert_eq!(written.len(), 1, "{written:?}");
        assert_eq!(written[0].text, "Changed");
        assert!(
            (written[0].bbox.x - 80.0).abs() < 0.01,
            "{:?}",
            written[0].bbox
        );
        assert!(can_undo(&session));
    }

    /// The trap the memory of the Windows port warns about. Two lines, so the
    /// checkpoint renumbers them — the moved run is painted last once
    /// written — and a run held from before it names the other line. Sent
    /// again, it must fold into the retype the checkpoint queued, not become
    /// a second edit of the same run that no save could replay.
    #[test]
    fn a_run_held_across_a_checkpoint_folds_into_its_retype() {
        let mut session = checkpointable_session(&["First line", "Second line"]);
        let first = shown(&session, "First line");
        record(&mut session, moved(&first, 80.0, 90.0)).expect("the move records");
        let held = shown(&session, "First line");

        record(&mut session, retyped(&held, "Changed")).expect("the retype checkpoints");
        record(&mut session, retyped(&held, "Changed again")).expect("the held run folds");
        record(&mut session, retyped(&held, "Changed for good")).expect("the held run folds");

        let written = saved_runs(&session);
        let texts: Vec<&str> = written.iter().map(|run| run.text.as_str()).collect();
        assert_eq!(texts.len(), 2, "{texts:?}");
        assert!(texts.contains(&"Changed for good"), "{texts:?}");
        assert!(texts.contains(&"Second line"), "{texts:?}");
        let changed = written
            .iter()
            .find(|run| run.text == "Changed for good")
            .expect("the retyped run");
        assert!((changed.bbox.x - 80.0).abs() < 0.01, "{:?}", changed.bbox);
    }

    /// Undo steps back across the checkpoint one edit at a time, exactly as
    /// if there were none, and redo walks forward again — through the
    /// history step the Undo and Redo actions run.
    #[test]
    fn undo_and_redo_walk_across_a_checkpoint() {
        use crate::app::annotations::command::step_session;

        let mut session = checkpointable_session(&["Original text"]);
        let original = shown_runs(&session);
        record(&mut session, moved(&original[0], 80.0, 90.0)).expect("the move records");
        let after_move = shown(&session, "Original text");
        record(&mut session, retyped(&after_move, "Changed")).expect("the retype checkpoints");

        assert!(
            step_session(&mut session, true).is_some(),
            "undo the retype"
        );
        let undone = shown(&session, "Original text");
        assert!(
            (undone.bbox.x - 80.0).abs() < 0.01,
            "still moved: {:?}",
            undone.bbox
        );
        assert_eq!(session.content_checkpoints.generation(), 1);

        assert!(step_session(&mut session, true).is_some(), "then the move");
        assert_eq!(
            session.content_checkpoints.generation(),
            2,
            "back on the old base"
        );
        assert_eq!(shown_runs(&session), original);
        assert!(!can_undo(&session));
        assert_eq!(step_session(&mut session, true), None);

        assert!(step_session(&mut session, false).is_some(), "redo the move");
        assert!(
            step_session(&mut session, false).is_some(),
            "redo the retype"
        );
        assert!(!can_redo(&session));
        let written = saved_runs(&session);
        assert_eq!(written.len(), 1, "{written:?}");
        assert_eq!(written[0].text, "Changed");
        assert!(
            (written[0].bbox.x - 80.0).abs() < 0.01,
            "{:?}",
            written[0].bbox
        );
    }

    /// Any other edit after stepping back drops the future across the
    /// checkpoint, as a fresh edit always drops the redo stack.
    #[test]
    fn a_fresh_edit_after_stepping_back_drops_the_checkpoint_ahead() {
        use crate::app::annotations::command::step_session;

        let mut session = checkpointable_session(&["Original text"]);
        let original = shown(&session, "Original text");
        record(&mut session, moved(&original, 80.0, 90.0)).expect("the move records");
        let after_move = shown(&session, "Original text");
        record(&mut session, retyped(&after_move, "Changed")).expect("the retype checkpoints");
        step_session(&mut session, true);
        step_session(&mut session, true);

        let back = shown(&session, "Original text");
        record(&mut session, retyped(&back, "Other")).expect("a fresh retype records");

        assert!(!can_redo(&session));
        assert_eq!(step_session(&mut session, false), None);
        let written = saved_runs(&session);
        assert_eq!(written.len(), 1, "{written:?}");
        assert_eq!(written[0].text, "Other");
    }

    /// Where the core may not checkpoint, the refusal stands and the session
    /// is left exactly as it was.
    #[test]
    fn a_session_with_imported_pdfs_keeps_the_refusal() {
        let mut session = checkpointable_session(&["Original text"]);
        let original = shown(&session, "Original text");
        record(&mut session, moved(&original, 80.0, 90.0)).expect("the move records");
        session
            .imported_sources
            .push(crate::app::state::ImportedSource {
                id: pdf_document::ImportedDocumentId(0),
                document: (*session.save_backing.as_ref().expect("a backing").base).clone(),
                name: "imported.pdf".to_string(),
            });
        assert!(!may_checkpoint(&session));

        let after_move = shown(&session, "Original text");
        assert!(record(&mut session, retyped(&after_move, "Changed")).is_err());
        assert_eq!(session.content_checkpoints.generation(), 0);
        assert_eq!(
            session
                .document_model
                .as_ref()
                .expect("a model")
                .pending_edits
                .entries()
                .len(),
            1
        );
    }

    /// Adds `text` as a new run below the page's first line, the way the
    /// Add text tool records it, and returns the run as the canvas shows it.
    fn inserted(session: &mut DocumentSession, text: &str) -> TextRun {
        let template = shown_runs(session).remove(0);
        let run = TextRun {
            id: pdf_document::ContentItemId(0),
            resource_font_name: "InsertedFont".to_string(),
            bbox: Rect {
                y: 40.0,
                ..template.bbox
            },
            text: text.to_string(),
            ..template
        };
        record(session, Command::InsertTextRun(run)).expect("the text inserts");
        shown(session, text)
    }

    fn saved_texts(session: &DocumentSession) -> Vec<String> {
        saved_runs(session)
            .into_iter()
            .map(|run| run.text)
            .collect()
    }

    /// The reader's report: Add text, select it, Delete — refused with
    /// "undo the insertion to remove it". The removal checkpoints instead.
    #[test]
    fn an_inserted_run_is_deleted_without_a_save() {
        let mut session = checkpointable_session(&["Original text"]);
        let run = inserted(&mut session, "Hay vece");

        super::super::editor::record_removal(&mut session, run, &[])
            .expect("the insertion is deleted");

        assert_eq!(saved_texts(&session), ["Original text"]);
        assert!(can_undo(&session));
    }

    /// Cut is a copy and then the same removal.
    #[test]
    fn an_inserted_run_is_cut_and_pasted_without_a_save() {
        use crate::app::content_edit::command::{copy, paste, record_selection_removal};

        let mut session = checkpointable_session(&["Original text"]);
        let run = inserted(&mut session, "Hay vece");
        let selection = pdf_edit::Selection {
            runs: vec![run],
            ..pdf_edit::Selection::default()
        };

        let clip = copy(&mut session, &selection).expect("the insertion copies");
        record_selection_removal(&mut session, &selection).expect("the insertion is cut");
        assert_eq!(saved_texts(&session), ["Original text"]);

        paste(&mut session, pdf_document::PageId(0), clip, 100.0, 300.0).expect("it pastes");
        let mut texts = saved_texts(&session);
        texts.sort();
        assert_eq!(texts, ["Hay vece", "Original text"]);
    }

    /// Moving and retyping a fresh insertion fold into it, as before.
    #[test]
    fn an_inserted_run_is_moved_and_retyped_without_a_save() {
        use crate::app::content_edit::command::record_selection_move;

        let mut session = checkpointable_session(&["Original text"]);
        let run = inserted(&mut session, "Hay vece");
        record(&mut session, moved(&run, 150.0, 200.0)).expect("the insertion moves");
        let run = shown(&session, "Hay vece");
        record(&mut session, retyped(&run, "Hay veces")).expect("the insertion retypes");
        let run = shown(&session, "Hay veces");
        let selection = pdf_edit::Selection {
            runs: vec![run],
            ..pdf_edit::Selection::default()
        };
        record_selection_move(&mut session, &selection, 10.0, 0.0)
            .expect("the insertion moves as a selection");

        let written = saved_runs(&session);
        let run = written
            .iter()
            .find(|run| run.text == "Hay veces")
            .unwrap_or_else(|| panic!("{written:?}"));
        assert!((run.bbox.x - 160.0).abs() < 0.05, "{:?}", run.bbox);
        assert!((run.bbox.y - 200.0).abs() < 0.05, "{:?}", run.bbox);
    }

    /// A pasted run is retyped through a checkpoint that writes the paste
    /// into the base. The run held from before it is the paste's synthetic
    /// one; sent again, it folds into that retype rather than naming a run
    /// no base holds. Undo steps back to the paste, then before it.
    #[test]
    fn a_pasted_run_is_retyped_without_a_save() {
        use crate::app::annotations::command::step_session;
        use crate::app::content_edit::command::{copy, paste};

        let mut session = checkpointable_session(&["Hello world"]);
        let line = pdf_edit::Selection {
            runs: shown_runs(&session),
            ..pdf_edit::Selection::default()
        };
        let clip = copy(&mut session, &line).expect("the line copies");
        paste(&mut session, pdf_document::PageId(0), clip, 100.0, 400.0).expect("it pastes");
        let held = shown_runs(&session)
            .into_iter()
            .find(|run| pdf_edit::pending_log_index(run.id).is_some())
            .expect("the paste shows a run");

        record(&mut session, retyped(&held, "Hello there")).expect("the retype checkpoints");
        record(&mut session, retyped(&held, "Hello again")).expect("the held run folds");

        assert_eq!(session.content_checkpoints.generation(), 1);
        let mut texts = saved_texts(&session);
        texts.sort();
        assert_eq!(texts, ["Hello again", "Hello world"]);

        assert!(
            step_session(&mut session, true).is_some(),
            "undo the retype"
        );
        assert_eq!(saved_texts(&session), ["Hello world", "Hello world"]);
        assert!(step_session(&mut session, true).is_some(), "then the paste");
        assert_eq!(saved_texts(&session), ["Hello world"]);
    }

    /// Where the core may not checkpoint, deleting an insertion is still
    /// refused — undo takes it back — and the quick actions say so up front.
    #[test]
    fn an_inserted_run_is_not_deleted_where_no_checkpoint_may_be_taken() {
        let mut session = checkpointable_session(&["Original text"]);
        let run = inserted(&mut session, "Hay vece");
        session
            .imported_sources
            .push(crate::app::state::ImportedSource {
                id: pdf_document::ImportedDocumentId(0),
                document: (*session.save_backing.as_ref().expect("a backing").base).clone(),
                name: "imported.pdf".to_string(),
            });

        assert!(!super::super::editor::removable(&session, &run, &[]));
        assert!(super::super::editor::record_removal(&mut session, run, &[]).is_err());
        assert_eq!(session.content_checkpoints.generation(), 0);
    }

    #[test]
    fn an_inserted_run_is_removable_where_a_checkpoint_may_be_taken() {
        let mut session = checkpointable_session(&["Original text"]);
        let run = inserted(&mut session, "Hay vece");
        assert!(super::super::editor::removable(&session, &run, &[]));
        let original = shown(&session, "Original text");
        assert!(super::super::editor::removable(&session, &original, &[]));
    }

    /// An image added with Add image and not saved is deleted the same way.
    #[test]
    fn an_inserted_image_is_deleted_without_a_save() {
        use image::{DynamicImage, ImageFormat, RgbImage};
        use pdf_document::{ContentItemId, ImageItem, ImageSource, PageId};

        let mut png = std::io::Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(RgbImage::from_pixel(8, 4, image::Rgb([200, 30, 30])))
            .write_to(&mut png, ImageFormat::Png)
            .expect("encodes");
        let mut session = checkpointable_session(&["Original text"]);
        let item = ImageItem {
            id: ContentItemId(0),
            page: PageId(0),
            bbox: Rect {
                x: 100.0,
                y: 300.0,
                width: 80.0,
                height: 40.0,
            },
            source: ImageSource::Resource("XIns1".to_string()),
        };
        let document = session.document_model.as_mut().expect("a model");
        crate::app::content_edit::command::apply_command(
            document,
            Command::InsertImage {
                item,
                source: Some(png.into_inner()),
            },
        );
        let images = |session: &DocumentSession| {
            pdf_save::read_pending_page_content_of(
                session.document_model.as_ref().expect("a model"),
                PageId(0),
                &session.save_backing.as_ref().expect("a backing").base,
                pdf_save::ImportedSources::none(),
            )
            .expect("the page reads")
            .images
        };
        let shown = images(&session).pop().expect("the image shows");

        record(
            &mut session,
            Command::RemoveImage {
                item: shown,
                source: None,
            },
        )
        .expect("the inserted image is deleted");

        assert!(images(&session).is_empty());
    }

    /// A several-item selection is a snapshot of the page content a base
    /// swap just replaced: its ids name the base it left.
    #[test]
    fn forgetting_page_content_lets_go_of_the_several_item_selection() {
        let mut session = checkpointable_session(&["Original text"]);
        session.content_selection = Some(crate::app::state::ContentSelection {
            page_index: 0,
            members: pdf_edit::Selection {
                runs: shown_runs(&session),
                ..pdf_edit::Selection::default()
            },
        });

        forget_page_content(&mut session);

        assert!(session.content_selection.is_none());
    }

    /// Queues an annotation beside the content edits, which is what keeps
    /// the core from writing the queue into a new base.
    fn annotated(session: &mut DocumentSession) {
        let document = session.document_model.as_mut().expect("a model");
        let mut log = std::mem::take(&mut document.pending_edits);
        assert!(log.apply(
            document,
            Command::AddAnnotation(crate::app::test_fixtures::a_highlight(
                1,
                pdf_document::PageId(0),
            )),
        ));
        document.pending_edits = log;
    }

    #[test]
    fn a_checkpointable_session_names_no_reason() {
        let mut session = checkpointable_session(&["Original text"]);
        let original = shown(&session, "Original text");
        record(&mut session, moved(&original, 80.0, 90.0)).expect("the move records");

        assert!(may_checkpoint(&session));
        assert_eq!(no_checkpoint_reason(&session), None);
    }

    #[test]
    fn an_annotation_in_the_queue_is_named_as_why_no_checkpoint() {
        let mut session = checkpointable_session(&["Original text"]);
        annotated(&mut session);

        assert!(!may_checkpoint(&session));
        assert_eq!(
            no_checkpoint_reason(&session),
            Some("edit-save-first-other-edits")
        );
    }

    #[test]
    fn imported_pdfs_are_named_as_why_no_checkpoint() {
        let mut session = checkpointable_session(&["Original text"]);
        session
            .imported_sources
            .push(crate::app::state::ImportedSource {
                id: pdf_document::ImportedDocumentId(0),
                document: (*session.save_backing.as_ref().expect("a backing").base).clone(),
                name: "imported.pdf".to_string(),
            });

        assert_eq!(
            no_checkpoint_reason(&session),
            Some("edit-save-first-imported")
        );
    }

    /// The reader's report: a retype of a moved run said only "save first",
    /// with nothing to say why this time it could not be done in memory.
    #[test]
    fn the_save_first_refusal_says_why_no_checkpoint_was_taken() {
        let mut session = checkpointable_session(&["Original text"]);
        let original = shown(&session, "Original text");
        record(&mut session, moved(&original, 80.0, 90.0)).expect("the move records");
        annotated(&mut session);

        let after_move = shown(&session, "Original text");
        let refusal = record(&mut session, retyped(&after_move, "Changed"))
            .expect_err("no checkpoint may be taken");

        assert!(
            refusal.ends_with(&crate::app::i18n::tr("edit-save-first-other-edits")),
            "{refusal}"
        );
        assert_eq!(session.content_checkpoints.generation(), 0);
    }
}

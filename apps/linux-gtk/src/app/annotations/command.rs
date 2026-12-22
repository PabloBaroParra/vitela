//! The one door from a UI action to the document's undoable command log.
//!
//! Every annotation mutation in this shell goes through [`command`], and the
//! history actions that replay them live here too — undo is the same log seen
//! from the other end.

use gtk::prelude::*;
use pdf_annotate::AnnotateError;
use pdf_document::{AnnotationId, Command, Document, FormFieldId};
use pdf_save::EditRefusal;

use crate::app::content_edit::{groups, inspector, tracked};
use crate::app::i18n::tr;
use crate::app::selection;
use crate::app::state::{annotation_model_unavailable, DocumentSession, Viewer};
use crate::app::write::{refresh_preview_with, PreviewChange};

use super::toolbar::update_annotation_controls;

const NO_DOCUMENT: &str = "annotate-no-document";
pub(crate) const COMMENT_CERTIFIED: &str = "annotate-comment-certified";

/// Connects model-native history to the window actions and standard shortcuts.
pub(crate) fn connect_history_shortcuts(
    application: &gtk::Application,
    window: &gtk::ApplicationWindow,
    viewer: &Viewer,
) {
    viewer.undo_action.connect_activate({
        let viewer = viewer.clone();
        move |_, _| undo(&viewer)
    });
    viewer.redo_action.connect_activate({
        let viewer = viewer.clone();
        move |_, _| redo(&viewer)
    });
    window.add_action(&viewer.undo_action);
    window.add_action(&viewer.redo_action);
    crate::app::shortcuts::UNDO.install(application);
    crate::app::shortcuts::REDO.install(application);
}

fn undo(viewer: &Viewer) {
    history(viewer, true);
}

fn redo(viewer: &Viewer) {
    history(viewer, false);
}

fn history(viewer: &Viewer, undo: bool) {
    let outcome = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        let Some(document) = session.document_model.as_ref() else {
            return;
        };
        // Peeked *before* stepping: `EditLog::peek_undo`/`peek_redo` are
        // read-only (T-163), so this looks at the command about to move
        // without consuming it — `step_session` still has to see it fresh a
        // moment later to actually apply the inverse. Through the content
        // checkpoints, so a step back across one still reads the edit it
        // undoes (`content_edit::checkpoint`).
        let checkpoints = &session.content_checkpoints;
        let next_command = if undo {
            checkpoints.peek_undo(&document.pending_edits)
        } else {
            checkpoints.peek_redo(&document.pending_edits)
        };
        let is_content_edit = next_command.is_some_and(Command::is_content_edit);
        // Same reason a content edit needs one: pdfium draws a form field
        // itself, so stepping the log past a form-field command leaves the
        // canvas showing the field as the current bytes have it until they
        // are rebuilt. See `forms::command`'s module doc.
        let is_form_field_edit = next_command.is_some_and(Command::is_form_field_edit);
        // Undo peeks the recorded command, then applies its inverse: an
        // inserted page is structural just as its removal is.
        //
        // Neither rotation is here, and both have their own path below: they
        // change no page's position in `Document.pages`, so none of the
        // reordering work a structural step needs applies to them — but they
        // do change what a page looks like, which a structural step never
        // does.
        let is_page_structure_edit = next_command.is_some_and(Command::is_page_structure_edit);
        // An annotation step pdfium has to redraw: taking out or putting back
        // a comment the file carried, which is in the page bitmap.
        let redraws_page = next_command.is_some_and(changes_page_render);
        // Which pages a rotation turns, so exactly the cards holding them can
        // be repainted — see `organize::invalidate_turned_pages`. The ids
        // rather than a `bool` because the whole point is that a turn costs
        // the cards it touched their thumbnails and leaves every other one
        // alone: one card for a page's quarter-turn, the block's pages for a
        // document's, and never the whole grid.
        let rotated_pages = match next_command {
            Some(Command::RotatePage { page, .. }) => vec![*page],
            Some(Command::RotatePages { pages, .. }) => pages.clone(),
            _ => Vec::new(),
        };

        let generation = session.content_checkpoints.generation();
        let stepped = step_session(session, undo);
        if session.content_checkpoints.generation() != generation {
            // The step crossed a checkpoint and swapped the base: every page's
            // parsed content names the one it left.
            crate::app::content_edit::checkpoint::forget_page_content(session);
            // The selected image or shape names the item as the base it left
            // held it.
            crate::app::content_edit::checkpoint::reselect_after_step(session, undo);
        }
        if is_content_edit {
            // A selected text block is a snapshot of the page content this
            // step has just changed under it, and so are a several-item
            // selection and the hover. Undoing a paste removes the very
            // items the paste selected: kept, their boxes stay on screen
            // over nothing.
            session.selected_text_block = None;
            session.content_selection = None;
            crate::app::content_edit::hover::forget(session);
            // A pasted image alone is held as the selected image, and its
            // synthetic id names a log entry: once that entry is undone, the
            // image is gone and so must its selection be.
            let entries = session
                .document_model
                .as_ref()
                .map_or(0, |document| document.pending_edits.entries().len());
            if session.selected_image.as_ref().is_some_and(|selected| {
                pdf_edit::pending_log_index(selected.item.id).is_some_and(|index| index >= entries)
            }) {
                session.selected_image = None;
            }
            crate::app::content_edit::follow_selection_after_step(session);
            groups::promote(session);
        }
        let Some(document) = session.document_model.as_ref() else {
            return;
        };
        match stepped {
            Some(surviving) => {
                session.selected_annotation = surviving;
                // The log is shared: an undo/redo step here may just as
                // easily have moved a form-field command (T-141) as an
                // annotation one, and `step_history` only ever resolves
                // `selected_annotation`. Without this, undoing an
                // `AddFormField` leaves `selected_form_field` pointing at an
                // id `document.form_fields` no longer holds — the style
                // inspector stays sensitive on a field that is gone, and the
                // next restyle attempt fails with "no longer exists" instead
                // of the inspector simply going blank. Same reasoning as
                // `step_history`'s own filter, just for the other selection.
                session.selected_form_field =
                    surviving_form_field(document, session.selected_form_field);
                session.edit_revision += 1;
                // Set here, content edit or not, rather than left to a
                // content command's refresh (`write::refresh_preview`), which
                // only re-asserts it when it succeeds: a step that has moved
                // the log has changed what Save would write whether or not
                // the preview caught up with it. Unsaved unless the step
                // walked the history back to where the file is — nothing left
                // to undo and no restored base — which is exactly when Save
                // goes grey (`save_state::differs_from_file`).
                session.unsaved_to_disk = crate::app::save_state::differs_from_file(session);
                // A comment pdfium draws needs the same full refresh a
                // content edit does, for the same reason: what changed is in
                // the page bitmap.
                Some((
                    is_content_edit || redraws_page,
                    is_page_structure_edit,
                    is_form_field_edit,
                    rotated_pages,
                ))
            }
            None => None,
        }
    };

    let Some((repaints_content, is_page_structure_edit, is_form_field_edit, rotated_pages)) =
        outcome
    else {
        return;
    };

    // Runs for both kinds and before the branch below: the log has already
    // moved, so Undo/Redo sensitivity is stale right now. A content edit's
    // refresh re-runs this once its reopen lands, but it may also fail — and
    // a failed refresh must not leave the toolbar describing a history that
    // no longer exists.
    update_annotation_controls(viewer);
    // The forms inspector's sensitivity and displayed style depend on
    // `selected_form_field`, which the step above may just have cleared —
    // see that assignment's own comment.
    crate::app::forms::update_forms_controls(viewer);
    // And the Edit card's image half, for exactly the reason stated above
    // the annotation call: its two buttons are gated on whether the selected
    // image already carries a queued edit (`content_edit::image_controls`),
    // and the step just taken may have been the one that queued or unqueued
    // it. The content-edit refresh below re-runs this when its reopen lands,
    // but only if it lands — and a failed refresh must not leave the card
    // refusing an image the log has just set free.
    crate::app::update_content_edit_controls(viewer);
    // `SetDocumentInfo` (T-176) is neither an annotation nor a form-field
    // command, so neither call above touches it — the log is shared, and an
    // undo/redo step here may just as easily have moved a metadata command.
    crate::app::metadata::refresh(viewer);
    selection::redraw(viewer);
    if is_page_structure_edit {
        crate::app::organize::refresh_if_visible(viewer);
    }
    // A content or form-field step can change what any page *looks* like
    // while the Organize grid holds cards it already rendered — this screen's
    // own header carries Undo/Redo. Its thumbnails are invalidated by the
    // refresh below, which says so with `PreviewChange::Content`, when the
    // reopen that shows the new pixels lands (`organize::refresh_after_reopen`).
    // A rotation changes only the pages it names, and the narrow answer is
    // the right one: those cards are pictures of an angle their pages no
    // longer have, every other card is still correct. They are marked here,
    // before the refresh starts, so that refresh counts the turn among the
    // ones its bytes hold (`organize::turns`).
    crate::app::organize::invalidate_turned_pages(viewer, &rotated_pages);

    // Only a full refresh shows the real result of undoing/redoing a content
    // edit (T-163, decision 6) or a form-field one — an annotation's overlay
    // already painted the truth in the `redraw` above without one, which is
    // exactly why an annotation is the one thing `pdf_save::save_preview`
    // leaves out.
    // A page-structure step needs one for the same reason a content edit
    // does, and a more pressing one: it has just reordered `Document.pages`
    // against a pdfium handle still holding the old order, so until the
    // reopen lands the canvas and the model disagree about which page is
    // which. The `refresh_if_visible` above keeps the grid honest in the
    // meantime — it renders against the handle as it still is.
    // A rotation needs one too, and only pdfium can give it: the angle lives
    // in the page's `/Rotate`, which nothing in this shell draws for itself.
    // Until the reopen lands, the canvas and every thumbnail show the page at
    // the angle the current bytes have it.
    if repaints_content || is_page_structure_edit || is_form_field_edit || !rotated_pages.is_empty()
    {
        // A step that only moved, added, dropped or turned pages leaves every
        // other page's pixels as they were — the turned ones were invalidated
        // above — so the Organize grid keeps its thumbnails across the reopen.
        let change = if repaints_content || is_form_field_edit {
            PreviewChange::Content
        } else {
            PreviewChange::PagesOnly
        };
        refresh_preview_with(
            viewer,
            tr(if undo {
                "annotate-undone"
            } else {
                "annotate-redone"
            }),
            change,
        );
    } else {
        viewer.info(&tr(if undo {
            "annotate-undone-pending"
        } else {
            "annotate-redone-pending"
        }));
    }
}

/// [`step_history`] for a whole session: through `pdf_save::checkpoint` when
/// the session has a backing, so an undo that empties the live queue steps
/// back across the in-memory base the core wrote it into, and a redo steps
/// forward again.
pub(crate) fn step_session(
    session: &mut DocumentSession,
    undo: bool,
) -> Option<Option<AnnotationId>> {
    let selected = session.selected_annotation;
    if session.save_backing.is_none() {
        return step_history(session.document_model.as_mut()?, selected, undo);
    }
    let watch = tracked::watch(session);
    let mut live = crate::app::content_edit::checkpoint::Live::of(session)?;
    let changed = if undo {
        pdf_save::checkpoint::undo(&mut live)
    } else {
        pdf_save::checkpoint::redo(&mut live)
    };
    watch.stepped(session, undo);
    let document = session.document_model.as_ref()?;
    changed.then(|| selected.filter(|id| document.annotations.get(*id).is_some()))
}

/// Replays one step of `document`'s edit history and reports the selection
/// that survives it.
///
/// `None` means the log had nothing to replay in that direction, and the
/// caller must leave the session alone — no revision bump, no repaint.
///
/// `Some(surviving)` carries the selection after the step, which is `None`
/// when the step took the selected annotation out of the document: a
/// selection that outlived its annotation would aim the next edit at an id
/// the document no longer holds.
///
/// Split out of [`history`] because everything above it is widget work and
/// everything here is not — this half is the part worth testing.
fn step_history(
    document: &mut Document,
    selected: Option<AnnotationId>,
    undo: bool,
) -> Option<Option<AnnotationId>> {
    // Moved out and put back for the same reason as `apply_command`: the log
    // lives inside the document that `undo`/`redo` need to borrow mutably.
    let mut log = std::mem::take(&mut document.pending_edits);
    let changed = if undo {
        log.undo(document)
    } else {
        log.redo(document)
    };
    document.pending_edits = log;
    changed.then(|| selected.filter(|id| document.annotations.get(*id).is_some()))
}

/// The form-field selection that survives an undo/redo step already applied
/// to `document` — the T-141 twin of `step_history`'s own annotation filter,
/// pulled out separately because the log is shared: whichever kind of
/// command the step actually replayed, both selections need re-checking
/// against the document it left behind, not just the one `step_history`
/// already knows about.
fn surviving_form_field(document: &Document, selected: Option<FormFieldId>) -> Option<FormFieldId> {
    selected.filter(|id| document.form_fields.get(*id).is_some())
}

/// Runs one annotation command against the open document, then reports the
/// outcome and repaints.
///
/// Every button shares this shape: refuse early when the document withholds
/// the permission, resolve the session, run the command, report. Keeping the
/// refusal in one place is what stops a future button from forgetting it.
pub(crate) fn command(
    viewer: &Viewer,
    operation: impl FnOnce(&mut DocumentSession) -> Result<String, String>,
) {
    command_if(viewer, |session| operation(session).map(Some));
}

/// [`command`] for an operation that may find nothing to change: `Ok(None)`
/// recorded nothing, so the document is not marked unsaved and nothing is
/// said. Answers whether the operation succeeded.
pub(crate) fn command_if(
    viewer: &Viewer,
    operation: impl FnOnce(&mut DocumentSession) -> Result<Option<String>, String>,
) -> bool {
    if let Some(refusal) = viewer.annotation_editing_refusal() {
        viewer.refuse(&refusal);
        return false;
    }
    let before = inspector::before_edit(viewer);
    // The borrow ends before the reporting below: both
    // `update_annotation_controls` and `redraw` borrow the state again.
    let (result, redraws_page) = {
        let mut state = viewer.state.borrow_mut();
        match state.session.as_mut() {
            Some(session) => {
                let depth = undo_depth(session);
                let result = operation(session);
                let redraws_page = session
                    .document_model
                    .as_ref()
                    .is_some_and(|document| recorded_page_render_change(document, depth));
                (result, redraws_page)
            }
            None => (Err(tr(NO_DOCUMENT)), false),
        }
    };
    let succeeded = result.is_ok();
    // An edit that leaves an annotation selected (markup on selected text,
    // a paste, a duplicate) made it to be seen: hidden annotations
    // (`annotation_visibility`) come back. Read before the reporting below,
    // which repaints.
    let selects = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .is_some_and(|session| session.selected_annotation.is_some());
    if succeeded && selects {
        crate::app::annotation_visibility::show(viewer);
    }
    let mut refresh = None;
    match result {
        Ok(None) => {}
        Ok(Some(message)) => {
            if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
                session.edit_revision += 1;
                // Annotation edits never go through `refresh_preview`'s
                // reopen, so this is the only place that marks them unsaved.
                session.unsaved_to_disk = true;
            }
            // The selected image or shape is still selected, and what the
            // Edit page and the rotation handle know of it was asked of the
            // document before this edit.
            inspector::after_edit(viewer, before);
            viewer.info(&message);
            refresh = redraws_page.then_some(message);
        }
        Err(error) => viewer.refuse(&error),
    }
    // Both outcomes, not just success: a rejected placement has already been
    // taken off the session, and its preview has to stop being painted.
    update_annotation_controls(viewer);
    selection::redraw(viewer);
    // The one annotation edit the overlay cannot show: a comment the file
    // carried is in pdfium's page bitmap, so taking it out (or putting it
    // back) leaves its icon on screen until the page is rendered again.
    if let Some(message) = refresh {
        refresh_preview_with(viewer, message, PreviewChange::Content);
    }
    succeeded
}

fn undo_depth(session: &DocumentSession) -> usize {
    session
        .document_model
        .as_ref()
        .map_or(0, |document| document.pending_edits.undo_depth())
}

/// Whether `command` is an annotation edit pdfium has to redraw the page
/// for: one that takes out or puts back a comment the file carried, which
/// the page render draws (`pdf_save::shows_in_session_preview`). Every other
/// annotation edit is the overlay's alone, and the other kinds of command
/// have refreshes of their own.
fn changes_page_render(command: &Command) -> bool {
    command.is_annotation_edit() && pdf_save::shows_in_session_preview(command)
}

/// Whether the log of `document`, `depth` steps deep before an operation,
/// has since recorded a command [`changes_page_render`].
fn recorded_page_render_change(document: &Document, depth: usize) -> bool {
    document.pending_edits.undo_depth() > depth
        && document
            .pending_edits
            .peek_undo()
            .is_some_and(changes_page_render)
}

/// The editable model for the open document.
///
/// Unreachable in practice — a session without a model reports
/// `AnnotationAccess::Unavailable`, which [`command`] refuses before it gets
/// here — but it reports the same message that refusal does, so the two can
/// never contradict each other if that ever stops being true.
pub(crate) fn model(session: &mut DocumentSession) -> Result<&mut Document, String> {
    session
        .document_model
        .as_mut()
        .ok_or_else(annotation_model_unavailable)
}

/// Records `command` in the document's own `EditLog`.
///
/// The log lives *inside* the document it mutates, so it is moved out for the
/// duration of the call and put back afterwards — `EditLog::apply` needs a
/// `&mut Document` that cannot also be borrowed through the log.
pub(super) fn apply_command(document: &mut Document, command: Command) {
    let mut log = std::mem::take(&mut document.pending_edits);
    log.apply(document, command);
    document.pending_edits = log;
}

/// Records a command the core built, once the file's certification has had
/// its say: `pdf_save::check_file_comment_edit` refuses one that changes,
/// removes or puts back a comment the opened file carries when the file is
/// certified against that. Asked of the built command, as the FFI's
/// `apply_edit` does — which comments an edit touches is only known then.
/// Nothing is recorded when it refuses.
pub(crate) fn record_checked(document: &mut Document, command: Command) -> Result<(), String> {
    pdf_save::check_file_comment_edit(document, &command).map_err(|refusal| match refusal {
        EditRefusal::CertifiedDocument => tr(COMMENT_CERTIFIED),
        other => other.to_string(),
    })?;
    apply_command(document, command);
    Ok(())
}

/// The words for a refusal the core gave while building a command: a
/// locked comment says `locked_key`, a vanished one `gone_key`, an
/// operation the core does not do to this annotation says so.
pub(crate) fn annotate_refusal(error: AnnotateError, locked_key: &str, gone_key: &str) -> String {
    match error {
        AnnotateError::Locked(_) => tr(locked_key),
        AnnotateError::AnnotationNotFound(_) => tr(gone_key),
        AnnotateError::UnsupportedOperation(_) => tr("annotate-unsupported"),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::annotations::test_support::{built, drag};
    use crate::app::state::Tool;
    use pdf_document::{Annotation, AnnotationId};

    /// A real built annotation, re-identified so a test can hold two.
    fn annotation(id: u64) -> Annotation {
        let mut annotation = built(&drag(Tool::Highlight, (10.0, 10.0), (60.0, 40.0)));
        annotation.id = AnnotationId(id);
        annotation
    }

    /// A document whose log already records adding `annotation` — seeded
    /// through `apply_command`, so the tests replay what the shell records.
    fn with_added(annotation: &Annotation) -> Document {
        let mut document = Document::blank();
        apply_command(&mut document, Command::AddAnnotation(annotation.clone()));
        document
    }

    #[test]
    fn undo_then_redo_round_trips_the_recorded_command() {
        let annotation = annotation(1);
        let mut document = with_added(&annotation);

        assert!(step_history(&mut document, None, true).is_some());
        assert!(document.annotations.is_empty());

        assert!(step_history(&mut document, None, false).is_some());
        assert_eq!(document.annotations.get(AnnotationId(1)), Some(&annotation));
    }

    #[test]
    fn undo_on_an_empty_log_reports_no_step() {
        let mut document = Document::blank();

        assert_eq!(step_history(&mut document, None, true), None);
    }

    #[test]
    fn redo_without_a_prior_undo_reports_no_step() {
        let mut document = with_added(&annotation(1));

        assert_eq!(step_history(&mut document, None, false), None);
    }

    /// The log lives inside the document it mutates and is moved out for the
    /// call — if it were not put back, the next step would find nothing.
    #[test]
    fn the_log_stays_on_the_document_across_a_step() {
        let mut document = with_added(&annotation(1));

        step_history(&mut document, None, true);

        assert!(document.pending_edits.can_redo());
        assert!(!document.pending_edits.can_undo());
    }

    #[test]
    fn undoing_an_add_drops_the_selection_it_pointed_at() {
        let annotation = annotation(1);
        let mut document = with_added(&annotation);

        let surviving = step_history(&mut document, Some(annotation.id), true);

        // A selection that outlived its annotation would let the next edit
        // target an id the document no longer holds.
        assert_eq!(surviving, Some(None));
    }

    #[test]
    fn redoing_a_removal_drops_the_selection_it_pointed_at() {
        let annotation = annotation(7);
        let mut document = Document::blank();
        document.annotations.insert(annotation.clone());
        apply_command(&mut document, Command::RemoveAnnotation(annotation.clone()));
        step_history(&mut document, None, true);

        let surviving = step_history(&mut document, Some(annotation.id), false);

        assert_eq!(surviving, Some(None));
    }

    #[test]
    fn undoing_a_removal_keeps_the_restored_selection() {
        let annotation = annotation(7);
        let mut document = Document::blank();
        document.annotations.insert(annotation.clone());
        apply_command(&mut document, Command::RemoveAnnotation(annotation.clone()));

        let surviving = step_history(&mut document, Some(annotation.id), true);

        assert_eq!(surviving, Some(Some(AnnotationId(7))));
        assert_eq!(document.annotations.get(AnnotationId(7)), Some(&annotation));
    }

    #[test]
    fn a_step_elsewhere_leaves_an_untouched_selection_alone() {
        let kept = annotation(1);
        let undone = annotation(2);
        let mut document = Document::blank();
        document.annotations.insert(kept.clone());
        apply_command(&mut document, Command::AddAnnotation(undone.clone()));

        let surviving = step_history(&mut document, Some(kept.id), true);

        assert_eq!(surviving, Some(Some(AnnotationId(1))));
    }

    #[test]
    fn a_step_with_no_selection_reports_none_surviving() {
        let mut document = with_added(&annotation(1));

        assert_eq!(step_history(&mut document, None, true), Some(None));
    }

    fn a_form_field(id: u64) -> pdf_document::FormField {
        pdf_document::FormField {
            id: FormFieldId(id),
            page: pdf_document::PageId(0),
            name: format!("Text_{id}"),
            rect: pdf_document::Rect {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 20.0,
            },
            style: pdf_document::TextStyle {
                font: pdf_document::FontFamily::Helvetica,
                size_pt: 12.0,
                color: pdf_document::Color { r: 0, g: 0, b: 0 },
            },
            value: pdf_document::FieldValue::Text(String::new()),
            kind: pdf_document::FormFieldKind::Text {
                multiline: false,
                max_len: None,
            },
            origin: pdf_document::FieldOrigin::New,
        }
    }

    #[test]
    fn a_field_still_in_the_document_survives() {
        let mut document = Document::blank();
        document.form_fields.insert(a_form_field(1));

        assert_eq!(
            surviving_form_field(&document, Some(FormFieldId(1))),
            Some(FormFieldId(1))
        );
    }

    /// The bug this function exists to fix: undoing the `AddFormField` that
    /// created the selected field must drop the selection along with it, the
    /// same way `step_history` already does for an annotation — otherwise
    /// the style inspector stays sensitive on a field the document no longer
    /// holds.
    #[test]
    fn a_field_removed_by_the_step_no_longer_survives() {
        let document = Document::blank();

        assert_eq!(surviving_form_field(&document, Some(FormFieldId(1))), None);
    }

    #[test]
    fn no_selection_survives_as_no_selection() {
        let document = Document::blank();

        assert_eq!(surviving_form_field(&document, None), None);
    }
}

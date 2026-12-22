//! Operations on the annotation that is already selected: the toolbar's
//! fixed-step Nudge and Grow, Delete, and stepping the selection itself.

use pdf_annotate::AnnotationChange;
use pdf_document::{Annotation, AnnotationId, AnnotationKind, Document, Rect};
use pdf_render::PageRotation;

use crate::app::duplicate::step_in_pdf;
use crate::app::i18n::{tr, tr_args};
use crate::app::nudge::{touches_page, OFF_PAGE};
use crate::app::selection;
use crate::app::state::Viewer;

use super::command::{annotate_refusal, command, command_if, model, record_checked};
use super::duplicate::page_frame;
use super::geometry::bounds;
use super::toolbar::update_annotation_controls;
use super::SELECTION_GONE;

/// Fallback rect for the one operation that can still need one without a
/// pointer behind it — see [`edit_resize`].
const DEFAULT_RECT: Rect = Rect {
    x: 72.0,
    y: 72.0,
    width: 144.0,
    height: 36.0,
};
/// How far the Nudge button shifts the selected annotation, in PDF points.
const NUDGE_PT: f64 = 12.0;
/// How much the Grow button enlarges the selected annotation.
const RESIZE_FACTOR: f64 = 1.25;

const SELECT_FIRST: &str = "annotate-select-first";
const COMMENT_LOCKED: &str = "annotate-comment-locked";
pub(super) const COMMENT_LOCKED_CHANGE: &str = "annotate-comment-locked-change";

fn edit(viewer: &Viewer, change: impl FnOnce(&Annotation) -> AnnotationChange) {
    command_if(viewer, |session| {
        let id = session
            .selected_annotation
            .ok_or_else(|| tr(SELECT_FIRST))?;
        let document = model(session)?;
        let depth = document.pending_edits.undo_depth();
        edit_checked(document, id, change)?;
        Ok((document.pending_edits.undo_depth() > depth).then(|| tr("annotate-edited")))
    });
}

/// Changes annotation `id` the way the core says to, as one undo step:
/// `pdf_annotate::change_annotation` refuses a locked comment (its `Locked`
/// flag forbids moving and resizing it), then the file's certification has
/// its say ([`record_checked`]). Nothing is recorded when either refuses.
fn edit_checked(
    document: &mut Document,
    id: AnnotationId,
    change: impl FnOnce(&Annotation) -> AnnotationChange,
) -> Result<(), String> {
    let change = change(
        document
            .annotations
            .get(id)
            .ok_or_else(|| tr(SELECTION_GONE))?,
    );
    let built = pdf_annotate::change_annotation(&document.annotations, id, change)
        .map_err(|error| annotate_refusal(error, COMMENT_LOCKED_CHANGE, SELECTION_GONE))?;
    match built {
        Some(built) => record_checked(document, built),
        None => Ok(()),
    }
}

fn nudge(_: &Annotation) -> AnnotationChange {
    AnnotationChange::Move {
        dx: NUDGE_PT,
        dy: NUDGE_PT,
    }
}

fn grow(annotation: &Annotation) -> AnnotationChange {
    AnnotationChange::Resize(resize_rect(annotation).unwrap_or(DEFAULT_RECT))
}

pub(super) fn edit_move(viewer: &Viewer) {
    edit(viewer, nudge);
}

pub(super) fn edit_resize(viewer: &Viewer) {
    edit(viewer, grow);
}

/// Moves the selected annotation by `step` points, right and down **as the
/// page is drawn** — the arrow keys (#898). Returns whether an annotation was
/// selected, so the key is spent on it (a refusal included) rather than
/// scrolling.
///
/// The move is the core's (`pdf_annotate::change_annotation`), as a drag's
/// and the Nudge button's are, so a locked comment and a certified file
/// refuse it the same way, and each press is one undo step. A press that
/// would leave the annotation entirely off its page is refused instead.
pub(crate) fn nudge_selection(viewer: &Viewer, step: (f64, f64)) -> bool {
    let found = {
        let Ok(state) = viewer.state.try_borrow() else {
            return false;
        };
        state.session.as_ref().and_then(|session| {
            let id = session.selected_annotation?;
            let annotation = session.document_model.as_ref()?.annotations.get(id)?;
            Some((bounds(annotation), page_frame(session, annotation.page)))
        })
    };
    let Some((rect, frame)) = found else {
        return false;
    };
    let rotation = frame.map_or(PageRotation::None, |(rotation, _)| rotation);
    let (dx, dy) = step_in_pdf(rotation, step);
    let leaves_page = rect
        .zip(frame.map(|(_, visible)| visible))
        .is_some_and(|(rect, visible)| {
            let moved = Rect {
                x: rect.x + dx,
                y: rect.y + dy,
                ..rect
            };
            !touches_page(moved, visible)
        });
    if leaves_page {
        viewer.refuse(&tr(OFF_PAGE));
        return true;
    }
    command_if(viewer, |session| {
        let id = session
            .selected_annotation
            .ok_or_else(|| tr(SELECT_FIRST))?;
        let document = model(session)?;
        let depth = document.pending_edits.undo_depth();
        edit_checked(document, id, |_| AnnotationChange::Move { dx, dy })?;
        Ok((document.pending_edits.undo_depth() > depth).then(|| tr("annotate-moved")))
    });
    true
}

pub(super) fn delete(viewer: &Viewer) {
    command(viewer, |session| {
        let id = session
            .selected_annotation
            .ok_or_else(|| tr(SELECT_FIRST))?;
        delete_checked(model(session)?, id)?;
        session.selected_annotation = None;
        Ok(tr("annotate-deleted"))
    });
}

/// Removes annotation `id` from `document` the way the core says to, as one
/// undo step — never a `RemoveAnnotation` built here.
///
/// `pdf_annotate::remove_annotation` refuses a locked comment and takes a
/// comment's replies and review states with it; then the file's
/// certification has its say ([`record_checked`]). The same order as the
/// FFI's `apply_edit`: which comments a removal touches is only known once
/// the thread is built. Nothing is recorded when either refuses.
fn delete_checked(document: &mut Document, id: AnnotationId) -> Result<(), String> {
    let removal = pdf_annotate::remove_annotation(&document.annotations, id)
        .map_err(|error| annotate_refusal(error, COMMENT_LOCKED, SELECTION_GONE))?;
    record_checked(document, removal)
}

/// Steps the selection one annotation backwards through the set, wrapping.
///
/// Not routed through `command`: changing which annotation is selected is
/// not an edit, records nothing in the `EditLog`, and so is not something the
/// document's annotate permission has any say over.
pub(super) fn select_previous(viewer: &Viewer) {
    let selected = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        let Some(document) = session.document_model.as_ref() else {
            return;
        };
        let ids: Vec<_> = document
            .annotations
            .iter()
            .map(|annotation| annotation.id)
            .collect();
        let Some(selected) = session
            .selected_annotation
            .and_then(|id| previous_annotation_id(&ids, id))
        else {
            return;
        };
        session.selected_annotation = Some(selected);
        selected
    };
    viewer.info(&tr_args("annotate-selected", &[("id", selected.0.into())]));
    update_annotation_controls(viewer);
    selection::redraw(viewer);
}

fn previous_annotation_id(ids: &[AnnotationId], selected: AnnotationId) -> Option<AnnotationId> {
    let index = ids.iter().position(|candidate| *candidate == selected)?;
    Some(ids[(index + ids.len() - 1) % ids.len()])
}

/// The grown rect for a resize, or `None` for a kind that has no rect to grow
/// (`Ink` is a polyline — `pdf-annotate` rejects resizing it).
fn resize_rect(annotation: &Annotation) -> Option<Rect> {
    let rect = match &annotation.kind {
        AnnotationKind::Highlight { rect, .. }
        | AnnotationKind::Underline { rect, .. }
        | AnnotationKind::Strikeout { rect, .. }
        | AnnotationKind::Shape { rect, .. }
        | AnnotationKind::TextNote { rect, .. }
        | AnnotationKind::FreeText { rect, .. }
        | AnnotationKind::Stamp { rect, .. } => rect,
        _ => return None,
    };
    Some(Rect {
        x: rect.x,
        y: rect.y,
        width: rect.width * RESIZE_FACTOR,
        height: rect.height * RESIZE_FACTOR,
    })
}

pub(super) fn supports_resize(annotation: &Annotation) -> bool {
    resize_rect(annotation).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::annotations::command::COMMENT_CERTIFIED;
    use crate::app::annotations::style::supports_restyle;
    use crate::app::annotations::test_support::{built, drag};
    use crate::app::state::Tool;
    use pdf_document::Command;

    #[test]
    fn nudging_a_locked_comment_is_refused_and_records_nothing() {
        let mut locked = note(1);
        locked.kind.comment_meta_mut().expect("a note").locked = true;
        let mut document = document_with([locked.clone()]);

        let refusal = edit_checked(&mut document, AnnotationId(1), nudge).expect_err("refused");

        assert_eq!(refusal, tr(COMMENT_LOCKED_CHANGE));
        assert_eq!(document.annotations.get(AnnotationId(1)), Some(&locked));
        assert_eq!(document.pending_edits.undo_depth(), 0);
    }

    #[test]
    fn a_certified_document_refuses_growing_a_comment_the_file_carries() {
        let lifted = note(1);
        let mut document = document_with([lifted.clone(), note(2)]);
        carried(&mut document, lifted.clone());
        document.file_annotations.set_certified_unchangeable(true);

        let refusal = edit_checked(&mut document, AnnotationId(1), grow).expect_err("refused");

        assert_eq!(refusal, tr(COMMENT_CERTIFIED));
        assert_eq!(document.annotations.get(AnnotationId(1)), Some(&lifted));
        edit_checked(&mut document, AnnotationId(2), nudge).expect("own note moved");
        assert_eq!(document.pending_edits.undo_depth(), 1);
    }

    #[test]
    fn a_nudge_is_one_undo_step() {
        let mut document = document_with([note(1)]);
        let before = document.annotations.get(AnnotationId(1)).cloned();

        edit_checked(&mut document, AnnotationId(1), nudge).expect("moved");
        assert_ne!(document.annotations.get(AnnotationId(1)).cloned(), before);

        undo(&mut document);
        assert_eq!(document.annotations.get(AnnotationId(1)).cloned(), before);
    }

    #[test]
    fn an_edit_is_reversible_through_its_inverse() {
        let before = built(&drag(Tool::Highlight, (100.0, 100.0), (200.0, 160.0)));
        let mut after = before.clone();
        pdf_annotate::move_annotation(&mut after, NUDGE_PT, NUDGE_PT).expect("move");

        let inverse = Command::ReplaceAnnotation {
            before: before.clone(),
            after: after.clone(),
        }
        .inverse();

        // The inverse must restore the *original* value, not merely be another
        // ReplaceAnnotation: an inverse that forgot to swap would still match
        // the variant.
        assert_eq!(
            inverse,
            Command::ReplaceAnnotation {
                before: after,
                after: before,
            }
        );
    }

    #[test]
    fn resize_remains_rejected_for_ink() {
        let mut annotation = built(&drag(Tool::Ink, (10.0, 10.0), (100.0, 100.0)));

        assert!(pdf_annotate::resize_annotation(&mut annotation, DEFAULT_RECT).is_err());
    }

    #[test]
    fn resize_grows_the_annotation_without_moving_its_origin() {
        let mut annotation = built(&drag(Tool::Shape, (100.0, 100.0), (200.0, 160.0)));
        pdf_annotate::move_annotation(&mut annotation, 20.0, 30.0).expect("move");

        let rect = resize_rect(&annotation).expect("shape has a rect");

        assert_eq!((rect.x, rect.y), (120.0, 130.0));
        assert_eq!(
            (rect.width, rect.height),
            (100.0 * RESIZE_FACTOR, 60.0 * RESIZE_FACTOR)
        );
    }

    #[test]
    fn only_supported_operations_are_enabled_for_each_annotation_kind() {
        let ink = built(&drag(Tool::Ink, (10.0, 10.0), (100.0, 100.0)));
        let note = built(&drag(Tool::TextNote, (10.0, 10.0), (100.0, 100.0)));

        assert!(!supports_resize(&ink));
        assert!(supports_restyle(&ink));
        assert!(supports_resize(&note));
        assert!(!supports_restyle(&note));
    }

    #[test]
    fn a_text_box_can_be_grown_like_any_other_rect_kind() {
        let text_box = pdf_annotate::free_text(
            AnnotationId(1),
            pdf_document::PageId(0),
            Rect {
                x: 100.0,
                y: 100.0,
                width: 200.0,
                height: 50.0,
            },
            "Hello",
        )
        .expect("valid text box");

        let rect = resize_rect(&text_box).expect("a text box has a rect");

        assert_eq!(
            (rect.width, rect.height),
            (200.0 * RESIZE_FACTOR, 50.0 * RESIZE_FACTOR)
        );
        assert!(supports_resize(&text_box));
    }

    fn note(id: u64) -> Annotation {
        pdf_annotate::text_note(
            AnnotationId(id),
            pdf_document::PageId(0),
            DEFAULT_RECT,
            "note",
        )
    }

    fn child(id: u64, parent: u64, kind: fn(AnnotationId) -> AnnotationKind) -> Annotation {
        Annotation {
            id: AnnotationId(id),
            page: pdf_document::PageId(0),
            kind: kind(AnnotationId(parent)),
        }
    }

    fn reply(parent: AnnotationId) -> AnnotationKind {
        AnnotationKind::Reply {
            parent,
            contents: "reply".to_string(),
            meta: pdf_document::CommentMeta::default(),
        }
    }

    fn resolved(parent: AnnotationId) -> AnnotationKind {
        AnnotationKind::ReviewState {
            parent,
            status: pdf_document::ReviewStatus::Completed,
            meta: pdf_document::CommentMeta::default(),
        }
    }

    fn document_with(annotations: impl IntoIterator<Item = Annotation>) -> Document {
        let mut document = Document::blank();
        for annotation in annotations {
            document.annotations.insert(annotation);
        }
        document
    }

    /// Marks `lifted` as a comment the opened file carried.
    fn carried(document: &mut Document, lifted: Annotation) {
        document
            .file_annotations
            .insert(pdf_document::FileAnnotation {
                object: pdf_document::FileObjectId {
                    number: 7,
                    generation: 0,
                },
                subtype: "Text".to_string(),
                lifted,
                date: None,
            });
    }

    fn ids(document: &Document) -> Vec<u64> {
        document.annotations.iter().map(|a| a.id.0).collect()
    }

    fn undo(document: &mut Document) {
        let mut log = std::mem::take(&mut document.pending_edits);
        assert!(log.undo(document), "one undo step");
        document.pending_edits = log;
    }

    #[test]
    fn deleting_an_ordinary_annotation_removes_it_as_one_undoable_step() {
        let highlight = built(&drag(Tool::Highlight, (100.0, 100.0), (200.0, 160.0)));
        let id = highlight.id;
        let mut document = document_with([highlight]);

        delete_checked(&mut document, id).expect("deleted");
        assert!(document.annotations.get(id).is_none());

        undo(&mut document);
        assert!(document.annotations.get(id).is_some());
    }

    #[test]
    fn deleting_a_locked_comment_is_refused_and_leaves_it_in_place() {
        let mut locked = note(1);
        locked.kind.comment_meta_mut().expect("a note").locked = true;
        let mut document = document_with([locked]);

        let refusal = delete_checked(&mut document, AnnotationId(1)).expect_err("refused");

        assert_eq!(refusal, tr(COMMENT_LOCKED));
        assert_eq!(ids(&document), [1]);
        assert_eq!(document.pending_edits.undo_depth(), 0);
    }

    #[test]
    fn deleting_a_thread_root_takes_its_replies_and_one_undo_restores_them_in_order() {
        let mut document = document_with([
            note(1),
            child(2, 1, reply),
            note(3),
            child(4, 1, resolved),
            child(5, 1, reply),
        ]);

        delete_checked(&mut document, AnnotationId(1)).expect("deleted");
        assert_eq!(ids(&document), [3]);

        undo(&mut document);
        assert_eq!(ids(&document), [1, 2, 3, 4, 5]);
    }

    #[test]
    fn a_certified_document_refuses_deleting_a_comment_the_file_carries() {
        let lifted = note(1);
        let mut document = document_with([lifted.clone(), note(2)]);
        carried(&mut document, lifted);
        document.file_annotations.set_certified_unchangeable(true);

        let refusal = delete_checked(&mut document, AnnotationId(1)).expect_err("refused");

        assert_eq!(refusal, tr(COMMENT_CERTIFIED));
        assert_eq!(ids(&document), [1, 2]);
        // The session's own comment is not the certification's business.
        delete_checked(&mut document, AnnotationId(2)).expect("own comment deleted");
        assert_eq!(ids(&document), [1]);
    }

    #[test]
    fn deleting_an_annotation_that_is_gone_reports_the_selection_gone() {
        let mut document = document_with([]);

        let refusal = delete_checked(&mut document, AnnotationId(9)).expect_err("refused");

        assert_eq!(refusal, tr(SELECTION_GONE));
    }

    #[test]
    fn previous_annotation_selection_wraps_to_an_earlier_annotation() {
        let ids = [AnnotationId(1), AnnotationId(2), AnnotationId(3)];

        assert_eq!(
            previous_annotation_id(&ids, AnnotationId(1)),
            Some(AnnotationId(3))
        );
        assert_eq!(
            previous_annotation_id(&ids, AnnotationId(3)),
            Some(AnnotationId(2))
        );
        assert_eq!(previous_annotation_id(&ids, AnnotationId(9)), None);
    }
}

//! A new family or size for the selected text box, in a box that holds it.
//!
//! The core says whether the text fits and how far the box has to grow
//! (`pdf_annotate::restyle_free_text`). What is said here is how far it may:
//! never off the page.

use pdf_annotate::AnnotateError;
use pdf_document::{Annotation, AnnotationKind, TextStyle};

use crate::app::i18n::tr;
use crate::app::state::{DocumentSession, Viewer};

use super::super::command::{annotate_refusal, command_if, model, record_checked};
use super::super::edit::COMMENT_LOCKED_CHANGE;
use super::super::SELECTION_GONE;

/// Restyles the selected text box as `change` says: one undo step, the box's
/// growth included, or a refusal that changes nothing.
pub(super) fn restyle(viewer: &Viewer, change: impl FnOnce(&mut TextStyle)) {
    command_if(viewer, |session| {
        let Some(mut after) = selected(session) else {
            return Err(tr(SELECTION_GONE));
        };
        let AnnotationKind::FreeText { rect, style, .. } = &after.kind else {
            return Err(tr(SELECTION_GONE));
        };
        // The page's lower edge is y = 0 here, as it is for every annotation:
        // see `geometry::clamped_to_page` and `pdf_render::place_rect`.
        let room = rect.y;
        let mut style = *style;
        change(&mut style);
        pdf_annotate::restyle_free_text(&mut after, style, room).map_err(|error| match error {
            AnnotateError::InvalidRect => tr("annotate-appearance-text-no-room"),
            other => annotate_refusal(other, COMMENT_LOCKED_CHANGE, SELECTION_GONE),
        })?;
        let document = model(session)?;
        let Some(built) = pdf_annotate::replace_annotation(&document.annotations, after)
            .map_err(|error| annotate_refusal(error, COMMENT_LOCKED_CHANGE, SELECTION_GONE))?
        else {
            return Ok(None);
        };
        record_checked(document, built)?;
        Ok(Some(tr("annotate-restyled")))
    });
}

fn selected(session: &DocumentSession) -> Option<Annotation> {
    let id = session.selected_annotation?;
    session
        .document_model
        .as_ref()?
        .annotations
        .get(id)
        .cloned()
}

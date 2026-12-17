//! A typed box, recorded through the door a drag release of the same kind
//! goes through — the same command, the same refusals, the same undo step.

use pdf_document::Rect;

use super::{Kind, Target};
use crate::app::content_edit::{image, multi, path, text};
use crate::app::state::{AnnotationDragMode, Corner, Viewer};

/// Moves or resizes the selection `target` describes to the PDF-space `to`.
pub(super) fn apply(viewer: &Viewer, target: Target, to: Rect) {
    let from = target.rect;
    if to == from {
        return;
    }
    let mode = if (to.width, to.height) == (from.width, from.height) {
        AnnotationDragMode::Move
    } else {
        // Which corner a drag would have held does not matter here: the
        // command carries the whole new box.
        AnnotationDragMode::Resize(Corner::BottomRight)
    };
    match target.kind {
        Kind::Image => {
            let item = selected_image(viewer, target.page_index);
            if let Some(item) = item {
                image::commit(viewer, item, mode, to);
            }
        }
        Kind::Shape => {
            let item = viewer
                .state
                .borrow()
                .session
                .as_ref()
                .and_then(|session| session.selected_path.as_ref())
                .filter(|selected| selected.page_index == target.page_index)
                .map(|selected| selected.item.clone());
            if let Some(item) = item {
                path::commit(viewer, item, mode, to);
            }
        }
        Kind::Text => {
            let block = viewer
                .state
                .borrow()
                .session
                .as_ref()
                .and_then(|session| session.selected_text_block.as_ref())
                .filter(|selected| selected.page_index == target.page_index)
                .map(|selected| (selected.run.clone(), selected.block.clone()));
            if let Some((run, block)) = block {
                text::commit_move(viewer, target.page_index, run, block, to);
            }
        }
        Kind::Group => {
            multi::commit_move(viewer, target.page_index, to.x - from.x, to.y - from.y);
        }
        Kind::Editing => {}
    }
}

fn selected_image(viewer: &Viewer, page_index: usize) -> Option<pdf_document::ImageItem> {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.selected_image.as_ref())
        .filter(|selected| selected.page_index == page_index)
        .map(|selected| selected.item.clone())
}

//! Multi-item selections through the FFI (B25 P3, T-208): what a marquee or
//! SHIFT+click gathers on one page — text runs, images, vector paths —
//! moved or removed as one undo step.
//!
//! The batches are built by `pdf_edit::selection`; they are recorded through
//! the same gate and fold as a text block (`text_blocks::apply_batch_edit`),
//! so a selection dragged twice before a save is still one undo step.

use pdf_edit::Selection;

use pdf_save::PastedMembers;

use crate::content_clipboard::{move_pending_paste, pasted_members};
use crate::document::{DocumentHandle, DocumentState};
use crate::error::FfiError;
use crate::text_blocks::apply_batch_edit;
use crate::types::{FfiContentImageItem, FfiContentPathItem, FfiContentTextRun, FfiRect};

/// The members of a selection, each exactly as `read_page_content` and
/// `read_page_paths` read it. A text block is sent as its runs.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct FfiContentSelection {
    pub runs: Vec<FfiContentTextRun>,
    pub images: Vec<FfiContentImageItem>,
    pub paths: Vec<FfiContentPathItem>,
}

/// Moves every member of `selection` by `(dx, dy)` points, as one undo step.
///
/// A selection that is exactly what a pending paste added (T-209) moves the
/// paste itself, so pasting and then nudging into place stays one step.
#[uniffi::export]
pub fn move_content_selection(
    handle: &DocumentHandle,
    selection: FfiContentSelection,
    dx: f64,
    dy: f64,
) -> Result<(), FfiError> {
    if !dx.is_finite() || !dy.is_finite() {
        return Err(unsupported("Selection offsets must be finite."));
    }
    {
        let mut state = handle.lock();
        if let PastedMembers::Whole(index) = pasted_members(&state, &selection)? {
            return move_pending_paste(&mut state, index, dx, dy);
        }
    }
    apply_selection_edit(handle, selection, |selection| {
        pdf_edit::move_selection(selection, dx, dy)
    })
}

/// Gives every member of `selection` its own box in `boxes` — runs first, then
/// images, then paths — as one undo step: what aligning a selection does. An
/// image or a path whose box changes size is resized; a text run only moves.
#[uniffi::export]
pub fn place_content_selection(
    handle: &DocumentHandle,
    selection: FfiContentSelection,
    boxes: Vec<FfiRect>,
) -> Result<(), FfiError> {
    let members = selection.runs.len() + selection.images.len() + selection.paths.len();
    if boxes.len() != members {
        return Err(unsupported("Every member of the selection needs a box."));
    }
    let finite = |rect: &FfiRect| {
        [rect.x, rect.y, rect.width, rect.height]
            .iter()
            .all(|side| side.is_finite())
    };
    if !boxes.iter().all(finite) {
        return Err(unsupported("Selection boxes must be finite."));
    }
    apply_selection_edit(handle, selection, |selection| {
        let mut placed = selection.clone();
        let runs = placed.runs.iter_mut().map(|run| &mut run.bbox);
        let images = placed.images.iter_mut().map(|image| &mut image.bbox);
        let paths = placed.paths.iter_mut().map(|path| &mut path.bbox);
        for (bbox, to) in runs.chain(images).chain(paths).zip(boxes) {
            *bbox = to.into();
        }
        pdf_edit::place_selection(selection, &placed)
    })
}

/// Removes every member of `selection`, as one undo step.
///
/// Pasted content that is not saved yet is removed through a checkpoint,
/// which writes the paste into the base first. Where the session may not
/// take one it is refused: the paste is taken back with undo, and a removal
/// of it would have nothing in the file to resolve.
#[uniffi::export]
pub fn remove_content_selection(
    handle: &DocumentHandle,
    selection: FfiContentSelection,
) -> Result<(), FfiError> {
    {
        let state = handle.lock();
        if let PastedMembers::Whole(_) = pasted_members(&state, &selection)? {
            if !state.may_checkpoint() {
                return Err(pdf_save::paste_not_deletable().into());
            }
        }
    }
    apply_selection_edit(handle, selection, pdf_edit::remove_selection)
}

fn apply_selection_edit(
    handle: &DocumentHandle,
    selection: FfiContentSelection,
    build: impl FnOnce(&Selection) -> Option<pdf_document::Command>,
) -> Result<(), FfiError> {
    apply_batch_edit(handle, |state| {
        let selection = core_selection(state, selection)?;
        build(&selection).ok_or_else(|| unsupported("The selection is empty."))
    })
}

/// `selection` as the core names it, refused when it spans pages.
pub(crate) fn core_selection(
    state: &DocumentState,
    selection: FfiContentSelection,
) -> Result<Selection, FfiError> {
    let selection = Selection {
        runs: collect(selection.runs, |run| state.text_run(run))?,
        images: collect(selection.images, |image| state.image_item(image))?,
        paths: collect(selection.paths, |path| state.path_item(path))?,
    };
    if !selection.is_on_one_page() {
        return Err(unsupported("A selection edits one page at a time."));
    }
    Ok(selection)
}

fn collect<T, U>(
    items: Vec<T>,
    convert: impl Fn(T) -> Result<U, FfiError>,
) -> Result<Vec<U>, FfiError> {
    items.into_iter().map(convert).collect()
}

fn unsupported(detail: &str) -> FfiError {
    FfiError::UnsupportedOperation {
        detail: detail.to_string(),
    }
}

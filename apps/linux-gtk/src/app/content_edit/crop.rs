//! Cropping the selected image in Edit PDF (#963): part of it hidden, none of
//! it taken out of the file.
//!
//! The core does the work (`pdf_edit::crop_image`, replayed at save time like
//! every content edit). It is one queued `Command::CropImage` for each
//! change, so one undo step, and it says what is hidden of the whole picture:
//! the last one stands, and none at all gives the picture back. The picture
//! keeps its id and stays selected; its box is what is left to see.
//!
//! The panel's card (`inspector::crop`) asks for it, and says there that what
//! is hidden stays in the file: this is no way to black something out.

use pdf_document::{Command, ImageCrop, ImageItem};
use pdf_edit::{CropRefusal, ImageFrame};

use crate::app::i18n::tr;
use crate::app::selection;
use crate::app::state::{DocumentSession, Viewer};
use crate::app::update_content_edit_controls;
use crate::app::write::refresh_preview;

use super::{command, image, offers};

const DONE: &str = "crop-done";
const RESET_DONE: &str = "crop-reset-done";

/// How the whole of `image` lies on its page and what is hidden of it, or
/// `None` where that cannot be read.
pub(super) fn image_frame(session: &DocumentSession, image: &ImageItem) -> Option<ImageFrame> {
    offers::with_page_sources(session, |document, base, sources| {
        pdf_save::image_frames_of(document, image.page, base, sources).ok()
    })??
    .remove(&image.id)
}

/// What `refusal` is in the reader's words.
pub(super) fn reason(refusal: CropRefusal) -> String {
    tr(reason_key(refusal))
}

fn reason_key(refusal: CropRefusal) -> &'static str {
    match refusal {
        CropRefusal::Inline => "crop-inline",
        CropRefusal::InForm => "crop-in-form",
        CropRefusal::OutOfRange => "crop-too-much",
        CropRefusal::Collapses | CropRefusal::Unmeasured => "crop-unmeasured",
    }
}

/// Hides `crop` of the selected image as one undo step, or says why not. Does
/// nothing outside content-edit mode or without exactly one image selected.
pub(crate) fn crop(viewer: &Viewer, crop: ImageCrop) {
    if !super::mode_is_active(viewer) {
        return;
    }
    let refusal = viewer.content_edit_refusal();
    let result = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        let Some(item) = the_image(session) else {
            return;
        };
        match refusal {
            Some(refusal) => Err(refusal),
            None => queue(session, item, crop),
        }
    };
    match result {
        Ok(()) => refresh_preview(viewer, tr(if crop.is_none() { RESET_DONE } else { DONE })),
        Err(reason) => viewer.refuse(&reason),
    }
    update_content_edit_controls(viewer);
    selection::redraw(viewer);
}

/// The selected image, when it is all there is selected.
fn the_image(session: &DocumentSession) -> Option<ImageItem> {
    if session.content_editor.is_some() || session.content_selection.is_some() {
        return None;
    }
    let selected = session.selected_image.as_ref()?;
    Some(selected.item.clone())
}

fn queue(session: &mut DocumentSession, item: ImageItem, crop: ImageCrop) -> Result<(), String> {
    // A lock is refused by the recording itself.
    command::record_crop(session, Command::CropImage { item, crop }).map_err(|failure| {
        match failure {
            Ok(refusal) => reason(refusal),
            Err(message) => message,
        }
    })?;
    image::reread_selected(session);
    Ok(())
}

/// Every message this module may say.
#[cfg(test)]
pub(super) fn message_keys() -> Vec<&'static str> {
    let refusals = [
        CropRefusal::Inline,
        CropRefusal::InForm,
        CropRefusal::OutOfRange,
        CropRefusal::Collapses,
        CropRefusal::Unmeasured,
    ];
    let mut keys: Vec<_> = refusals.map(reason_key).to_vec();
    keys.extend([DONE, RESET_DONE]);
    keys
}

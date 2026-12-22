//! The image entries of the selection's menu (issue #924): Replace image…
//! and Extract image…, offered when the selection is one image.
//!
//! Replace image… is the inspector card's Replace button — same
//! enablement (`ImageControls`), same refusals before the picker, same one
//! undo step. Extract image… is [`super::image_extract`].
//!
//! Not here yet, each waiting on its own item of the roadmap (#762) rather
//! than shown dead: Rotate (Images › Free rotation — no core command turns
//! an image placement) and Crop (Images › Non-destructive crop).

use crate::app::context_menu::Entry;
use crate::app::i18n::tr;
use crate::app::state::Viewer;

use super::{image, image_controls, image_extract, locks, panel, ImageControls};

pub(super) const REPLACE: &str = "edit-menu-replace-image";
pub(super) const EXTRACT: &str = "edit-menu-extract-image";

/// The image section, as things stand. `on_it` wraps each entry's action so
/// it runs only on the selection the menu was opened over.
pub(super) fn entries(
    viewer: &Viewer,
    on_it: impl Fn(Box<dyn Fn(&Viewer)>) -> Box<dyn Fn()>,
) -> Vec<Entry> {
    let replace_refusal = viewer.content_edit_refusal().or_else(|| {
        match image_controls(viewer.state.borrow().session.as_ref()) {
            ImageControls::Ready => None,
            ImageControls::PendingEdit => Some(tr(panel::IMAGE_PENDING_EDIT)),
            ImageControls::Locked => Some(tr(locks::LOCKED)),
            ImageControls::Nothing => Some(tr(panel::NO_IMAGE_SELECTED)),
        }
    });
    let replace = Entry::new(
        tr(REPLACE),
        on_it(Box::new(|viewer| {
            if let Some(window) = viewer.window() {
                image::replace_selected(&window, viewer);
            }
        })),
    )
    .refused(replace_refusal);
    let extract = Entry::new(
        tr(EXTRACT),
        on_it(Box::new(|viewer| {
            if let Some(window) = viewer.window() {
                image_extract::extract_selected(&window, viewer);
            }
        })),
    )
    .refused(image_extract::extractable(viewer).err());
    vec![replace, extract]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::i18n::{has_message, Language};

    #[test]
    fn every_image_entry_and_reason_exists_in_both_languages() {
        for key in [
            REPLACE,
            EXTRACT,
            "edit-menu-extract-image-unsaved",
            "edit-menu-extract-image-inline",
            "edit-menu-extract-image-unsupported",
            "edit-menu-extract-image-not-found",
            "edit-extract-image-title",
            "edit-extract-image-accept",
            "edit-extract-image-filter-png",
            "edit-extract-image-filter-jpeg",
            "edit-extract-image-file-name",
            "edit-extract-image-did",
            "edit-extract-image-failed",
        ] {
            for language in [Language::English, Language::Spanish] {
                assert!(has_message(language, key), "{key} in {language:?}");
            }
        }
    }
}

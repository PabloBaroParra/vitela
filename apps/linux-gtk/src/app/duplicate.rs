//! Ctrl+D: one key, two selections (issues #849, #851).
//!
//! In content-edit mode the key duplicates the page content selected there —
//! a text block, an image, a shape or several items
//! (`content_edit::duplicate`). Everywhere else it duplicates the selected
//! annotation (`annotations::duplicate`). One window action carries the
//! accelerator and routes by the mode, so the key is never bound twice.
//!
//! Both copies land the same [`DUPLICATE_STEP_PT`] to the right of and below
//! the original **as the page is drawn** ([`step_in_pdf`]), are kept on the
//! page, are one undo step, and become the selection, so repeats cascade.

use gtk::prelude::*;
use pdf_render::PageRotation;

use crate::app::state::Viewer;

/// How far a copy lands from its original, right and down as the page is
/// drawn, in PDF points.
pub(crate) const DUPLICATE_STEP_PT: f64 = 10.0;

/// A step of `(right, down)` as the page is drawn, in the unrotated PDF
/// space annotations and page content live in: the inverse of
/// `pdf_render::place_point` for a difference, where the origin's offsets
/// cancel out.
pub(crate) fn step_in_pdf(rotation: PageRotation, (right, down): (f64, f64)) -> (f64, f64) {
    match rotation {
        PageRotation::None => (right, -down),
        PageRotation::Clockwise90 => (down, right),
        PageRotation::Clockwise180 => (-right, down),
        PageRotation::Clockwise270 => (-down, -right),
    }
}

/// Whether Ctrl+D has something to act on in the current mode: the content
/// selection in content-edit mode, the selected annotation otherwise. The
/// two never both enable it, so the key always means one thing.
pub(crate) fn enabled(
    content_edit_mode: bool,
    annotation_selected: bool,
    content_duplicable: bool,
) -> bool {
    if content_edit_mode {
        content_duplicable
    } else {
        annotation_selected
    }
}

/// Wires Ctrl+D to duplicating the current selection.
///
/// A window action with an accelerator, gated the way Delete's is
/// (`annotations::connect_delete_shortcut`): its enabled state is kept by
/// `annotations::update_annotation_controls`, off while a text field has the
/// focus, so the key is never taken from someone typing.
pub(crate) fn connect_shortcut(
    application: &gtk::Application,
    window: &gtk::ApplicationWindow,
    viewer: &Viewer,
) {
    let action = &viewer.annotation_buttons.duplicate_action;
    action.set_enabled(false);
    action.connect_activate({
        let viewer = viewer.clone();
        move |_, _| duplicate(&viewer)
    });
    window.add_action(action);
    crate::app::shortcuts::DUPLICATE.install(application);
}

/// Duplicates whatever the current mode has selected.
pub(crate) fn duplicate(viewer: &Viewer) {
    if crate::app::content_edit::mode_is_active(viewer) {
        crate::app::content_edit::duplicate::duplicate(viewer);
    } else {
        crate::app::annotations::duplicate(viewer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_render::{point_to_pdf, PagePlacement};

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} vs {b}");
    }

    /// The step matches what the canvas's own pointer transform makes of a
    /// move right and down, on every turn.
    #[test]
    fn the_step_is_right_and_down_as_drawn_on_every_turn() {
        for rotation in [
            PageRotation::None,
            PageRotation::Clockwise90,
            PageRotation::Clockwise180,
            PageRotation::Clockwise270,
        ] {
            let quarter = matches!(
                rotation,
                PageRotation::Clockwise90 | PageRotation::Clockwise270
            );
            let (width, height) = if quarter {
                (842.0, 595.0)
            } else {
                (595.0, 842.0)
            };
            let page = PagePlacement {
                width_pt: width,
                height_pt: height,
                rotation,
                scale: 1.0,
                origin_x_pt: 0.0,
                origin_y_pt: 0.0,
            };
            let from = point_to_pdf(100.0, 100.0, page);
            let to = point_to_pdf(110.0, 120.0, page);
            let expected = (f64::from(to.0 - from.0), f64::from(to.1 - from.1));
            let step = step_in_pdf(rotation, (10.0, 20.0));
            close(step.0, expected.0);
            close(step.1, expected.1);
        }
    }

    #[test]
    fn the_mode_decides_which_selection_enables_the_key() {
        assert!(enabled(false, true, false));
        assert!(!enabled(false, false, true));
        assert!(enabled(true, false, true));
        assert!(!enabled(true, true, false));
    }
}

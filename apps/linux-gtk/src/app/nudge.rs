//! The arrow keys move the selection (#898): one point a press, ten with
//! Shift, in the direction the reader sees on the page.
//!
//! What moves is what a drag moves in the current mode — the Edit PDF
//! selection (`content_edit::inspector::nudge`), the selected form field
//! while "Edit forms" is on (`forms::nudge`), and otherwise the selected
//! annotation (`annotations::nudge`). Each press goes through the door a drag
//! release of the same kind goes through, so it is refused where a drag is
//! refused and is the same undo step a drag is.
//!
//! Who gets the key is `canvas_keys`'s decision: it asks here first, and only
//! while the canvas has the focus (or nothing does). With nothing movable
//! selected the arrows go on scrolling the canvas.

use gtk::gdk;
use pdf_document::Rect;
use pdf_render::VisibleBounds;

use crate::app::state::Viewer;

/// How far one arrow press moves the selection, in PDF points.
pub(crate) const NUDGE_PT: f64 = 1.0;
/// How far one Shift+arrow press moves it.
pub(crate) const NUDGE_FAR_PT: f64 = 10.0;

/// The status line's word for a press that would leave the page.
pub(crate) const OFF_PAGE: &str = "nudge-off-page";

/// The step `key` with `modifiers` held makes, as `(right, down)` on the
/// displayed page, or `None` when it is not a nudge key. Caps Lock and Num
/// Lock do not count; any other modifier but Shift makes it another key.
pub(crate) fn step_for(key: gdk::Key, modifiers: gdk::ModifierType) -> Option<(f64, f64)> {
    let held = modifiers
        & (gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::SHIFT_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SUPER_MASK
            | gdk::ModifierType::META_MASK
            | gdk::ModifierType::HYPER_MASK);
    let distance = if held.is_empty() {
        NUDGE_PT
    } else if held == gdk::ModifierType::SHIFT_MASK {
        NUDGE_FAR_PT
    } else {
        return None;
    };
    let (right, down) = match key {
        gdk::Key::Left | gdk::Key::KP_Left => (-1.0, 0.0),
        gdk::Key::Right | gdk::Key::KP_Right => (1.0, 0.0),
        gdk::Key::Up | gdk::Key::KP_Up => (0.0, -1.0),
        gdk::Key::Down | gdk::Key::KP_Down => (0.0, 1.0),
        _ => return None,
    };
    Some((right * distance, down * distance))
}

/// Whether the PDF-space `rect` still touches the `visible` page — the rule a typed X or Y keeps
/// (`content_edit::inspector::frame::accepts`), so no key can push a
/// selection where no pointer can reach it again. The page's turn does not
/// matter: touching is the same in either frame.
pub(crate) fn touches_page(rect: Rect, visible: VisibleBounds) -> bool {
    rect.x <= visible.right
        && rect.x + rect.width >= visible.left
        && rect.y <= visible.top
        && rect.y + rect.height >= visible.bottom
}

/// Whether a pointer gesture is in flight. A key press then would record a
/// move the release records again from a stale origin, so the key is left
/// alone.
fn dragging(viewer: &Viewer) -> bool {
    let Ok(state) = viewer.state.try_borrow() else {
        return true;
    };
    state.session.as_ref().is_some_and(|session| {
        session.annotation_drag.is_some()
            || session.form_field_drag.is_some()
            || session.image_drag.is_some()
            || session.path_drag.is_some()
            || session.rotation_drag.is_some()
            || session.text_drag.is_some()
    })
}

/// Moves the current mode's selection by `step` (right, down as drawn).
/// Returns whether there was a selection to move — a refusal included, so
/// the key is spent on it rather than scrolling; `false` leaves the key to
/// the canvas.
pub(crate) fn nudge(viewer: &Viewer, step: (f64, f64)) -> bool {
    if dragging(viewer) {
        return false;
    }
    if crate::app::content_edit::mode_is_active(viewer) {
        crate::app::content_edit::inspector::nudge::nudge(viewer, step)
    } else if crate::app::forms::mode_is_active(viewer) {
        crate::app::forms::nudge(viewer, step)
    } else {
        crate::app::annotations::nudge(viewer, step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_render::PagePlacement;

    const NONE: gdk::ModifierType = gdk::ModifierType::empty();
    const SHIFT: gdk::ModifierType = gdk::ModifierType::SHIFT_MASK;

    #[test]
    fn an_arrow_steps_one_point_and_shift_ten_on_screen() {
        assert_eq!(step_for(gdk::Key::Right, NONE), Some((1.0, 0.0)));
        assert_eq!(step_for(gdk::Key::Left, NONE), Some((-1.0, 0.0)));
        assert_eq!(step_for(gdk::Key::Up, NONE), Some((0.0, -1.0)));
        assert_eq!(step_for(gdk::Key::Down, NONE), Some((0.0, 1.0)));
        assert_eq!(step_for(gdk::Key::Right, SHIFT), Some((10.0, 0.0)));
        assert_eq!(step_for(gdk::Key::Up, SHIFT), Some((0.0, -10.0)));
        assert_eq!(step_for(gdk::Key::KP_Down, SHIFT), Some((0.0, 10.0)));
        assert_eq!(step_for(gdk::Key::KP_Left, NONE), Some((-1.0, 0.0)));
    }

    #[test]
    fn other_modifiers_and_other_keys_are_not_nudges() {
        for modifiers in [
            gdk::ModifierType::CONTROL_MASK,
            gdk::ModifierType::ALT_MASK,
            gdk::ModifierType::SUPER_MASK,
            gdk::ModifierType::CONTROL_MASK | SHIFT,
        ] {
            assert_eq!(step_for(gdk::Key::Right, modifiers), None, "{modifiers:?}");
        }
        for key in [gdk::Key::Page_Down, gdk::Key::Home, gdk::Key::a] {
            assert_eq!(step_for(key, NONE), None, "{key:?}");
        }
        let locks = gdk::ModifierType::LOCK_MASK;
        assert_eq!(step_for(gdk::Key::Down, locks), Some((0.0, 1.0)));
    }

    #[test]
    fn a_box_touching_any_edge_is_still_on_the_page() {
        let page = PagePlacement::upright(595.0, 842.0, 1.0).visible();
        let rect = |x, y| Rect {
            x,
            y,
            width: 50.0,
            height: 20.0,
        };
        assert!(touches_page(rect(100.0, 100.0), page));
        assert!(touches_page(rect(-50.0, 0.0), page));
        assert!(touches_page(rect(595.0, 842.0), page));
        assert!(!touches_page(rect(-50.5, 0.0), page));
        assert!(!touches_page(rect(595.5, 0.0), page));
        assert!(!touches_page(rect(0.0, -20.5), page));
        assert!(!touches_page(rect(0.0, 842.5), page));

        let moved = PagePlacement {
            origin_x_pt: 100.0,
            origin_y_pt: -30.0,
            ..PagePlacement::upright(595.0, 842.0, 1.0)
        }
        .visible();
        assert!(touches_page(rect(50.0, -50.0), moved));
        assert!(!touches_page(rect(49.5, 0.0), moved));
        assert!(!touches_page(rect(100.0, -50.5), moved));
        assert!(touches_page(rect(695.0, 812.0), moved));
        assert!(!touches_page(rect(100.0, 812.5), moved));
    }
}

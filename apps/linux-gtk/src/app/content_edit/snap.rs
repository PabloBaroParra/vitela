//! Adjust the pointer once so the preview and the recorded move use the
//! same translation, regardless of where inside the object the press landed.

use pdf_document::Rect;
use pdf_render::{point_to_pdf, PagePlacement};

use crate::app::state::{AnnotationDragMode, DocumentSession, SelectionGesture, Viewer};

type Point = (f64, f64);

fn moving(session: &DocumentSession) -> Option<(usize, Point, Rect)> {
    if let Some(drag) = &session.image_drag {
        return matches!(drag.mode, AnnotationDragMode::Move).then_some((
            drag.page_index,
            drag.origin,
            drag.item.bbox,
        ));
    }
    if let Some(drag) = &session.path_drag {
        return matches!(drag.mode, AnnotationDragMode::Move).then_some((
            drag.page_index,
            drag.origin,
            drag.item.bbox,
        ));
    }
    if let Some(gesture) = &session.selection_gesture {
        let SelectionGesture::Move {
            page_index, origin, ..
        } = gesture
        else {
            return None;
        };
        let bounds = super::multi::union(&session.content_selection.as_ref()?.members)?;
        return Some((*page_index, *origin, bounds));
    }
    let drag = session.text_drag.as_ref()?;
    Some((drag.page_index, drag.origin, drag.run.bbox))
}

pub(super) fn move_pointer(viewer: &Viewer, point: Point) -> Option<Point> {
    let step = viewer.page_grid.snap_interval()?;
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let (index, press, bounds) = moving(session)?;
    let page = session.pages.get(index)?.placement();
    let delta = (point.0 - press.0, point.1 - press.1);
    if delta.0.abs().max(delta.1.abs()) * page.scale < super::CLICK_EPSILON_PX {
        return Some(press);
    }
    let (dx, dy) = translation(page, bounds, delta, step);
    Some((press.0 + dx, press.1 + dy))
}

fn translation(page: PagePlacement, bounds: Rect, delta: Point, step: f64) -> Point {
    // The displayed top-left is a PDF corner. On each axis it is either
    // zero or the far edge. A quarter turn swaps axes, but both use the same step.
    let (x, y) = point_to_pdf(0.0, 0.0, page);
    let (width, height) = page.unrotated();
    let axis = |origin: f32, start: f64, size: f64, travel: f64, extent: f64| {
        let sign = if origin == 0.0 { 1.0 } else { -1.0 };
        let near = if origin == 0.0 {
            start
        } else {
            extent - start - size
        };
        let target = near + sign * travel;
        let mut snapped = (target / step).round() * step;
        // Never push an otherwise fully visible object past the page edge.
        if (0.0..=extent - size).contains(&target) {
            snapped = snapped.min(((extent - size) / step).floor() * step);
        }
        sign * (snapped - near)
    };
    (
        axis(x, bounds.x, bounds.width, delta.0, width),
        axis(y, bounds.y, bounds.height, delta.1, height),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::content_edit::{begin_drag, extend_drag, test_support::Fixture, text};
    use crate::app::rulers::POINTS_PER_MM;
    use gtk::prelude::*;
    use pdf_render::{place_point, PageRotation};

    #[test]
    fn displayed_corner_lands_on_grid_at_every_rotation_and_zoom() {
        let bounds = Rect {
            x: 21.0,
            y: 33.0,
            width: 43.0,
            height: 17.0,
        };
        for rotation in [
            PageRotation::None,
            PageRotation::Clockwise90,
            PageRotation::Clockwise180,
            PageRotation::Clockwise270,
        ] {
            for scale in [0.5, 3.0] {
                let page = PagePlacement {
                    rotation,
                    ..PagePlacement::upright(257.0, 405.0, scale)
                };
                let (dx, dy) = translation(page, bounds, (13.0, 18.0), 10.0);
                let a = place_point((bounds.x + dx, bounds.y + dy), page);
                let b = place_point(
                    (bounds.x + bounds.width + dx, bounds.y + bounds.height + dy),
                    page,
                );
                for edge in [a.0.min(b.0), a.1.min(b.1)] {
                    assert_eq!(edge % (10.0 * scale), 0.0);
                }
                assert!((dx - 13.0).abs() <= 5.0 && (dy - 18.0).abs() <= 5.0);
            }
        }
    }

    #[gtk::test]
    fn gtk_ui_text_drag_snaps_only_when_enabled_and_grid_visible() {
        let fixture = Fixture::new(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        let grid = &viewer.page_grid;
        let press = Fixture::middle(&fixture.runs[0]);
        let to = (press.0 + 31.0, press.1 - 22.0);
        assert!(begin_drag(viewer, 0, press, 8.0, false));
        let drag_at = |point| {
            assert!(extend_drag(viewer, point));
            let state = viewer.state.borrow();
            let drag = state.session.as_ref().unwrap().text_drag.as_ref().unwrap();
            (drag.current, text::dragged_origin(drag))
        };
        grid.show.set_active(true);
        assert_eq!(drag_at(to).0, to);
        grid.spacing.set_value(7.0);
        grid.snap.set_active(true);
        assert_eq!(drag_at((press.0 + 0.1, press.1)).0, press);
        let (_, moved) = drag_at(to);
        for edge in [moved.x, moved.y] {
            let units = edge / (7.0 * POINTS_PER_MM);
            assert!((units - units.round()).abs() < 1e-8);
        }
        grid.show.set_active(false);
        assert_eq!(drag_at(to).0, to);
    }
}

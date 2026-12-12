//! Adjust the pointer once so the preview and the recorded edit agree.

use pdf_document::Rect;
use pdf_render::{point_to_pdf, PagePlacement};

use crate::app::state::{AnnotationDragMode, DocumentSession, SelectionGesture, Viewer};

type Point = (f64, f64);

fn target(session: &DocumentSession) -> Option<(usize, Point, Rect)> {
    // A move aligns the whole box. A resize follows the pointer directly,
    // so align just that point and let the existing geometry hold the anchor.
    let handle = |index, press: Point, bounds, mode| {
        let target = match mode {
            AnnotationDragMode::Move => bounds,
            AnnotationDragMode::Resize(_) => Rect {
                x: press.0,
                y: press.1,
                width: 0.0,
                height: 0.0,
            },
        };
        Some((index, press, target))
    };
    if let Some(drag) = &session.image_drag {
        return handle(drag.page_index, drag.origin, drag.item.bbox, drag.mode);
    }
    if let Some(drag) = &session.path_drag {
        return handle(drag.page_index, drag.origin, drag.item.bbox, drag.mode);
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

pub(super) fn drag_pointer(viewer: &Viewer, point: Point) -> Option<Point> {
    let step = viewer.page_grid.snap_interval()?;
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let (index, press, bounds) = target(session)?;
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

    #[gtk::test]
    fn gtk_ui_resize_snaps_the_handle_and_preserves_the_opposite_corner() {
        use crate::app::content_edit::geometry;
        use crate::app::state::{Corner, ImageDrag};

        let fixture = Fixture::image_page();
        let viewer = fixture.viewer();
        let item = crate::app::test_fixtures::shown_images(
            viewer.state.borrow().session.as_ref().unwrap(),
        )
        .remove(0);
        let bounds = item.bbox;
        let press = (
            bounds.x + bounds.width - 1.0,
            bounds.y + bounds.height - 1.0,
        );
        let page = {
            let mut state = viewer.state.borrow_mut();
            let session = state.session.as_mut().unwrap();
            session.image_drag = Some(ImageDrag {
                page_index: 0,
                item,
                mode: AnnotationDragMode::Resize(Corner::TopRight),
                origin: press,
                current: press,
            });
            session.pages[0].placement()
        };
        let resize = |point| {
            assert!(extend_drag(viewer, point));
            let state = viewer.state.borrow();
            let drag = state.session.as_ref().unwrap().image_drag.as_ref().unwrap();
            geometry::dragged_rect(bounds, drag).unwrap()
        };
        let to = (press.0 + 34.0, press.1 + 27.0);
        viewer.page_grid.show.set_active(true);
        let free = resize(to);
        assert_eq!((free.x + free.width, free.y + free.height), to);
        viewer.page_grid.snap.set_active(true);
        assert_eq!(resize(press), bounds);
        let snapped = resize(to);
        assert_eq!((snapped.x, snapped.y), (bounds.x, bounds.y));
        let corner = place_point(
            (snapped.x + snapped.width, snapped.y + snapped.height),
            page,
        );
        let pointer = place_point(to, page);
        let step = 10.0 * POINTS_PER_MM * page.scale;
        for (edge, raw) in [(corner.0, pointer.0), (corner.1, pointer.1)] {
            assert!((edge - (raw / step).round() * step).abs() < 1e-8);
        }
    }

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

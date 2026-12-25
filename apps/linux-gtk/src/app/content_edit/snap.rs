//! Adjust the pointer once so the preview and the recorded edit agree.

use crate::app::guides;
use crate::app::page_grid::{
    add_guides, nearest, translation, EdgeGuide, EdgeMatch, SNAP_REACH_PX,
};
use gtk::prelude::*;
use pdf_document::{PageContent, Rect};

use super::{geometry, multi};
use crate::app::state::{AnnotationDragMode, DocumentSession, Viewer};

type Point = (f64, f64);

pub(super) fn target(
    session: &DocumentSession,
) -> Option<(usize, Point, Rect, AnnotationDragMode)> {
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
        Some((index, press, target, mode))
    };
    if let Some(drag) = &session.image_drag {
        return handle(drag.page_index, drag.origin, drag.item.bbox, drag.mode);
    }
    if let Some(drag) = &session.path_drag {
        return handle(drag.page_index, drag.origin, drag.item.bbox, drag.mode);
    }
    if session.selection_gesture.is_some() {
        let moving = multi::moving(session)?;
        let bounds = multi::union(moving.members)?;
        return Some((
            moving.page_index,
            moving.origin,
            bounds,
            AnnotationDragMode::Move,
        ));
    }
    let drag = session.text_drag.as_ref()?;
    Some((
        drag.page_index,
        drag.origin,
        drag.run.bbox,
        AnnotationDragMode::Move,
    ))
}

pub(super) fn drag_pointer(viewer: &Viewer, point: Point, shift: bool) -> Option<Point> {
    viewer.page_grid.guide.replace(None);
    let step = viewer.page_grid.snap_interval();
    let edges = viewer.page_grid.edges.is_active();
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let (index, press, bounds, mode) = target(session)?;
    let guides = guides::snap_lines(viewer, session, index);
    let constrain = shift && mode == AnnotationDragMode::Move;
    if !constrain && step.is_none() && !edges && guides.is_none() {
        return None;
    }
    let page = session.pages.get(index)?.placement();
    let delta = (point.0 - press.0, point.1 - press.1);
    if delta.0.abs().max(delta.1.abs()) * page.scale < super::CLICK_EPSILON_PX {
        return Some(press);
    }
    // Choose from raw travel, before a nearby grid line can change the
    // dominant axis. A locked coordinate must not acquire an edge guide.
    let lock_x = constrain && delta.0.abs() < delta.1.abs();
    let lock_y = constrain && !lock_x;
    let (mut dx, mut dy) = step.map_or(delta, |step| translation(page, bounds, delta, step));
    if lock_x {
        dx = 0.0;
    }
    if lock_y {
        dy = 0.0;
    }
    let tolerance = SNAP_REACH_PX / page.scale;
    let mut matched = [None, None];
    if edges {
        if let Some(content) = session.pages.get(index)?.content.as_ref() {
            matched = edge_matches(session, content, tolerance, bounds, delta);
        }
    }
    if let Some(lines) = &guides {
        add_guides(&mut matched, lines, bounds, delta, tolerance);
    }
    let [x, y] = matched;
    // An image resized in proportion takes its size from one side. Decided
    // by the raw travel as well, and only that side meets a line.
    let proportional = session
        .image_drag
        .as_ref()
        .filter(|drag| drag.oblique)
        .and_then(|drag| match drag.mode {
            AnnotationDragMode::Resize(corner) => {
                let bbox = drag.item.bbox;
                Some((bbox, corner, geometry::width_leads(bbox, corner, point)))
            }
            AnnotationDragMode::Move => None,
        });
    let width_leads = proportional.map(|(_, _, width)| width);
    let x = x.filter(|_| !lock_x && width_leads != Some(false));
    let y = y.filter(|_| !lock_y && width_leads != Some(true));
    dx = x.map_or(dx, |matched| delta.0 + matched.correction);
    dy = y.map_or(dy, |matched| delta.1 + matched.correction);
    let mut pointer = (press.0 + dx, press.1 + dy);
    if let Some((bbox, corner, width)) = proportional {
        pointer = geometry::led_by(bbox, corner, pointer, width);
    }
    if x.is_some() || y.is_some() {
        viewer.page_grid.guide.replace(Some(EdgeGuide {
            page_index: index,
            pointer,
            x: x.map(|matched| matched.edge),
            y: y.map(|matched| matched.edge),
        }));
    }
    Some(pointer)
}

/// Find the closest edge on each PDF axis, independently of grid snapping.
/// A quarter-turned page swaps displayed axes, but both still have `page.scale`
/// pixels per PDF point, so `tolerance` is in PDF points.
fn edge_matches(
    session: &DocumentSession,
    content: &PageContent,
    tolerance: f64,
    bounds: Rect,
    delta: Point,
) -> [Option<EdgeMatch>; 2] {
    let mut x = None;
    let mut y = None;
    let mut consider = |other: Rect| {
        for (best, start, size, travel, edge, extent) in [
            (
                &mut x,
                bounds.x,
                bounds.width,
                delta.0,
                other.x,
                other.width,
            ),
            (
                &mut y,
                bounds.y,
                bounds.height,
                delta.1,
                other.y,
                other.height,
            ),
        ] {
            for moving in [start + travel, start + size + travel] {
                for fixed in [edge, edge + extent] {
                    nearest(best, &[moving], fixed, tolerance);
                }
            }
        }
    };
    for_each_other_box(session, content, &mut consider);
    [x, y]
}

/// Page-content boxes except the members carried by the current gesture.
/// IDs are scoped by kind: an image and a run may share a numeric ID.
pub(super) fn for_each_other_box(
    session: &DocumentSession,
    content: &PageContent,
    visit: &mut impl FnMut(Rect),
) {
    let selection = multi::moving(session).map(|moving| moving.members);
    let excluded_run = session.text_drag.as_ref();
    let excluded_image = session.image_drag.as_ref();
    let excluded_path = session.path_drag.as_ref();
    for run in &content.text_runs {
        if excluded_run.is_some_and(|drag| {
            drag.run.id == run.id || drag.block.iter().any(|member| member.id == run.id)
        }) || selection.is_some_and(|members| members.runs.iter().any(|item| item.id == run.id))
        {
            continue;
        }
        visit(run.bbox);
    }
    for image in &content.images {
        if excluded_image.is_some_and(|drag| drag.item.id == image.id)
            || selection
                .is_some_and(|members| members.images.iter().any(|item| item.id == image.id))
        {
            continue;
        }
        visit(image.bbox);
    }
    for path in &content.paths {
        if excluded_path.is_some_and(|drag| drag.item.id == path.id)
            || selection.is_some_and(|members| members.paths.iter().any(|item| item.id == path.id))
        {
            continue;
        }
        visit(path.bbox);
    }
}

#[cfg(test)]
fn edge_translation(
    session: &DocumentSession,
    content: &PageContent,
    page: pdf_render::PagePlacement,
    bounds: Rect,
    delta: Point,
) -> (Option<f64>, Option<f64>) {
    let [x, y] = edge_matches(session, content, SNAP_REACH_PX / page.scale, bounds, delta);
    (
        x.map(|match_| delta.0 + match_.correction),
        y.map(|match_| delta.1 + match_.correction),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::content_edit::{begin_drag, extend_drag, test_support::Fixture, text};
    use crate::app::rulers::POINTS_PER_MM;
    use pdf_render::{place_point, PagePlacement, PageRotation};

    #[gtk::test]
    fn gtk_ui_resize_snaps_the_handle_and_preserves_the_opposite_corner() {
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
                oblique: false,
            });
            session.pages[0].placement()
        };
        let resize = |point| {
            assert!(extend_drag(viewer, point, true));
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

    /// A picture kept in proportion is as large as the side pulled further
    /// makes it. Only that side can land on a line, and it does; a line
    /// near the other one would be shown for nothing.
    #[gtk::test]
    fn gtk_ui_an_oblique_resize_snaps_the_side_that_sets_its_size() {
        use crate::app::state::{Corner, ImageDrag};

        let fixture = Fixture::image_page();
        let viewer = fixture.viewer();
        let item = crate::app::test_fixtures::shown_images(
            viewer.state.borrow().session.as_ref().unwrap(),
        )
        .remove(0);
        let bounds = item.bbox;
        let corner = (bounds.x + bounds.width, bounds.y + bounds.height);
        // An edge to land on 40 points past the corner along each axis.
        {
            let mut state = viewer.state.borrow_mut();
            let session = state.session.as_mut().unwrap();
            let content = session.pages[0].content.as_mut().unwrap();
            content.text_runs.clear();
            content.paths.clear();
            content.images.truncate(1);
            let mut neighbor = item.clone();
            neighbor.id = pdf_document::ContentItemId(987);
            neighbor.bbox = Rect {
                x: corner.0 + 40.0,
                y: corner.1 + 40.0,
                width: 500.0,
                height: 500.0,
            };
            content.images.push(neighbor);
            session.image_drag = Some(ImageDrag {
                page_index: 0,
                item,
                mode: AnnotationDragMode::Resize(Corner::TopRight),
                origin: corner,
                current: corner,
                oblique: true,
            });
        }
        viewer.page_grid.edges.set_active(true);
        let resize = |by: (f64, f64)| {
            assert!(extend_drag(
                viewer,
                (corner.0 + by.0, corner.1 + by.1),
                false
            ));
            let state = viewer.state.borrow();
            let drag = state.session.as_ref().unwrap().image_drag.as_ref().unwrap();
            let to = geometry::dragged_rect(bounds, drag).unwrap();
            assert!((to.width / to.height - bounds.width / bounds.height).abs() < 1e-9);
            let guide = *viewer.page_grid.guide.borrow();
            (to, guide.map(|guide| (guide.x, guide.y)))
        };
        // As far as the other side goes at the same size.
        let up = 40.0 * bounds.height / bounds.width;
        let across = 40.0 * bounds.width / bounds.height;

        let (to, guide) = resize((41.0, up - 1.0));
        assert_eq!(guide, Some((Some(corner.0 + 40.0), None)));
        assert!((to.x + to.width - corner.0 - 40.0).abs() < 1e-9);
        // Pulled back onto the line, the width would no longer lead by
        // itself.
        let (to, guide) = resize((41.0, up * 1.02));
        assert_eq!(guide, Some((Some(corner.0 + 40.0), None)));
        assert!((to.x + to.width - corner.0 - 40.0).abs() < 1e-9);

        let (to, guide) = resize((across - 9.0, 41.0));
        assert_eq!(guide, Some((None, Some(corner.1 + 40.0))));
        assert!((to.y + to.height - corner.1 - 40.0).abs() < 1e-9);

        // Near the line only with the side that does not count.
        let (to, guide) = resize((across + 60.0, 41.0));
        assert_eq!(guide, None);
        assert!((to.x + to.width - corner.0 - across - 60.0).abs() < 1e-9);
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
                    origin_x_pt: -37.0,
                    origin_y_pt: 9.0,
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
            assert!(extend_drag(viewer, point, false));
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

    #[gtk::test]
    fn gtk_ui_edge_snap_excludes_dragged_run_and_overrides_grid_per_axis() {
        let fixture = Fixture::new(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        let press = Fixture::middle(&fixture.runs[0]);
        assert!(begin_drag(viewer, 0, press, 8.0, false));
        let (bounds, page) = {
            let mut state = viewer.state.borrow_mut();
            let session = state.session.as_mut().unwrap();
            let bounds = session.text_drag.as_ref().unwrap().run.bbox;
            let content = session.pages[0].content.as_mut().unwrap();
            content.text_runs.truncate(1);
            let mut neighbor = content.text_runs[0].clone();
            neighbor.id = pdf_document::ContentItemId(987);
            neighbor.bbox = Rect {
                x: bounds.x + 113.0,
                y: bounds.y + 104.0,
                width: 20.0,
                height: 12.0,
            };
            content.text_runs.push(neighbor);
            (bounds, session.pages[0].placement())
        };
        let grid = &viewer.page_grid;
        grid.show.set_active(true);
        grid.snap.set_active(true);
        grid.edges.set_active(true);
        let delta = (116.0, 27.0);
        let to = (press.0 + delta.0, press.1 + delta.1);
        assert!(extend_drag(viewer, to, false));
        let actual = viewer
            .state
            .borrow()
            .session
            .as_ref()
            .unwrap()
            .text_drag
            .as_ref()
            .unwrap()
            .current;
        let grid_delta = translation(page, bounds, delta, grid.snap_interval().unwrap());
        assert!((actual.0 - press.0 - 113.0).abs() < 1e-8);
        assert!((actual.1 - press.1 - grid_delta.1).abs() < 1e-8);
        let guide = grid.guide.borrow().expect("edge match has a guide");
        assert_eq!(guide.pointer, actual);
        assert_eq!(guide.x, Some(bounds.x + 113.0));
        assert_eq!(guide.y, None);
        let mut surface = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 900, 900)
            .expect("surface");
        {
            let context = gtk::cairo::Context::new(&surface).expect("context");
            let state = viewer.state.borrow();
            grid.draw_guide(&context, state.session.as_ref().unwrap(), 0, page);
        }
        let guide_start = place_point((bounds.x + 113.0, 0.0), page);
        let guide_end = place_point((bounds.x + 113.0, page.visible().top), page);
        assert!((guide_start.1 - guide_end.1).abs() < 1e-8);
        let row = guide_start.1.round() as usize;
        let stride = surface.stride() as usize;
        let painted = surface.data().unwrap();
        assert!(
            (row - 1..=row + 1).any(|y| painted[y * stride..(y + 1) * stride]
                .iter()
                .any(|byte| *byte != 0)),
            "a rotated page paints a horizontal matching guide"
        );
        assert!(painted[(row + 30) * stride..(row + 31) * stride]
            .iter()
            .all(|byte| *byte == 0));
        drop(painted);
        let diagonal = (to.0, press.1 + 105.);
        assert_eq!(
            drag_pointer(viewer, diagonal, true),
            Some((press.0 + 113., press.1))
        );
        let locked = grid.guide.borrow().unwrap();
        assert_eq!(locked.x, guide.x);
        assert_eq!(locked.y, None);
        assert_eq!(locked.pointer, (press.0 + 113., press.1));
        grid.snap.set_active(false);
        assert_eq!(
            drag_pointer(viewer, to, false),
            Some((press.0 + 113.0, to.1))
        );
        grid.edges.set_active(false);
        assert_eq!(drag_pointer(viewer, to, false), None);
        assert!(grid.guide.borrow().is_none());
        grid.edges.set_active(true);
        grid.guide.replace(Some(guide));
        {
            let mut state = viewer.state.borrow_mut();
            state.session.as_mut().unwrap().text_drag = None;
        }
        let mut cleared =
            gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 900, 900).unwrap();
        {
            let context = gtk::cairo::Context::new(&cleared).unwrap();
            let state = viewer.state.borrow();
            grid.draw_guide(&context, state.session.as_ref().unwrap(), 0, page);
        }
        assert!(cleared.data().unwrap().iter().all(|pixel| *pixel == 0));
    }

    #[gtk::test]
    fn gtk_ui_text_move_snaps_to_a_ruler_guide_only_while_rulers_show() {
        use crate::app::guides::{self, Axis, Guide};

        let fixture = Fixture::new(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        let press = Fixture::middle(&fixture.runs[0]);
        assert!(begin_drag(viewer, 0, press, 8.0, false));
        let bounds = {
            let state = viewer.state.borrow();
            state
                .session
                .as_ref()
                .unwrap()
                .text_drag
                .as_ref()
                .unwrap()
                .run
                .bbox
        };
        // A quarter turn draws PDF y across the page: a vertical guide fixes it.
        let guide = Guide {
            page_index: 0,
            axis: Axis::Vertical,
            offset: bounds.y + 50.0,
        };
        let to = (press.0 + 20.0, press.1 + 49.5);
        guides::place_for_test(viewer, guide);
        viewer.rulers.toggle.set_active(false);
        assert_eq!(drag_pointer(viewer, to, false), None);
        viewer.rulers.toggle.set_active(true);
        let snapped = (press.0 + 20.0, press.1 + 50.0);
        assert_eq!(drag_pointer(viewer, to, false), Some(snapped));
        let feedback = viewer
            .page_grid
            .guide
            .borrow()
            .expect("a guide match shows");
        assert_eq!((feedback.x, feedback.y), (None, Some(guide.offset)));
        assert_eq!(feedback.pointer, snapped);
        // Shift keeps the locked coordinate off the guide.
        let sideways = (press.0 + 60.0, press.1 + 49.5);
        assert_eq!(
            drag_pointer(viewer, sideways, true),
            Some((press.0 + 60.0, press.1))
        );
        assert!(viewer.page_grid.guide.borrow().is_none());
        let along = (press.0 + 3.0, press.1 + 49.5);
        assert_eq!(
            drag_pointer(viewer, along, true),
            Some((press.0, press.1 + 50.0))
        );
    }

    #[gtk::test]
    fn gtk_ui_image_resize_snaps_its_handle_to_a_ruler_guide() {
        use crate::app::guides::{self, Axis, Guide};
        use crate::app::state::{Corner, ImageDrag};

        let fixture = Fixture::image_page();
        let viewer = fixture.viewer();
        let item = crate::app::test_fixtures::shown_images(
            viewer.state.borrow().session.as_ref().unwrap(),
        )
        .remove(0);
        let press = (
            item.bbox.x + item.bbox.width,
            item.bbox.y + item.bbox.height,
        );
        let height = {
            let mut state = viewer.state.borrow_mut();
            let session = state.session.as_mut().unwrap();
            session.image_drag = Some(ImageDrag {
                page_index: 0,
                item,
                mode: AnnotationDragMode::Resize(Corner::TopRight),
                origin: press,
                current: press,
                oblique: false,
            });
            session.pages[0].placement().visible().top
        };
        // Upright, a horizontal guide sits `offset` below the top: PDF y is
        // the page height minus it.
        guides::place_for_test(
            viewer,
            Guide {
                page_index: 0,
                axis: Axis::Horizontal,
                offset: height - (press.1 + 30.0),
            },
        );
        let to = (press.0 + 17.0, press.1 + 29.5);
        assert_eq!(
            drag_pointer(viewer, to, false),
            Some((press.0 + 17.0, press.1 + 30.0))
        );
    }

    #[gtk::test]
    fn gtk_ui_edge_snap_ignores_the_only_selected_image() {
        use crate::app::state::ImageDrag;

        let fixture = Fixture::image_page();
        let viewer = fixture.viewer();
        let item = crate::app::test_fixtures::shown_images(
            viewer.state.borrow().session.as_ref().unwrap(),
        )
        .remove(0);
        let press = (item.bbox.x + 1.0, item.bbox.y + 1.0);
        {
            let mut state = viewer.state.borrow_mut();
            state.session.as_mut().unwrap().image_drag = Some(ImageDrag {
                page_index: 0,
                item,
                mode: AnnotationDragMode::Move,
                origin: press,
                current: press,
                oblique: false,
            });
        }
        viewer.page_grid.edges.set_active(true);
        let to = (press.0 + 5.0, press.1 + 6.0);
        assert_eq!(drag_pointer(viewer, to, false), Some(to));
    }

    #[gtk::test]
    fn gtk_ui_shift_tracks_raw_travel_and_releases_without_restarting() {
        let fixture = Fixture::new(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        let press = Fixture::middle(&fixture.runs[0]);
        assert!(begin_drag(viewer, 0, press, 8.0, false));
        let drag = |dx, dy, shift| {
            assert!(extend_drag(viewer, (press.0 + dx, press.1 + dy), shift));
            let state = viewer.state.borrow();
            state
                .session
                .as_ref()
                .unwrap()
                .text_drag
                .as_ref()
                .unwrap()
                .current
        };
        assert_eq!(drag(30., -12., true), (press.0 + 30., press.1));
        assert_eq!(drag(30., -42., true), (press.0, press.1 - 42.));
        assert_eq!(drag(30., -42., false), (press.0 + 30., press.1 - 42.));
        viewer.page_grid.show.set_active(true);
        viewer.page_grid.snap.set_active(true);
        let free = drag(30., -42., false);
        assert_eq!(drag(30., -42., true), (press.0, free.1));
    }

    #[gtk::test]
    fn gtk_ui_group_edges_use_screen_tolerance_and_exclude_every_member() {
        use crate::app::state::ContentSelection;
        use pdf_edit::Selection;

        let fixture = Fixture::new(PageRotation::None);
        let viewer = fixture.viewer();
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut().unwrap();
        let members = session.pages[0].content.as_ref().unwrap().text_runs.clone();
        let bounds = super::super::multi::union(&Selection {
            runs: members.clone(),
            images: vec![],
            paths: vec![],
        })
        .unwrap();
        let mut neighbor = members[0].clone();
        neighbor.id = pdf_document::ContentItemId(988);
        neighbor.bbox = Rect {
            x: bounds.x + 100.0,
            y: bounds.y + 120.0,
            width: 10.0,
            height: 10.0,
        };
        session.pages[0]
            .content
            .as_mut()
            .unwrap()
            .text_runs
            .push(neighbor);
        session.content_selection = Some(ContentSelection {
            page_index: 0,
            members: Selection {
                runs: members,
                images: vec![],
                paths: vec![],
            },
        });
        session.selection_gesture = Some(crate::app::state::SelectionGesture::Move {
            page_index: 0,
            origin: (bounds.x, bounds.y),
            current: (bounds.x, bounds.y),
        });
        let content = session.pages[0].content.as_ref().unwrap();
        let delta = (95.0, 25.0);
        for (scale, expected) in [(0.5, Some(100.0)), (3.0, None)] {
            let page = PagePlacement::upright(595.0, 842.0, scale);
            let (x, y) = edge_translation(session, content, page, bounds, delta);
            assert_eq!(x, expected);
            assert_eq!(y, None);
        }
        drop(state);
        let to = (bounds.x + 95., bounds.y + 25.);
        assert_eq!(drag_pointer(viewer, to, true), Some((to.0, bounds.y)));
    }
}

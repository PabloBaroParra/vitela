//! Temporary distances from a moved selection to nearby page content.

use gtk::{cairo, prelude::*};
use pdf_document::Rect;
use pdf_render::place_point;

use crate::app::i18n::coordinate_mm;
use crate::app::state::{AnnotationDragMode, DocumentSession, PageSlot, SelectionGesture, Viewer};

use super::{snap, CLICK_EPSILON_PX};

type Point = (f64, f64);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Gap {
    from: Point,
    to: Point,
}

impl Gap {
    fn length(self) -> f64 {
        (self.to.0 - self.from.0)
            .abs()
            .max((self.to.1 - self.from.1).abs())
    }
}

/// Return the closest visible horizontal and vertical gaps between disjoint
/// boxes, provided they overlap along the other axis. Distances are page
/// points; the reach is converted from screen pixels by the caller.
#[cfg(test)]
fn nearest_gaps(
    moving: Rect,
    others: impl IntoIterator<Item = Rect>,
    reach: f64,
) -> [Option<Gap>; 2] {
    let mut best: [Option<Gap>; 2] = [None, None];
    for other in others {
        consider(&mut best, moving, other, reach);
    }
    best
}

fn consider(best: &mut [Option<Gap>; 2], moving: Rect, other: Rect, reach: f64) {
    let overlap_y = moving.y.max(other.y)..=end_y(moving).min(end_y(other));
    if !overlap_y.is_empty() {
        let mid = (*overlap_y.start() + *overlap_y.end()) / 2.0;
        let edges = if end_x(moving) <= other.x {
            Some((end_x(moving), other.x))
        } else if end_x(other) <= moving.x {
            Some((moving.x, end_x(other)))
        } else {
            None
        };
        if let Some((from, to)) = edges {
            choose(
                &mut best[0],
                Gap {
                    from: (from, mid),
                    to: (to, mid),
                },
                reach,
            );
        }
    }
    let overlap_x = moving.x.max(other.x)..=end_x(moving).min(end_x(other));
    if !overlap_x.is_empty() {
        let mid = (*overlap_x.start() + *overlap_x.end()) / 2.0;
        let edges = if end_y(moving) <= other.y {
            Some((end_y(moving), other.y))
        } else if end_y(other) <= moving.y {
            Some((moving.y, end_y(other)))
        } else {
            None
        };
        if let Some((from, to)) = edges {
            choose(
                &mut best[1],
                Gap {
                    from: (mid, from),
                    to: (mid, to),
                },
                reach,
            );
        }
    }
}

fn end_x(rect: Rect) -> f64 {
    rect.x + rect.width
}

fn end_y(rect: Rect) -> f64 {
    rect.y + rect.height
}

fn choose(best: &mut Option<Gap>, gap: Gap, reach: f64) {
    let length = gap.length();
    if length > 0.0 && length <= reach && best.is_none_or(|old| length < old.length()) {
        *best = Some(gap);
    }
}

fn moving_box(session: &DocumentSession, index: usize, scale: f64) -> Option<Rect> {
    if session
        .image_drag
        .as_ref()
        .is_some_and(|drag| drag.mode != AnnotationDragMode::Move)
        || session
            .path_drag
            .as_ref()
            .is_some_and(|drag| drag.mode != AnnotationDragMode::Move)
    {
        return None;
    }
    let (page, press, bounds) = snap::target(session)?;
    if page != index || bounds.width < 0.0 || bounds.height < 0.0 {
        return None;
    }
    let current = session
        .image_drag
        .as_ref()
        .map(|drag| drag.current)
        .or_else(|| session.path_drag.as_ref().map(|drag| drag.current))
        .or(match session.selection_gesture.as_ref() {
            Some(SelectionGesture::Move { current, .. }) => Some(*current),
            _ => None,
        })
        .or_else(|| {
            session
                .text_drag
                .as_ref()
                .filter(|drag| drag.refusal.is_none())
                .map(|drag| drag.current)
        })?;
    let delta = (current.0 - press.0, current.1 - press.1);
    if delta.0.abs().max(delta.1.abs()) * scale < CLICK_EPSILON_PX {
        return None;
    }
    Some(Rect {
        x: bounds.x + delta.0,
        y: bounds.y + delta.1,
        ..bounds
    })
}

/// Called only in Edit PDF's overlay paint. No cached PDF read or mutation on
/// the frame clock: a disappearing drag simply stops drawing its indicators.
pub(crate) fn draw(
    viewer: &Viewer,
    cr: &cairo::Context,
    session: &DocumentSession,
    index: usize,
    page: &PageSlot,
) {
    if !viewer.page_grid.spacing_overlay.is_active() {
        return;
    }
    let placement = page.placement();
    let (Some(moving), Some(content)) =
        (moving_box(session, index, placement.scale), &page.content)
    else {
        return;
    };
    let mut gaps = [None, None];
    snap::for_each_other_box(session, content, &mut |bbox| {
        consider(&mut gaps, moving, bbox, 120.0 / placement.scale)
    });
    if gaps.iter().all(Option::is_none) || cr.save().is_err() {
        return;
    }
    cr.set_line_width(1.0);
    cr.set_font_size(11.0);
    cr.set_source_rgba(0.10, 0.53, 0.73, 0.95);
    for gap in gaps.into_iter().flatten() {
        let start = place_point(gap.from, placement);
        let end = place_point(gap.to, placement);
        cr.move_to(start.0, start.1);
        cr.line_to(end.0, end.1);
        let _ = cr.stroke();
        let label = format!("{} mm", coordinate_mm(gap.length()));
        cr.move_to((start.0 + end.0) / 2.0 + 4.0, (start.1 + end.1) / 2.0 - 4.0);
        let _ = cr.show_text(&label);
    }
    let _ = cr.restore();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::content_edit::{begin_drag, extend_drag, test_support::Fixture};
    use pdf_render::PageRotation;

    fn box_at(x: f64, y: f64) -> Rect {
        Rect {
            x,
            y,
            width: 20.0,
            height: 20.0,
        }
    }

    #[test]
    fn picks_nearest_positive_gaps_on_each_axis_with_overlapping_projections() {
        let gaps = nearest_gaps(
            box_at(30.0, 30.0),
            [
                box_at(65.0, 35.0),
                box_at(54.0, 35.0),
                box_at(35.0, 58.0),
                box_at(60.0, 100.0),
            ],
            30.0,
        );
        assert_eq!(
            gaps,
            [
                Some(Gap {
                    from: (50.0, 42.5),
                    to: (54.0, 42.5)
                }),
                Some(Gap {
                    from: (42.5, 50.0),
                    to: (42.5, 58.0)
                })
            ]
        );
    }

    #[test]
    fn ignores_overlaps_distant_objects_and_nonoverlapping_projections() {
        assert_eq!(
            nearest_gaps(
                box_at(30.0, 30.0),
                [box_at(45.0, 45.0), box_at(70.0, 90.0), box_at(92.0, 30.0)],
                40.0,
            ),
            [None, None]
        );
    }

    #[test]
    fn gap_segments_follow_page_rotation_and_zoom() {
        let gap = nearest_gaps(box_at(30.0, 30.0), [box_at(60.0, 30.0)], 30.0)[0].unwrap();
        for rotation in [
            PageRotation::None,
            PageRotation::Clockwise90,
            PageRotation::Clockwise180,
            PageRotation::Clockwise270,
        ] {
            for scale in [0.5, 2.0] {
                let placement = pdf_render::PagePlacement {
                    rotation,
                    ..pdf_render::PagePlacement::upright(200.0, 300.0, scale)
                };
                let from = place_point(gap.from, placement);
                let to = place_point(gap.to, placement);
                assert!(((to.0 - from.0).hypot(to.1 - from.1) - 10.0 * scale).abs() < 1e-8);
            }
        }
    }

    #[gtk::test]
    fn gtk_ui_spacing_only_paints_during_an_enabled_move_on_its_page() {
        let fixture = Fixture::new(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        let press = Fixture::middle(&fixture.runs[0]);
        assert!(begin_drag(viewer, 0, press, 8.0, false));
        let bounds = viewer
            .state
            .borrow()
            .session
            .as_ref()
            .unwrap()
            .text_drag
            .as_ref()
            .unwrap()
            .run
            .bbox;
        {
            let mut state = viewer.state.borrow_mut();
            let content = state.session.as_mut().unwrap().pages[0]
                .content
                .as_mut()
                .unwrap();
            content.text_runs.truncate(1);
            let mut neighbor = content.text_runs[0].clone();
            neighbor.id = pdf_document::ContentItemId(991);
            neighbor.bbox = Rect {
                x: bounds.x + bounds.width + 30.0,
                y: bounds.y,
                width: 10.0,
                height: bounds.height,
            };
            content.text_runs.push(neighbor);
        }
        assert!(extend_drag(viewer, (press.0 + 12.0, press.1)));
        let paint = || {
            let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 900, 900).unwrap();
            {
                let context = cairo::Context::new(&surface).unwrap();
                let state = viewer.state.borrow();
                let session = state.session.as_ref().unwrap();
                draw(viewer, &context, session, 0, &session.pages[0]);
            }
            let inked = surface.data().unwrap().iter().any(|byte| *byte != 0);
            inked
        };
        assert!(!paint());
        viewer.page_grid.spacing_overlay.set_active(true);
        assert!(paint());
        {
            let mut state = viewer.state.borrow_mut();
            state.session.as_mut().unwrap().pages[0]
                .content
                .as_mut()
                .unwrap()
                .text_runs
                .truncate(1);
        }
        assert!(!paint(), "the dragged run is not its own neighbour");
        {
            let mut state = viewer.state.borrow_mut();
            state.session.as_mut().unwrap().text_drag = None;
        }
        assert!(!paint());
    }
}

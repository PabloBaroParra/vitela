//! Pure hit-test/drag math for images in content-edit mode — the image twin
//! of `annotations::geometry`, forked rather than shared per T-162's design:
//! images are page content, not `document.annotations`, and generalizing the
//! two would blur that boundary for no shared behavior beyond the shape.
//!
//! Everything here is a pure function over rects and points — no GTK, no
//! session state — same posture as `content_edit::model`.

use pdf_document::Rect;
use pdf_render::{place_rect, PagePlacement, TextRect};

use crate::app::state::{AnnotationDragMode, Corner, ImageDrag};

/// Floor for each side of a resized image, mirroring
/// `annotations::geometry::MIN_TRACED_PT`: without it, dragging a corner
/// handle past its opposite could shrink an image to a zero-width or
/// zero-height rect that paints nothing and can never be grabbed again.
pub(crate) const MIN_IMAGE_PT: f64 = 4.0;

/// Where a corner sits, in PDF page space.
fn corner_point(rect: Rect, corner: Corner) -> (f64, f64) {
    let (left, bottom) = (rect.x, rect.y);
    let (right, top) = (rect.x + rect.width, rect.y + rect.height);
    match corner {
        Corner::BottomLeft => (left, bottom),
        Corner::BottomRight => (right, bottom),
        Corner::TopLeft => (left, top),
        Corner::TopRight => (right, top),
    }
}

/// The corner whose handle is under `point`, if any.
///
/// `reach` is the grab radius in PDF points, derived by the caller from the
/// zoom so the handle stays the same size under the pointer however far the
/// page is scaled — mirrors `annotations::geometry::corner_at`.
pub(crate) fn corner_at(rect: Rect, point: (f64, f64), reach: f64) -> Option<Corner> {
    Corner::ALL.into_iter().find(|corner| {
        let (corner_x, corner_y) = corner_point(rect, *corner);
        (point.0 - corner_x).abs() <= reach && (point.1 - corner_y).abs() <= reach
    })
}

/// Whether `point` is inside the image's body. Edges count as inside.
pub(crate) fn contains(rect: Rect, point: (f64, f64)) -> bool {
    point.0 >= rect.x
        && point.0 <= rect.x + rect.width
        && point.1 >= rect.y
        && point.1 <= rect.y + rect.height
}

fn opposite(corner: Corner) -> Corner {
    match corner {
        Corner::BottomLeft => Corner::TopRight,
        Corner::BottomRight => Corner::TopLeft,
        Corner::TopLeft => Corner::BottomRight,
        Corner::TopRight => Corner::BottomLeft,
    }
}

/// The rect a resize drag produces: the grabbed corner follows the pointer,
/// the opposite corner stays put, and the result is normalised so dragging a
/// corner past its opposite flips the rect rather than inverting it — mirrors
/// `annotations::geometry::resized_rect`.
pub(super) fn resized_rect(rect: Rect, corner: Corner, point: (f64, f64)) -> Rect {
    let (anchor_x, anchor_y) = corner_point(rect, opposite(corner));
    Rect {
        x: anchor_x.min(point.0),
        y: anchor_y.min(point.1),
        width: (point.0 - anchor_x).abs().max(MIN_IMAGE_PT),
        height: (point.1 - anchor_y).abs().max(MIN_IMAGE_PT),
    }
}

/// Whether the width is the side of `rect` pulled further, for its length,
/// by its `corner` going to `point`: the one that sets the size of what is
/// [`resized_in_proportion`].
pub(super) fn width_leads(rect: Rect, corner: Corner, point: (f64, f64)) -> bool {
    let (anchor_x, anchor_y) = corner_point(rect, opposite(corner));
    let (across, up) = (point.0 - anchor_x, point.1 - anchor_y);
    across.abs() / rect.width >= up.abs() / rect.height
}

/// `point` with the coordinate that does not lead put where the other one
/// takes the corner, so that the leading one alone sets the size.
pub(super) fn led_by(rect: Rect, corner: Corner, point: (f64, f64), width: bool) -> (f64, f64) {
    let (anchor_x, anchor_y) = corner_point(rect, opposite(corner));
    let (across, up) = (point.0 - anchor_x, point.1 - anchor_y);
    if width {
        let up = (rect.height * across.abs() / rect.width).copysign(up);
        (point.0, anchor_y + up)
    } else {
        let across = (rect.width * up.abs() / rect.height).copysign(across);
        (anchor_x + across, point.1)
    }
}

/// [`resized_rect`] in `rect`'s own proportions, for an image any others
/// would skew. The side pulled further, for its length, sets the size, and
/// the shorter one stops at the same floor.
fn resized_in_proportion(rect: Rect, corner: Corner, point: (f64, f64)) -> Rect {
    let (anchor_x, anchor_y) = corner_point(rect, opposite(corner));
    let (across, up) = (point.0 - anchor_x, point.1 - anchor_y);
    let floor = MIN_IMAGE_PT / rect.width.min(rect.height);
    // One already under the floor is not made larger by a pull inwards.
    let scale = (across.abs() / rect.width)
        .max(up.abs() / rect.height)
        .max(floor.min(1.0));
    let (width, height) = (rect.width * scale, rect.height * scale);
    Rect {
        x: if across < 0.0 {
            anchor_x - width
        } else {
            anchor_x
        },
        y: if up < 0.0 {
            anchor_y - height
        } else {
            anchor_y
        },
        width,
        height,
    }
}

/// Applies a drag in progress to `bbox`, producing the rect that would be
/// committed if the drag ended now — the image twin of
/// `annotations::geometry::dragged`, but over a plain [`Rect`] rather than an
/// `Annotation`: an image has no kind that can refuse a resize the way ink
/// does, so this never actually fails. `Option` is kept in the signature to
/// mirror the annotation twin's shape and leave room for a future placement
/// mode that can.
pub(crate) fn dragged_rect(bbox: Rect, drag: &ImageDrag) -> Option<Rect> {
    // A handle can be grabbed a few pixels away from the actual corner.
    if drag.current == drag.origin {
        return Some(bbox);
    }
    match drag.mode {
        AnnotationDragMode::Move => {
            let dx = drag.current.0 - drag.origin.0;
            let dy = drag.current.1 - drag.origin.1;
            Some(Rect {
                x: bbox.x + dx,
                y: bbox.y + dy,
                width: bbox.width,
                height: bbox.height,
            })
        }
        AnnotationDragMode::Resize(corner) if drag.oblique => {
            Some(resized_in_proportion(bbox, corner, drag.current))
        }
        AnnotationDragMode::Resize(corner) => Some(resized_rect(bbox, corner, drag.current)),
    }
}

fn text_rect(rect: Rect) -> TextRect {
    TextRect {
        x_pt: rect.x as f32,
        y_pt: rect.y as f32,
        width_pt: rect.width as f32,
        height_pt: rect.height as f32,
    }
}

/// Where `rect` begins and ends down `page` as it is drawn.
pub(super) fn top_and_bottom(rect: Rect, page: PagePlacement) -> (f64, f64) {
    let placed = place_rect(text_rect(rect), page);
    (placed.top, placed.top + placed.height)
}

/// Where the rotation handle is, in the pixels of its page's layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TurnHandle {
    /// The middle of the handle.
    pub(crate) at: (f64, f64),
    /// Where the line from it meets the box.
    pub(crate) foot: (f64, f64),
}

/// How far the middle of the handle is from the box, at any zoom.
pub(crate) const TURN_HANDLE_GAP_PX: f64 = 24.0;
/// To the outside of the handle's ring.
pub(crate) const TURN_HANDLE_RADIUS_PX: f64 = 6.0;
/// What the angle keeps to with Shift held, and without it only this near
/// to a whole quarter.
const TURN_STEP: f64 = 15.0;
const QUARTER_CLING: f64 = 2.0;

/// The size `page` is drawn at.
pub(crate) fn drawn_size(page: PagePlacement) -> (f64, f64) {
    let (width, height) = (f64::from(page.width_pt), f64::from(page.height_pt));
    (width * page.scale, height * page.scale)
}

/// The rotation handle of what is outlined at `rect` on `page`: outside the
/// middle of the top edge as the reader sees it. The page's layer ends where
/// the page does, so where there is no room for it there it is under the
/// bottom edge, and where there is none either, inside the top one. A box
/// that runs off the page has it at the page's edge.
pub(crate) fn turn_handle(rect: Rect, page: PagePlacement) -> TurnHandle {
    let placed = place_rect(text_rect(rect), page);
    let (width, height) = drawn_size(page);
    let (top, bottom) = (placed.top, placed.top + placed.height);
    let fits = |y: f64| y >= TURN_HANDLE_RADIUS_PX && y <= height - TURN_HANDLE_RADIUS_PX;
    let (over, under) = (top - TURN_HANDLE_GAP_PX, bottom + TURN_HANDLE_GAP_PX);
    let (y, edge) = if fits(over) {
        (over, top)
    } else if fits(under) {
        (under, bottom)
    } else {
        (top + TURN_HANDLE_GAP_PX, top)
    };
    // Not `clamp`, which will not have a page smaller than the handle.
    let on_page = |at: f64, end: f64| {
        at.min(end - TURN_HANDLE_RADIUS_PX)
            .max(TURN_HANDLE_RADIUS_PX)
    };
    let x = placed.left + placed.width / 2.0;
    TurnHandle {
        at: (on_page(x, width), on_page(y, height)),
        foot: (x, edge),
    }
}

/// How far a pointer gone from `from` to `to` has turned round `centre`, all
/// in PDF page space: in degrees over -180 and up to 180, clockwise as the
/// reader sees it, whichever way the page is turned. `None` with either of
/// them on the centre.
pub(super) fn turned(centre: (f64, f64), from: (f64, f64), to: (f64, f64)) -> Option<f64> {
    if from == centre || to == centre {
        return None;
    }
    // Counterclockwise in the file's frame, where up is more. A turn of the
    // page takes both alike.
    let angle = |(x, y): (f64, f64)| (y - centre.1).atan2(x - centre.0);
    Some(half_turn((angle(from) - angle(to)).to_degrees()))
}

/// `degrees` over -180 and up to 180.
pub(super) fn half_turn(degrees: f64) -> f64 {
    let turn = degrees.rem_euclid(360.0);
    if turn > 180.0 {
        turn - 360.0
    } else {
        turn
    }
}

/// The turn to make of `turn`, for something at the angle `from`: to a whole
/// step of the angle it comes to with `steps`, and without, to a whole
/// quarter if it is about there.
pub(super) fn settled_turn(from: f64, turn: f64, steps: bool) -> f64 {
    let angle = from + turn;
    let nearest = |step: f64| (angle / step).round() * step;
    if steps {
        half_turn(nearest(TURN_STEP) - from)
    } else if (angle - nearest(90.0)).abs() <= QUARTER_CLING {
        half_turn(nearest(90.0) - from)
    } else {
        turn
    }
}

/// `point` turned round `centre` by `degrees`, clockwise as seen: both are
/// in pixels, where down is more.
pub(crate) fn turned_about(centre: (f64, f64), point: (f64, f64), degrees: f64) -> (f64, f64) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (x, y) = (point.0 - centre.0, point.1 - centre.1);
    (centre.0 + x * cos - y * sin, centre.1 + x * sin + y * cos)
}

/// The corners of `rect`, each next to the one before it.
pub(crate) fn corners(rect: Rect) -> [(f64, f64); 4] {
    [
        Corner::BottomLeft,
        Corner::BottomRight,
        Corner::TopRight,
        Corner::TopLeft,
    ]
    .map(|corner| corner_point(rect, corner))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::state::{AnnotationDragMode, Corner, ImageDrag};
    use pdf_document::{ContentItemId, ImageItem, ImageSource, PageId};
    use pdf_render::PageRotation;

    fn a_rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn sample_item() -> ImageItem {
        ImageItem {
            id: ContentItemId(0),
            page: PageId(0),
            bbox: a_rect(100.0, 500.0, 200.0, 40.0),
            source: ImageSource::Resource("Im1".to_string()),
        }
    }

    #[test]
    fn a_press_inside_an_images_body_hits_it_and_one_outside_does_not() {
        let rect = a_rect(100.0, 500.0, 200.0, 40.0);

        assert!(contains(rect, (150.0, 520.0)));
        assert!(contains(rect, (100.0, 500.0)), "edges count as inside");
        assert!(!contains(rect, (99.0, 520.0)));
        assert!(!contains(rect, (150.0, 541.0)));
    }

    #[test]
    fn each_corner_has_its_own_handle() {
        let rect = a_rect(100.0, 500.0, 200.0, 40.0);
        let reach = 5.0;

        assert_eq!(
            corner_at(rect, (100.0, 500.0), reach),
            Some(Corner::BottomLeft)
        );
        assert_eq!(
            corner_at(rect, (300.0, 500.0), reach),
            Some(Corner::BottomRight)
        );
        assert_eq!(
            corner_at(rect, (100.0, 540.0), reach),
            Some(Corner::TopLeft)
        );
        assert_eq!(
            corner_at(rect, (300.0, 540.0), reach),
            Some(Corner::TopRight)
        );
        assert_eq!(
            corner_at(rect, (200.0, 520.0), reach),
            None,
            "the body is not a handle"
        );
    }

    #[test]
    fn a_move_drag_translates_the_bbox_by_the_pointer_delta() {
        let bbox = a_rect(100.0, 500.0, 200.0, 40.0);
        let drag = ImageDrag {
            page_index: 0,
            item: sample_item(),
            mode: AnnotationDragMode::Move,
            origin: (150.0, 520.0),
            current: (170.0, 495.0),
            oblique: false,
        };

        let moved = dragged_rect(bbox, &drag).expect("a move always applies");

        assert_eq!((moved.x, moved.y), (120.0, 475.0));
        assert_eq!((moved.width, moved.height), (200.0, 40.0));
    }

    /// Pulling a corner must hold the opposite one still — otherwise the
    /// image slides while it resizes and the user chases it.
    #[test]
    fn a_resize_drag_holds_the_opposite_corner_still() {
        let bbox = a_rect(100.0, 500.0, 200.0, 40.0);
        let drag = ImageDrag {
            page_index: 0,
            item: sample_item(),
            mode: AnnotationDragMode::Resize(Corner::TopRight),
            origin: (300.0, 540.0),
            current: (400.0, 600.0),
            oblique: false,
        };

        let resized = dragged_rect(bbox, &drag).expect("a resize always applies");

        assert_eq!(
            (resized.x, resized.y),
            (100.0, 500.0),
            "anchor must not move"
        );
        assert_eq!((resized.width, resized.height), (300.0, 100.0));
    }

    /// Every corner: the opposite one stays, the further pull sets the size,
    /// and pushed onto it or past it the box keeps its proportions.
    #[test]
    fn an_oblique_image_is_resized_in_proportion_from_every_corner() {
        let bbox = a_rect(100.0, 500.0, 200.0, 40.0);
        for corner in Corner::ALL {
            let anchor = corner_point(bbox, opposite(corner));
            let held = corner_point(bbox, corner);
            let pull = |times: (f64, f64)| {
                let drag = ImageDrag {
                    page_index: 0,
                    item: sample_item(),
                    mode: AnnotationDragMode::Resize(corner),
                    origin: held,
                    current: (
                        anchor.0 + (held.0 - anchor.0) * times.0,
                        anchor.1 + (held.1 - anchor.1) * times.1,
                    ),
                    oblique: true,
                };
                dragged_rect(bbox, &drag).expect("a resize always applies")
            };
            for (times, scale) in [
                ((2.0, 1.1), 2.0),
                ((0.2, 0.5), 0.5),
                ((-1.5, 0.3), 1.5),
                ((0.001, 0.0), 0.1),
            ] {
                let to = pull(times);
                assert!((to.width - 200.0 * scale).abs() < 1e-9, "{corner:?} {to:?}");
                assert!((to.height - 40.0 * scale).abs() < 1e-9, "{corner:?} {to:?}");
                let stays = Corner::ALL.into_iter().any(|at| {
                    let (x, y) = corner_point(to, at);
                    (x - anchor.0).abs() < 1e-9 && (y - anchor.1).abs() < 1e-9
                });
                assert!(stays, "{corner:?} {to:?}");
            }
        }
    }

    #[test]
    fn dragging_a_corner_past_its_opposite_flips_rather_than_inverts() {
        let bbox = a_rect(100.0, 500.0, 200.0, 40.0);
        let drag = ImageDrag {
            page_index: 0,
            item: sample_item(),
            mode: AnnotationDragMode::Resize(Corner::TopRight),
            origin: (300.0, 540.0),
            current: (40.0, 460.0),
            oblique: false,
        };

        let flipped = dragged_rect(bbox, &drag).expect("a resize always applies");

        assert!(flipped.width > 0.0 && flipped.height > 0.0);
        assert_eq!((flipped.x, flipped.y), (40.0, 460.0));
    }

    const ROTATIONS: [PageRotation; 4] = [
        PageRotation::None,
        PageRotation::Clockwise90,
        PageRotation::Clockwise180,
        PageRotation::Clockwise270,
    ];

    /// A page 600 by 800, turned.
    fn page(rotation: PageRotation, scale: f64) -> PagePlacement {
        let (width_pt, height_pt) = match rotation {
            PageRotation::Clockwise90 | PageRotation::Clockwise270 => (800.0, 600.0),
            _ => (600.0, 800.0),
        };
        PagePlacement {
            width_pt,
            height_pt,
            rotation,
            scale,
            origin_x_pt: 0.0,
            origin_y_pt: 0.0,
        }
    }

    #[test]
    fn the_handle_is_as_far_over_the_box_as_seen_at_any_turn_and_zoom() {
        let rect = a_rect(250.0, 300.0, 60.0, 200.0);
        for rotation in ROTATIONS {
            for scale in [0.5, 1.0, 4.0] {
                let page = page(rotation, scale);
                let placed = place_rect(text_rect(rect), page);
                let middle = placed.left + placed.width / 2.0;
                assert_eq!(
                    turn_handle(rect, page),
                    TurnHandle {
                        at: (middle, placed.top - TURN_HANDLE_GAP_PX),
                        foot: (middle, placed.top),
                    },
                    "{rotation:?} at {scale}"
                );
            }
        }
    }

    /// What is at the top, as seen, is at another edge of the file's page on
    /// each turn of it.
    #[test]
    fn where_the_page_ends_the_handle_is_below_and_then_inside() {
        for (rotation, highest) in ROTATIONS.into_iter().zip([
            a_rect(200.0, 770.0, 100.0, 20.0),
            a_rect(10.0, 300.0, 20.0, 100.0),
            a_rect(200.0, 10.0, 100.0, 20.0),
            a_rect(570.0, 300.0, 20.0, 100.0),
        ]) {
            let page = page(rotation, 1.0);
            let placed = place_rect(text_rect(highest), page);
            assert_eq!(placed.top, 10.0, "{rotation:?}");
            let handle = turn_handle(highest, page);
            assert_eq!(handle.foot.1, 30.0, "{rotation:?}");
            assert_eq!(handle.at.1, 30.0 + TURN_HANDLE_GAP_PX, "{rotation:?}");

            let handle = turn_handle(a_rect(0.0, 0.0, 600.0, 800.0), page);
            assert_eq!((handle.foot.1, handle.at.1), (0.0, TURN_HANDLE_GAP_PX));
        }
        // Zoomed out, the same gap no longer fits over it.
        let near = a_rect(200.0, 700.0, 100.0, 40.0);
        let upright = |scale| turn_handle(near, page(PageRotation::None, scale));
        assert!(upright(1.0).at.1 < upright(1.0).foot.1);
        assert!(upright(0.4).at.1 > upright(0.4).foot.1);
        // Running off the page to the left and at its top: at the edge.
        let off = a_rect(-300.0, 700.0, 320.0, 200.0);
        let handle = turn_handle(off, page(PageRotation::None, 1.0));
        assert_eq!(
            handle.at,
            (TURN_HANDLE_RADIUS_PX, 100.0 + TURN_HANDLE_GAP_PX)
        );
    }

    /// The turn read off the pointer is the one that takes what is painted
    /// from the press to the pointer.
    #[test]
    fn a_turn_is_clockwise_as_seen_on_any_page() {
        let (centre, from) = ((300.0, 400.0), (300.0, 500.0));
        for rotation in ROTATIONS {
            let page = page(rotation, 1.5);
            let seen = |point| pdf_render::place_point(point, page);
            for degrees in [10.0, 90.0, 179.0, -45.0, -170.0] {
                let to = turned_about(seen(centre), seen(from), degrees);
                let (x, y) = pdf_render::point_to_pdf(to.0, to.1, page);
                let turn = turned(centre, from, (f64::from(x), f64::from(y)));
                let turn = turn.expect("a turn");
                assert!((turn - degrees).abs() < 1e-3, "{turn} on {rotation:?}");
            }
        }
        // On screen down is more: from the top, clockwise is to the right.
        let (x, y) = turned_about((0.0, 0.0), (0.0, -10.0), 90.0);
        assert!((x - 10.0).abs() < 1e-9 && y.abs() < 1e-9);
        assert_eq!(turned(centre, from, centre), None);
        assert_eq!(turned(centre, centre, from), None);
    }

    #[test]
    fn a_turn_keeps_to_steps_of_the_angle_or_clings_to_a_quarter() {
        for (from, turn, steps, settled) in [
            // Nothing near: as it is.
            (0.0, 44.3, false, 44.3),
            (20.0, 40.0, false, 40.0),
            // About at a quarter, of the angle and not of the turn.
            (0.0, 88.2, false, 90.0),
            (0.0, 87.9, false, 87.9),
            (0.0, -1.9, false, 0.0),
            (20.0, 71.0, false, 70.0),
            (20.0, 90.0, false, 90.0),
            // Half a turn either way is one.
            (0.0, -179.0, false, 180.0),
            (170.0, 9.0, false, 10.0),
            // Steps of the angle.
            (0.0, 37.0, true, 30.0),
            (0.0, 38.0, true, 45.0),
            (20.0, 2.0, true, -5.0),
            (20.0, 29.0, true, 25.0),
            (-170.0, -20.0, true, -25.0),
        ] {
            let is = settled_turn(from, turn, steps);
            assert!((is - settled).abs() < 1e-9, "{from} {turn} {steps}: {is}");
        }
    }
}

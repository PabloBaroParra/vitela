//! Pointer maths for annotations: what a gesture traces, what counts as a drag
//! rather than a click, where the resize handles sit, and what a drag in
//! progress does to the annotation under it.
//!
//! Everything here is a pure function over rects and points — no GTK, no
//! session state, no borrowing. That is what makes the whole module testable
//! without a display.

use pdf_annotate::AnnotationChange;
use pdf_document::{Annotation, AnnotationKind, Rect};
use pdf_render::VisibleBounds;

use crate::app::state::{AnnotationDrag, AnnotationDragMode, Corner, Placement, Tool};

/// Size given to an annotation the user placed with a click rather than a
/// drag, in PDF points.
pub(super) const CLICK_SIZE_PT: (f64, f64) = (144.0, 36.0);
/// Side of the sticky-note icon the overlay paints (`selection`'s
/// `draw_note_icon`), in PDF points — and the size a new note is made at, so
/// the rect a click selects is the icon the user sees.
pub(super) const NOTE_ICON_PT: f64 = 20.0;
/// The same for a text box: wide enough for a sentence at 12pt, and tall
/// enough for two lines before the first edit.
pub(super) const FREE_TEXT_CLICK_SIZE_PT: (f64, f64) = (200.0, 50.0);
/// How far the pointer must travel from the press point before the gesture
/// counts as a drag rather than a click.
///
/// Without a click affordance, a press that wobbles by one pixel would produce
/// a sliver the user can neither see nor grab again — and it would be
/// effectively unrecoverable, since deleting an annotation needs it selected.
const MIN_DRAG_PT: f64 = 8.0;
/// Floor for each side of a traced rect, so a flat sweep still leaves
/// something visible and selectable behind.
const MIN_TRACED_PT: f64 = 4.0;

/// The size a click gives `tool`'s annotation.
fn click_size(tool: Tool) -> (f64, f64) {
    match tool {
        Tool::FreeText => FREE_TEXT_CLICK_SIZE_PT,
        Tool::TextNote => (NOTE_ICON_PT, NOTE_ICON_PT),
        _ => CLICK_SIZE_PT,
    }
}

/// The smallest `(width, height)` a rect traced with `tool` may have.
///
/// A text box answers to the core's own minimum, one glyph line plus its
/// padding, so the drag can never trace a box the core would shrink-refuse.
/// Everything else keeps the visibility floor.
fn traced_floor(tool: Tool) -> (f64, f64) {
    match tool {
        Tool::FreeText => {
            pdf_annotate::min_free_text_size(&pdf_annotate::default_free_text_style())
        }
        _ => (MIN_TRACED_PT, MIN_TRACED_PT),
    }
}
/// Height of the band a freehand rule occupies, in PDF points. Thin enough to
/// read as a line, tall enough that the rect stays a real target for the edit
/// buttons rather than a degenerate one.
const RULE_BAND_PT: f64 = 2.0;

/// Exactly the rect the pointer traced, normalised so dragging in any of the
/// four directions produces the same rectangle.
///
/// Each side is floored at [`MIN_TRACED_PT`] so a perfectly flat sweep — which
/// is what highlighting a line of text *is* — cannot collapse into a
/// zero-height band that paints nothing and can never be selected again. A
/// floor only stops the rect shrinking; it never moves it, so the preview
/// keeps tracking the pointer.
///
/// A [`Placement::lock_aspect`] drag (Shift held on a shape) traces the square
/// [`square_corner`] gives instead of the free rect.
pub(super) fn traced_rect(placement: &Placement) -> Rect {
    let (origin_x, origin_y) = placement.origin;
    let (current_x, current_y) = if placement.lock_aspect {
        square_corner(placement.origin, placement.current)
    } else {
        placement.current
    };
    let (floor_width, floor_height) = traced_floor(placement.tool);
    let width = (current_x - origin_x).abs().max(floor_width);

    if placement.tool.draws_a_rule() {
        // Pinned to the press point: the rule stays exactly where the pointer
        // went down, however much the hand drifted while sweeping sideways.
        return Rect {
            x: origin_x.min(current_x),
            y: origin_y,
            width,
            height: RULE_BAND_PT,
        };
    }
    Rect {
        x: origin_x.min(current_x),
        y: origin_y.min(current_y),
        width,
        height: (current_y - origin_y).abs().max(floor_height),
    }
}

/// The far corner of the square traced from `origin` toward `current`: its
/// side is the larger of the two extents, and on each axis it stays on the
/// side of `origin` the pointer is on, so it squares in all four directions.
pub(super) fn square_corner(origin: (f64, f64), current: (f64, f64)) -> (f64, f64) {
    let side = (current.0 - origin.0)
        .abs()
        .max((current.1 - origin.1).abs());
    let toward = |from: f64, to: f64| if to >= from { from + side } else { from - side };
    (toward(origin.0, current.0), toward(origin.1, current.1))
}

/// A default-sized rect with the press point at its top-left corner. PDF space
/// has a bottom-left origin, so "top-left" is `y - height`.
fn click_rect(placement: &Placement) -> Rect {
    let (origin_x, origin_y) = placement.origin;
    let (width, height) = click_size(placement.tool);

    if placement.tool.draws_a_rule() {
        // A default-length rule *on* the press point, not a box hanging below
        // it — dropping the line 36pt away from the click would be a surprise.
        return Rect {
            x: origin_x,
            y: origin_y,
            width,
            height: RULE_BAND_PT,
        };
    }
    Rect {
        x: origin_x,
        y: origin_y - height,
        width,
        height,
    }
}

/// Whether the pointer travelled far enough for this to be a drag rather than
/// a click.
///
/// Measured as distance from the press point, **not** per axis. Highlighting a
/// line of text is a deliberately wide, shallow sweep whose height stays under
/// any sane threshold; judging that axis on its own called a real drag a
/// click, so the preview jumped to a default-sized box, and crossing the
/// threshold while moving up and down made it flip back and forth.
pub(super) fn is_a_drag(placement: &Placement) -> bool {
    let (origin_x, origin_y) = placement.origin;
    let (current_x, current_y) = placement.current;
    let across = current_x - origin_x;

    if placement.tool.draws_a_rule() {
        // Only travel along the rule counts, for the same reason its height is
        // pinned: vertical movement changes nothing about the mark, so letting
        // it decide drag-versus-click would contradict what the user sees.
        return across.abs() >= MIN_DRAG_PT;
    }
    across.hypot(current_y - origin_y) >= MIN_DRAG_PT
}

/// The rect to commit: what the pointer traced, or a default-sized box when it
/// barely moved.
///
/// Decided here, at the end of the gesture, rather than continuously while it
/// runs. A mid-drag decision means the shape under the pointer can change
/// identity as the threshold is crossed, which reads as the preview popping.
pub(super) fn committed_rect(placement: &Placement) -> Rect {
    if is_a_drag(placement) {
        traced_rect(placement)
    } else {
        click_rect(placement)
    }
}

/// The rectangle an annotation occupies, whatever its kind.
///
/// Ink has no rect of its own, so it reports the bounding box of its stroke —
/// enough to hit-test and to move, though not to resize (`pdf-annotate`
/// refuses that, and squashing a polyline into a box would be a guess).
///
/// A comment the file carried (`FileComment`) reports its `/Rect` only when
/// it is an icon (a note, an attachment, a sound): pdfium draws it, not the
/// overlay, but a click on it must still select it so it can be deleted. The
/// core refuses moving or resizing it, so it gets an outline and no handles
/// (`selection::draw_annotation`). Any other one — a highlight, a box, a
/// callout — covers page content, and a press there selects the text under
/// it as before; its card still reveals it (`comments::select_anchor`).
pub(crate) fn bounds(annotation: &Annotation) -> Option<Rect> {
    match &annotation.kind {
        AnnotationKind::Highlight { rect, .. }
        | AnnotationKind::Underline { rect, .. }
        | AnnotationKind::Strikeout { rect, .. }
        | AnnotationKind::Shape { rect, .. }
        | AnnotationKind::TextNote { rect, .. }
        | AnnotationKind::FreeText { rect, .. }
        | AnnotationKind::Stamp { rect, .. } => Some(*rect),
        AnnotationKind::FileComment { subtype, rect, .. } if is_icon_subtype(subtype) => {
            Some(*rect)
        }
        AnnotationKind::Ink { points, .. } => {
            let (first_x, first_y) = *points.first()?;
            let (mut min_x, mut min_y) = (first_x, first_y);
            let (mut max_x, mut max_y) = (first_x, first_y);
            for &(x, y) in points {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
            Some(Rect {
                x: min_x,
                y: min_y,
                width: max_x - min_x,
                height: max_y - min_y,
            })
        }
        _ => None,
    }
}

/// Whether a file annotation of `subtype` is drawn as a fixed icon rather
/// than over page content.
fn is_icon_subtype(subtype: &str) -> bool {
    matches!(subtype, "Text" | "FileAttachment" | "Sound")
}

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
/// `reach` is the grab radius in PDF points. The caller derives it from the
/// zoom so the handle stays the same size under the pointer however far the
/// page is scaled — a handle that shrank with the page would become
/// impossible to hit when zoomed out.
pub(super) fn corner_at(rect: Rect, point: (f64, f64), reach: f64) -> Option<Corner> {
    Corner::ALL.into_iter().find(|corner| {
        let (corner_x, corner_y) = corner_point(rect, *corner);
        (point.0 - corner_x).abs() <= reach && (point.1 - corner_y).abs() <= reach
    })
}

/// Whether `point` is inside the annotation's body.
pub(super) fn contains(rect: Rect, point: (f64, f64)) -> bool {
    point.0 >= rect.x
        && point.0 <= rect.x + rect.width
        && point.1 >= rect.y
        && point.1 <= rect.y + rect.height
}

/// The rect a resize drag produces: the grabbed corner follows the pointer,
/// the opposite corner stays put, and the result is normalised so dragging a
/// corner past its opposite flips the rect rather than inverting it.
#[cfg(test)]
fn resized_rect(rect: Rect, corner: Corner, point: (f64, f64)) -> Rect {
    resized_rect_at_least(rect, corner, point, (MIN_TRACED_PT, MIN_TRACED_PT))
}

/// [`resized_rect`] with a per-annotation floor `(width, height)`.
///
/// The floor clamps instead of refusing: a drag that ends below it yields the
/// smallest legal rect on the side of the anchor the pointer is on, so the
/// box never goes degenerate and never jumps across its own anchor.
fn resized_rect_at_least(rect: Rect, corner: Corner, point: (f64, f64), floor: (f64, f64)) -> Rect {
    let (anchor_x, anchor_y) = corner_point(rect, opposite(corner));
    let width = (point.0 - anchor_x).abs().max(floor.0);
    let height = (point.1 - anchor_y).abs().max(floor.1);
    Rect {
        x: if point.0 >= anchor_x {
            anchor_x
        } else {
            anchor_x - width
        },
        y: if point.1 >= anchor_y {
            anchor_y
        } else {
            anchor_y - height
        },
        width,
        height,
    }
}

/// [`resized_rect_at_least`] holding `rect`'s width to height ratio — the
/// ratio the annotation had when the drag began, since the drag never touches
/// the annotation until it commits.
///
/// The pull that is larger relative to its side sets the size, the same "the
/// larger extent wins" rule as [`square_corner`]; the other side follows the
/// ratio. Under grid snapping the pointer is already snapped, so the winning
/// edge keeps its grid line and only the following edge may fall between
/// lines. The floor scales the whole rect up rather than flooring one side,
/// so a squeeze down to nothing keeps the ratio too. A rect with a side
/// already under its floor (or under a point) has no ratio worth keeping —
/// scaling a hairline up to the floor would make it thousands of points
/// long — so it resizes freely.
fn aspect_locked_rect(rect: Rect, corner: Corner, point: (f64, f64), floor: (f64, f64)) -> Rect {
    if rect.width < floor.0.max(1.0) || rect.height < floor.1.max(1.0) {
        return resized_rect_at_least(rect, corner, point, floor);
    }
    let (anchor_x, anchor_y) = corner_point(rect, opposite(corner));
    let by_width = |width: f64| (width, width * rect.height / rect.width);
    let by_height = |height: f64| (height * rect.width / rect.height, height);
    let (pull_x, pull_y) = ((point.0 - anchor_x).abs(), (point.1 - anchor_y).abs());
    let (mut width, mut height) = if pull_y * rect.width > pull_x * rect.height {
        by_height(pull_y)
    } else {
        by_width(pull_x)
    };
    if width < floor.0 || height < floor.1 {
        (width, height) = if floor.1 * rect.width > floor.0 * rect.height {
            by_height(floor.1)
        } else {
            by_width(floor.0)
        };
    }
    Rect {
        x: if point.0 >= anchor_x {
            anchor_x
        } else {
            anchor_x - width
        },
        y: if point.1 >= anchor_y {
            anchor_y
        } else {
            anchor_y - height
        },
        width,
        height,
    }
}

fn opposite(corner: Corner) -> Corner {
    match corner {
        Corner::BottomLeft => Corner::TopRight,
        Corner::BottomRight => Corner::TopLeft,
        Corner::TopLeft => Corner::BottomRight,
        Corner::TopRight => Corner::BottomLeft,
    }
}

/// The change a drag in progress asks of `annotation`, in the core's terms:
/// what `pdf_annotate::change_annotation` builds the committed command from,
/// so the core — not this shell — decides whether the annotation may take it
/// (a locked comment may not). `None` for a resize of an annotation with no
/// rect to resize.
pub(crate) fn drag_change(
    annotation: &Annotation,
    drag: &AnnotationDrag,
) -> Option<AnnotationChange> {
    Some(match drag.mode {
        AnnotationDragMode::Move => AnnotationChange::Move {
            dx: drag.current.0 - drag.origin.0,
            dy: drag.current.1 - drag.origin.1,
        },
        AnnotationDragMode::Resize(corner) => {
            let floor = match &annotation.kind {
                AnnotationKind::FreeText { style, .. } => pdf_annotate::min_free_text_size(style),
                _ => (MIN_TRACED_PT, MIN_TRACED_PT),
            };
            let original = bounds(annotation)?;
            AnnotationChange::Resize(if drag.lock_aspect {
                aspect_locked_rect(original, corner, drag.current, floor)
            } else {
                resized_rect_at_least(original, corner, drag.current, floor)
            })
        }
    })
}

/// Applies a drag in progress to a copy of the annotation: [`drag_change`]
/// worked out on the geometry alone, with no say from a lock. What the
/// geometry tests pin; the canvas and the commit both go through the core
/// (`gesture::drag_command`).
#[cfg(test)]
pub(crate) fn dragged(annotation: &Annotation, drag: &AnnotationDrag) -> Option<Annotation> {
    let mut moved = annotation.clone();
    match drag_change(annotation, drag)? {
        AnnotationChange::Move { dx, dy } => {
            pdf_annotate::move_annotation(&mut moved, dx, dy).ok()?
        }
        AnnotationChange::Resize(rect) => pdf_annotate::resize_annotation(&mut moved, rect).ok()?,
        _ => return None,
    }
    Some(moved)
}

/// Slides `rect` back inside the `visible` page, shrinking it only when it is
/// bigger than the page. PDF space, y up.
///
/// A click near an edge asks for a default-sized box that hangs off the page;
/// the box that lands should still be all there, and still the size asked
/// for whenever the page can hold it.
pub(super) fn clamped_to_page(rect: Rect, visible: VisibleBounds) -> Rect {
    let width = rect.width.min(visible.width());
    let height = rect.height.min(visible.height());
    let (left, bottom) = (visible.left, visible.bottom);
    Rect {
        x: rect.x.clamp(left, (visible.right - width).max(left)),
        y: rect.y.clamp(bottom, (visible.top - height).max(bottom)),
        width,
        height,
    }
}

/// The one rect enclosing every rect in `rects`, or `None` for none.
///
/// What a comment on selected text highlights: the model's `Highlight` holds
/// a single rect (no `/QuadPoints` yet), and a comment is one thread with one
/// anchor, so a selection over several lines is marked by the box around them.
pub(super) fn enclosing(rects: impl IntoIterator<Item = Rect>) -> Option<Rect> {
    rects.into_iter().reduce(|a, b| {
        let (left, bottom) = (a.x.min(b.x), a.y.min(b.y));
        let right = (a.x + a.width).max(b.x + b.width);
        let top = (a.y + a.height).max(b.y + b.height);
        Rect {
            x: left,
            y: bottom,
            width: right - left,
            height: top - bottom,
        }
    })
}

/// Where a sticky note's icon goes: [`NOTE_ICON_PT`] square, in the top-left
/// corner of the note's `rect`. PDF space, bottom-left origin, so the top is
/// `y + height`.
///
/// A note made at the icon size is its own icon. One with a bigger rect — made
/// by another viewer, or here before notes were icon-sized — keeps that rect
/// for hit-testing and its tooltip, and shows the icon in its corner.
pub(crate) fn note_icon_rect(rect: Rect) -> Rect {
    Rect {
        x: rect.x,
        y: rect.y + rect.height - NOTE_ICON_PT,
        width: NOTE_ICON_PT,
        height: NOTE_ICON_PT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::annotations::test_support::{built, click, drag, rect_of};
    use crate::app::state::Tool;
    use pdf_render::PagePlacement;

    /// The whole point of the placement gesture: the annotation lands where
    /// the user dragged, not at a fixed rect.
    #[test]
    fn a_drag_places_the_annotation_where_it_was_drawn() {
        let rect = rect_of(&built(&drag(
            Tool::Highlight,
            (120.0, 400.0),
            (300.0, 460.0),
        )));

        assert_eq!((rect.x, rect.y), (120.0, 400.0));
        assert_eq!((rect.width, rect.height), (180.0, 60.0));
    }

    /// PDF space has a bottom-left origin, so a drag "down and left" on screen
    /// still has to normalise into the same rectangle.
    #[test]
    fn a_drag_in_any_direction_produces_the_same_rect() {
        let forward = rect_of(&built(&drag(Tool::Shape, (120.0, 400.0), (300.0, 460.0))));
        let backward = rect_of(&built(&drag(Tool::Shape, (300.0, 460.0), (120.0, 400.0))));

        assert_eq!((forward.x, forward.y), (backward.x, backward.y));
        assert_eq!(
            (forward.width, forward.height),
            (backward.width, backward.height)
        );
    }

    /// A click is a legitimate way to drop an annotation; it must not produce
    /// a zero-size one the user can never select again.
    #[test]
    fn a_click_places_a_default_sized_annotation_at_the_pointer() {
        let rect = rect_of(&built(&click(Tool::Shape, (200.0, 500.0))));
        let (width, height) = CLICK_SIZE_PT;

        assert_eq!((rect.width, rect.height), (width, height));
        // Anchored by its top-left corner, which in PDF space is `y - height`.
        assert_eq!((rect.x, rect.y), (200.0, 500.0 - height));
    }

    /// A sticky note is its icon: a click leaves a rect the size of the
    /// glyph the overlay paints, not a text-sized box the icon sits in a
    /// corner of.
    #[test]
    fn a_clicked_note_is_icon_sized_with_its_top_left_at_the_pointer() {
        let rect = rect_of(&built(&click(Tool::TextNote, (200.0, 500.0))));

        assert_eq!((rect.width, rect.height), (NOTE_ICON_PT, NOTE_ICON_PT));
        assert_eq!((rect.x, rect.y), (200.0, 500.0 - NOTE_ICON_PT));
    }

    /// A note made elsewhere, or before notes were icon-sized, keeps its own
    /// rect; the icon goes in that rect's top-left corner (PDF space, so the
    /// top is `y + height`).
    #[test]
    fn a_note_icon_sits_at_the_top_left_of_a_bigger_note() {
        let icon = note_icon_rect(a_rect(100.0, 500.0, 144.0, 36.0));

        assert_eq!(icon, a_rect(100.0, 516.0, NOTE_ICON_PT, NOTE_ICON_PT));
    }

    #[test]
    fn an_icon_sized_note_is_its_own_icon() {
        let note = a_rect(100.0, 500.0, NOTE_ICON_PT, NOTE_ICON_PT);

        assert_eq!(note_icon_rect(note), note);
    }

    #[test]
    fn a_press_that_barely_moves_is_treated_as_a_click() {
        let barely = drag(Tool::Shape, (200.0, 500.0), (201.0, 500.5));
        let rect = rect_of(&built(&barely));

        assert_eq!((rect.width, rect.height), CLICK_SIZE_PT);
    }

    /// The bug this pair exists for: sweeping a highlight along a line of text
    /// is deliberately wide and shallow. Judging each axis on its own called
    /// that a click and swapped in a default-sized box mid-gesture, and moving
    /// up and down across the threshold made the preview flip back and forth.
    #[test]
    fn a_wide_shallow_sweep_is_a_drag_not_a_click() {
        let sweep = drag(Tool::Highlight, (100.0, 500.0), (400.0, 502.0));

        assert!(is_a_drag(&sweep));
        let rect = rect_of(&built(&sweep));
        assert_eq!(rect.x, 100.0);
        assert_eq!(rect.width, 300.0);
        assert_ne!((rect.width, rect.height), CLICK_SIZE_PT);
    }

    /// Every point of a sweep past the click threshold must keep tracing, so
    /// the preview never changes identity while the pointer is down.
    #[test]
    fn a_sweep_never_flips_back_to_a_click_as_it_grows() {
        for x in [110.0, 150.0, 200.0, 300.0, 400.0] {
            for y in [498.0, 500.0, 502.0, 505.0] {
                let sweep = drag(Tool::Highlight, (100.0, 500.0), (x, y));
                assert!(is_a_drag(&sweep), "sweep to ({x}, {y}) must stay a drag");
            }
        }
    }

    /// A rule is a line. Sweeping right with a shaky hand must still leave a
    /// straight one at the height the pointer went down.
    #[test]
    fn a_rule_swept_sideways_stays_on_the_press_point() {
        for tool in [Tool::Underline, Tool::Strikeout] {
            let shaky = drag(tool, (100.0, 500.0), (300.0, 537.0));
            let rect = rect_of(&built(&shaky));

            assert_eq!(rect.y, 500.0, "{tool:?} must not follow vertical drift");
            assert_eq!(rect.height, RULE_BAND_PT, "{tool:?} must stay a line");
            assert_eq!(rect.width, 200.0, "{tool:?} must follow the sweep");
        }
    }

    #[test]
    fn vertical_drift_changes_nothing_about_a_rule() {
        let straight = rect_of(&built(&drag(
            Tool::Underline,
            (100.0, 500.0),
            (300.0, 500.0),
        )));

        for drift in [-40.0, -5.0, 5.0, 40.0] {
            let wobbled = rect_of(&built(&drag(
                Tool::Underline,
                (100.0, 500.0),
                (300.0, 500.0 + drift),
            )));

            assert_eq!(
                (wobbled.x, wobbled.y, wobbled.width, wobbled.height),
                (straight.x, straight.y, straight.width, straight.height),
                "a drift of {drift} must not move the rule"
            );
        }
    }

    /// The rule treatment must not leak into the band-shaped tools.
    #[test]
    fn a_highlight_still_uses_both_axes() {
        let rect = rect_of(&built(&drag(
            Tool::Highlight,
            (100.0, 500.0),
            (300.0, 540.0),
        )));

        assert_eq!(rect.height, 40.0);
    }

    #[test]
    fn a_clicked_rule_lands_on_the_pointer_not_below_it() {
        let rect = rect_of(&built(&click(Tool::Underline, (200.0, 500.0))));

        assert_eq!(rect.y, 500.0);
        assert_eq!(rect.height, RULE_BAND_PT);
        assert_eq!(rect.width, CLICK_SIZE_PT.0);
    }

    #[test]
    fn a_flat_sweep_still_leaves_something_selectable() {
        let flat = drag(Tool::Highlight, (100.0, 500.0), (400.0, 500.0));
        let rect = traced_rect(&flat);

        assert_eq!(rect.width, 300.0);
        assert_eq!(rect.height, MIN_TRACED_PT);
    }

    fn a_rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn a_press_inside_an_annotation_hits_it_and_one_outside_does_not() {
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

    /// Pulling a corner must hold the opposite one still — otherwise the
    /// annotation slides while it resizes and the user chases it.
    #[test]
    fn a_resize_holds_the_opposite_corner_still() {
        let rect = a_rect(100.0, 500.0, 200.0, 40.0);

        let grown = resized_rect(rect, Corner::TopRight, (400.0, 600.0));

        assert_eq!((grown.x, grown.y), (100.0, 500.0), "anchor must not move");
        assert_eq!((grown.width, grown.height), (300.0, 100.0));
    }

    #[test]
    fn dragging_a_corner_past_its_opposite_flips_rather_than_inverts() {
        let rect = a_rect(100.0, 500.0, 200.0, 40.0);

        // TopRight dragged below-left of the anchored BottomLeft corner.
        let flipped = resized_rect(rect, Corner::TopRight, (40.0, 460.0));

        assert!(flipped.width > 0.0 && flipped.height > 0.0);
        assert_eq!((flipped.x, flipped.y), (40.0, 460.0));
    }

    #[test]
    fn a_move_drag_shifts_the_annotation_by_the_pointer_delta() {
        let annotation = built(&drag(Tool::Shape, (100.0, 500.0), (200.0, 560.0)));
        let moved = dragged(
            &annotation,
            &AnnotationDrag {
                id: annotation.id,
                mode: AnnotationDragMode::Move,
                origin: (150.0, 520.0),
                current: (170.0, 495.0),
                lock_aspect: false,
            },
        )
        .expect("a shape can be moved");

        let before = bounds(&annotation).expect("shape has bounds");
        let after = bounds(&moved).expect("shape has bounds");

        assert_eq!((after.x - before.x, after.y - before.y), (20.0, -25.0));
        assert_eq!((after.width, after.height), (before.width, before.height));
    }

    /// Ink has no rect to reshape, so it reports bounds for hit-testing and
    /// moving but must refuse a resize rather than squash its polyline.
    #[test]
    fn ink_can_be_moved_but_not_resized() {
        let ink = built(&drag(Tool::Ink, (10.0, 10.0), (60.0, 40.0)));
        let handle = AnnotationDrag {
            id: ink.id,
            mode: AnnotationDragMode::Resize(Corner::TopRight),
            origin: (60.0, 40.0),
            current: (90.0, 70.0),
            lock_aspect: false,
        };

        assert!(bounds(&ink).is_some(), "ink still reports bounds");
        assert!(dragged(&ink, &handle).is_none(), "ink refuses a resize");
        assert!(dragged(
            &ink,
            &AnnotationDrag {
                mode: AnnotationDragMode::Move,
                ..handle
            }
        )
        .is_some());
    }

    #[test]
    fn ink_bounds_cover_every_point_of_the_stroke() {
        let mut placement = drag(Tool::Ink, (10.0, 10.0), (60.0, 40.0));
        placement.points = vec![(10.0, 30.0), (35.0, 10.0), (60.0, 40.0)];
        let ink = built(&placement);

        let rect = bounds(&ink).expect("ink has bounds");

        assert_eq!((rect.x, rect.y), (10.0, 10.0));
        assert_eq!((rect.width, rect.height), (50.0, 30.0));
    }

    #[test]
    fn a_click_with_the_text_box_tool_places_a_200_by_50_box_at_the_pointer() {
        let rect = rect_of(&built(&click(Tool::FreeText, (200.0, 500.0))));

        assert_eq!((rect.width, rect.height), FREE_TEXT_CLICK_SIZE_PT);
        assert_eq!((rect.x, rect.y), (200.0, 450.0));
    }

    #[test]
    fn a_drag_with_the_text_box_tool_uses_the_dragged_rect() {
        let rect = rect_of(&built(&drag(
            Tool::FreeText,
            (100.0, 400.0),
            (300.0, 460.0),
        )));

        assert_eq!((rect.x, rect.y), (100.0, 400.0));
        assert_eq!((rect.width, rect.height), (200.0, 60.0));
    }

    #[test]
    fn a_drag_below_the_core_minimum_is_floored_at_it() {
        let (min_width, min_height) =
            pdf_annotate::min_free_text_size(&pdf_annotate::default_free_text_style());
        let sliver = traced_rect(&drag(Tool::FreeText, (100.0, 400.0), (110.0, 410.0)));

        assert_eq!((sliver.width, sliver.height), (min_width, min_height));
    }

    #[test]
    fn a_text_box_reports_its_rect_as_its_bounds() {
        let annotation = free_text_with(a_rect(100.0, 450.0, 200.0, 50.0));

        assert_eq!(bounds(&annotation), Some(a_rect(100.0, 450.0, 200.0, 50.0)));
    }

    /// A comment the file carried is drawn by pdfium, not the overlay — but
    /// it still sits somewhere on the page, and a click there must reach it.
    #[test]
    fn a_file_comment_reports_its_rect_as_its_bounds() {
        let rect = a_rect(300.0, 700.0, 20.0, 20.0);
        let comment = crate::app::test_fixtures::a_file_comment(
            1,
            pdf_document::PageId(0),
            rect,
            "From the file",
        );

        assert_eq!(bounds(&comment), Some(rect));
    }

    /// Any other comment the file carried — a highlight, a box, a callout —
    /// covers page content the user still selects text in: a press there
    /// must fall through to the text, as it did before such comments were
    /// clickable. Only the icon-like ones (a note, an attachment, a sound)
    /// are hit-tested.
    #[test]
    fn only_an_icon_like_file_comment_reports_bounds() {
        let rect = a_rect(100.0, 500.0, 200.0, 12.0);
        let with_subtype = |subtype: &str| {
            let mut comment = crate::app::test_fixtures::a_file_comment(
                1,
                pdf_document::PageId(0),
                rect,
                "From the file",
            );
            if let AnnotationKind::FileComment { subtype: s, .. } = &mut comment.kind {
                *s = subtype.to_owned();
            }
            comment
        };

        for icon in ["Text", "FileAttachment", "Sound"] {
            assert_eq!(bounds(&with_subtype(icon)), Some(rect), "{icon}");
        }
        for covering in ["Highlight", "Square", "FreeText", "Underline", "Ink"] {
            assert_eq!(bounds(&with_subtype(covering)), None, "{covering}");
        }
    }

    fn free_text_with(rect: Rect) -> Annotation {
        pdf_annotate::free_text(
            pdf_document::AnnotationId(1),
            pdf_document::PageId(0),
            rect,
            "Hello there",
        )
        .expect("valid text box")
    }

    #[test]
    fn a_resize_drag_that_ends_below_the_minimum_is_clamped_never_degenerate() {
        let (min_width, min_height) =
            pdf_annotate::min_free_text_size(&pdf_annotate::default_free_text_style());
        let annotation = free_text_with(a_rect(100.0, 500.0, 200.0, 50.0));
        let squeezed = dragged(
            &annotation,
            &AnnotationDrag {
                id: annotation.id,
                mode: AnnotationDragMode::Resize(Corner::TopRight),
                origin: (300.0, 550.0),
                current: (101.0, 501.0),
                lock_aspect: false,
            },
        )
        .expect("a text box clamps instead of refusing");

        let rect = bounds(&squeezed).expect("rect");
        assert_eq!((rect.x, rect.y), (100.0, 500.0), "anchor must not move");
        assert_eq!((rect.width, rect.height), (min_width, min_height));
    }

    #[test]
    fn a_clamped_resize_keeps_to_the_side_of_the_anchor_the_pointer_is_on() {
        let rect = resized_rect_at_least(
            a_rect(100.0, 500.0, 200.0, 50.0),
            Corner::TopRight,
            (95.0, 495.0),
            (16.0, 18.0),
        );

        assert_eq!((rect.x, rect.y), (84.0, 482.0));
        assert_eq!((rect.width, rect.height), (16.0, 18.0));
    }

    #[test]
    fn moving_a_text_box_keeps_its_size() {
        let annotation = free_text_with(a_rect(100.0, 500.0, 200.0, 50.0));
        let moved = dragged(
            &annotation,
            &AnnotationDrag {
                id: annotation.id,
                mode: AnnotationDragMode::Move,
                origin: (150.0, 520.0),
                current: (160.0, 500.0),
                lock_aspect: false,
            },
        )
        .expect("a text box moves");

        let rect = bounds(&moved).expect("rect");
        assert_eq!((rect.x, rect.y), (110.0, 480.0));
        assert_eq!((rect.width, rect.height), (200.0, 50.0));
    }

    fn letter() -> VisibleBounds {
        PagePlacement::upright(612.0, 792.0, 1.0).visible()
    }

    #[test]
    fn a_box_is_held_to_the_page_wherever_the_page_starts() {
        let page = PagePlacement {
            origin_x_pt: 40.0,
            origin_y_pt: -25.0,
            ..PagePlacement::upright(612.0, 792.0, 1.0)
        }
        .visible();

        let low = clamped_to_page(a_rect(0.0, -90.0, 200.0, 50.0), page);
        assert_eq!((low.x, low.y), (40.0, -25.0));
        let high = clamped_to_page(a_rect(900.0, 900.0, 200.0, 50.0), page);
        assert_eq!((high.x, high.y), (452.0, 717.0));
    }

    #[test]
    fn a_box_hanging_off_the_page_is_slid_back_in_at_the_same_size() {
        let rect = clamped_to_page(a_rect(500.0, -10.0, 200.0, 50.0), letter());

        assert_eq!((rect.x, rect.y), (412.0, 0.0));
        assert_eq!((rect.width, rect.height), (200.0, 50.0));
    }

    #[test]
    fn a_box_inside_the_page_is_left_alone() {
        let inside = a_rect(100.0, 100.0, 200.0, 50.0);

        assert_eq!(clamped_to_page(inside, letter()), inside);
    }

    #[test]
    fn the_lines_of_a_selection_are_enclosed_by_one_rect() {
        let rect = enclosing([
            a_rect(120.0, 500.0, 200.0, 12.0),
            a_rect(100.0, 486.0, 150.0, 12.0),
        ]);

        assert_eq!(rect, Some(a_rect(100.0, 486.0, 220.0, 26.0)));
        assert_eq!(enclosing([]), None);
    }

    #[test]
    fn a_box_bigger_than_the_page_shrinks_to_it() {
        let rect = clamped_to_page(a_rect(0.0, 0.0, 900.0, 50.0), letter());

        assert_eq!((rect.x, rect.width), (0.0, 612.0));
    }

    fn shape_drag(origin: (f64, f64), end: (f64, f64), lock_aspect: bool) -> Rect {
        let mut placement = drag(Tool::Shape, origin, end);
        placement.lock_aspect = lock_aspect;
        traced_rect(&placement)
    }

    /// Shift squares a shape from the press point toward the pointer, the
    /// side following the larger extent, whichever way the pointer went.
    #[test]
    fn a_locked_shape_drag_traces_a_square_in_every_direction() {
        for (end, x, y) in [
            ((160.0, 130.0), 100.0, 100.0),
            ((40.0, 130.0), 40.0, 100.0),
            ((160.0, 70.0), 100.0, 40.0),
            ((40.0, 70.0), 40.0, 40.0),
        ] {
            let rect = shape_drag((100.0, 100.0), end, true);
            assert_eq!(rect, a_rect(x, y, 60.0, 60.0), "towards {end:?}");
        }
    }

    #[test]
    fn a_locked_shape_drag_follows_the_taller_extent_too() {
        assert_eq!(
            shape_drag((100.0, 100.0), (80.0, 190.0), true),
            a_rect(10.0, 100.0, 90.0, 90.0)
        );
    }

    #[test]
    fn an_unlocked_shape_drag_is_left_free() {
        assert_eq!(
            shape_drag((100.0, 100.0), (160.0, 130.0), false),
            a_rect(100.0, 100.0, 60.0, 30.0)
        );
    }

    #[test]
    fn a_locked_shape_drag_that_never_moved_floors_to_a_square() {
        assert_eq!(
            shape_drag((100.0, 100.0), (100.0, 100.0), true),
            a_rect(100.0, 100.0, MIN_TRACED_PT, MIN_TRACED_PT)
        );
    }

    #[test]
    fn square_corner_keeps_the_pointer_side_of_each_axis() {
        assert_eq!(square_corner((0.0, 0.0), (3.0, -7.0)), (7.0, -7.0));
        assert_eq!(square_corner((0.0, 0.0), (-9.0, 2.0)), (-9.0, 9.0));
        assert_eq!(square_corner((5.0, 5.0), (5.0, 5.0)), (5.0, 5.0));
    }

    /// Every corner, pulled out by (400, 60) from its anchor: the wider pull
    /// wins and a 200x50 rect grows to 400x100, the anchor held still.
    #[test]
    fn a_locked_resize_keeps_the_ratio_from_every_corner() {
        let rect = a_rect(100.0, 500.0, 200.0, 50.0);
        for corner in Corner::ALL {
            let (anchor_x, anchor_y) = corner_point(rect, opposite(corner));
            let (grabbed_x, grabbed_y) = corner_point(rect, corner);
            let sign = |grabbed: f64, anchor: f64| if grabbed > anchor { 1.0 } else { -1.0 };
            let point = (
                anchor_x + 400.0 * sign(grabbed_x, anchor_x),
                anchor_y + 60.0 * sign(grabbed_y, anchor_y),
            );
            let resized = aspect_locked_rect(rect, corner, point, (MIN_TRACED_PT, MIN_TRACED_PT));
            assert_eq!(
                (resized.width, resized.height),
                (400.0, 100.0),
                "{corner:?}"
            );
            assert_eq!(
                corner_point(resized, opposite(corner)),
                (anchor_x, anchor_y),
                "{corner:?}: the anchor must not move"
            );
        }
    }

    #[test]
    fn a_locked_resize_follows_the_taller_pull() {
        let resized = aspect_locked_rect(
            a_rect(100.0, 500.0, 200.0, 50.0),
            Corner::TopRight,
            (200.0, 700.0),
            (MIN_TRACED_PT, MIN_TRACED_PT),
        );
        assert_eq!(resized, a_rect(100.0, 500.0, 800.0, 200.0));
    }

    #[test]
    fn a_locked_resize_past_the_anchor_flips_and_keeps_the_ratio() {
        let resized = aspect_locked_rect(
            a_rect(100.0, 500.0, 200.0, 50.0),
            Corner::TopRight,
            (0.0, 480.0),
            (MIN_TRACED_PT, MIN_TRACED_PT),
        );
        assert_eq!(resized, a_rect(0.0, 475.0, 100.0, 25.0));
    }

    /// The floor scales the whole rect up rather than flooring one side, so
    /// the ratio survives a squeeze down to nothing.
    #[test]
    fn a_locked_resize_below_the_floor_keeps_the_ratio() {
        let resized = aspect_locked_rect(
            a_rect(100.0, 500.0, 200.0, 50.0),
            Corner::TopRight,
            (101.0, 501.0),
            (16.0, 18.0),
        );
        assert_eq!(resized, a_rect(100.0, 500.0, 72.0, 18.0));
    }

    #[test]
    fn a_locked_resize_of_a_flat_rect_falls_back_to_the_free_resize() {
        let flat = a_rect(100.0, 500.0, 200.0, 0.0);
        let floor = (MIN_TRACED_PT, MIN_TRACED_PT);
        assert_eq!(
            aspect_locked_rect(flat, Corner::TopRight, (400.0, 560.0), floor),
            resized_rect_at_least(flat, Corner::TopRight, (400.0, 560.0), floor)
        );
    }

    /// A hairline's ratio is not worth keeping: holding it would turn the
    /// floor or a small pull into a rect thousands of points wide.
    #[test]
    fn a_locked_resize_of_a_near_flat_rect_falls_back_to_the_free_resize() {
        let floor = (MIN_TRACED_PT, MIN_TRACED_PT);
        for (thin, point) in [
            (a_rect(100.0, 500.0, 200.0, 0.001), (101.0, 501.0)),
            (a_rect(100.0, 500.0, 200.0, 0.001), (150.0, 900.0)),
            (a_rect(100.0, 500.0, 0.001, 200.0), (900.0, 650.0)),
        ] {
            let resized = aspect_locked_rect(thin, Corner::TopRight, point, floor);
            assert_eq!(
                resized,
                resized_rect_at_least(thin, Corner::TopRight, point, floor)
            );
            assert!(resized.width.is_finite() && resized.width < 1_000.0);
            assert!(resized.height.is_finite() && resized.height < 1_000.0);
        }
    }

    #[test]
    fn a_locked_resize_drag_commits_the_original_ratio() {
        let annotation = built(&drag(Tool::Shape, (100.0, 500.0), (200.0, 560.0)));
        let drag = |lock_aspect| AnnotationDrag {
            id: annotation.id,
            mode: AnnotationDragMode::Resize(Corner::TopRight),
            origin: (200.0, 560.0),
            current: (400.0, 580.0),
            lock_aspect,
        };
        let before = bounds(&annotation).unwrap();
        let locked = bounds(&dragged(&annotation, &drag(true)).unwrap()).unwrap();
        let free = bounds(&dragged(&annotation, &drag(false)).unwrap()).unwrap();
        let ratio = |rect: Rect| rect.width / rect.height;
        assert!((ratio(locked) - ratio(before)).abs() < 1e-9, "{locked:?}");
        assert_eq!((locked.x, locked.y), (before.x, before.y));
        assert_eq!(locked.width, free.width, "the wider pull sets the size");
        assert_ne!(ratio(free), ratio(before));
    }

    #[test]
    fn a_locked_move_is_still_a_plain_move() {
        let annotation = built(&drag(Tool::Shape, (100.0, 500.0), (200.0, 560.0)));
        let moved = dragged(
            &annotation,
            &AnnotationDrag {
                id: annotation.id,
                mode: AnnotationDragMode::Move,
                origin: (150.0, 520.0),
                current: (170.0, 495.0),
                lock_aspect: true,
            },
        )
        .unwrap();
        let before = bounds(&annotation).unwrap();
        let after = bounds(&moved).unwrap();
        assert_eq!((after.x - before.x, after.y - before.y), (20.0, -25.0));
        assert_eq!((after.width, after.height), (before.width, before.height));
    }
}

//! Ruler guides (issue #857). Press on the top ruler and drag onto a page for
//! a horizontal guide, on the left ruler for a vertical one. Drag a guide to
//! move it, and back onto its ruler to remove it; "Clear guides" beside the
//! Rulers toggle removes them all. Display only: the list lives on the
//! document's session, so each tab keeps its own, and nothing reaches the
//! PDF or the undo log.
//!
//! ## Where a guide is
//!
//! A guide belongs to the page it was dropped on: that page's index and an
//! offset in points from the page's **displayed** top edge (horizontal) or
//! left edge (vertical) — the origin the rulers count from, each sheet
//! starting at zero. Zoom and scroll only move where the page is drawn, so the
//! guide stays on the same spot of the paper, and pages of other sizes never
//! show it. The page is the one whose row holds the pointer; a vertical guide
//! must also fall within that page's width. A drop between pages or off a
//! page's side places nothing, and a guide being moved goes back. The index
//! is a page position: moving pages in Organize does not carry guides along.
//!
//! Guides are shown, and can be moved, only while the rulers are on.

use gtk::prelude::*;
use gtk::{cairo, gdk, graphene, EventSequenceState, GestureDrag, Overlay, PropagationPhase};
use pdf_render::{PagePlacement, PageRotation};

use super::i18n::length;
use super::measure_unit::MeasureUnit;
use super::state::{DocumentSession, PageSlot, Viewer};

type Point = (f64, f64);

/// How near a press must land to pick a guide up, in logical pixels.
const GRAB_PX: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axis {
    /// A line across the page at a height, pulled from the top ruler.
    Horizontal,
    /// A line down the page at a distance from its left edge, pulled from
    /// the left ruler.
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Guide {
    pub(crate) page_index: usize,
    pub(crate) axis: Axis,
    /// Points from the page's displayed top edge (horizontal) or left edge
    /// (vertical).
    pub(crate) offset: f64,
}

impl Guide {
    /// The readout while dragging, built at draw time so a unit change
    /// relabels a drag in progress.
    pub(crate) fn label(self, unit: MeasureUnit) -> String {
        length(unit, self.offset)
    }

    /// The pixel-aligned line this guide draws on a page `size` logical
    /// pixels big, at `factor` pixels per point.
    pub(crate) fn segment(self, factor: f64, size: Point) -> (Point, Point) {
        let at = (self.offset * factor).floor() + 0.5;
        match self.axis {
            Axis::Horizontal => ((0.0, at), (size.0, at)),
            Axis::Vertical => ((at, 0.0), (at, size.1)),
        }
    }

    /// This guide as a line in the unrotated PDF space content rects live
    /// in: which PDF axis it fixes (0 for x, 1 for y) and where. PDF y counts
    /// up from the bottom, and a quarter turn makes a vertical guide fix y.
    pub(crate) fn pdf_line(self, page: PagePlacement) -> (usize, f64) {
        let visible = page.visible();
        let from_left = (0, visible.left + self.offset);
        let from_right = (0, visible.right - self.offset);
        let from_bottom = (1, visible.bottom + self.offset);
        let from_top = (1, visible.top - self.offset);
        match (page.rotation, self.axis) {
            (PageRotation::None, Axis::Vertical) => from_left,
            (PageRotation::None, Axis::Horizontal) => from_top,
            (PageRotation::Clockwise90, Axis::Vertical) => from_bottom,
            (PageRotation::Clockwise90, Axis::Horizontal) => from_left,
            (PageRotation::Clockwise180, Axis::Vertical) => from_right,
            (PageRotation::Clockwise180, Axis::Horizontal) => from_bottom,
            (PageRotation::Clockwise270, Axis::Vertical) => from_top,
            (PageRotation::Clockwise270, Axis::Horizontal) => from_right,
        }
    }

    /// How far `point`, in the page's points, is from this guide.
    fn distance(self, point: Point) -> f64 {
        match self.axis {
            Axis::Horizontal => (point.1 - self.offset).abs(),
            Axis::Vertical => (point.0 - self.offset).abs(),
        }
    }
}

/// One document's guides, in the order they were placed.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Guides(Vec<Guide>);

impl Guides {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn push(&mut self, guide: Guide) {
        self.0.push(guide);
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    /// The guides on one page: what drawing and snapping ask for.
    pub(crate) fn on_page(&self, page_index: usize) -> impl Iterator<Item = Guide> + '_ {
        self.0
            .iter()
            .copied()
            .filter(move |guide| guide.page_index == page_index)
    }

    /// Takes out the guide on `page_index` nearest `point` (page points), if
    /// it is no further than `tolerance` points.
    pub(crate) fn take_near(
        &mut self,
        page_index: usize,
        point: Point,
        tolerance: f64,
    ) -> Option<Guide> {
        let (index, _) = self
            .0
            .iter()
            .enumerate()
            .filter(|(_, guide)| guide.page_index == page_index)
            .map(|(index, guide)| (index, guide.distance(point)))
            .filter(|(_, distance)| *distance <= tolerance)
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        Some(self.0.remove(index))
    }
}

/// Guide positions a drag can snap to: PDF x lines, then PDF y lines.
pub(crate) type SnapLines = [Vec<f64>; 2];

/// The guides a drag on `page_index` snaps to (issue #859), or `None` when
/// the page has none or the rulers, and with them the guides, are hidden.
pub(crate) fn snap_lines(
    viewer: &Viewer,
    session: &DocumentSession,
    page_index: usize,
) -> Option<SnapLines> {
    if !viewer.rulers.shown() {
        return None;
    }
    let page = session.pages.get(page_index)?.placement();
    let mut lines = SnapLines::default();
    for guide in session.guides.on_page(page_index) {
        let (axis, at) = guide.pdf_line(page);
        lines[axis].push(at);
    }
    lines.iter().any(|axis| !axis.is_empty()).then_some(lines)
}

/// Shows the rulers and places `guide`, as dragging one out would.
#[cfg(test)]
pub(crate) fn place_for_test(viewer: &Viewer, guide: Guide) {
    // The rulers are offered only once a page's size is shown.
    viewer.page_dimensions.set_visible(true);
    viewer.rulers.toggle.set_active(true);
    assert!(viewer.rulers.shown());
    let mut state = viewer.state.borrow_mut();
    state
        .session
        .as_mut()
        .expect("a session")
        .guides
        .push(guide);
}

/// A page as laid out on the canvas, in the canvas's logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PageBox {
    pub(crate) index: usize,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    /// Logical pixels per point.
    pub(crate) factor: f64,
}

impl PageBox {
    fn holds_row(&self, y: f64) -> bool {
        (self.y..=self.y + self.height).contains(&y)
    }

    fn holds_column(&self, x: f64) -> bool {
        (self.x..=self.x + self.width).contains(&x)
    }

    /// `point` in this page's points from its displayed top-left corner.
    fn local(&self, point: Point) -> Point {
        (
            (point.0 - self.x) / self.factor,
            (point.1 - self.y) / self.factor,
        )
    }
}

/// What releasing a guide drag at a point would do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Target {
    Place(Guide),
    /// Back on its own ruler.
    Remove,
    /// Between pages, or off a page's side.
    Nowhere,
}

/// Where a guide along `axis` dragged to `point` lands. `point` and `pages`
/// are in the canvas's coordinates, whose origin is the corner the rulers
/// meet at: above it is the top ruler, left of it the left one.
pub(crate) fn target(axis: Axis, pages: &[PageBox], point: Point) -> Target {
    let on_own_ruler = match axis {
        Axis::Horizontal => point.1 < 0.0,
        Axis::Vertical => point.0 < 0.0,
    };
    if on_own_ruler {
        return Target::Remove;
    }
    let Some(page) = pages.iter().find(|page| page.holds_row(point.1)) else {
        return Target::Nowhere;
    };
    let (x, y) = page.local(point);
    let offset = match axis {
        Axis::Horizontal => y,
        Axis::Vertical if page.holds_column(point.0) => x,
        Axis::Vertical => return Target::Nowhere,
    };
    Target::Place(Guide {
        page_index: page.index,
        axis,
        offset,
    })
}

/// A guide being dragged. A moved guide is out of the session's list until
/// the drag ends.
pub(crate) struct Drag {
    session_id: u64,
    axis: Axis,
    original: Option<Guide>,
    pub(crate) target: Target,
    /// The pointer in the target page's logical pixels, for the readout.
    pointer: Point,
}

/// The pages on screen, laid out in `canvas`'s coordinates.
fn page_boxes(viewer: &Viewer, canvas: &gtk::Widget) -> Vec<PageBox> {
    let Ok(state) = viewer.state.try_borrow() else {
        return Vec::new();
    };
    let Some(session) = state.session.as_ref() else {
        return Vec::new();
    };
    let Some((first, last)) = session.last_visible else {
        return Vec::new();
    };
    session
        .pages
        .get(first..=last)
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(_, page)| page.budget.factor > 0.0)
        .filter_map(|(offset, page)| {
            let bounds = page.highlights.compute_bounds(canvas)?;
            Some(PageBox {
                index: first + offset,
                x: bounds.x().into(),
                y: bounds.y().into(),
                width: bounds.width().into(),
                height: bounds.height().into(),
                factor: page.budget.factor,
            })
        })
        .collect()
}

/// Starts a new guide from a ruler. Nothing while another drag runs.
pub(crate) fn start_new(viewer: &Viewer, axis: Axis) -> bool {
    let mut drag = viewer.rulers.guide_drag.borrow_mut();
    if drag.is_some() || !viewer.rulers.shown() {
        return false;
    }
    let Some(session_id) = session_id(viewer) else {
        return false;
    };
    *drag = Some(Drag {
        session_id,
        axis,
        original: None,
        target: Target::Nowhere,
        pointer: (0.0, 0.0),
    });
    true
}

/// Picks up the guide under `point`, in `canvas`'s coordinates, if any.
pub(crate) fn start_move(viewer: &Viewer, canvas: &gtk::Widget, point: Point) -> bool {
    if viewer.rulers.guide_drag.borrow().is_some() || !viewer.rulers.shown() {
        return false;
    }
    let pages = page_boxes(viewer, canvas);
    let Some(page) = pages
        .iter()
        .find(|page| page.holds_row(point.1) && page.holds_column(point.0))
    else {
        return false;
    };
    // Only a press on the page itself: a bar or scrollbar floating over a
    // guide keeps its own presses, as with the hand tool (`pan`).
    let picked = canvas.pick(point.0, point.1, gtk::PickFlags::DEFAULT);
    let guide = {
        let mut state = viewer.state.borrow_mut();
        let session_id = state.session_id;
        let Some(session) = state.session.as_mut() else {
            return false;
        };
        let on_page = session.pages.get(page.index).map(|slot| &slot.highlights);
        if picked
            .as_ref()
            .and_then(|w| w.downcast_ref::<gtk::DrawingArea>())
            != on_page
        {
            return false;
        }
        let guide = session
            .guides
            .take_near(page.index, page.local(point), GRAB_PX / page.factor);
        guide.map(|guide| (guide, session_id))
    };
    let Some((guide, session_id)) = guide else {
        return false;
    };
    *viewer.rulers.guide_drag.borrow_mut() = Some(Drag {
        session_id,
        axis: guide.axis,
        original: Some(guide),
        target: Target::Place(guide),
        pointer: (point.0 - page.x, point.1 - page.y),
    });
    redraw(viewer);
    true
}

/// Follows the pointer, at `point` in `canvas`'s coordinates.
pub(crate) fn drag_to(viewer: &Viewer, canvas: &gtk::Widget, point: Point) {
    let Some(axis) = viewer.rulers.guide_drag.borrow().as_ref().map(|d| d.axis) else {
        return;
    };
    let pages = page_boxes(viewer, canvas);
    let target = target(axis, &pages, point);
    let pointer = match target {
        Target::Place(guide) => pages
            .iter()
            .find(|page| page.index == guide.page_index)
            .map_or((0.0, 0.0), |page| (point.0 - page.x, point.1 - page.y)),
        _ => (0.0, 0.0),
    };
    if let Some(drag) = viewer.rulers.guide_drag.borrow_mut().as_mut() {
        drag.target = target;
        drag.pointer = pointer;
    }
    redraw(viewer);
}

/// Ends the drag where it is: placed, removed, or — between pages — a moved
/// guide back where it was.
pub(crate) fn finish(viewer: &Viewer) {
    end(viewer, true);
}

/// Ends the drag with nothing changed.
pub(crate) fn cancel(viewer: &Viewer) {
    end(viewer, false);
}

fn end(viewer: &Viewer, commit: bool) {
    let Some(drag) = viewer.rulers.guide_drag.borrow_mut().take() else {
        return;
    };
    let kept = match drag.target {
        Target::Place(guide) if commit => Some(guide),
        Target::Remove if commit => None,
        _ => drag.original,
    };
    if let Some(guide) = kept {
        let mut state = viewer.state.borrow_mut();
        if state.session_id == drag.session_id {
            if let Some(session) = state.session.as_mut() {
                session.guides.push(guide);
            }
        }
    }
    redraw(viewer);
}

/// Lifts the guides off the session a save reopen is about to replace.
pub(crate) fn take(viewer: &Viewer) -> Guides {
    let mut state = viewer.state.borrow_mut();
    state
        .session
        .as_mut()
        .map(|session| std::mem::take(&mut session.guides))
        .unwrap_or_default()
}

/// Puts [`take`]'s guides on the session the reopen installed.
pub(crate) fn restore(viewer: &Viewer, guides: Guides) {
    if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
        session.guides = guides;
    }
    sync_clear(viewer);
}

/// Removes every guide of the document on screen.
pub(crate) fn clear(viewer: &Viewer) {
    cancel(viewer);
    if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
        session.guides.clear();
    }
    redraw(viewer);
}

fn session_id(viewer: &Viewer) -> Option<u64> {
    let state = viewer.state.try_borrow().ok()?;
    state.session.as_ref().map(|_| state.session_id)
}

/// Repaints the pages on screen and brings "Clear guides" in line.
fn redraw(viewer: &Viewer) {
    if let Ok(state) = viewer.state.try_borrow() {
        if let Some(session) = state.session.as_ref() {
            if let Some((first, last)) = session.last_visible {
                for page in session.pages.get(first..=last).into_iter().flatten() {
                    page.highlights.queue_draw();
                }
            }
        }
    }
    sync_clear(viewer);
}

/// "Clear guides" is offered only when the document on screen has some.
pub(crate) fn sync_clear(viewer: &Viewer) {
    let any = viewer.state.try_borrow().is_ok_and(|state| {
        state
            .session
            .as_ref()
            .is_some_and(|session| !session.guides.is_empty())
    });
    viewer.rulers.clear.set_sensitive(any);
}

/// Paints page `page_index`'s guides, and the one being dragged onto it with
/// its position.
pub(crate) fn draw(
    viewer: &Viewer,
    cr: &cairo::Context,
    session: &DocumentSession,
    page_index: usize,
    page: &PageSlot,
) {
    if !viewer.rulers.shown() {
        return;
    }
    let drag = viewer.rulers.guide_drag.borrow();
    let dragged = drag.as_ref().and_then(|drag| match drag.target {
        Target::Place(guide) if guide.page_index == page_index => Some((guide, drag.pointer)),
        _ => None,
    });
    let factor = page.budget.factor;
    let size = (
        f64::from(page.width_pt) * factor,
        f64::from(page.height_pt) * factor,
    );
    let mut lines = session.guides.on_page(page_index).peekable();
    if lines.peek().is_none() && dragged.is_none() {
        return;
    }
    if cr.save().is_err() {
        return;
    }
    cr.set_source_rgba(0.0, 0.62, 0.86, 0.9);
    cr.set_line_width(1.0);
    for guide in lines.chain(dragged.map(|(guide, _)| guide)) {
        let (a, b) = guide.segment(factor, size);
        cr.move_to(a.0, a.1);
        cr.line_to(b.0, b.1);
    }
    let _ = cr.stroke();
    if let Some((guide, pointer)) = dragged {
        let ((x, y), _) = guide.segment(factor, size);
        let anchor = match guide.axis {
            Axis::Horizontal => (pointer.0, y),
            Axis::Vertical => (x, pointer.1),
        };
        super::selection::draw_label(
            cr,
            anchor,
            &guide.label(viewer.page_grid.unit()),
            size.0 as i32,
            size.1 as i32,
        );
    }
    let _ = cr.restore();
}

/// Wires the rulers as guide sources, the canvas as where guides move, and
/// "Clear guides".
pub(crate) fn connect(viewer: &Viewer, canvas: &Overlay) {
    let rulers = &viewer.rulers;
    for (area, axis) in [
        (&rulers.horizontal, Axis::Horizontal),
        (&rulers.vertical, Axis::Vertical),
    ] {
        let drag = GestureDrag::new();
        drag.set_button(gdk::BUTTON_PRIMARY);
        drag.connect_drag_begin({
            let viewer = viewer.clone();
            move |gesture, _, _| {
                let state = if start_new(&viewer, axis) {
                    EventSequenceState::Claimed
                } else {
                    EventSequenceState::Denied
                };
                gesture.set_state(state);
            }
        });
        drag.connect_drag_update({
            let viewer = viewer.clone();
            let canvas = canvas.clone().upcast::<gtk::Widget>();
            move |gesture, dx, dy| {
                let (Some((x, y)), Some(area)) = (gesture.start_point(), gesture.widget()) else {
                    return;
                };
                let point = graphene::Point::new((x + dx) as f32, (y + dy) as f32);
                if let Some(point) = area.compute_point(&canvas, &point) {
                    drag_to(&viewer, &canvas, (point.x().into(), point.y().into()));
                }
            }
        });
        connect_end(&drag, viewer);
        area.add_controller(drag);
    }

    // Capture phase on the canvas, like the hand tool: a press on a guide
    // never reaches the page's own gestures, and any other press is left to
    // them.
    let drag = GestureDrag::new();
    drag.set_button(gdk::BUTTON_PRIMARY);
    drag.set_propagation_phase(PropagationPhase::Capture);
    drag.connect_drag_begin({
        let viewer = viewer.clone();
        let canvas = canvas.clone().upcast::<gtk::Widget>();
        move |gesture, x, y| {
            let state = if start_move(&viewer, &canvas, (x, y)) {
                EventSequenceState::Claimed
            } else {
                EventSequenceState::Denied
            };
            gesture.set_state(state);
        }
    });
    drag.connect_drag_update({
        let viewer = viewer.clone();
        let canvas = canvas.clone().upcast::<gtk::Widget>();
        move |gesture, dx, dy| {
            if let Some((x, y)) = gesture.start_point() {
                drag_to(&viewer, &canvas, (x + dx, y + dy));
            }
        }
    });
    connect_end(&drag, viewer);
    canvas.add_controller(drag);

    rulers.toggle.connect_toggled({
        let viewer = viewer.clone();
        move |_| {
            cancel(&viewer);
            redraw(&viewer);
        }
    });
    rulers.clear.connect_clicked({
        let viewer = viewer.clone();
        move |_| clear(&viewer)
    });
    sync_clear(viewer);
}

fn connect_end(drag: &GestureDrag, viewer: &Viewer) {
    drag.connect_drag_end({
        let viewer = viewer.clone();
        move |_, _, _| finish(&viewer)
    });
    drag.connect_cancel({
        let viewer = viewer.clone();
        move |_, _| cancel(&viewer)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(index: usize, y: f64, width: f64, height: f64, factor: f64) -> PageBox {
        // Pages are centred in a 1000-pixel-wide column.
        PageBox {
            index,
            x: (1000.0 - width) / 2.0,
            y,
            width,
            height,
            factor,
        }
    }

    #[test]
    fn a_guide_fixes_the_pdf_axis_it_is_drawn_along_at_every_rotation() {
        use pdf_render::{place_point, PageRotation};
        for rotation in [
            PageRotation::None,
            PageRotation::Clockwise90,
            PageRotation::Clockwise180,
            PageRotation::Clockwise270,
        ] {
            let page = PagePlacement {
                rotation,
                origin_x_pt: -20.0,
                origin_y_pt: 7.75,
                ..PagePlacement::upright(300.0, 500.0, 2.0)
            };
            for (axis, offset) in [(Axis::Vertical, 37.0), (Axis::Horizontal, 41.0)] {
                let guide = Guide {
                    page_index: 0,
                    axis,
                    offset,
                };
                let (pdf_axis, at) = guide.pdf_line(page);
                for other in [13.0, 170.0] {
                    let mut point = [other, other];
                    point[pdf_axis] = at;
                    let shown = place_point((point[0], point[1]), page);
                    let shown = match axis {
                        Axis::Vertical => shown.0,
                        Axis::Horizontal => shown.1,
                    };
                    assert!(
                        (shown / page.scale - offset).abs() < 1e-9,
                        "{rotation:?} {axis:?}"
                    );
                }
            }
        }
    }

    /// A letter page over a landscape A4 one, at 1.5 pixels per point.
    fn mixed() -> [PageBox; 2] {
        [
            page(4, 10.0, 612.0 * 1.5, 792.0 * 1.5, 1.5),
            page(5, 10.0 + 792.0 * 1.5 + 12.0, 842.0 * 1.5, 595.0 * 1.5, 1.5),
        ]
    }

    #[test]
    fn a_guide_lands_on_the_page_whose_row_holds_the_pointer() {
        let [letter, a4] = mixed();
        assert_eq!(
            target(Axis::Horizontal, &[letter, a4], (500.0, letter.y + 150.0)),
            Target::Place(Guide {
                page_index: 4,
                axis: Axis::Horizontal,
                offset: 100.0,
            })
        );
        // The second page's own top is zero, whatever the first one's size.
        assert_eq!(
            target(Axis::Horizontal, &[letter, a4], (500.0, a4.y + 300.0)),
            Target::Place(Guide {
                page_index: 5,
                axis: Axis::Horizontal,
                offset: 200.0,
            })
        );
    }

    #[test]
    fn a_vertical_guide_counts_from_its_own_page_s_left_edge() {
        let [letter, a4] = mixed();
        // One pointer column is a different distance into each page.
        for (row, page) in [(letter.y + 5.0, letter), (a4.y + 5.0, a4)] {
            let Target::Place(guide) = target(Axis::Vertical, &[letter, a4], (300.0, row)) else {
                panic!("on page {}", page.index);
            };
            assert_eq!(guide.page_index, page.index);
            assert!((guide.offset - (300.0 - page.x) / 1.5).abs() < 1e-9);
        }
        // The landscape page is wider: a column beside the letter page is
        // off it, and on the landscape one.
        let beside = letter.x - 20.0;
        assert_eq!(
            target(Axis::Vertical, &[letter, a4], (beside, letter.y + 5.0)),
            Target::Nowhere
        );
        assert!(matches!(
            target(Axis::Vertical, &[letter, a4], (beside, a4.y + 5.0)),
            Target::Place(_)
        ));
    }

    #[test]
    fn its_own_ruler_removes_and_the_gap_places_nothing() {
        let pages = mixed();
        assert_eq!(
            target(Axis::Horizontal, &pages, (500.0, -3.0)),
            Target::Remove
        );
        assert_eq!(
            target(Axis::Vertical, &pages, (-3.0, 500.0)),
            Target::Remove
        );
        // The other ruler is not the guide's own.
        assert_eq!(
            target(Axis::Vertical, &pages, (500.0, -3.0)),
            Target::Nowhere
        );
        let gap = pages[0].y + pages[0].height + 6.0;
        assert_eq!(
            target(Axis::Horizontal, &pages, (500.0, gap)),
            Target::Nowhere
        );
        assert_eq!(
            target(Axis::Horizontal, &[], (500.0, 50.0)),
            Target::Nowhere
        );
    }

    #[test]
    fn a_guide_keeps_its_paper_spot_at_any_zoom() {
        let guide = Guide {
            page_index: 0,
            axis: Axis::Horizontal,
            offset: 72.0,
        };
        assert_eq!(
            guide.segment(1.0, (612.0, 792.0)),
            ((0.0, 72.5), (612.0, 72.5))
        );
        assert_eq!(
            guide.segment(2.0, (1224.0, 1584.0)),
            ((0.0, 144.5), (1224.0, 144.5))
        );
        let vertical = Guide {
            axis: Axis::Vertical,
            ..guide
        };
        assert_eq!(
            vertical.segment(0.5, (306.0, 396.0)),
            ((36.5, 0.0), (36.5, 396.0))
        );
    }

    #[test]
    fn the_readout_follows_the_unit() {
        let guide = Guide {
            page_index: 0,
            axis: Axis::Vertical,
            offset: 72.0,
        };
        assert_eq!(guide.label(MeasureUnit::Mm), "25.4 mm");
        assert_eq!(guide.label(MeasureUnit::Cm), "2.54 cm");
        assert_eq!(guide.label(MeasureUnit::In), "1.00 in");
        assert_eq!(guide.label(MeasureUnit::Pt), "72.0 pt");
    }

    #[test]
    fn a_press_picks_up_the_nearest_guide_of_its_page_only() {
        let at = |page_index, axis, offset| Guide {
            page_index,
            axis,
            offset,
        };
        let mut guides = Guides::default();
        guides.push(at(0, Axis::Horizontal, 100.0));
        guides.push(at(0, Axis::Horizontal, 103.0));
        guides.push(at(1, Axis::Horizontal, 101.0));
        guides.push(at(0, Axis::Vertical, 50.0));
        assert_eq!(guides.take_near(0, (10.0, 110.0), 4.0), None);
        assert_eq!(
            guides.take_near(0, (10.0, 102.0), 4.0),
            Some(at(0, Axis::Horizontal, 103.0))
        );
        assert_eq!(
            guides.take_near(0, (52.0, 300.0), 4.0),
            Some(at(0, Axis::Vertical, 50.0))
        );
        assert_eq!(guides.on_page(0).count() + guides.on_page(1).count(), 2);
        assert_eq!(
            guides.on_page(1).collect::<Vec<_>>(),
            [at(1, Axis::Horizontal, 101.0)]
        );
        guides.clear();
        assert!(guides.is_empty());
    }

    /// Issue #857: ruler guides are not in the file, so the reopen a save ends
    /// on must carry them over, as a preview refresh does.
    #[gtk::test]
    fn gtk_ui_a_save_keeps_the_ruler_guides() {
        use crate::app::test_support::{pump_for, FileDocument};
        use crate::app::write::save;

        let saving = FileDocument::new("guides");
        saving.open_file();
        let viewer = &saving.built.viewer;
        let guide = Guide {
            page_index: 0,
            axis: Axis::Vertical,
            offset: 36.0,
        };
        let guides = || {
            let state = viewer.state.borrow();
            let session = state.session.as_ref().expect("a session");
            session.guides.on_page(0).collect::<Vec<_>>()
        };
        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .expect("a session")
            .guides
            .push(guide);
        saving.mark_dirty();

        save(&saving.built.window, viewer);
        saving.wait_for_the_save();
        pump_for(std::time::Duration::from_millis(50));

        assert_eq!(guides(), [guide]);
    }
}

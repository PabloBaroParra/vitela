//! The rotation handle (#950): a round grip outside the top edge of the Edit
//! PDF selection, dragged round to turn it.
//!
//! Where it is, for the painting, the press and the cursor alike, is
//! [`geometry::turn_handle`]'s answer. It is there for an image, a shape,
//! several items or a group, wherever the inspector's angle field would turn
//! them, and it reads that answer from where the inspector keeps it: the
//! page is not asked again for a repaint or a move of the pointer.
//!
//! A drag of it only turns outlines. What it comes to is recorded on the
//! release, by the angle field's own way (`transform`), which is also the
//! keyboard's. The drag holds on to nothing of the document: it remembers
//! which one, at which edit, with what selected, it began on, and once that
//! is no longer so (an undo by its key, a checkpoint) it is over, with
//! nothing painted and nothing recorded.

use gtk::cairo;
use pdf_document::Rect;
use pdf_edit::Selection;
use pdf_render::{place_point, PagePlacement};

use crate::app::selection::{
    draw_label, redraw, HANDLE_RGB, SELECTED_CONTENT_SELECTION_RGBA, SELECTION_DASH,
    SELECTION_MARGIN_PT,
};
use crate::app::state::{DocumentSession, PageSlot, Viewer, ViewerState};

use super::geometry::{self, TurnHandle};
use super::inspector::{angle, stamp, Stamp};
use super::transform::{self, Change};
use super::{clipboard, format_painter, hover, locks, multi, CLICK_EPSILON_PX};

/// The white round the handle, so that it stands out on a dark picture.
const RING_PX: f64 = 1.5;

/// A drag of the handle, in PDF page space.
pub(crate) struct RotationDrag {
    page_index: usize,
    /// What the turn is of, and the document it was then in.
    members: Selection,
    stamp: Stamp,
    centre: (f64, f64),
    origin: (f64, f64),
    current: (f64, f64),
    /// The angle one image was at, as the reader sees it. Nothing else has
    /// one.
    from: Option<f64>,
    /// Whether the pointer has gone further than a click's.
    moved: bool,
    /// How far the selection is turned, in degrees clockwise as seen.
    turn: f64,
}

impl RotationDrag {
    /// What the angle field would say of it.
    fn reading(&self) -> String {
        format!("{}°", angle::shown(self.from.unwrap_or(0.0) + self.turn))
    }

    fn is_of(&self, session: &DocumentSession) -> bool {
        self.stamp == stamp(session)
            && clipboard::current_selection(session)
                .is_some_and(|(page, members)| page == self.page_index && members == self.members)
    }
}

/// The turn being shown on `page_index`, once the pointer has moved.
fn shown_on(session: &DocumentSession, page_index: usize) -> Option<&RotationDrag> {
    session
        .rotation_drag
        .as_ref()
        .filter(|drag| drag.moved && drag.page_index == page_index && drag.is_of(session))
}

/// Whether the selection on `page_index` is painted turned, and so not where
/// it lies.
pub(crate) fn is_turning(session: &DocumentSession, page_index: usize) -> bool {
    shown_on(session, page_index).is_some()
}

/// The selection's box as it is outlined, which the handle stands off from.
fn outlined(session: &DocumentSession, members: &Selection) -> Option<Rect> {
    let bbox = multi::union(members)?;
    let margin = match session.content_selection {
        Some(_) => SELECTION_MARGIN_PT,
        None => 0.0,
    };
    Some(Rect {
        x: bbox.x - margin,
        y: bbox.y - margin,
        width: bbox.width + 2.0 * margin,
        height: bbox.height + 2.0 * margin,
    })
}

/// What can be turned on `page_index`, and its outlined box.
fn turnable(viewer: &Viewer, state: &ViewerState, page_index: usize) -> Option<(Selection, Rect)> {
    if !state.content_edit_mode || format_painter::press_is_taken(state) {
        return None;
    }
    let session = state.session.as_ref()?;
    if session.content_editor.is_some() || session.content_edit_access.refusal().is_some() {
        return None;
    }
    let (page, members) = clipboard::current_selection(session)?;
    if page != page_index || locks::refusal(session, &members).is_some() {
        return None;
    }
    let order = &viewer.edit_panel.inspector.order;
    if !order.known_to_turn(session, &members) {
        return None;
    }
    let bbox = outlined(session, &members)?;
    Some((members, bbox))
}

/// The handle on `page_index`, or `None` where there is none: nothing there
/// can be turned, or something is being dragged.
pub(crate) fn handle(
    viewer: &Viewer,
    state: &ViewerState,
    page_index: usize,
) -> Option<TurnHandle> {
    let session = state.session.as_ref()?;
    if hover::dragging(session) {
        return None;
    }
    let (_, bbox) = turnable(viewer, state, page_index)?;
    let page = session.pages.get(page_index)?;
    Some(geometry::turn_handle(bbox, page.placement()))
}

/// How far the handle on `page_index` goes over the selection's own box, and
/// how far under it, in pixels: what is to be left free for it.
pub(super) fn clearance(viewer: &Viewer, state: &ViewerState, page_index: usize) -> (f64, f64) {
    let measured = || {
        let handle = handle(viewer, state, page_index)?;
        let session = state.session.as_ref()?;
        let page = session.pages.get(page_index)?.placement();
        let (_, members) = clipboard::current_selection(session)?;
        let (top, bottom) = geometry::top_and_bottom(multi::union(&members)?, page);
        let radius = geometry::TURN_HANDLE_RADIUS_PX;
        let (over, under) = (top - (handle.at.1 - radius), handle.at.1 + radius - bottom);
        Some((over.max(0.0), under.max(0.0)))
    };
    measured().unwrap_or((0.0, 0.0))
}

/// Whether `point` (PDF page space) is on the handle and not on a corner,
/// which has the first say where the two overlap.
pub(crate) fn is_at(viewer: &Viewer, page_index: usize, point: (f64, f64), reach: f64) -> bool {
    let state = viewer.state.borrow();
    let Some(handle) = handle(viewer, &state, page_index) else {
        return false;
    };
    let Some(session) = state.session.as_ref() else {
        return false;
    };
    let image = session.selected_image.as_ref().map(|held| held.item.bbox);
    let shape = session.selected_path.as_ref().map(|held| held.item.bbox);
    let corner = image
        .or(shape)
        .and_then(|bbox| geometry::corner_at(bbox, point, reach));
    if corner.is_some() {
        return false;
    }
    let Some(page) = session.pages.get(page_index).map(PageSlot::placement) else {
        return false;
    };
    let (x, y) = place_point(point, page);
    let reach = reach * page.scale;
    (x - handle.at.0).abs() <= reach && (y - handle.at.1).abs() <= reach
}

/// A press at `point`: takes hold of the handle if it is there.
pub(super) fn press(viewer: &Viewer, page_index: usize, point: (f64, f64), reach: f64) -> bool {
    if !is_at(viewer, page_index, point, reach) {
        return false;
    }
    let drag = {
        let state = viewer.state.borrow();
        let turnable = turnable(viewer, &state, page_index);
        let Some((session, (members, bbox))) = state.session.as_ref().zip(turnable) else {
            return false;
        };
        RotationDrag {
            page_index,
            members,
            stamp: stamp(session),
            centre: (bbox.x + bbox.width / 2.0, bbox.y + bbox.height / 2.0),
            origin: point,
            current: point,
            from: viewer.edit_panel.inspector.seen_angle(session),
            moved: false,
            turn: 0.0,
        }
    };
    if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
        session.rotation_drag = Some(drag);
    }
    redraw(viewer);
    true
}

/// The pointer of the drag is at `point`; `steps` keeps to whole steps of
/// the angle. Returns whether there was a drag of the handle.
pub(super) fn extend(viewer: &Viewer, point: (f64, f64), steps: bool) -> bool {
    {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return false;
        };
        let Some(drag) = session.rotation_drag.as_mut() else {
            return false;
        };
        let scale = session
            .pages
            .get(drag.page_index)
            .map_or(1.0, |page| page.budget.factor);
        drag.current = point;
        let far = |to: f64, from: f64| (to - from).abs() * scale >= CLICK_EPSILON_PX;
        drag.moved |= far(point.0, drag.origin.0) || far(point.1, drag.origin.1);
        // On the very centre there is no telling: it stays as it was.
        let turned = geometry::turned(drag.centre, drag.origin, point).filter(|_| drag.moved);
        if let Some(turned) = turned {
            drag.turn = geometry::settled_turn(drag.from.unwrap_or(0.0), turned, steps);
        }
    }
    redraw(viewer);
    true
}

/// The drag is let go of: what it came to is recorded as one edit, if it
/// came to anything. Returns whether there was a drag of the handle.
pub(super) fn finish(viewer: &Viewer) -> bool {
    let (is_current, turn) = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return false;
        };
        let Some(drag) = session.rotation_drag.take() else {
            return false;
        };
        (drag.is_of(session), drag.turn)
    };
    if is_current && turn != 0.0 {
        transform::transform(viewer, Change::Rotate(turn));
    } else {
        redraw(viewer);
    }
    true
}

/// Whether the handle is being dragged.
pub(crate) fn in_flight(viewer: &Viewer) -> bool {
    let state = viewer.state.borrow();
    let session = state.session.as_ref();
    session.is_some_and(|session| session.rotation_drag.is_some())
}

/// Paints the handle on `page_index`; while it is dragged, the selection
/// turned as far as it is, the handle with it, and the angle by the pointer.
pub(crate) fn draw(
    viewer: &Viewer,
    context: &cairo::Context,
    state: &ViewerState,
    page_index: usize,
) {
    let Some(session) = state.session.as_ref() else {
        return;
    };
    let Some(page) = session.pages.get(page_index).map(PageSlot::placement) else {
        return;
    };
    let Some(drag) = session
        .rotation_drag
        .as_ref()
        .filter(|drag| drag.page_index == page_index && drag.is_of(session))
    else {
        if let Some(handle) = handle(viewer, state, page_index) {
            draw_handle(context, handle);
        }
        return;
    };
    let Some(bbox) = outlined(session, &drag.members) else {
        return;
    };
    let centre = place_point(drag.centre, page);
    let turn = |point| geometry::turned_about(centre, point, drag.turn);
    if drag.moved {
        draw_turned(context, session, &drag.members, page, turn);
    }
    let handle = geometry::turn_handle(bbox, page);
    draw_handle(
        context,
        TurnHandle {
            at: turn(handle.at),
            foot: turn(handle.foot),
        },
    );
    if drag.moved {
        let _ = context.save();
        let (width, height) = geometry::drawn_size(page);
        let pointer = place_point(drag.current, page);
        draw_label(
            context,
            pointer,
            &drag.reading(),
            width as i32,
            height as i32,
        );
        let _ = context.restore();
    }
}

/// Each item's box, turned: one alone in a solid line, as when it is moved,
/// and several in dashes.
fn draw_turned(
    context: &cairo::Context,
    session: &DocumentSession,
    members: &Selection,
    page: PagePlacement,
    turn: impl Fn((f64, f64)) -> (f64, f64),
) {
    let _ = context.save();
    let (red, green, blue, alpha) = SELECTED_CONTENT_SELECTION_RGBA;
    context.set_source_rgba(red, green, blue, alpha);
    if session.content_selection.is_some() {
        context.set_dash(&SELECTION_DASH, 0.0);
    }
    let images = members.images.iter().map(|image| image.bbox);
    for bbox in images.chain(members.paths.iter().map(|path| path.bbox)) {
        for corner in geometry::corners(bbox) {
            let (x, y) = turn(place_point(corner, page));
            context.line_to(x, y);
        }
        context.close_path();
    }
    let _ = context.stroke();
    let _ = context.restore();
}

fn draw_handle(context: &cairo::Context, TurnHandle { at, foot }: TurnHandle) {
    let _ = context.save();
    let (red, green, blue) = HANDLE_RGB;
    context.set_source_rgb(red, green, blue);
    context.set_line_width(1.0);
    context.move_to(foot.0, foot.1);
    context.line_to(at.0, at.1);
    let _ = context.stroke();
    let disc = |radius: f64| {
        context.arc(at.0, at.1, radius, 0.0, std::f64::consts::TAU);
        let _ = context.fill();
    };
    context.set_source_rgb(1.0, 1.0, 1.0);
    disc(geometry::TURN_HANDLE_RADIUS_PX);
    context.set_source_rgb(red, green, blue);
    disc(geometry::TURN_HANDLE_RADIUS_PX - RING_PX);
    let _ = context.restore();
}

#[cfg(test)]
mod tests;

//! The press/move/release lifecycles: placing a new annotation with an armed
//! tool, and dragging an existing one by its body or a corner handle.
//!
//! `selection` owns the per-page gesture and calls in here first; a `false`
//! return means the drag was not claimed and text selection may have it.

use pdf_document::{Annotation, AnnotationId, AnnotationSet, Command};

use crate::app::guides;
use crate::app::i18n::{tr, tr_args};
use crate::app::page_grid::{lock_axis, snap_drag, snap_point};
use crate::app::selection;
use crate::app::state::{AnnotationDrag, AnnotationDragMode, Placement, Tool, Viewer};

use super::builder::annotation_at;
use super::command::{annotate_refusal, apply_command, command, model, record_checked};
use super::edit::supports_resize;
use super::edit::COMMENT_LOCKED_CHANGE;
use super::freetext::prompt_for_free_text;
use super::geometry::{
    bounds, committed_rect, contains, corner_at, drag_change, is_a_drag, traced_rect,
};
use super::note::prompt_for_note;
use super::toolbar::{disarm, update_annotation_controls};
use super::SELECTION_GONE;

const DRAG_UNSUPPORTED: &str = "annotate-drag-unsupported";

/// Starts drawing an annotation, if a tool is armed. Returns whether the drag
/// was claimed — a `false` leaves it to text selection.
pub(crate) fn begin_placement(viewer: &Viewer, page_index: usize, point: (f64, f64)) -> bool {
    if viewer.annotation_editing_refusal().is_some() {
        return false;
    }
    let mut state = viewer.state.borrow_mut();
    let Some(tool) = state.active_tool else {
        return false;
    };
    // Text markup and the other tools ignore the drawing preset entirely.
    let style = state.drawing_styles.get(tool).unwrap_or_default();
    let markup_color = state.markup_color;
    let Some(session) = state.session.as_mut() else {
        return false;
    };
    session.placement = Some(Placement {
        tool,
        style,
        markup_color,
        page_index,
        origin: point,
        current: point,
        points: if tool.is_freehand() {
            vec![point]
        } else {
            Vec::new()
        },
        lock_aspect: false,
    });
    true
}

/// Extends the placement in flight. Returns whether there was one.
///
/// `shift` squares a shape (issue #837). It is read on every update, as the
/// move axis lock reads it, so pressing or releasing Shift mid-drag changes
/// the preview at the next pointer motion. Every other tool ignores it: ink
/// is freehand, and a square highlight, note or text box means nothing.
pub(crate) fn extend_placement(viewer: &Viewer, point: (f64, f64), shift: bool) -> bool {
    {
        let mut state = viewer.state.borrow_mut();
        let Some(placement) = state
            .session
            .as_mut()
            .and_then(|session| session.placement.as_mut())
        else {
            return false;
        };
        placement.current = point;
        placement.lock_aspect = shift && placement.tool == Tool::Shape;
        if placement.tool.is_freehand() {
            placement.points.push(point);
        }
    }
    selection::redraw(viewer);
    true
}

/// Keep raw samples for ink and for the click threshold. Rounding first
/// would turn a tiny wobble across a cell midpoint into a full-cell drag.
pub(crate) fn grid_placement(
    viewer: &Viewer,
    page: &crate::app::state::PageSlot,
    raw: &Placement,
) -> Option<Placement> {
    let step = viewer.page_grid.snap_interval()?;
    if raw.tool.is_freehand() {
        return None;
    }
    let page = page.placement();
    let origin = snap_point(page, raw.origin, step);
    Some(Placement {
        tool: raw.tool,
        style: raw.style,
        markup_color: raw.markup_color,
        page_index: raw.page_index,
        origin,
        current: if is_a_drag(raw) {
            snap_point(page, raw.current, step)
        } else {
            origin
        },
        points: Vec::new(),
        // Squared after snapping, in `traced_rect`: both corners are then
        // on grid lines, so the side is whole steps and the square is too.
        lock_aspect: raw.lock_aspect,
    })
}

/// Commits the placement in flight, if any, and disarms the tool — unless the
/// user turned on "Keep tool selected".
///
/// Disarming after one annotation is the default, and deliberately so: a tool
/// that stays armed turns the next stray drag into another annotation. Ctrl+Z
/// takes that back, but only after the user notices — not arming the trap in
/// the first place is cheaper than undoing it. Marking up a long document one
/// highlight at a time is the case that trap is worth it for, so the toolbar
/// offers it as an explicit opt-in (issue #835): the tool then stays armed
/// until another tool is picked, its own button is clicked again, or Escape
/// releases it. Every placement is still its own command, so each one is still
/// its own undo step. A note or text box keeps its prompt either way; the tool
/// simply stays armed under it, so it is still armed once the prompt closes,
/// whether its Add or its Cancel closed it.
pub(crate) fn finish_placement(viewer: &Viewer) {
    let placement = {
        let mut state = viewer.state.borrow_mut();
        match state
            .session
            .as_mut()
            .and_then(|session| session.placement.take())
        {
            Some(placement) => placement,
            None => return,
        }
    };
    let rect = {
        let state = viewer.state.borrow();
        let snapped = state
            .session
            .as_ref()
            .and_then(|session| session.pages.get(placement.page_index))
            .and_then(|page| grid_placement(viewer, page, &placement));
        match snapped {
            Some(p) if is_a_drag(&placement) => traced_rect(&p),
            Some(p) => committed_rect(&p),
            None => committed_rect(&placement),
        }
    };
    if !viewer.state.borrow().keep_tool_armed {
        disarm(viewer);
    }
    // A note needs its text first: ask, and let the dialog's Add record it.
    if placement.tool == Tool::TextNote {
        prompt_for_note(viewer, placement.page_index, rect);
        return;
    }
    // So does a text box: it is never recorded blank.
    if placement.tool == Tool::FreeText {
        prompt_for_free_text(viewer, placement.page_index, rect);
        return;
    }
    command(viewer, move |session| {
        let id = AnnotationId(session.next_annotation_id);
        // See `DocumentSession::backend_pages`: a canvas index is pdfium's,
        // and only the open handle's order turns it into a page id.
        let page = session
            .backend_page_id(placement.page_index)
            .ok_or_else(crate::app::state::page_no_longer_present)?;
        let annotation = annotation_at(&placement, id, page, rect)?;
        {
            let document = model(session)?;
            apply_command(document, Command::AddAnnotation(annotation));
        }
        session.next_annotation_id += 1;
        session.selected_annotation = Some(id);
        Ok(tr_args(
            "annotate-added",
            &[("tool", placement.tool.label().into())],
        ))
    });
}

/// Grabs an annotation under the pointer: a corner handle of the selected one
/// resizes it, its body moves it, and any other annotation becomes the
/// selection. Returns whether the drag was claimed.
///
/// Tried after an armed tool and before text selection. Direct manipulation is
/// what the toolbar's fixed-step buttons cannot give: they nudge by a constant
/// the user never chose, which is fine as a fine adjustment and useless as the
/// only way to place something.
pub(crate) fn begin_annotation_drag(
    viewer: &Viewer,
    page_index: usize,
    point: (f64, f64),
    reach: f64,
) -> bool {
    // Hidden annotations (`annotation_visibility`) take no press: it selects
    // text, as it would where there is none.
    if viewer.annotation_editing_refusal().is_some()
        || !crate::app::annotation_visibility::shown(viewer)
    {
        return false;
    }
    let mut state = viewer.state.borrow_mut();
    let Some(session) = state.session.as_mut() else {
        return false;
    };
    let Some(document) = session.document_model.as_ref() else {
        return false;
    };

    // The selected annotation gets first refusal on the press, so its handles
    // stay reachable even where another annotation overlaps them.
    // pdfium's page index names a page id only through the open handle's own
    // order — see `DocumentSession::backend_pages`.
    let page_id = session.backend_page_id(page_index);
    let selected = session
        .selected_annotation
        .and_then(|id| document.annotations.get(id))
        .filter(|annotation| Some(annotation.page) == page_id);
    if let Some(annotation) = selected {
        if let Some(rect) = bounds(annotation) {
            let mode = match corner_at(rect, point, reach) {
                // Ink cannot be resized, so it offers no corners to pull.
                Some(corner) if supports_resize(annotation) => {
                    Some(AnnotationDragMode::Resize(corner))
                }
                _ if contains(rect, point) => Some(AnnotationDragMode::Move),
                _ => None,
            };
            if let Some(mode) = mode {
                session.annotation_drag = Some(AnnotationDrag {
                    id: annotation.id,
                    mode,
                    origin: point,
                    current: point,
                    lock_aspect: false,
                });
                return true;
            }
        }
    }

    let hit = topmost_at(document, page_id, point);
    match hit {
        Some(id) => {
            session.selected_annotation = Some(id);
            session.annotation_drag = Some(AnnotationDrag {
                id,
                mode: AnnotationDragMode::Move,
                origin: point,
                current: point,
                lock_aspect: false,
            });
            drop(state);
            update_annotation_controls(viewer);
            selection::redraw(viewer);
            true
        }
        None => {
            // A press on bare page is a deselection: the user is pointing at
            // something that is not the annotation. The drag itself is not
            // claimed — it goes on to select text as usual.
            let deselected = session.selected_annotation.take().is_some();
            drop(state);
            if deselected {
                update_annotation_controls(viewer);
                selection::redraw(viewer);
            }
            false
        }
    }
}

/// The annotation a press at `point` on page `page_id` lands on, topmost
/// first: the set paints in order, so the last one drawn is the one the user
/// sees on top and means to click.
fn topmost_at(
    document: &pdf_document::Document,
    page_id: Option<pdf_document::PageId>,
    point: (f64, f64),
) -> Option<AnnotationId> {
    document
        .annotations
        .iter()
        .filter(|annotation| Some(annotation.page) == page_id)
        .filter(|annotation| bounds(annotation).is_some_and(|rect| contains(rect, point)))
        .last()
        .map(|annotation| annotation.id)
}

/// Selects the annotation under `point` on page `page_index` — a right-click
/// on it, before its menu opens — and says whether there was one. Nothing
/// moves and no drag starts. The selected one keeps the selection when the
/// point is on it, even where another overlaps it, as a press on it does.
///
/// `false`, and nothing changed, where annotations cannot be edited or are
/// hidden: the press that would select one there selects text instead.
pub(crate) fn select_at(viewer: &Viewer, page_index: usize, point: (f64, f64)) -> bool {
    if viewer.annotation_editing_refusal().is_some()
        || !crate::app::annotation_visibility::shown(viewer)
    {
        return false;
    }
    {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return false;
        };
        let Some(document) = session.document_model.as_ref() else {
            return false;
        };
        let page_id = session.backend_page_id(page_index);
        let keeps = session
            .selected_annotation
            .and_then(|id| document.annotations.get(id))
            .filter(|annotation| Some(annotation.page) == page_id)
            .and_then(bounds)
            .is_some_and(|rect| contains(rect, point));
        if keeps {
            return true;
        }
        let Some(hit) = topmost_at(document, page_id, point) else {
            return false;
        };
        session.selected_annotation = Some(hit);
    }
    update_annotation_controls(viewer);
    selection::redraw(viewer);
    true
}

fn snapped_drag(
    viewer: &Viewer,
    session: &crate::app::state::DocumentSession,
    drag: &AnnotationDrag,
    point: (f64, f64),
) -> Option<(f64, f64)> {
    let step = viewer.page_grid.snap_interval();
    let annotation = session.document_model.as_ref()?.annotations.get(drag.id)?;
    let index = session.backend_index(annotation.page)?;
    let guides = guides::snap_lines(viewer, session, index);
    if step.is_none() && guides.is_none() {
        return None;
    }
    Some(snap_drag(
        session.pages.get(index)?.placement(),
        drag.mode,
        bounds(annotation)?,
        drag.origin,
        point,
        step,
        &guides.unwrap_or_default(),
    ))
}

/// Extends the annotation drag in flight. Returns whether there was one.
///
/// `shift` locks a move to one axis, and keeps a corner resize at the ratio
/// the annotation had when the drag began (issue #837). The pointer is
/// snapped first either way; see `aspect_locked_rect` for what that means
/// for a resize.
pub(crate) fn extend_annotation_drag(viewer: &Viewer, point: (f64, f64), shift: bool) -> bool {
    {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return false;
        };
        let Some(mut drag) = session.annotation_drag.take() else {
            return false;
        };
        let adjusted = snapped_drag(viewer, session, &drag, point).unwrap_or(point);
        drag.current = if shift && drag.mode == AnnotationDragMode::Move {
            lock_axis(drag.origin, point, adjusted)
        } else {
            adjusted
        };
        drag.lock_aspect = shift && matches!(drag.mode, AnnotationDragMode::Resize(_));
        session.annotation_drag = Some(drag);
    }
    selection::redraw(viewer);
    true
}

/// Commits the annotation drag in flight, if any.
///
/// A drag that never moved is just a click that selected something, so it
/// records nothing: an `EditLog` full of no-op edits would make undo useless.
pub(crate) fn finish_annotation_drag(viewer: &Viewer) {
    let drag = {
        let mut state = viewer.state.borrow_mut();
        match state
            .session
            .as_mut()
            .and_then(|session| session.annotation_drag.take())
        {
            Some(drag) => drag,
            None => return,
        }
    };
    if drag.origin == drag.current {
        selection::redraw(viewer);
        return;
    }
    command(viewer, move |session| {
        let document = model(session)?;
        let built = drag_command(&document.annotations, &drag)?;
        record_checked(document, built)?;
        Ok(match drag.mode {
            AnnotationDragMode::Move => tr("annotate-moved"),
            AnnotationDragMode::Resize(_) => tr("annotate-resized"),
        })
    });
}

/// The `ReplaceAnnotation` that commits `drag`, built by the core
/// (`pdf_annotate::change_annotation`) so it refuses what the core refuses —
/// a locked comment above all, whose `Locked` flag forbids moving and
/// resizing it.
fn drag_command(annotations: &AnnotationSet, drag: &AnnotationDrag) -> Result<Command, String> {
    let annotation = annotations.get(drag.id).ok_or_else(|| tr(SELECTION_GONE))?;
    let change = drag_change(annotation, drag).ok_or_else(|| tr(DRAG_UNSUPPORTED))?;
    pdf_annotate::change_annotation(annotations, drag.id, change)
        .map_err(|error| annotate_refusal(error, COMMENT_LOCKED_CHANGE, SELECTION_GONE))?
        .ok_or_else(|| tr(DRAG_UNSUPPORTED))
}

/// What the canvas paints for the annotation `drag` holds: the value the
/// release would commit, or `None` — painted where it sits — when the core
/// would refuse it. A locked comment therefore never appears to move under
/// the pointer only to jump back on release.
pub(crate) fn drag_preview(
    annotations: &AnnotationSet,
    drag: &AnnotationDrag,
) -> Option<Annotation> {
    match drag_command(annotations, drag).ok()? {
        Command::ReplaceAnnotation { after, .. } => Some(after),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::annotations::geometry::dragged;
    use crate::app::annotations::test_support::drag;
    use crate::app::content_edit::test_support::Fixture;
    use crate::app::rulers::POINTS_PER_MM;
    use gtk::prelude::*;
    use pdf_render::PageRotation;

    #[gtk::test]
    fn gtk_ui_grid_preserves_ink_and_classifies_clicks_before_rounding() {
        let fixture = Fixture::new(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        let state = viewer.state.borrow();
        let page = &state.session.as_ref().unwrap().pages[0];
        let mut raw = drag(Tool::Shape, (14.0, 14.0), (15.0, 15.0));
        raw.style.opacity = pdf_document::annotation::Opacity::from_percent(25).unwrap();
        viewer.page_grid.snap.set_active(true);
        assert!(grid_placement(viewer, page, &raw).is_none());
        drop(state);
        viewer.page_grid.show.set_active(true);
        let state = viewer.state.borrow();
        let page = &state.session.as_ref().unwrap().pages[0];
        let click = grid_placement(viewer, page, &raw).unwrap();
        assert_eq!(click.origin, click.current);
        assert_eq!(click.style.opacity, raw.style.opacity);
        let ink = drag(Tool::Ink, (11.0, 13.0), (63.0, 45.0));
        assert!(grid_placement(viewer, page, &ink).is_none());
    }

    #[gtk::test]
    fn gtk_ui_shift_preserves_the_off_grid_axis_through_preview_and_commit() {
        let fixture = Fixture::new(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        {
            let mut state = viewer.state.borrow_mut();
            state.content_edit_mode = false;
            state.preview_refresh_in_flight = true;
            state.active_tool = Some(Tool::Shape);
        }
        assert!(begin_placement(viewer, 0, (37., 39.)));
        assert!(extend_placement(viewer, (117., 99.), false));
        finish_placement(viewer);
        let geometry = || {
            let state = viewer.state.borrow();
            let session = state.session.as_ref().unwrap();
            let annotation = session
                .document_model
                .as_ref()
                .unwrap()
                .annotations
                .get(session.selected_annotation.unwrap())
                .unwrap();
            match &session.annotation_drag {
                Some(drag) => bounds(&dragged(annotation, drag).unwrap()).unwrap(),
                None => bounds(annotation).unwrap(),
            }
        };
        let before = geometry();
        assert!(begin_annotation_drag(viewer, 0, (60., 60.), 4.));
        let move_to = |point, shift| {
            assert!(extend_annotation_drag(viewer, point, shift));
            geometry()
        };
        let horizontal = move_to((100., 75.), true);
        assert_eq!((horizontal.x, horizontal.y), (before.x + 40., before.y));
        let vertical = move_to((75., 100.), true);
        assert_eq!((vertical.x, vertical.y), (before.x, before.y + 40.));
        assert_eq!(move_to((75., 100.), false).x, before.x + 15.);
        viewer.page_grid.show.set_active(true);
        viewer.page_grid.snap.set_active(true);
        let free = move_to((75., 100.), false);
        assert_ne!(free.x, before.x);
        let locked = move_to((75., 100.), true);
        assert_eq!((locked.x, locked.y), (before.x, free.y));
        finish_annotation_drag(viewer);
        assert_eq!(geometry(), locked);
    }

    #[gtk::test]
    fn gtk_ui_rotated_annotation_keeps_grid_alignment_through_placement_move_and_resize() {
        let fixture = Fixture::new(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        viewer.page_grid.show.set_active(true);
        viewer.page_grid.snap.set_active(true);
        let step = 10.0 * POINTS_PER_MM;
        {
            let mut state = viewer.state.borrow_mut();
            state.content_edit_mode = false;
            state.preview_refresh_in_flight = true;
            state.active_tool = Some(Tool::Shape);
        }
        assert!(begin_placement(viewer, 0, (30.0, 31.0)));
        assert!(extend_placement(viewer, (112.0, 85.0), false));
        let preview = {
            let state = viewer.state.borrow();
            let session = state.session.as_ref().unwrap();
            let p = grid_placement(
                viewer,
                &session.pages[0],
                session.placement.as_ref().unwrap(),
            )
            .unwrap();
            bounds(&super::super::placement_preview(&p).unwrap()).unwrap()
        };
        finish_placement(viewer);
        let recorded = || {
            let state = viewer.state.borrow();
            let session = state.session.as_ref().unwrap();
            let document = session.document_model.as_ref().unwrap();
            bounds(
                document
                    .annotations
                    .get(session.selected_annotation.unwrap())
                    .unwrap(),
            )
            .unwrap()
        };
        assert_eq!(recorded(), preview);
        let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a} vs {b}");
        close(preview.x, step);
        close(preview.y, step);
        assert!(begin_annotation_drag(viewer, 0, (50.0, 50.0), 4.0));
        assert!(extend_annotation_drag(viewer, (80.0, 105.0), false));
        finish_annotation_drag(viewer);
        let moved = recorded();
        close(moved.x, 2.0 * step);
        close(moved.y, 3.0 * step);
        let corner = (moved.x + moved.width, moved.y + moved.height);
        assert!(begin_annotation_drag(viewer, 0, corner, 4.0));
        assert!(extend_annotation_drag(viewer, (202.0, 171.0), false));
        finish_annotation_drag(viewer);
        let resized = recorded();
        close(resized.x, moved.x);
        close(resized.y, moved.y);
        close(resized.width, 5.0 * step);
        close(resized.height, 3.0 * step);
    }

    /// A viewer with `tool` armed on a page shown upright, where PDF space and
    /// the grid line up without a quarter turn in between.
    fn armed(tool: Tool) -> Fixture {
        let fixture = Fixture::new(PageRotation::None);
        {
            let mut state = fixture.viewer().state.borrow_mut();
            state.content_edit_mode = false;
            state.preview_refresh_in_flight = true;
            state.active_tool = Some(tool);
        }
        fixture
    }

    /// What the canvas paints for the placement in flight.
    fn placement_bounds(viewer: &Viewer) -> pdf_document::Rect {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().unwrap();
        let raw = session.placement.as_ref().unwrap();
        let snapped = grid_placement(viewer, &session.pages[0], raw);
        bounds(&super::super::placement_preview(snapped.as_ref().unwrap_or(raw)).unwrap()).unwrap()
    }

    /// The selected annotation as the canvas paints it: through the drag in
    /// flight, if there is one.
    fn selected_bounds(viewer: &Viewer) -> pdf_document::Rect {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().unwrap();
        let annotation = session
            .document_model
            .as_ref()
            .unwrap()
            .annotations
            .get(session.selected_annotation.unwrap())
            .unwrap();
        let annotations = &session.document_model.as_ref().unwrap().annotations;
        let painted = session
            .annotation_drag
            .as_ref()
            .and_then(|drag| drag_preview(annotations, drag));
        bounds(painted.as_ref().unwrap_or(annotation)).unwrap()
    }

    fn annotation_count(viewer: &Viewer) -> usize {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().unwrap();
        session
            .document_model
            .as_ref()
            .unwrap()
            .annotations
            .iter()
            .count()
    }

    fn ratio(rect: pdf_document::Rect) -> f64 {
        rect.width / rect.height
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} vs {b}");
    }

    #[gtk::test]
    fn gtk_ui_shift_squares_a_shape_through_preview_and_commit_in_one_undo_step() {
        let fixture = armed(Tool::Shape);
        let viewer = fixture.viewer();
        let before = annotation_count(viewer);
        assert!(begin_placement(viewer, 0, (100., 300.)));

        assert!(extend_placement(viewer, (160., 270.), true));
        let square = placement_bounds(viewer);
        close(square.width, square.height);
        // Shift released mid-drag: the next update traces the free rect.
        assert!(extend_placement(viewer, (160., 270.), false));
        let free = placement_bounds(viewer);
        assert!(free.width > free.height, "{free:?}");
        // And pressed again: square once more, without lifting the pointer.
        assert!(extend_placement(viewer, (160., 270.), true));
        assert_eq!(placement_bounds(viewer), square);

        finish_placement(viewer);
        assert_eq!(selected_bounds(viewer), square);
        assert_eq!(annotation_count(viewer), before + 1);
        viewer.undo_action.activate(None);
        assert_eq!(annotation_count(viewer), before, "one undo step");
    }

    #[gtk::test]
    fn gtk_ui_a_shape_drawn_without_shift_keeps_its_traced_proportions() {
        let fixture = armed(Tool::Shape);
        let viewer = fixture.viewer();
        assert!(begin_placement(viewer, 0, (100., 300.)));
        assert!(extend_placement(viewer, (160., 270.), false));
        let preview = placement_bounds(viewer);
        finish_placement(viewer);
        let committed = selected_bounds(viewer);
        assert_eq!(committed, preview);
        assert!(committed.width > committed.height, "{committed:?}");
    }

    /// Snap first, then square: both traced corners sit on grid lines, so
    /// the side — the larger of two whole-step extents — is whole steps too.
    #[gtk::test]
    fn gtk_ui_a_squared_shape_stays_on_the_grid() {
        let fixture = armed(Tool::Shape);
        let viewer = fixture.viewer();
        viewer.page_grid.show.set_active(true);
        viewer.page_grid.snap.set_active(true);
        let step = 10.0 * POINTS_PER_MM;
        assert!(begin_placement(viewer, 0, (31., 302.)));
        assert!(extend_placement(viewer, (118., 268.), true));
        let preview = placement_bounds(viewer);
        finish_placement(viewer);
        let committed = selected_bounds(viewer);
        assert_eq!(committed, preview);
        close(committed.width, committed.height);
        // Rows count down from the page's top edge, so only the column and
        // the side are whole steps from the origin.
        for edge in [committed.x, committed.width] {
            close((edge / step).round() * step, edge);
        }
    }

    #[gtk::test]
    fn gtk_ui_shift_leaves_ink_freehand() {
        let fixture = armed(Tool::Ink);
        let viewer = fixture.viewer();
        assert!(begin_placement(viewer, 0, (100., 300.)));
        assert!(extend_placement(viewer, (130., 290.), true));
        assert!(extend_placement(viewer, (160., 270.), true));
        assert!(
            !viewer
                .state
                .borrow()
                .session
                .as_ref()
                .unwrap()
                .placement
                .as_ref()
                .unwrap()
                .lock_aspect
        );
        finish_placement(viewer);
        let ink = selected_bounds(viewer);
        assert!(ink.width > ink.height, "{ink:?}");
    }

    #[gtk::test]
    fn gtk_ui_shift_keeps_the_ratio_of_a_corner_resize_in_one_undo_step() {
        let fixture = armed(Tool::Shape);
        let viewer = fixture.viewer();
        assert!(begin_placement(viewer, 0, (100., 300.)));
        assert!(extend_placement(viewer, (180., 260.), false));
        finish_placement(viewer);
        let original = selected_bounds(viewer);
        let count = annotation_count(viewer);
        let corner = (original.x + original.width, original.y + original.height);
        let pulled = (corner.0 + 100., corner.1 + 10.);

        assert!(begin_annotation_drag(viewer, 0, corner, 4.));
        assert!(extend_annotation_drag(viewer, pulled, true));
        let locked = selected_bounds(viewer);
        close(ratio(locked), ratio(original));
        assert_eq!((locked.x, locked.y), (original.x, original.y));
        close(locked.width, original.width + 100.);
        // Toggling Shift mid-drag switches the preview at the next update.
        assert!(extend_annotation_drag(viewer, pulled, false));
        let free = selected_bounds(viewer);
        close(free.height, original.height + 10.);
        assert!(extend_annotation_drag(viewer, pulled, true));
        assert_eq!(selected_bounds(viewer), locked);

        finish_annotation_drag(viewer);
        assert_eq!(selected_bounds(viewer), locked);
        assert_eq!(annotation_count(viewer), count);
        viewer.undo_action.activate(None);
        assert_eq!(selected_bounds(viewer), original, "one undo step");
    }

    /// Snap first, then keep the ratio: the pointer lands on the grid, the
    /// wider pull's edge keeps that grid line and the other edge follows.
    #[gtk::test]
    fn gtk_ui_a_ratio_locked_resize_keeps_its_dominant_edge_on_the_grid() {
        let fixture = armed(Tool::Shape);
        let viewer = fixture.viewer();
        assert!(begin_placement(viewer, 0, (100., 300.)));
        assert!(extend_placement(viewer, (180., 260.), false));
        finish_placement(viewer);
        let original = selected_bounds(viewer);
        viewer.page_grid.show.set_active(true);
        viewer.page_grid.snap.set_active(true);
        let step = 10.0 * POINTS_PER_MM;
        let corner = (original.x + original.width, original.y + original.height);

        assert!(begin_annotation_drag(viewer, 0, corner, 4.));
        assert!(extend_annotation_drag(
            viewer,
            (corner.0 + 97., corner.1 + 3.),
            true
        ));
        finish_annotation_drag(viewer);
        let resized = selected_bounds(viewer);
        close(ratio(resized), ratio(original));
        assert_eq!((resized.x, resized.y), (original.x, original.y));
        let right = resized.x + resized.width;
        close((right / step).round() * step, right);
    }

    #[gtk::test]
    fn gtk_ui_annotation_move_and_resize_snap_to_ruler_guides() {
        use crate::app::guides::{self, Axis, Guide};

        let fixture = armed(Tool::Shape);
        let viewer = fixture.viewer();
        assert!(begin_placement(viewer, 0, (100., 300.)));
        assert!(extend_placement(viewer, (180., 260.), false));
        finish_placement(viewer);
        let original = selected_bounds(viewer);
        // Upright, a vertical guide's offset is PDF x.
        let vertical = |offset| Guide {
            page_index: 0,
            axis: Axis::Vertical,
            offset,
        };
        guides::place_for_test(viewer, vertical(original.x + 30.));
        let press = (140., 280.);
        assert!(begin_annotation_drag(viewer, 0, press, 4.));
        let to = (press.0 + 29.5, press.1 + 5.);
        viewer.rulers.toggle.set_active(false);
        assert!(extend_annotation_drag(viewer, to, false));
        close(selected_bounds(viewer).x, original.x + 29.5);
        viewer.rulers.toggle.set_active(true);
        assert!(extend_annotation_drag(viewer, to, false));
        let moved = selected_bounds(viewer);
        close(moved.x, original.x + 30.);
        close(moved.y, original.y + 5.);
        // Shift keeps a vertical move off a vertical guide.
        assert!(extend_annotation_drag(
            viewer,
            (press.0 + 29.5, press.1 + 60.),
            true
        ));
        close(selected_bounds(viewer).x, original.x);
        assert!(extend_annotation_drag(viewer, to, false));
        finish_annotation_drag(viewer);

        let right = moved.x + moved.width;
        guides::place_for_test(viewer, vertical(right + 10.));
        let corner = (right, moved.y + moved.height);
        assert!(begin_annotation_drag(viewer, 0, corner, 4.));
        assert!(extend_annotation_drag(
            viewer,
            (corner.0 + 9.5, corner.1 + 6.),
            false
        ));
        finish_annotation_drag(viewer);
        let resized = selected_bounds(viewer);
        close(resized.x + resized.width, right + 10.);
        close(resized.y + resized.height, corner.1 + 6.);
    }

    /// A viewer over a blank page holding `annotation`, selected.
    fn holding(annotation: pdf_document::Annotation) -> crate::app::signature::test_support::Built {
        use crate::app::signature::test_support::{open_document, Built};
        let built = Built::new();
        let viewer = built.viewer();
        open_document(viewer);
        {
            let mut state = viewer.state.borrow_mut();
            let session = state.session.as_mut().unwrap();
            session.selected_annotation = Some(annotation.id);
            session
                .document_model
                .as_mut()
                .unwrap()
                .annotations
                .insert(annotation);
        }
        built
    }

    /// `a_highlight(1)` carrying a comment, locked when `locked`.
    fn highlight_comment(locked: bool) -> pdf_document::Annotation {
        let mut annotation = crate::app::test_fixtures::a_highlight(1, pdf_document::PageId(0));
        if let pdf_document::AnnotationKind::Highlight { comment, .. } = &mut annotation.kind {
            *comment = Some(pdf_document::MarkupComment {
                contents: "comment".to_owned(),
                meta: pdf_document::CommentMeta {
                    locked,
                    ..Default::default()
                },
            });
        }
        annotation
    }

    /// What the document holds for the annotation, how deep its undo is,
    /// and whether it is marked unsaved.
    fn recorded_state(viewer: &Viewer) -> (Option<pdf_document::Annotation>, usize, bool) {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().unwrap();
        let document = session.document_model.as_ref().unwrap();
        (
            document
                .annotations
                .get(pdf_document::AnnotationId(1))
                .cloned(),
            document.pending_edits.undo_depth(),
            session.unsaved_to_disk,
        )
    }

    /// Drags from `from` to `to`, checking what the canvas paints halfway.
    /// Answers the bounds painted while the pointer was at `to`.
    fn drag_between(viewer: &Viewer, from: (f64, f64), to: (f64, f64)) -> pdf_document::Rect {
        assert!(begin_annotation_drag(viewer, 0, from, 4.0));
        assert!(extend_annotation_drag(viewer, to, false));
        let painted = selected_bounds(viewer);
        finish_annotation_drag(viewer);
        assert!(viewer
            .state
            .borrow()
            .session
            .as_ref()
            .unwrap()
            .annotation_drag
            .is_none());
        painted
    }

    #[gtk::test]
    fn gtk_ui_a_locked_comment_refuses_a_drag_move_and_never_paints_it_moved() {
        let built = holding(highlight_comment(true));
        let viewer = built.viewer();
        let before = recorded_state(viewer);
        let held = bounds(before.0.as_ref().unwrap()).unwrap();

        let painted = drag_between(viewer, (10.0, 10.0), (60.0, 80.0));

        assert_eq!(painted, held, "the drag never showed the comment moving");
        assert_eq!(recorded_state(viewer), before);
        assert_eq!(viewer.last_said(), tr("annotate-comment-locked-change"));
    }

    #[gtk::test]
    fn gtk_ui_a_locked_comment_refuses_a_corner_resize() {
        let built = holding(highlight_comment(true));
        let viewer = built.viewer();
        let before = recorded_state(viewer);
        let held = bounds(before.0.as_ref().unwrap()).unwrap();

        let painted = drag_between(viewer, (100.0, 20.0), (160.0, 70.0));

        assert_eq!(painted, held, "the drag never showed the comment resized");
        assert_eq!(recorded_state(viewer), before);
        assert_eq!(viewer.last_said(), tr("annotate-comment-locked-change"));
    }

    #[gtk::test]
    fn gtk_ui_a_locked_note_refuses_a_drag_move() {
        let mut note = pdf_annotate::text_note(
            pdf_document::AnnotationId(1),
            pdf_document::PageId(0),
            pdf_document::Rect {
                x: 0.0,
                y: 0.0,
                width: 24.0,
                height: 24.0,
            },
            "note",
        );
        note.kind.comment_meta_mut().unwrap().locked = true;
        let built = holding(note);
        let viewer = built.viewer();
        let before = recorded_state(viewer);

        drag_between(viewer, (10.0, 10.0), (60.0, 80.0));

        assert_eq!(recorded_state(viewer), before);
        assert_eq!(viewer.last_said(), tr("annotate-comment-locked-change"));
    }

    /// A sticky note the file carried, unselected, over (10, 10)-(30, 30).
    fn holding_file_comment() -> crate::app::signature::test_support::Built {
        let built = holding(crate::app::test_fixtures::a_file_comment(
            1,
            pdf_document::PageId(0),
            pdf_document::Rect {
                x: 10.0,
                y: 10.0,
                width: 20.0,
                height: 20.0,
            },
            "From the file",
        ));
        built
            .viewer()
            .state
            .borrow_mut()
            .session
            .as_mut()
            .unwrap()
            .selected_annotation = None;
        built
    }

    fn selected(viewer: &Viewer) -> Option<AnnotationId> {
        viewer
            .state
            .borrow()
            .session
            .as_ref()
            .unwrap()
            .selected_annotation
    }

    /// The comment pdfium draws has no overlay of its own, but a press on its
    /// icon still selects it — and a right-click does too, before its menu.
    #[gtk::test]
    fn gtk_ui_a_press_on_a_file_comment_selects_it() {
        let built = holding_file_comment();
        let viewer = built.viewer();

        assert!(begin_annotation_drag(viewer, 0, (20.0, 20.0), 4.0));
        finish_annotation_drag(viewer);
        assert_eq!(selected(viewer), Some(AnnotationId(1)));

        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .unwrap()
            .selected_annotation = None;
        assert!(select_at(viewer, 0, (15.0, 25.0)));
        assert_eq!(selected(viewer), Some(AnnotationId(1)));
        assert!(!select_at(viewer, 0, (200.0, 200.0)), "bare page");
    }

    /// A highlight the file carried covers text: a press inside it starts a
    /// text selection, as before such comments were clickable, rather than
    /// selecting it and claiming a drag the core then refuses.
    #[gtk::test]
    fn gtk_ui_a_press_inside_a_file_highlight_comment_selects_text() {
        let mut comment = crate::app::test_fixtures::a_file_comment(
            1,
            pdf_document::PageId(0),
            pdf_document::Rect {
                x: 10.0,
                y: 10.0,
                width: 200.0,
                height: 20.0,
            },
            "From the file",
        );
        if let pdf_document::AnnotationKind::FileComment { subtype, .. } = &mut comment.kind {
            *subtype = "Highlight".to_owned();
        }
        let built = holding(comment);
        let viewer = built.viewer();
        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .unwrap()
            .selected_annotation = None;

        assert!(
            !begin_annotation_drag(viewer, 0, (50.0, 20.0), 4.0),
            "the press goes on to select text"
        );
        assert_eq!(selected(viewer), None);
        assert!(!select_at(viewer, 0, (50.0, 20.0)));
        assert_eq!(selected(viewer), None);
    }

    /// Its look is the file's own, which the model does not hold: it cannot
    /// be dragged anywhere, and a drag records nothing.
    #[gtk::test]
    fn gtk_ui_a_file_comment_refuses_a_drag_move() {
        let built = holding_file_comment();
        let viewer = built.viewer();
        let before = recorded_state(viewer);

        let painted = drag_between(viewer, (20.0, 20.0), (60.0, 80.0));

        assert_eq!(painted, bounds(before.0.as_ref().unwrap()).unwrap());
        assert_eq!(recorded_state(viewer), before);
        assert_eq!(viewer.last_said(), tr("annotate-unsupported"));
    }

    /// Delete on the selected icon removes it as one undo step, and asks
    /// pdfium for a fresh page render: the icon is in its bitmap, and an
    /// overlay repaint alone would leave it on screen. The undo asks again.
    #[gtk::test]
    fn gtk_ui_deleting_a_file_comment_refreshes_the_page_render() {
        let built = holding_file_comment();
        let viewer = built.viewer();
        assert!(select_at(viewer, 0, (20.0, 20.0)));
        // Held, so the request is recorded rather than run.
        viewer.state.borrow_mut().preview_refresh_in_flight = true;

        super::super::edit::delete(viewer);

        let (gone, depth, unsaved) = recorded_state(viewer);
        assert_eq!((gone, depth, unsaved), (None, 1, true));
        assert_eq!(selected(viewer), None);
        assert!(
            viewer
                .state
                .borrow_mut()
                .preview_refresh_pending
                .take()
                .is_some(),
            "the delete asked for a page render"
        );

        viewer.undo_action.activate(None);
        assert!(recorded_state(viewer).0.is_some(), "undo put it back");
        assert!(
            viewer.state.borrow().preview_refresh_pending.is_some(),
            "and asked for a page render again"
        );
    }

    /// The overlay paints a session's own annotations: deleting one needs no
    /// page render.
    #[gtk::test]
    fn gtk_ui_deleting_a_session_annotation_needs_no_page_render() {
        let built = holding(crate::app::test_fixtures::a_highlight(
            1,
            pdf_document::PageId(0),
        ));
        let viewer = built.viewer();
        viewer.state.borrow_mut().preview_refresh_in_flight = true;

        super::super::edit::delete(viewer);

        assert_eq!(recorded_state(viewer).1, 1);
        assert!(viewer.state.borrow().preview_refresh_pending.is_none());
        viewer.undo_action.activate(None);
        assert!(viewer.state.borrow().preview_refresh_pending.is_none());
    }

    #[gtk::test]
    fn gtk_ui_an_unlocked_comment_still_moves_and_resizes_one_undo_step_each() {
        let built = holding(highlight_comment(false));
        let viewer = built.viewer();
        let held = bounds(recorded_state(viewer).0.as_ref().unwrap()).unwrap();

        let painted = drag_between(viewer, (10.0, 10.0), (60.0, 80.0));
        let (moved, depth, unsaved) = recorded_state(viewer);
        let moved = bounds(moved.as_ref().unwrap()).unwrap();
        assert_eq!(moved, painted, "what was painted is what landed");
        close(moved.x, held.x + 50.0);
        close(moved.y, held.y + 70.0);
        assert_eq!(depth, 1);
        assert!(unsaved);

        let corner = (moved.x + moved.width, moved.y + moved.height);
        drag_between(viewer, corner, (corner.0 + 30.0, corner.1 + 10.0));
        let (resized, depth, _) = recorded_state(viewer);
        let resized = bounds(resized.as_ref().unwrap()).unwrap();
        close(resized.width, moved.width + 30.0);
        assert_eq!(depth, 2);
    }
}

//! The press/move/release lifecycles for form fields (T-141): placing a new
//! field when a kind is armed, and dragging an existing one by its body or a
//! corner handle — the form-field twin of `annotations::gesture`.
//!
//! `forms` owns the per-page gesture dispatch and calls in here; a `false`
//! return means the press was not claimed.

use pdf_document::{Command, FormFieldId, Rect};
use pdf_render::PageRotation;

use crate::app::duplicate::step_in_pdf;
use crate::app::i18n::{tr, tr_args};
use crate::app::nudge::{touches_page, OFF_PAGE};
use crate::app::selection;
use crate::app::state::{AnnotationDragMode, FormFieldDrag, FormPlacement, Viewer};

use super::builder::{field_at, field_for_placement};
use super::command::{apply_command, command, model, structural_edit_refusal};
use super::fill::focus_field;
use super::geometry::{contains, corner_at, dragged_rect, grid_rect};
use super::toolbar::update_forms_controls;
use super::SELECTION_GONE;

/// Starts placing a field, if a kind is armed. Returns whether the drag was
/// claimed — a `false` leaves it to [`begin_field_drag`].
pub(crate) fn begin_placement(viewer: &Viewer, page_index: usize, point: (f64, f64)) -> bool {
    if structural_edit_refusal(viewer).is_some() {
        return false;
    }
    let mut state = viewer.state.borrow_mut();
    let Some(kind) = state.form_field_kind else {
        return false;
    };
    let Some(session) = state.session.as_mut() else {
        return false;
    };
    session.form_placement = Some(FormPlacement {
        kind,
        page_index,
        origin: point,
        current: point,
    });
    true
}

/// Extends the placement in flight. Returns whether there was one.
pub(crate) fn extend_placement(viewer: &Viewer, point: (f64, f64)) -> bool {
    {
        let mut state = viewer.state.borrow_mut();
        let Some(placement) = state
            .session
            .as_mut()
            .and_then(|session| session.form_placement.as_mut())
        else {
            return false;
        };
        placement.current = point;
    }
    selection::redraw(viewer);
    true
}

/// Commits the placement in flight, if any, and disarms the placement kind —
/// the same "one placement, then back to select" posture
/// `annotations::gesture::finish_placement` documents: an armed kind that
/// stayed armed would turn the next stray drag into another field.
pub(crate) fn finish_placement(viewer: &Viewer) {
    let placement = {
        let mut state = viewer.state.borrow_mut();
        match state
            .session
            .as_mut()
            .and_then(|session| session.form_placement.take())
        {
            Some(placement) => placement,
            None => return,
        }
    };
    super::set_field_kind(viewer, None);
    command(viewer, move |session| {
        let id = FormFieldId(session.next_form_field_id);
        // Resolved before the model is borrowed mutably below, and through
        // the open handle rather than off the canvas index — see
        // `DocumentSession::backend_pages`.
        let page = session
            .backend_page_id(placement.page_index)
            .ok_or_else(crate::app::state::page_no_longer_present)?;
        {
            let snapped = viewer.page_grid.snap_interval().and_then(|step| {
                let slot = session.pages.get(placement.page_index)?;
                Some(grid_rect(&placement, slot.placement(), step))
            });
            let document = model(session)?;
            let field = match snapped {
                Some(rect) => field_at(&document.form_fields, placement.kind, id, page, rect),
                None => field_for_placement(&document.form_fields, id, page, &placement),
            };
            apply_command(document, Command::AddFormField(field));
        }
        session.next_form_field_id += 1;
        session.selected_form_field = Some(id);
        Ok(tr_args(
            "forms-added",
            &[("kind", placement.kind.label().into())],
        ))
    });
    // T-143: the panel's own focus follows the field this placement just
    // selected — read back from state rather than threading `id` out of the
    // closure above, since `command` already rebuilt `fill_rows` (and with
    // it `focus_targets`) by the time this runs.
    //
    // The lookup is bound to `selected` *before* the `if let`, not inlined
    // into its scrutinee: a `Ref` produced there would otherwise stay
    // borrowed for the whole block (temporary lifetime extension), including
    // the `focus_field` call below. `focus_field` calls `grab_focus`, which
    // GTK dispatches synchronously — it re-enters `fill::mark_selected`
    // through the widget's focus-enter signal before returning, and that
    // handler needs its own `borrow_mut()` on the same `RefCell`. With the
    // outer borrow still held, that collision panicked with "RefCell already
    // borrowed" inside a GTK C callback, which cannot unwind — aborting the
    // whole process instead of just this handler.
    let selected = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.selected_form_field);
    if let Some(id) = selected {
        focus_field(viewer, id);
    }
}

/// Grabs a field under the pointer: a corner handle of the selected one
/// resizes it, its body moves it, and any other field on the page becomes
/// the selection. Returns whether the drag was claimed — a `false` leaves
/// the press to deselect (or, outside forms-edit mode, to reach text
/// selection instead — `forms::begin_drag`'s caller decides that part).
///
/// Tried after [`begin_placement`]: a press that lands while a kind is armed
/// always places a new field, never targets an existing one — mirrors
/// `content_edit::handle_drag_end`'s own "an insert kind always creates,
/// never falls back to hit-testing" rule.
pub(crate) fn begin_field_drag(
    viewer: &Viewer,
    page_index: usize,
    point: (f64, f64),
    reach: f64,
) -> bool {
    if structural_edit_refusal(viewer).is_some() {
        return false;
    }
    let mut state = viewer.state.borrow_mut();
    let Some(session) = state.session.as_mut() else {
        return false;
    };
    let Some(document) = session.document_model.as_ref() else {
        return false;
    };

    // The selected field gets first refusal on the press, so its handles
    // stay reachable even where another field overlaps them — mirrors
    // `annotations::gesture::begin_annotation_drag`'s own precedence.
    // pdfium's page index names a page id only through the open handle's own
    // order — see `DocumentSession::backend_pages`.
    let page_id = session.backend_page_id(page_index);
    let selected = session
        .selected_form_field
        .and_then(|id| document.form_fields.get(id))
        .filter(|field| Some(field.page) == page_id);
    if let Some(field) = selected {
        let mode = match corner_at(field.rect, point, reach) {
            Some(corner) => Some(AnnotationDragMode::Resize(corner)),
            None if contains(field.rect, point) => Some(AnnotationDragMode::Move),
            None => None,
        };
        if let Some(mode) = mode {
            session.form_field_drag = Some(FormFieldDrag {
                id: field.id,
                mode,
                origin: point,
                current: point,
            });
            return true;
        }
    }

    // Topmost first: the set paints in order, so the last one drawn is the
    // one the user sees on top and means to click.
    let hit = document
        .form_fields
        .iter()
        .filter(|field| Some(field.page) == page_id)
        .filter(|field| contains(field.rect, point))
        .last()
        .map(|field| field.id);
    match hit {
        Some(id) => {
            session.selected_form_field = Some(id);
            session.form_field_drag = Some(FormFieldDrag {
                id,
                mode: AnnotationDragMode::Move,
                origin: point,
                current: point,
            });
            drop(state);
            update_forms_controls(viewer);
            selection::redraw(viewer);
            // T-143: clicking a different field into selection also moves
            // the panel's keyboard focus to it.
            focus_field(viewer, id);
            true
        }
        None => {
            let deselected = session.selected_form_field.take().is_some();
            drop(state);
            if deselected {
                update_forms_controls(viewer);
                selection::redraw(viewer);
            }
            false
        }
    }
}

/// The grid and ruler guides' pull on a field drag, if either is on.
fn snapped_drag(
    viewer: &Viewer,
    session: &crate::app::state::DocumentSession,
    drag: &FormFieldDrag,
    point: (f64, f64),
) -> Option<(f64, f64)> {
    let step = viewer.page_grid.snap_interval();
    let field = session.document_model.as_ref()?.form_fields.get(drag.id)?;
    let index = session.backend_index(field.page)?;
    let guides = crate::app::guides::snap_lines(viewer, session, index);
    if step.is_none() && guides.is_none() {
        return None;
    }
    Some(crate::app::page_grid::snap_drag(
        session.pages.get(index)?.placement(),
        drag.mode,
        field.rect,
        drag.origin,
        point,
        step,
        &guides.unwrap_or_default(),
    ))
}

/// Extends the field drag in flight. Returns whether there was one.
pub(crate) fn extend_field_drag(viewer: &Viewer, point: (f64, f64), shift: bool) -> bool {
    {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return false;
        };
        let Some(mut drag) = session.form_field_drag.take() else {
            return false;
        };
        let adjusted = snapped_drag(viewer, session, &drag, point).unwrap_or(point);
        drag.current = if shift && drag.mode == AnnotationDragMode::Move {
            crate::app::page_grid::lock_axis(drag.origin, point, adjusted)
        } else {
            adjusted
        };
        session.form_field_drag = Some(drag);
    }
    selection::redraw(viewer);
    true
}

/// Commits the field drag in flight, if any. A drag that never moved is just
/// the click that selected the field, so it records nothing.
pub(crate) fn finish_field_drag(viewer: &Viewer) {
    let drag = {
        let mut state = viewer.state.borrow_mut();
        match state
            .session
            .as_mut()
            .and_then(|session| session.form_field_drag.take())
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
        let before = document
            .form_fields
            .get(drag.id)
            .map(|field| field.rect)
            .ok_or_else(|| tr(SELECTION_GONE))?;
        let after = dragged_rect(before, &drag);
        apply_command(
            document,
            match drag.mode {
                AnnotationDragMode::Move => Command::MoveFormField {
                    id: drag.id,
                    from: before,
                    to: after,
                },
                AnnotationDragMode::Resize(_) => Command::ResizeFormField {
                    id: drag.id,
                    from: before,
                    to: after,
                },
            },
        );
        Ok(match drag.mode {
            AnnotationDragMode::Move => tr("forms-moved"),
            AnnotationDragMode::Resize(_) => tr("forms-resized"),
        })
    });
}

/// Moves the selected field by `step` points, right and down **as the page
/// is drawn** — the arrow keys (#898). Returns whether a field was selected,
/// so the key is spent on it (a refusal included) rather than scrolling.
///
/// Recorded as the `MoveFormField` a body drag records, through the same
/// [`command`], so the same structural-edit permission refuses it and each
/// press is one undo step. A press that would leave the field entirely off
/// its page is refused instead.
pub(crate) fn nudge(viewer: &Viewer, step: (f64, f64)) -> bool {
    let found = {
        let Ok(state) = viewer.state.try_borrow() else {
            return false;
        };
        state.session.as_ref().and_then(|session| {
            let id = session.selected_form_field?;
            let field = session.document_model.as_ref()?.form_fields.get(id)?;
            let page = session
                .backend_index(field.page)
                .and_then(|index| session.pages.get(index))
                .map(|slot| slot.placement());
            Some((field.rect, page))
        })
    };
    let Some((rect, page)) = found else {
        return false;
    };
    let rotation = page.map_or(PageRotation::None, |page| page.rotation);
    let (dx, dy) = step_in_pdf(rotation, step);
    let moved = move |rect: Rect| Rect {
        x: rect.x + dx,
        y: rect.y + dy,
        ..rect
    };
    if page.is_some_and(|page| !touches_page(moved(rect), page.unrotated())) {
        viewer.refuse(&tr(OFF_PAGE));
        return true;
    }
    command(viewer, move |session| {
        let id = session
            .selected_form_field
            .ok_or_else(|| tr(SELECTION_GONE))?;
        let document = model(session)?;
        let before = document
            .form_fields
            .get(id)
            .map(|field| field.rect)
            .ok_or_else(|| tr(SELECTION_GONE))?;
        apply_command(
            document,
            Command::MoveFormField {
                id,
                from: before,
                to: moved(before),
            },
        );
        Ok(tr("forms-moved"))
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::content_edit::test_support::Fixture;
    use crate::app::forms;
    use crate::app::rulers::POINTS_PER_MM;
    use crate::app::state::FieldKind;
    use gtk::prelude::*;
    use pdf_render::PageRotation;

    /// #898: in Edit forms the arrows move the selected field by a step on
    /// the displayed page — on a quarter-turned page, Right is up the PDF's
    /// y — one undo step a press; a document that withholds structural
    /// edits refuses it.
    #[gtk::test]
    fn gtk_ui_the_arrows_move_the_selected_field_as_the_page_is_drawn() {
        let fixture = Fixture::new(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        viewer.state.borrow_mut().preview_refresh_in_flight = true;
        forms::set_mode(viewer, true);
        forms::set_field_kind(viewer, Some(FieldKind::Text));
        assert!(forms::begin_drag(viewer, 0, (37., 39.), 4.));
        assert!(forms::extend_drag(viewer, (117., 99.), false));
        forms::finish_drag(viewer);
        forms::set_field_kind(viewer, None);
        let state = || {
            let state = viewer.state.borrow();
            let session = state.session.as_ref().unwrap();
            let document = session.document_model.as_ref().unwrap();
            let rect = document
                .form_fields
                .get(session.selected_form_field.unwrap())
                .unwrap()
                .rect;
            (rect, document.pending_edits.undo_depth())
        };
        let (before, depth) = state();

        assert!(crate::app::nudge::nudge(viewer, (1.0, 0.0)));
        assert!(crate::app::nudge::nudge(viewer, (0.0, 10.0)));

        let (after, now) = state();
        assert_eq!((after.x, after.y), (before.x + 10.0, before.y + 1.0));
        assert_eq!((after.width, after.height), (before.width, before.height));
        assert_eq!(now, depth + 2, "one undo step a press");

        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .unwrap()
            .annotation_access = crate::app::state::AnnotationAccess::Forbidden;
        assert!(crate::app::nudge::nudge(viewer, (1.0, 0.0)));
        assert_eq!(state(), (after, now), "refused, nothing recorded");
        assert_eq!(
            viewer.last_said(),
            structural_edit_refusal(viewer).expect("a refusal")
        );
    }

    #[gtk::test]
    fn gtk_ui_shift_keeps_an_off_grid_field_on_its_row_through_commit() {
        let fixture = Fixture::new(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        viewer.state.borrow_mut().preview_refresh_in_flight = true;
        forms::set_mode(viewer, true);
        forms::set_field_kind(viewer, Some(FieldKind::Text));
        assert!(forms::begin_drag(viewer, 0, (37., 39.), 4.));
        assert!(forms::extend_drag(viewer, (117., 99.), false));
        forms::finish_drag(viewer);
        let geometry = || {
            let state = viewer.state.borrow();
            let session = state.session.as_ref().unwrap();
            let rect = session
                .document_model
                .as_ref()
                .unwrap()
                .form_fields
                .get(session.selected_form_field.unwrap())
                .unwrap()
                .rect;
            session
                .form_field_drag
                .as_ref()
                .map_or(rect, |drag| dragged_rect(rect, drag))
        };
        let before = geometry();
        assert!(forms::begin_drag(viewer, 0, (60., 60.), 4.));
        let move_to = |point, shift| {
            assert!(forms::extend_drag(viewer, point, shift));
            geometry()
        };
        let vertical = move_to((75., 100.), true);
        assert_eq!((vertical.x, vertical.y), (before.x, before.y + 40.));
        let horizontal = move_to((100., 75.), true);
        assert_eq!((horizontal.x, horizontal.y), (before.x + 40., before.y));
        assert_eq!(move_to((100., 75.), false).y, before.y + 15.);
        viewer.page_grid.show.set_active(true);
        viewer.page_grid.snap.set_active(true);
        let free = move_to((100., 75.), false);
        assert_ne!(free.y, before.y);
        let locked = move_to((100., 75.), true);
        assert_eq!((locked.x, locked.y), (free.x, before.y));
        forms::finish_drag(viewer);
        assert_eq!(geometry(), locked);
    }

    #[gtk::test]
    fn gtk_ui_form_grid_aligns_rotated_preview_and_edits_until_hidden() {
        let fixture = Fixture::new(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        viewer.state.borrow_mut().preview_refresh_in_flight = true;
        forms::set_mode(viewer, true);
        viewer.page_grid.show.set_active(true);
        viewer.page_grid.spacing.set_value(5.0);
        viewer.page_grid.snap.set_active(true);
        let step = 5.0 * POINTS_PER_MM;
        forms::set_field_kind(viewer, Some(FieldKind::Text));
        assert!(forms::begin_drag(viewer, 0, (30.0, 31.0), 4.0));
        assert!(forms::extend_drag(viewer, (115.0, 87.0), true));
        let preview = {
            let state = viewer.state.borrow();
            let session = state.session.as_ref().unwrap();
            grid_rect(
                session.form_placement.as_ref().unwrap(),
                session.pages[0].placement(),
                step,
            )
        };
        forms::finish_drag(viewer);
        let recorded = || {
            let state = viewer.state.borrow();
            let session = state.session.as_ref().unwrap();
            session
                .document_model
                .as_ref()
                .unwrap()
                .form_fields
                .get(session.selected_form_field.unwrap())
                .unwrap()
                .rect
        };
        let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a} vs {b}");
        assert_eq!(recorded(), preview);
        close(preview.x, 2.0 * step);
        close(preview.width, 6.0 * step);
        let edit = |from, to, shift| {
            assert!(forms::begin_drag(viewer, 0, from, 4.0));
            assert!(forms::extend_drag(viewer, to, shift));
            forms::finish_drag(viewer);
            recorded()
        };
        let moved = edit((50.0, 50.0), (80.0, 65.0), false);
        close(moved.x, 4.0 * step);
        close(moved.y, 3.0 * step);
        let resized = edit(
            (moved.x + moved.width, moved.y + moved.height),
            (173.0, 128.0),
            true,
        );
        close(resized.width, 8.0 * step);
        close(resized.height, 6.0 * step);
        viewer.page_grid.show.set_active(false);
        let free = edit((80.0, 65.0), (91.0, 72.0), false);
        close(free.x, resized.x + 11.0);
        close(free.y, resized.y + 7.0);
    }

    #[gtk::test]
    fn gtk_ui_field_move_and_resize_snap_to_ruler_guides_on_a_turned_page() {
        use crate::app::guides::{self, Axis, Guide};

        let fixture = Fixture::new(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        viewer.state.borrow_mut().preview_refresh_in_flight = true;
        forms::set_mode(viewer, true);
        forms::set_field_kind(viewer, Some(FieldKind::Text));
        assert!(forms::begin_drag(viewer, 0, (37., 39.), 4.));
        assert!(forms::extend_drag(viewer, (117., 99.), false));
        forms::finish_drag(viewer);
        let recorded = || {
            let state = viewer.state.borrow();
            let session = state.session.as_ref().unwrap();
            session
                .document_model
                .as_ref()
                .unwrap()
                .form_fields
                .get(session.selected_form_field.unwrap())
                .unwrap()
                .rect
        };
        let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a} vs {b}");
        let before = recorded();
        // A quarter turn: a horizontal guide fixes PDF x, a vertical one PDF y.
        let guide = |axis, offset| Guide {
            page_index: 0,
            axis,
            offset,
        };
        guides::place_for_test(viewer, guide(Axis::Horizontal, before.x + 20.));
        assert!(forms::begin_drag(viewer, 0, (60., 60.), 4.));
        assert!(forms::extend_drag(viewer, (79.5, 64.), false));
        forms::finish_drag(viewer);
        let moved = recorded();
        close(moved.x, before.x + 20.);
        close(moved.y, before.y + 4.);

        let corner = (moved.x + moved.width, moved.y + moved.height);
        guides::place_for_test(viewer, guide(Axis::Vertical, corner.1 + 10.));
        assert!(forms::begin_drag(viewer, 0, corner, 4.));
        assert!(forms::extend_drag(
            viewer,
            (corner.0 + 5., corner.1 + 9.5),
            false
        ));
        forms::finish_drag(viewer);
        let resized = recorded();
        close(resized.x + resized.width, corner.0 + 5.);
        close(resized.y + resized.height, corner.1 + 10.);
    }
}

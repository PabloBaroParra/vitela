//! Ctrl+drag: drop a copy where the drag is released (issue #933).
//!
//! Holding Ctrl while dragging a selection leaves the original where it is
//! and lands a copy where the pointer comes up — Edit PDF content (a text
//! block, an image, a shape, several items) and annotations. Form fields
//! have no duplicate to reuse, so a Ctrl+drag of one is a plain move.
//!
//! Nothing here moves anything: the drag in flight is the move drag the
//! mode already runs, snapped and axis-locked the way it always is. Only
//! its release changes — the copy is recorded by the Ctrl+D command of its
//! kind with the drag's offset (`annotations::duplicate_moved`,
//! `content_edit::duplicate::duplicate_by`), so it is one undo step and
//! meets Ctrl+D's refusals, and the original is never touched.
//!
//! Ctrl is read on every pointer update and again on release
//! ([`update`]), so pressing or letting go of it mid-drag switches between
//! a copy and a move. Ctrl is read at the press by nothing else on the
//! canvas (Shift is the multi-selection toggle), and a Ctrl+press that never
//! travels past the click threshold stays the click it was ([`finish`]).
//! Only a move is copied: a corner drag stays a resize.
//!
//! Escape cancels any object drag in flight, copy or move (`escape`):
//! [`cancel`] drops it, and the rest of the gesture is ignored.

use gtk::gdk;
use gtk::prelude::*;
use pdf_document::AnnotationId;
use pdf_edit::Selection;

use crate::app::state::{AnnotationDragMode, DocumentSession, SelectionGesture, Viewer};

/// The cursor a drag shows while it is a copy, from the freedesktop
/// cursor names GTK resolves.
pub(crate) const COPY_CURSOR: &str = "copy";

/// The state of the drag in flight, as far as Ctrl+drag goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DragCopy {
    /// Ctrl is held and the drag moves something that can be copied.
    pub(crate) copying: bool,
    /// Escape cancelled the drag: the rest of the gesture does nothing.
    pub(crate) cancelled: bool,
}

/// Whether `modifiers` ask a drag for a copy.
pub(crate) fn wants_copy(modifiers: gdk::ModifierType) -> bool {
    modifiers.contains(gdk::ModifierType::CONTROL_MASK)
}

/// What the drag in flight would copy, and by how far in PDF space.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Carried {
    Annotation {
        id: AnnotationId,
        offset: (f64, f64),
    },
    Content {
        page_index: usize,
        members: Selection,
        offset: (f64, f64),
    },
}

fn offset(origin: (f64, f64), current: (f64, f64)) -> (f64, f64) {
    (current.0 - origin.0, current.1 - origin.1)
}

/// What the move drag in flight on `session` carries, when a copy of it can
/// be made: an annotation being moved outside content-edit mode; a text
/// block, image, shape or the multi-selection being moved inside it, with
/// no retype box open (Ctrl+D's own condition). `None` for a resize, a
/// marquee, a placement or no drag at all.
pub(crate) fn carried(session: &DocumentSession, content_edit_mode: bool) -> Option<Carried> {
    if !content_edit_mode {
        return session
            .annotation_drag
            .as_ref()
            .filter(|drag| drag.mode == AnnotationDragMode::Move)
            .map(|drag| Carried::Annotation {
                id: drag.id,
                offset: offset(drag.origin, drag.current),
            });
    }
    if session.content_editor.is_some() {
        return None;
    }
    if let Some(drag) = session
        .image_drag
        .as_ref()
        .filter(|drag| drag.mode == AnnotationDragMode::Move)
    {
        return Some(Carried::Content {
            page_index: drag.page_index,
            members: Selection {
                images: vec![drag.item.clone()],
                ..Selection::default()
            },
            offset: offset(drag.origin, drag.current),
        });
    }
    if let Some(drag) = session
        .path_drag
        .as_ref()
        .filter(|drag| drag.mode == AnnotationDragMode::Move)
    {
        return Some(Carried::Content {
            page_index: drag.page_index,
            members: Selection {
                paths: vec![drag.item.clone()],
                ..Selection::default()
            },
            offset: offset(drag.origin, drag.current),
        });
    }
    if let Some(drag) = session.text_drag.as_ref() {
        let runs = if drag.block.is_empty() {
            vec![drag.run.clone()]
        } else {
            drag.block.clone()
        };
        return Some(Carried::Content {
            page_index: drag.page_index,
            members: Selection {
                runs,
                ..Selection::default()
            },
            offset: offset(drag.origin, drag.current),
        });
    }
    // Locked items are not moved, but a copy of them can be dragged out.
    if let Some(SelectionGesture::Locked {
        page_index,
        members,
        origin,
        current,
    }) = session.selection_gesture.as_ref()
    {
        return Some(Carried::Content {
            page_index: *page_index,
            members: members.clone(),
            offset: offset(*origin, *current),
        });
    }
    if let Some(SelectionGesture::Move {
        page_index,
        origin,
        current,
    }) = session.selection_gesture.as_ref()
    {
        let held = session
            .content_selection
            .as_ref()
            .filter(|held| held.page_index == *page_index)?;
        return Some(Carried::Content {
            page_index: *page_index,
            members: held.members.clone(),
            offset: offset(*origin, *current),
        });
    }
    None
}

/// Whether the drag in flight is a copy right now. `false` while the state
/// is held elsewhere: a copy is only ever painted, never decided, from here.
pub(crate) fn copying(viewer: &Viewer) -> bool {
    viewer
        .state
        .try_borrow()
        .ok()
        .and_then(|state| state.session.as_ref().map(|s| s.drag_copy.copying))
        .unwrap_or(false)
}

/// Whether Escape cancelled the drag in flight.
pub(crate) fn cancelled(viewer: &Viewer) -> bool {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .is_some_and(|session| session.drag_copy.cancelled)
}

/// A press starts a fresh gesture: neither a copy nor cancelled yet.
pub(crate) fn begin(viewer: &Viewer) {
    if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
        session.drag_copy = DragCopy::default();
    }
}

/// Re-reads Ctrl for the drag in flight on `area`, the page layer the
/// gesture belongs to: the drag is a copy while `ctrl` is held and it moves
/// something that can be copied. Shows or takes back the copy cursor when
/// that changes.
pub(crate) fn update(viewer: &Viewer, area: Option<&gtk::Widget>, ctrl: bool) {
    let changed = {
        let mut state = viewer.state.borrow_mut();
        let mode = state.content_edit_mode;
        let Some(session) = state.session.as_mut() else {
            return;
        };
        let copying = ctrl && !session.drag_copy.cancelled && carried(session, mode).is_some();
        let changed = session.drag_copy.copying != copying;
        session.drag_copy.copying = copying;
        changed
    };
    if !changed {
        return;
    }
    if let Some(area) = area {
        show_cursor(viewer, area);
    }
    crate::app::selection::redraw(viewer);
}

/// The cursor `area` shows for the drag in flight: the copy cursor while it
/// is a copy, else what the layer shows with nothing hovered.
fn show_cursor(viewer: &Viewer, area: &gtk::Widget) {
    if copying(viewer) {
        area.set_cursor_from_name(Some(COPY_CURSOR));
    } else {
        area.set_cursor(crate::app::arming::cursor(viewer).as_ref());
    }
}

/// Resolves the release of a copy drag; `offset_px` is the gesture's own
/// offset in widget pixels. Returns whether the release was taken here.
///
/// A copy that travelled past the click threshold records the duplicate at
/// the drag's offset and drops the drag, so the move it would otherwise
/// have been is never recorded. One that did not is a click: the drag is
/// put back where it started and `false` lets the release go on as the
/// click it is, selecting what it pressed and moving nothing.
pub(crate) fn finish(viewer: &Viewer, offset_px: (f64, f64)) -> bool {
    let threshold = crate::app::content_edit::CLICK_EPSILON_PX;
    let travelled = offset_px.0.abs() >= threshold || offset_px.1.abs() >= threshold;
    let carried = {
        let mut state = viewer.state.borrow_mut();
        let mode = state.content_edit_mode;
        let Some(session) = state.session.as_mut() else {
            return false;
        };
        if !session.drag_copy.copying {
            return false;
        }
        session.drag_copy.copying = false;
        let carried = carried(session, mode);
        let moved = carried.as_ref().is_some_and(|carried| {
            let (Carried::Annotation { offset, .. } | Carried::Content { offset, .. }) = carried;
            *offset != (0.0, 0.0)
        });
        if !(travelled && moved) {
            stand_still(session);
            return false;
        }
        drop_object_drags(session);
        carried
    };
    viewer.page_grid.guide.replace(None);
    match carried {
        Some(Carried::Annotation { id, offset }) => {
            crate::app::annotations::duplicate_moved(viewer, id, offset);
        }
        Some(Carried::Content {
            page_index,
            members,
            offset,
        }) => {
            crate::app::content_edit::duplicate::duplicate_by(viewer, page_index, &members, offset)
        }
        None => return false,
    }
    true
}

/// Puts every object drag in flight back where it started, so its release
/// records no move.
fn stand_still(session: &mut DocumentSession) {
    if let Some(drag) = session.annotation_drag.as_mut() {
        drag.current = drag.origin;
    }
    if let Some(drag) = session.image_drag.as_mut() {
        drag.current = drag.origin;
    }
    if let Some(drag) = session.path_drag.as_mut() {
        drag.current = drag.origin;
    }
    if let Some(drag) = session.text_drag.as_mut() {
        drag.current = drag.origin;
    }
    if let Some(
        SelectionGesture::Move {
            origin, current, ..
        }
        | SelectionGesture::Locked {
            origin, current, ..
        },
    ) = session.selection_gesture.as_mut()
    {
        *current = *origin;
    }
}

/// Takes every object drag in flight off the session, recording nothing.
fn drop_object_drags(session: &mut DocumentSession) {
    session.annotation_drag = None;
    session.image_drag = None;
    session.path_drag = None;
    session.text_drag = None;
    session.form_field_drag = None;
    session.selection_gesture = None;
    session.rotation_drag = None;
}

/// Whether an object drag is in flight on `session`: an annotation, a form
/// field or page content being moved, resized or turned, or a marquee. What Escape
/// cancels before anything else.
pub(crate) fn in_flight(session: &DocumentSession) -> bool {
    session.annotation_drag.is_some()
        || session.image_drag.is_some()
        || session.path_drag.is_some()
        || session.text_drag.is_some()
        || session.form_field_drag.is_some()
        || session.selection_gesture.is_some()
        || session.rotation_drag.is_some()
}

/// Escape during a drag: drops the drag in flight, copy or move, recording
/// nothing, and marks the gesture cancelled so its remaining updates and its
/// release do nothing.
pub(crate) fn cancel(viewer: &Viewer) {
    {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        drop_object_drags(session);
        session.drag_copy = DragCopy {
            copying: false,
            cancelled: true,
        };
    }
    viewer.page_grid.guide.replace(None);
    restore_cursors(viewer);
    viewer.info(&crate::app::i18n::tr("drag-cancelled"));
    crate::app::selection::redraw(viewer);
}

/// The gesture is over: the copy flag goes, the pages give the copy cursor
/// back, and Escape is told there is no drag left to cancel.
pub(crate) fn end(viewer: &Viewer) {
    if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
        session.drag_copy = DragCopy::default();
    }
    restore_cursors(viewer);
    crate::app::escape::update(viewer);
}

/// Every page layer still showing the copy cursor goes back to what it
/// shows with nothing hovered.
fn restore_cursors(viewer: &Viewer) {
    let layers: Vec<gtk::DrawingArea> = {
        let state = viewer.state.borrow();
        state
            .session
            .as_ref()
            .map(|session| {
                session
                    .pages
                    .iter()
                    .map(|page| page.highlights.clone())
                    .collect()
            })
            .unwrap_or_default()
    };
    for layer in layers {
        let shown = layer.cursor().and_then(|cursor| cursor.name());
        if shown.as_deref() == Some(COPY_CURSOR) {
            layer.set_cursor(crate::app::arming::cursor(viewer).as_ref());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ctrl_asks_for_a_copy() {
        assert!(wants_copy(gdk::ModifierType::CONTROL_MASK));
        assert!(wants_copy(
            gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK
        ));
        assert!(!wants_copy(gdk::ModifierType::SHIFT_MASK));
        assert!(!wants_copy(gdk::ModifierType::ALT_MASK));
        assert!(!wants_copy(gdk::ModifierType::empty()));
    }
}

#[cfg(test)]
mod gtk_tests {
    use super::*;
    use crate::app::content_edit::test_support::Fixture;
    use crate::app::selection::{drag_to, press, release};
    use crate::app::state::ContentSelection;
    use crate::app::test_support::wait_until;
    use pdf_document::{Annotation, Command, PageContent, PageId, Rect};
    use pdf_render::PageRotation;

    const CTRL: gdk::ModifierType = gdk::ModifierType::CONTROL_MASK;
    const NONE: gdk::ModifierType = gdk::ModifierType::empty();

    /// The page as the canvas shows it, pending edits layered on.
    fn shown(viewer: &Viewer) -> PageContent {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().expect("a session");
        let backing = session.save_backing.as_ref().expect("a backing");
        pdf_save::read_pending_page_content_of(
            session.document_model.as_ref().expect("a model"),
            PageId(0),
            &backing.base,
            pdf_save::ImportedSources::none(),
        )
        .expect("the page reads")
    }

    fn entries(viewer: &Viewer) -> Vec<Command> {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().expect("a session");
        let model = session.document_model.as_ref().expect("a model");
        model.pending_edits.entries().to_vec()
    }

    fn layer(viewer: &Viewer) -> gtk::Widget {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().expect("a session");
        session.pages[0].highlights.clone().upcast()
    }

    fn cursor_name(viewer: &Viewer) -> Option<String> {
        layer(viewer)
            .cursor()
            .and_then(|cursor| cursor.name())
            .map(|name| name.to_string())
    }

    fn session_copying(viewer: &Viewer) -> bool {
        let state = viewer.state.borrow();
        state.session.as_ref().expect("a session").drag_copy.copying
    }

    /// Ctrl+drag the way the page's gesture delivers it, from `from` to `to`
    /// in PDF page space: `held` at the press, on the way, and at release.
    fn drag(fixture: &Fixture, from: (f64, f64), to: (f64, f64), held: [gdk::ModifierType; 3]) {
        let viewer = fixture.viewer();
        let area = layer(viewer);
        let (start, end) = (fixture.on_screen(from), fixture.on_screen(to));
        let halfway = ((start.0 + end.0) / 2.0, (start.1 + end.1) / 2.0);
        press(viewer, 0, start, held[0]);
        drag_to(viewer, 0, Some(&area), halfway, held[1]);
        drag_to(viewer, 0, Some(&area), end, held[1]);
        release(
            viewer,
            0,
            Some(&area),
            Some(start),
            (end.0 - start.0, end.1 - start.1),
            held[2],
        );
    }

    fn middle(rect: Rect) -> (f64, f64) {
        (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 0.05, "{a} vs {b}");
    }

    fn same_place(a: Rect, b: Rect) {
        close(a.x, b.x);
        close(a.y, b.y);
        close(a.width, b.width);
        close(a.height, b.height);
    }

    /// Where a plain drag of the shape on a `rotation` page moves it.
    fn moved_shape(rotation: PageRotation, by: (f64, f64)) -> Rect {
        let fixture = Fixture::opened_shape_page(rotation);
        let viewer = fixture.viewer();
        let original = shown(viewer).paths[0].bbox;
        let from = middle(original);
        drag(&fixture, from, (from.0 + by.0, from.1 + by.1), [NONE; 3]);
        assert_eq!(entries(viewer).len(), 1, "{}", viewer.last_said());
        shown(viewer).paths[0].bbox
    }

    /// A Ctrl+drag of the shape on a `rotation` page leaves it where it was
    /// and lands one copy where a plain drag would have moved it: one
    /// `PasteContent`, one undo step, the copy selected.
    fn copies_the_shape(rotation: PageRotation, by: (f64, f64)) {
        let moved = moved_shape(rotation, by);
        let fixture = Fixture::opened_shape_page(rotation);
        let viewer = fixture.viewer();
        let said = viewer.said_log();
        let original = shown(viewer).paths[0].bbox;
        let from = middle(original);

        drag(&fixture, from, (from.0 + by.0, from.1 + by.1), [CTRL; 3]);

        assert!(
            matches!(entries(viewer).as_slice(), [Command::PasteContent { .. }]),
            "{}",
            viewer.last_said()
        );
        let paths = shown(viewer).paths;
        assert_eq!(paths.len(), 2, "{paths:?}");
        assert_eq!(paths[0].bbox, original, "the original stays");
        same_place(paths[1].bbox, moved);
        assert_ne!(paths[1].bbox, original);
        let selected = viewer.state.borrow().session.as_ref().and_then(|session| {
            let held = session.content_selection.as_ref()?;
            Some(
                held.members
                    .paths
                    .iter()
                    .map(|path| path.bbox)
                    .collect::<Vec<_>>(),
            )
        });
        assert_eq!(selected, Some(vec![paths[1].bbox]), "the copy is selected");
        assert!(
            wait_until(|| said
                .borrow()
                .iter()
                .any(|line| line == "Duplicated 1 item. Changes are pending save.")),
            "{:?}",
            said.borrow()
        );

        viewer.undo_action.activate(None);
        assert!(entries(viewer).is_empty(), "one undo step");
        assert_eq!(shown(viewer).paths.len(), 1);
    }

    #[gtk::test]
    fn gtk_ui_ctrl_drag_drops_a_copy_of_a_shape_where_a_move_would_land() {
        copies_the_shape(PageRotation::None, (60.0, -120.0));
    }

    #[gtk::test]
    fn gtk_ui_ctrl_drag_on_a_rotated_page_lands_where_a_move_would() {
        copies_the_shape(PageRotation::Clockwise90, (60.0, -120.0));
    }

    #[gtk::test]
    fn gtk_ui_the_drag_shows_the_copy_cursor_only_while_it_is_a_copy() {
        let fixture = Fixture::opened_shape_page(PageRotation::None);
        let viewer = fixture.viewer();
        let area = layer(viewer);
        let from = middle(shown(viewer).paths[0].bbox);
        let start = fixture.on_screen(from);
        let end = fixture.on_screen((from.0 + 50.0, from.1 - 50.0));

        press(viewer, 0, start, CTRL);
        drag_to(viewer, 0, Some(&area), end, CTRL);
        assert!(session_copying(viewer));
        assert_eq!(cursor_name(viewer).as_deref(), Some(COPY_CURSOR));

        // Ctrl let go mid-drag: back to a move.
        drag_to(viewer, 0, Some(&area), end, NONE);
        assert!(!session_copying(viewer));
        assert_ne!(cursor_name(viewer).as_deref(), Some(COPY_CURSOR));

        drag_to(viewer, 0, Some(&area), end, CTRL);
        release(
            viewer,
            0,
            Some(&area),
            Some(start),
            (end.0 - start.0, end.1 - start.1),
            CTRL,
        );
        assert_ne!(cursor_name(viewer).as_deref(), Some(COPY_CURSOR));
        assert_eq!(shown(viewer).paths.len(), 2);
    }

    #[gtk::test]
    fn gtk_ui_ctrl_let_go_before_the_release_moves_instead() {
        let fixture = Fixture::opened_shape_page(PageRotation::None);
        let viewer = fixture.viewer();
        let original = shown(viewer).paths[0].bbox;
        let from = middle(original);

        drag(&fixture, from, (from.0 + 40.0, from.1), [CTRL, CTRL, NONE]);

        let paths = shown(viewer).paths;
        assert_eq!(paths.len(), 1, "moved, not copied");
        assert_ne!(paths[0].bbox, original);
        assert!(!matches!(
            entries(viewer).as_slice(),
            [Command::PasteContent { .. }]
        ));
    }

    #[gtk::test]
    fn gtk_ui_ctrl_pressed_during_a_move_makes_it_a_copy() {
        let fixture = Fixture::opened_shape_page(PageRotation::None);
        let viewer = fixture.viewer();
        let original = shown(viewer).paths[0].bbox;
        let from = middle(original);

        drag(&fixture, from, (from.0 + 40.0, from.1), [NONE, NONE, CTRL]);

        let paths = shown(viewer).paths;
        assert_eq!(paths.len(), 2);
        assert_eq!(paths[0].bbox, original);
    }

    #[gtk::test]
    fn gtk_ui_a_ctrl_click_that_does_not_travel_selects_and_records_nothing() {
        let fixture = Fixture::opened_shape_page(PageRotation::None);
        let viewer = fixture.viewer();
        let original = shown(viewer).paths[0].bbox;
        let from = middle(original);

        // Under the click threshold: a hand that shook, not a drag.
        drag(&fixture, from, (from.0 + 1.0, from.1), [CTRL; 3]);

        assert!(entries(viewer).is_empty(), "{:?}", entries(viewer));
        assert_eq!(shown(viewer).paths[0].bbox, original);
        let selected = viewer
            .state
            .borrow()
            .session
            .as_ref()
            .is_some_and(|session| session.selected_path.is_some());
        assert!(selected, "the click selected the shape");
    }

    #[gtk::test]
    fn gtk_ui_escape_cancels_a_copy_drag_and_records_nothing() {
        let fixture = Fixture::opened_shape_page(PageRotation::None);
        let viewer = fixture.viewer();
        let area = layer(viewer);
        let original = shown(viewer).paths[0].bbox;
        let from = middle(original);
        let start = fixture.on_screen(from);
        let end = fixture.on_screen((from.0 + 50.0, from.1 - 50.0));
        press(viewer, 0, start, CTRL);
        drag_to(viewer, 0, Some(&area), end, CTRL);

        let escape = viewer
            .window()
            .and_then(|window| window.lookup_action(crate::app::escape::ACTION))
            .expect("the Escape action");
        assert!(escape.is_enabled(), "a drag in flight takes Escape");
        escape.activate(None);

        assert_ne!(cursor_name(viewer).as_deref(), Some(COPY_CURSOR));
        // The rest of the gesture lands on nothing.
        drag_to(viewer, 0, Some(&area), start, CTRL);
        release(
            viewer,
            0,
            Some(&area),
            Some(start),
            (end.0 - start.0, end.1 - start.1),
            CTRL,
        );
        assert!(entries(viewer).is_empty());
        let paths = shown(viewer).paths;
        assert_eq!(paths.len(), 1, "no copy");
        assert_eq!(paths[0].bbox, original, "no move");
    }

    #[gtk::test]
    fn gtk_ui_escape_cancels_a_plain_move_too() {
        let fixture = Fixture::opened_shape_page(PageRotation::None);
        let viewer = fixture.viewer();
        let area = layer(viewer);
        let original = shown(viewer).paths[0].bbox;
        let from = middle(original);
        let start = fixture.on_screen(from);
        let end = fixture.on_screen((from.0 + 50.0, from.1));
        press(viewer, 0, start, NONE);
        drag_to(viewer, 0, Some(&area), end, NONE);

        cancel(viewer);
        release(
            viewer,
            0,
            Some(&area),
            Some(start),
            (end.0 - start.0, end.1 - start.1),
            NONE,
        );

        assert!(entries(viewer).is_empty());
        assert_eq!(shown(viewer).paths[0].bbox, original);
    }

    #[gtk::test]
    fn gtk_ui_ctrl_drag_copies_a_text_block() {
        // The fixture's two lines read as one block, which a press grabs.
        let fixture = Fixture::opened(PageRotation::None);
        let viewer = fixture.viewer();
        let originals = shown(viewer).text_runs;
        let from = Fixture::middle(&fixture.runs[0]);
        let by = (30.0, -200.0);

        drag(&fixture, from, (from.0 + by.0, from.1 + by.1), [CTRL; 3]);

        assert!(
            matches!(entries(viewer).as_slice(), [Command::PasteContent { .. }]),
            "{}",
            viewer.last_said()
        );
        let runs = shown(viewer).text_runs;
        assert_eq!(runs.len(), 2 * originals.len(), "{runs:?}");
        assert_eq!(
            &runs[..originals.len()],
            &originals[..],
            "the originals stay"
        );
        for (original, copy) in originals.iter().zip(&runs[originals.len()..]) {
            assert_eq!(copy.text, original.text);
            close(copy.bbox.x, original.bbox.x + by.0);
            close(copy.bbox.y, original.bbox.y + by.1);
        }
    }

    #[gtk::test]
    fn gtk_ui_ctrl_drag_copies_a_several_item_selection_as_one_step() {
        let fixture = Fixture::opened_shape_page(PageRotation::None);
        let viewer = fixture.viewer();
        let content = shown(viewer);
        {
            let mut state = viewer.state.borrow_mut();
            state.session.as_mut().expect("a session").content_selection = Some(ContentSelection {
                page_index: 0,
                members: Selection {
                    runs: content.text_runs.clone(),
                    paths: content.paths.clone(),
                    ..Selection::default()
                },
            });
        }
        crate::app::update_content_edit_controls(viewer);
        let from = middle(content.paths[0].bbox);

        drag(&fixture, from, (from.0 + 200.0, from.1 - 100.0), [CTRL; 3]);

        assert_eq!(entries(viewer).len(), 1, "{}", viewer.last_said());
        let after = shown(viewer);
        assert_eq!(after.text_runs.len(), 2);
        assert_eq!(after.paths.len(), 2);
        assert_eq!(
            after.paths[0].bbox, content.paths[0].bbox,
            "the original stays"
        );
        let held = viewer.state.borrow().session.as_ref().and_then(|session| {
            session
                .content_selection
                .as_ref()
                .map(|held| held.members.paths.len())
        });
        assert_eq!(held, Some(1), "the copy is the selection");
    }

    #[gtk::test]
    fn gtk_ui_ctrl_drag_is_refused_where_ctrl_d_is() {
        let fixture = Fixture::opened_shape_page(PageRotation::None);
        let viewer = fixture.viewer();
        let original = shown(viewer).paths[0].bbox;
        let from = middle(original);
        let area = layer(viewer);
        let (start, end) = (
            fixture.on_screen(from),
            fixture.on_screen((from.0 + 50.0, from.1)),
        );
        press(viewer, 0, start, CTRL);
        drag_to(viewer, 0, Some(&area), end, CTRL);
        // Ctrl+D's refusal, met while the pointer is down: the press itself
        // would not have been taken on a protected document.
        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .expect("a session")
            .content_edit_access = crate::app::state::ContentEditAccess::Forbidden;
        let refusal = viewer.content_edit_refusal().expect("refused");

        release(
            viewer,
            0,
            Some(&area),
            Some(start),
            (end.0 - start.0, end.1 - start.1),
            CTRL,
        );

        assert_eq!(viewer.last_said().as_str(), refusal);
        assert!(entries(viewer).is_empty());
        assert_eq!(shown(viewer).paths.len(), 1);
    }

    // --- Annotations, out of content-edit mode.

    fn annotations_fixture(rotation: PageRotation) -> Fixture {
        let fixture = Fixture::new(rotation);
        let viewer = fixture.viewer();
        {
            let mut state = viewer.state.borrow_mut();
            state.content_edit_mode = false;
            let session = state.session.as_mut().unwrap();
            let page = session.backend_page_id(0).unwrap();
            let annotations = &mut session.document_model.as_mut().unwrap().annotations;
            annotations.insert(pdf_annotate::shape(
                AnnotationId(1),
                page,
                Rect {
                    x: 100.0,
                    y: 400.0,
                    width: 80.0,
                    height: 40.0,
                },
                pdf_document::Color { r: 255, g: 0, b: 0 },
            ));
            session.next_annotation_id = 10;
        }
        crate::app::annotations::update_annotation_controls(viewer);
        fixture
    }

    fn annotation(viewer: &Viewer, id: u64) -> Option<Annotation> {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().unwrap();
        let document = session.document_model.as_ref().unwrap();
        document.annotations.get(AnnotationId(id)).cloned()
    }

    fn annotation_log(viewer: &Viewer) -> Vec<Command> {
        entries(viewer)
    }

    fn copies_the_annotation(rotation: PageRotation) {
        let fixture = annotations_fixture(rotation);
        let viewer = fixture.viewer();
        let said = viewer.said_log();
        let original = annotation(viewer, 1).unwrap();
        let before = crate::app::annotations::bounds(&original).unwrap();
        let from = middle(before);
        let by = (70.0, -150.0);

        drag(&fixture, from, (from.0 + by.0, from.1 + by.1), [CTRL; 3]);

        assert_eq!(
            annotation(viewer, 1).unwrap(),
            original,
            "the original stays"
        );
        let copy = annotation(viewer, 10).expect("the copy is recorded");
        let after = crate::app::annotations::bounds(&copy).unwrap();
        close(after.x, before.x + by.0);
        close(after.y, before.y + by.1);
        close(after.width, before.width);
        let selected = viewer
            .state
            .borrow()
            .session
            .as_ref()
            .unwrap()
            .selected_annotation;
        assert_eq!(selected, Some(AnnotationId(10)));
        assert!(matches!(
            annotation_log(viewer).as_slice(),
            [Command::AddAnnotation(_)]
        ));
        assert!(
            wait_until(|| said
                .borrow()
                .iter()
                .any(|line| line == "Annotation duplicated. Changes are pending save.")),
            "{:?}",
            said.borrow()
        );

        viewer.undo_action.activate(None);
        assert!(annotation(viewer, 10).is_none(), "one undo step");
        assert_eq!(annotation(viewer, 1).unwrap(), original);
    }

    #[gtk::test]
    fn gtk_ui_ctrl_drag_drops_a_copy_of_an_annotation() {
        copies_the_annotation(PageRotation::None);
    }

    #[gtk::test]
    fn gtk_ui_ctrl_drag_copies_an_annotation_on_a_rotated_page() {
        copies_the_annotation(PageRotation::Clockwise270);
    }

    #[gtk::test]
    fn gtk_ui_the_carried_annotation_copy_is_what_the_release_records() {
        let fixture = annotations_fixture(PageRotation::None);
        let viewer = fixture.viewer();
        let area = layer(viewer);
        let before = crate::app::annotations::bounds(&annotation(viewer, 1).unwrap()).unwrap();
        let from = middle(before);
        let start = fixture.on_screen(from);
        let end = fixture.on_screen((from.0 + 30.0, from.1 + 30.0));
        press(viewer, 0, start, CTRL);
        drag_to(viewer, 0, Some(&area), end, CTRL);

        assert!(session_copying(viewer));
        assert_eq!(cursor_name(viewer).as_deref(), Some(COPY_CURSOR));
        let carried = {
            let state = viewer.state.borrow();
            carried(state.session.as_ref().unwrap(), false)
        };
        let Some(Carried::Annotation { id, offset }) = carried else {
            panic!("an annotation is carried: {carried:?}");
        };
        assert_eq!(id, AnnotationId(1));
        close(offset.0, 30.0);
        close(offset.1, 30.0);
    }

    #[gtk::test]
    fn gtk_ui_a_ctrl_corner_drag_stays_a_resize() {
        let fixture = annotations_fixture(PageRotation::None);
        let viewer = fixture.viewer();
        {
            let mut state = viewer.state.borrow_mut();
            state.session.as_mut().unwrap().selected_annotation = Some(AnnotationId(1));
        }
        let before = crate::app::annotations::bounds(&annotation(viewer, 1).unwrap()).unwrap();
        // The top-right corner as drawn on an upright page.
        let corner = (before.x + before.width, before.y + before.height);

        drag(
            &fixture,
            corner,
            (corner.0 + 40.0, corner.1 + 20.0),
            [CTRL; 3],
        );

        assert!(annotation(viewer, 10).is_none(), "no copy");
        let after = crate::app::annotations::bounds(&annotation(viewer, 1).unwrap()).unwrap();
        assert!(after.width > before.width, "{before:?} -> {after:?}");
    }
}

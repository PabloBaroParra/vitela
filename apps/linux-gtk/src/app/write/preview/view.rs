//! Where the user was *looking*, carried across a preview refresh's reopen:
//! the screen on show, the zoom, and the reading position.
//!
//! The other half of what [`super::refresh_preview`] lifts over
//! `document::show_document` — see [`super::edits`] for what the user had
//! edited, and for why each of these is a `take`/`restore` pair.
//!
//! These three are also the reason the restores have an order.
//! [`restore_screen`] runs last because the stack only hands allocations to
//! the page it is showing, and [`restore_view_state`] reads them.

use gtk::glib;
use gtk::prelude::*;

use crate::app::document::is_current;
use crate::app::state::Viewer;

/// Reads which view-stack page is on show, so [`refresh_preview`](super::refresh_preview) can put it
/// back after the rebuild.
///
/// `document::show_document` always lands on the editor page, which is right for an
/// open — the user asked for a document and a document is what they get — and
/// wrong for a refresh, which rebuilds the document already on screen rather
/// than navigating anywhere. Every page operation run from the Organize
/// screen goes `organize::command` -> [`refresh_preview`](super::refresh_preview), so without this a
/// single reorder or delete threw the user back to the editor mid-organize
/// and made them re-enter the screen to move the next page.
pub(super) fn take_screen(viewer: &Viewer) -> Option<glib::GString> {
    viewer.view_stack.visible_child_name()
}

/// Puts [`take_screen`]'s result back.
///
/// Runs *after* [`restore_view_state`], not before: `show_document`'s
/// measuring and the zoom/scroll restore both read allocations the stack only
/// hands to the page it is showing, so the editor has to stay on show for the
/// whole rebuild and step aside only once it is done.
///
/// Unconditional on the session, unlike the two restores above it — a screen
/// is a widget, and where the user is standing in the app has no business
/// depending on whether a model survived the reopen.
pub(super) fn restore_screen(viewer: &Viewer, preserved: Option<glib::GString>) {
    let Some(screen) = preserved else {
        return;
    };
    if viewer.view_stack.visible_child_name().as_deref() != Some(screen.as_str()) {
        viewer.view_stack.set_visible_child_name(&screen);
    }
}

/// Where the user was looking, as opposed to what they had edited
/// ([`EditState`](super::edits::EditState)) or what is being rendered.
///
/// `document::show_document` resets both halves for the same reason: a *different*
/// document has no business inheriting the previous one's zoom or scroll
/// position. Re-showing the same one does.
#[derive(Clone, Copy)]
pub(crate) struct ViewState {
    zoom: crate::app::layout::Zoom,
    reading: crate::app::page_stack::ReadingPosition,
}

impl ViewState {
    /// A view to restore that was not read off this window: one remembered
    /// from an earlier run (`session_state`).
    pub(crate) fn new(
        zoom: crate::app::layout::Zoom,
        reading: crate::app::page_stack::ReadingPosition,
    ) -> Self {
        Self { zoom, reading }
    }

    pub(crate) fn zoom(&self) -> crate::app::layout::Zoom {
        self.zoom
    }

    pub(crate) fn reading(&self) -> crate::app::page_stack::ReadingPosition {
        self.reading
    }
}

/// A restore the scroller could not take yet: the one place a view waits.
///
/// The position is page-anchored ([`ViewState`]) and turned into a scroll
/// offset only when applied, against the pages as laid out at that moment —
/// a pixel offset taken before a page above it changed height would put the
/// reader somewhere else. It waits while the scroller has not been laid out
/// for those pages yet: a document just shown, pages resized while the
/// editor is not on show (a turn made from Organize), a grown page whose new
/// extent the scroller has not caught up with.
///
/// There is at most one, owned by the window: a later restore replaces it,
/// and it is dropped as soon as it lands. It lapses on its own once another
/// session is installed, or the zoom it was taken at is no longer the
/// session's.
///
/// Keyed by the session, not the generation. A page op or a save from
/// Organize starts a new generation before its reopen lands, and its own
/// `take_view_state` must still find the restore waiting from the op before
/// — the scroller's offset is the clamped one. That cannot restore a stale
/// position: every way another document reaches the screen (an open, a
/// reload, a rebuild, a tab switch) installs a new session and so lapses it,
/// and every restore that comes after replaces it. Within one session the
/// position is a page and a point in it, resolved against the pages as laid
/// out when it is applied, so turns and edits in between only move where it
/// lands to where that page now is.
#[derive(Clone, Copy)]
pub(crate) struct PendingView {
    session_id: u64,
    view: ViewState,
}

/// The pending restore, if it is still the session's.
fn live_pending(state: &crate::app::state::ViewerState) -> Option<PendingView> {
    let pending = state.pending_view?;
    let session = state.session.as_ref()?;
    (pending.session_id == state.session_id && pending.view.zoom == session.zoom).then_some(pending)
}

/// Reads the current zoom and reading position. Pure observation — unlike
/// `edits::take_edit_state` there is nothing to move out, because
/// `document::show_document` rebuilds these from scratch rather than carrying them.
///
/// While a restore is still waiting for the scroller ([`PendingView`]), that
/// restore *is* where the reader is: the scroller's offset has not been
/// moved there yet, and may have been measured against other page heights.
pub(crate) fn take_view_state(viewer: &Viewer) -> Option<ViewState> {
    // Read before the borrow: `vadjustment()` touches the widget tree, not
    // `viewer.state`, but keeping the two apart is what lets the borrow below
    // stay as short as it is.
    let offset = viewer.scroll.vadjustment().value();
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    if let Some(pending) = live_pending(&state) {
        return Some(pending.view);
    }
    Some(ViewState {
        zoom: session.zoom,
        reading: session.page_stack.reading_position(offset),
    })
}

/// Puts the zoom and reading position back after `document::show_document` has reset
/// them to "freshly opened": fit-width, scrolled to the top — or after a
/// preview refresh changed the height of pages above the reader.
///
/// Order matters. `set_zoom` recomputes every page's box and with it
/// `page_stack`, so the reading position must be resolved *after* it —
/// against the stacking the user will actually be scrolling through, not the
/// fit-width one `show_document` left behind.
///
/// Scrolls at once when the scroller can take it, and otherwise leaves it
/// pending ([`PendingView`]) for [`connect_pending_view`] to apply once the
/// scroller has been laid out for these pages.
pub(crate) fn restore_view_state(viewer: &Viewer, generation: u64, preserved: Option<ViewState>) {
    let Some(preserved) = preserved else {
        return;
    };
    if !is_current(viewer, generation) {
        return;
    }
    // A no-op when the zoom already matches `show_document`'s fresh default;
    // a full `refresh_layout` when it does not (see its own guard).
    crate::app::layout::set_zoom(viewer, preserved.zoom);
    {
        let mut state = viewer.state.borrow_mut();
        if state.session.is_none() {
            return;
        }
        let session_id = state.session_id;
        state.pending_view = Some(PendingView {
            session_id,
            view: preserved,
        });
    }
    apply_pending_view(viewer);
}

/// Applies the pending restore each time the scroller's extent changes —
/// the moment it is laid out for the pages the restore is resolved against.
pub(crate) fn connect_pending_view(viewer: &Viewer) {
    viewer.scroll.vadjustment().connect_changed({
        let viewer = viewer.clone();
        move |_| apply_pending_view(&viewer)
    });
}

/// Scrolls to the pending restore, resolved against the pages as laid out
/// now, and drops it once it has landed: when the scroller shows it, or has
/// been laid out for these pages and cannot come any closer. Until then it
/// is left for the next change of extent, and a scroller that clamps it in
/// the meantime does not count as having landed it.
fn apply_pending_view(viewer: &Viewer) {
    let (target, extent) = {
        let Ok(mut state) = viewer.state.try_borrow_mut() else {
            return;
        };
        if state.pending_view.is_none() {
            return;
        }
        let Some(pending) = live_pending(&state) else {
            state.pending_view = None;
            return;
        };
        let stack = &state.session.as_ref().expect("a live restore").page_stack;
        let extent = stack.len().checked_sub(1).map_or(0.0, |last| {
            stack.top(last) + f64::from(stack.height(last).unwrap_or(0))
        });
        (stack.position_offset(pending.view.reading), extent)
    };
    // No borrow held: `set_value` emits `value_changed`, whose handlers
    // borrow the state again.
    let adjustment = viewer.scroll.vadjustment();
    if (adjustment.value() - target).abs() > 0.5 {
        adjustment.set_value(target);
    }
    let landed = (adjustment.value() - target).abs() <= 0.5;
    // An extent left over from taller pages is not these pages laid out.
    let laid_out = (adjustment.upper() - extent.max(adjustment.page_size())).abs() <= 1.0;
    if landed || laid_out {
        viewer.state.borrow_mut().pending_view = None;
    }
}

#[cfg(test)]
mod tests {
    use super::{restore_screen, take_screen};
    use crate::app::home::{show_editor, EDITOR_PAGE};
    use crate::app::organize::ORGANIZE_PAGE;
    use crate::app::ui_tests::built_ui;
    use gtk::prelude::*;

    /// A preview refresh rebuilds the document that is already on screen; it
    /// is not a navigation, so it must leave the user on the screen they were
    /// using. `show_document` — which every refresh runs through — always
    /// switches to the editor page, and that is what used to eject the user
    /// from Organize on every single page move.
    #[gtk::test]
    fn gtk_ui_a_rebuild_leaves_the_user_on_the_screen_they_were_using() {
        let built = built_ui();
        built
            .viewer
            .view_stack
            .set_visible_child_name(ORGANIZE_PAGE);

        let preserved = take_screen(&built.viewer);
        // Stands in for `show_document`, whose one effect on the view stack
        // this is; the rest of it needs an opened pdfium document.
        show_editor(&built.viewer);
        assert_eq!(
            built.viewer.view_stack.visible_child_name().as_deref(),
            Some(EDITOR_PAGE),
            "the rebuild is expected to land on the editor — that is the behavior being undone"
        );
        restore_screen(&built.viewer, preserved);

        assert_eq!(
            built.viewer.view_stack.visible_child_name().as_deref(),
            Some(ORGANIZE_PAGE)
        );
        built.window.close();
    }

    /// The editor is the common case, and putting it back must be a no-op
    /// rather than a second switch to the page already on show.
    #[gtk::test]
    fn gtk_ui_a_rebuild_started_from_the_editor_stays_on_the_editor() {
        let built = built_ui();
        built.viewer.view_stack.set_visible_child_name(EDITOR_PAGE);

        let preserved = take_screen(&built.viewer);
        show_editor(&built.viewer);
        restore_screen(&built.viewer, preserved);

        assert_eq!(
            built.viewer.view_stack.visible_child_name().as_deref(),
            Some(EDITOR_PAGE)
        );
        built.window.close();
    }
}

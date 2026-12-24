//! The toolbar's page number field: it reads the first page on screen, and
//! going to another page is typing its number there and pressing Enter.
//!
//! ## Who writes the field
//!
//! `render::update_viewport` reports every new first page ([`show_page`]),
//! but only while the user is not typing in the field: a scroll tick must
//! not overwrite a half-typed number. Everything that ends the typing —
//! Enter, Escape, the cursor leaving — writes the current page back
//! ([`show_current`]), so the field never keeps a number the view is not on.
//!
//! Its tab leaving the screen ends it too ([`tab_left`]): the number was typed
//! for the pages of that document. A save, which opens the same document again,
//! does not.
//!
//! ## Where the cursor goes
//!
//! Enter on a page that exists goes there and hands the cursor to the canvas,
//! where the arrow keys go on from the new page. Enter on anything else — not
//! a number, page 0, past the last page — goes nowhere, puts the current page
//! back and keeps the cursor, selected, for another try. Escape puts the
//! current page back and hands the cursor to the canvas. Ctrl+L
//! ([`shortcuts::GO_TO_PAGE`]) is the way in: it selects the field's number,
//! so the first digit typed replaces it.
//!
//! The field sits in the toolbar, outside the canvas's scrolled window, so
//! putting the cursor in it scrolls nothing. Giving the canvas the cursor
//! back can (`content_edit::editor::focus_without_scrolling` tells that
//! story): both adjustments are held across it.

use gtk::prelude::*;
use gtk::{gdk, glib, EventControllerFocus, EventControllerKey, PropagationPhase};

use super::home::EDITOR_PAGE;
use super::i18n::tr_args;
use super::shortcuts;
use super::state::Viewer;

/// The page index `text` names in a document of `page_count` pages: the
/// one-based number the user reads, surrounding blanks allowed. `None` for
/// anything that is not a page of this document.
pub(crate) fn parse_page(text: &str, page_count: usize) -> Option<usize> {
    let number: usize = text.trim().parse().ok()?;
    (1..=page_count).contains(&number).then(|| number - 1)
}

/// Shows `first`, a page index, out of `page_count` — unless the user is
/// typing in the field, which keeps what they typed. The total is always
/// written: it is not something they type. The footer's "Page N of M" is
/// always written too: it reports where the view is, not what is typed.
pub(crate) fn show_page(viewer: &Viewer, first: usize, page_count: usize) {
    viewer.page_total.set_text(&format!("/ {page_count}"));
    write_footer(viewer, first, page_count);
    if !is_typing(viewer) {
        write_page(viewer, first);
    }
}

/// The tab on screen is being left or closed: a number being typed was for its
/// document, so the field lets go of the cursor and reads the next one's page
/// when `render::update_viewport` reports it.
pub(crate) fn tab_left(viewer: &Viewer) {
    if is_typing(viewer) {
        leave_to_canvas(viewer);
    }
}

/// The footer's "Page N of M", shown on the editor only.
fn write_footer(viewer: &Viewer, first: usize, page_count: usize) {
    let text = tr_args(
        "editor-footer-page",
        &[("page", (first + 1).into()), ("total", page_count.into())],
    );
    let label = &viewer.footer_page;
    label.set_text(&text);
    label.update_property(&[gtk::accessible::Property::Label(&text)]);
    label.set_visible(viewer.view_stack.visible_child_name().as_deref() == Some(EDITOR_PAGE));
}

/// Writes the session's current page into the field, typing or not: the
/// typing is over. Nothing without a page on screen yet, or while the state
/// is mutably borrowed — a focus change in the middle of a handler, which
/// reports the page itself once it is done.
fn show_current(viewer: &Viewer) {
    let current = viewer.state.try_borrow().ok().and_then(|state| {
        state
            .session
            .as_ref()
            .and_then(|session| session.last_visible.map(|(first, _)| first))
    });
    if let Some(first) = current {
        write_page(viewer, first);
    }
}

fn write_page(viewer: &Viewer, first: usize) {
    let text = (first + 1).to_string();
    // Only on a change: setting the same text still moves the cursor.
    if viewer.page_entry.text() != text {
        viewer.page_entry.set_text(&text);
    }
}

/// Whether the cursor is in the field. A `GtkEntry` hands its focus to an
/// inner `GtkText`, so the focus widget is a descendant.
fn is_typing(viewer: &Viewer) -> bool {
    let entry = viewer.page_entry.upcast_ref::<gtk::Widget>();
    entry
        .root()
        .and_then(|root| root.focus())
        .is_some_and(|focused| &focused == entry || focused.is_ancestor(entry))
}

/// Ctrl+L: the cursor in the field, its number selected. Only on the
/// editor with a document, where the field is on screen; elsewhere the key
/// does nothing, like the panel keys (`window_commands::toggle_panel`).
pub(crate) fn focus_field(viewer: &Viewer) {
    let on_editor = viewer.view_stack.visible_child_name().as_deref() == Some(EDITOR_PAGE);
    if !on_editor || viewer.state.borrow().session.is_none() {
        return;
    }
    viewer.page_entry.grab_focus();
    viewer.page_entry.select_region(0, -1);
}

/// Enter: to the typed page and back to the canvas, or, for a page the
/// document does not have, back to the current number to try again.
fn go(viewer: &Viewer) {
    let target = {
        let state = viewer.state.borrow();
        state
            .session
            .as_ref()
            .and_then(|session| parse_page(&viewer.page_entry.text(), session.pages.len()))
    };
    match target {
        Some(page_index) => {
            super::navigate_to_page(viewer, page_index);
            leave_to_canvas(viewer);
            show_current(viewer);
        }
        None => {
            show_current(viewer);
            viewer.page_entry.select_region(0, -1);
        }
    }
}

/// Escape: the typing is dropped, the current page put back and the cursor
/// handed to the canvas.
fn cancel(viewer: &Viewer) {
    leave_to_canvas(viewer);
    show_current(viewer);
}

/// Hands the cursor to the canvas without letting it scroll.
fn leave_to_canvas(viewer: &Viewer) {
    let scroll = &viewer.scroll;
    let (horizontal, vertical) = (scroll.hadjustment(), scroll.vadjustment());
    let (left, top) = (horizontal.value(), vertical.value());
    if !scroll.grab_focus() {
        if let Some(root) = viewer.page_entry.root() {
            root.set_focus(None::<&gtk::Widget>);
        }
    }
    horizontal.set_value(left);
    vertical.set_value(top);
}

/// Installs `win.go-to-page` with its key, and the field's own Enter,
/// Escape and focus handling.
pub(crate) fn connect(
    application: &gtk::Application,
    window: &gtk::ApplicationWindow,
    viewer: &Viewer,
) {
    let action = gtk::gio::SimpleAction::new(shortcuts::GO_TO_PAGE.action, None);
    action.connect_activate({
        let viewer = viewer.clone();
        move |_, _| focus_field(&viewer)
    });
    window.add_action(&action);
    shortcuts::GO_TO_PAGE.install(application);

    viewer.page_entry.connect_activate({
        let viewer = viewer.clone();
        move |_| go(&viewer)
    });

    // Capture, so the inner `GtkText` never gets a say: it does nothing
    // with Escape, and an input method composing there would.
    let keys = EventControllerKey::new();
    keys.set_propagation_phase(PropagationPhase::Capture);
    keys.connect_key_pressed({
        let viewer = viewer.clone();
        move |_, key, _, _| {
            if key != gdk::Key::Escape {
                return glib::Propagation::Proceed;
            }
            cancel(&viewer);
            glib::Propagation::Stop
        }
    });
    viewer.page_entry.add_controller(keys);

    // A click elsewhere ends the typing too, and leaves no stray number.
    let focus = EventControllerFocus::new();
    focus.connect_leave({
        let viewer = viewer.clone();
        move |_| show_current(&viewer)
    });
    viewer.page_entry.add_controller(focus);
}

/// Whether `widget` is, or is inside, the page field — for `escape`, which
/// leaves the key to it.
pub(crate) fn contains(viewer: &Viewer, widget: &gtk::Widget) -> bool {
    let entry = viewer.page_entry.upcast_ref::<gtk::Widget>();
    widget == entry || widget.is_ancestor(entry)
}

#[cfg(test)]
mod tests;

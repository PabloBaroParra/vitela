//! Moving through the document with the keyboard: Page Up and Page Down, Home
//! and End, the arrows, and Alt+Page Down / Alt+Page Up from page to page.
//!
//! ## Why these are not left to the scroller
//!
//! `GtkScrolledWindow` has bindings for most of these keys, and they never
//! ran. A key press is delivered to the widget that has the focus and to its
//! ancestors, and the focus was usually somewhere in the toolbar or a side
//! panel, of which the canvas's scroller is not an ancestor. Its bindings
//! were never on the key's path, and Page Down and End did nothing at all.
//!
//! ## The pages and the focus
//!
//! Each page is a named group ("Page 3 of 12", `document::page_column`),
//! and one page at a time can take the focus: the one on screen, a roving
//! Tab stop that follows the scroll. Tab therefore enters the document where
//! the user is reading and leaves it with the next press, whatever the page
//! count. Alt+Page Down and Alt+Page Up put the next or previous page at the
//! top of the view and give it the focus, which is what makes a screen
//! reader say where the user now is ([`turn_page`]). A page that has the
//! focus keeps it, and stays the Tab stop, while the view is scrolled away
//! from it.
//!
//! So the keys are read on the window, in its capture phase, and applied to
//! the canvas's adjustments directly. That makes them work wherever the
//! focus happens to rest — and makes *who the key belongs to* a decision
//! this module has to take, since it now sees the key first ([`takes`]):
//!
//! * A text field, the inline editor, a spin button, the command palette, an
//!   open popover and every control that moves something of its own with
//!   these keys (a list, a slider, a drop-down) keep all of them.
//! * Any other control — a button, a toggle, a toolbar group — has no use
//!   for Page Up, Page Down, Home or End: with the focus on one, those
//!   scroll the document. It does use the arrows — they move the focus to
//!   the next control — so the arrows stay with it.
//! * With the focus on the canvas, or nowhere, every key scrolls — except
//!   that an arrow, or Shift with one, moves the selection when there is
//!   one a drag could move ([`super::nudge`], #898).
//!
//! The paging keys are given up by default and kept by a named few, rather
//! than the other way round: where the focus rests after a click on the
//! toolbar is an accident of what was clicked, and the document not
//! scrolling "because a toolbar group has the focus" is the defect this
//! module exists to end. The arrows are the opposite — kept unless the
//! canvas plainly has the focus — because moving the focus with them is
//! something every control does.
//!
//! A click on the page gives the canvas the focus, and so does a document
//! arriving on screen — an open, a switch to its tab — unless a text field
//! or a popover has it: a field keeps the cursor while the user works on
//! the page with the mouse, as it always has. So the arrows scroll a
//! document that has just been opened, and one that has just been clicked.
//! They stop when the user moves the focus to a control, and that is the
//! control's to keep: an edit made from a panel button redraws the page
//! without taking the focus off the button.
//!
//! These are not window actions: an accelerator is taken before the focused
//! widget is asked, so each key would need its action switched on and off
//! at every focus change. A decision made at the key press reads the focus
//! as it is. The keys are listed in `shortcuts::table` all the same, where
//! the conflict check and the shortcuts window read them.

mod bindings;
mod rule;

use gtk::prelude::*;
use gtk::{gdk, glib, EventControllerKey, GestureClick, PropagationPhase};

use super::home::EDITOR_PAGE;
use super::state::Viewer;

pub(crate) use bindings::{Nav, BINDINGS};
pub(crate) use rule::{nudges, takes, Context, Focus};

use bindings::nav_for;
use rule::{end_target, neighbour, step};

fn focused(viewer: &Viewer) -> Option<gtk::Widget> {
    viewer
        .window()
        .and_then(|window| gtk::prelude::GtkWindowExt::focus(&window))
}

fn focus(viewer: &Viewer, focused: Option<&gtk::Widget>) -> Focus {
    let Some(focused) = focused else {
        return Focus::Nowhere;
    };
    if super::annotations::text_input_has_focus(viewer) || moves_with_these_keys(focused) {
        return Focus::Keyed;
    }
    let canvas: &gtk::Widget = viewer.scroll.upcast_ref();
    if focused == canvas || focused.is_ancestor(canvas) {
        return Focus::Canvas;
    }
    // The window itself holds the focus when no widget in it does.
    if focused.is::<gtk::Window>() {
        return Focus::Nowhere;
    }
    Focus::Control
}

/// Whether `widget` is a control that Page Up, Page Down, Home and End
/// already do something in: they move a slider's value, a list's cursor, a
/// drop-down's choice.
fn moves_with_these_keys(widget: &gtk::Widget) -> bool {
    widget.is::<gtk::Range>()
        || widget.is::<gtk::ListBox>()
        || widget.is::<gtk::ListBoxRow>()
        || widget.is::<gtk::ListBase>()
        || widget.is::<gtk::DropDown>()
        || widget.is::<gtk::Notebook>()
        || widget.ancestor(gtk::DropDown::static_type()).is_some()
}

/// Reads the context, or `None` while the state is mutably borrowed — a key
/// arriving in the middle of a handler is left to whoever else wants it.
fn context(viewer: &Viewer) -> Option<Context> {
    let (palette_open, has_pages) = {
        let state = viewer.state.try_borrow().ok()?;
        (
            state.palette_open,
            state
                .session
                .as_ref()
                .is_some_and(|session| !session.pages.is_empty()),
        )
    };
    let focused = focused(viewer);
    Some(Context {
        document_on_screen: has_pages
            && viewer.view_stack.visible_child_name().as_deref() == Some(EDITOR_PAGE),
        palette_open,
        popover_focused: focused
            .as_ref()
            .is_some_and(|focused| focused.ancestor(gtk::Popover::static_type()).is_some()),
        focus: focus(viewer, focused.as_ref()),
    })
}

/// Moves the view as `nav` says.
fn go(viewer: &Viewer, nav: Nav) {
    let vertical = viewer.scroll.vadjustment();
    match nav {
        Nav::FirstPage => vertical.set_value(vertical.lower()),
        Nav::LastPage => {
            let top = {
                let state = viewer.state.borrow();
                state.session.as_ref().map(|session| {
                    let stack = &session.page_stack;
                    stack.top(stack.len().saturating_sub(1))
                })
            };
            if let Some(top) = top {
                let bottom = (vertical.upper() - vertical.page_size()).max(vertical.lower());
                vertical.set_value(end_target(vertical.value(), top, bottom));
            }
        }
        Nav::Left | Nav::Right => {
            let horizontal = viewer.scroll.hadjustment();
            if let Some(step) = step(nav, horizontal.page_size()) {
                horizontal.set_value(horizontal.value() + step);
            }
        }
        Nav::PageUp | Nav::PageDown | Nav::LineUp | Nav::LineDown => {
            if let Some(step) = step(nav, vertical.page_size()) {
                vertical.set_value(vertical.value() + step);
            }
        }
        Nav::NextPage | Nav::PreviousPage => turn_page(viewer, nav),
    }
}

/// Puts the page after or before the current one at the top of the view
/// and gives it the focus, so a screen reader names it.
///
/// "The current one" is the focused page while it is on screen — the view
/// cannot always bring the last pages to its top, and the page the view
/// reads as first would then send the focus backwards — and otherwise the
/// first page on screen, or the current page while no range on screen has
/// been computed.
fn turn_page(viewer: &Viewer, nav: Nav) {
    let (overlay, top) = {
        let state = viewer.state.borrow();
        let Some(session) = state.session.as_ref() else {
            return;
        };
        let Some(column) = session.page_column.as_ref() else {
            return;
        };
        let on_screen = |index: &usize| {
            session
                .last_visible
                .is_none_or(|(first, last)| (first..=last).contains(index))
        };
        let from = column
            .focused_page(&session.pages)
            .filter(on_screen)
            .or(session.last_visible.map(|(first, _)| first))
            // No range computed yet, as right after a zoom, a tab switch or
            // a preview swap: the page last marked current is still the one
            // the user was reading.
            .or(column.current_page())
            .unwrap_or(0);
        let Some(target) = neighbour(nav, from, session.pages.len()) else {
            return;
        };
        column.move_tab_stop(target, &session.pages);
        column.mark_current(target, &session.pages);
        (
            session.pages[target].overlay.clone(),
            session.page_stack.top(target),
        )
    };
    // GTK scrolls a newly focused child into view, which for a page wider
    // than a zoomed view means its left edge: the horizontal position is
    // put back, and the vertical one is the page's top anyway.
    let (horizontal, vertical) = (viewer.scroll.hadjustment(), viewer.scroll.vadjustment());
    let left = horizontal.value();
    overlay.grab_focus();
    horizontal.set_value(left);
    vertical.set_value(top);
}

/// Answers one key press: moves the selection with an arrow when there is
/// one to move ([`super::nudge`]), else scrolls and stops the key when it is
/// the canvas's, and lets it go on otherwise.
///
/// A key the canvas takes is stopped even when the view is already at the
/// end it points to, so it never falls through to move the focus instead.
pub(crate) fn handle_key(
    viewer: &Viewer,
    key: gdk::Key,
    modifiers: gdk::ModifierType,
) -> glib::Propagation {
    // An arrow moves the selection first, where there is one to move (#898).
    if let Some(step) = super::nudge::step_for(key, modifiers) {
        if context(viewer).is_some_and(nudges) && super::nudge::nudge(viewer, step) {
            return glib::Propagation::Stop;
        }
    }
    let Some(nav) = nav_for(key, modifiers) else {
        return glib::Propagation::Proceed;
    };
    if !context(viewer).is_some_and(|context| takes(nav, context)) {
        return glib::Propagation::Proceed;
    }
    go(viewer, nav);
    glib::Propagation::Stop
}

/// Gives the canvas the focus when a document has just arrived on screen —
/// opened in front, or its tab switched to — so the arrows scroll it
/// without a click on the page first. Like the click, it leaves a text
/// field and a popover the focus they have.
pub(crate) fn focus_on_arrival(viewer: &Viewer) {
    if context(viewer).is_some_and(|context| context.document_on_screen) {
        focus_canvas(viewer);
    }
}

/// Gives the canvas the focus for a click on the page, unless a text field
/// or a popover has it.
fn focus_canvas(viewer: &Viewer) {
    let Some(context) = context(viewer) else {
        return;
    };
    if context.popover_focused || context.palette_open || context.focus == Focus::Canvas {
        return;
    }
    if super::annotations::text_input_has_focus(viewer) {
        return;
    }
    viewer.scroll.grab_focus();
}

/// Reads the keys on `window` and makes a click on `page_area` give the
/// canvas the focus.
pub(super) fn connect(window: &gtk::ApplicationWindow, page_area: &gtk::Overlay, viewer: &Viewer) {
    // Stated rather than relied on: the canvas has to be able to hold the
    // focus for a click on the page to hand it over.
    viewer.scroll.set_focusable(true);

    let keys = EventControllerKey::new();
    // Capture, on the window: the only place every key passes whatever has
    // the focus. `handle_key` gives back the ones that are not the canvas's.
    keys.set_propagation_phase(PropagationPhase::Capture);
    keys.connect_key_pressed({
        let viewer = viewer.clone();
        move |_, key, _, modifiers| handle_key(&viewer, key, modifiers)
    });
    window.add_controller(keys);

    let click = GestureClick::new();
    // Every button, and never claimed: this only watches the press go by on
    // its way to the page's own gestures.
    click.set_button(0);
    click.set_propagation_phase(PropagationPhase::Capture);
    click.connect_pressed({
        let viewer = viewer.clone();
        move |_, _, _, _| focus_canvas(&viewer)
    });
    page_area.add_controller(click);
}

#[cfg(test)]
mod tests;

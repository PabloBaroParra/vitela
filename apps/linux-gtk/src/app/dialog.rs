//! What every custom dialog window in this shell shares.
//!
//! A dialog here is a plain `gtk::Window`, and a plain window does two
//! things a dialog should not: it ignores Escape, and it leaves its buttons
//! wherever the code that built it happened to append them. The two helpers
//! below are the one answer to each, so every dialog backs out and lays out
//! its buttons the same way.
//!
//! - [`close_on_escape`] makes Escape *close* the window — `close`, not
//!   `destroy`, so the dialog's own `close-request` handler runs and Escape
//!   is the same answer as the title bar's close button. Each dialog makes
//!   that handler its Cancel; Escape needs nothing more.
//! - [`action_row`] builds the row of buttons at the foot of a dialog:
//!   right-aligned, Cancel just left of the primary answer, any other
//!   buttons further left, and the primary styled — and made the window's
//!   default, so Enter answers with it, unless what it does cannot be taken
//!   back.

use gtk::prelude::*;
use gtk::{gdk, glib, Align, Box as GtkBox, Button, EventControllerKey, Orientation};

/// Gap between two buttons in a dialog's action row.
pub(crate) const ACTION_SPACING: i32 = 8;

/// Makes Escape close `window`, through `close` — so its `close-request`
/// handler runs, exactly as for the title bar's close button.
///
/// Bubble phase: whatever has the focus and has a use for Escape (an open
/// drop-down's popover, an input-method composition) answers first.
pub(crate) fn close_on_escape(window: &gtk::Window) {
    let keys = EventControllerKey::new();
    keys.connect_key_pressed({
        let window = window.downgrade();
        move |_, key, _, _| {
            if key != gdk::Key::Escape {
                return glib::Propagation::Proceed;
            }
            if let Some(window) = window.upgrade() {
                window.close();
            }
            glib::Propagation::Stop
        }
    });
    window.add_controller(keys);
}

/// What a dialog's primary answer does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Primary {
    /// The answer the dialog exists for: styled as suggested, and Enter
    /// gives it.
    Suggested,
    /// An answer that destroys something: styled as destructive, and never
    /// reached by Enter alone. No dialog has a destructive primary yet — the
    /// signature offer's Delete is an extra beside Cancel — but the rule
    /// lives here so the first one cannot be made Enter's answer by habit.
    #[cfg_attr(not(test), allow(dead_code))]
    Destructive,
}

/// The action row of `window`: `extras` (in order), then `cancel`, then
/// `primary`, right-aligned. The caller appends the row to the dialog's
/// content and keeps wiring the buttons' clicks itself.
///
/// Enter presses the window's default — a [`Primary::Suggested`] primary —
/// only where the focus has no use for the key. GTK binds Return on every
/// button and check button, so a focused Cancel still cancels and a focused
/// radio still toggles; an entry keeps its own Enter (its `activate`) unless
/// it was built to activate the default.
pub(crate) fn action_row(
    window: &gtk::Window,
    extras: &[&Button],
    cancel: &Button,
    primary: &Button,
    kind: Primary,
) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, ACTION_SPACING);
    row.set_halign(Align::End);
    for button in extras.iter().copied().chain([cancel, primary]) {
        row.append(button);
    }
    match kind {
        Primary::Suggested => {
            primary.add_css_class("suggested-action");
            window.set_default_widget(Some(primary));
        }
        Primary::Destructive => primary.add_css_class("destructive-action"),
    }
    row
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gtk::glib::translate::IntoGlib;

    use super::*;

    const NONE: gdk::ModifierType = gdk::ModifierType::empty();

    /// Fires `key` at every key controller on `window`, as GTK fires it — by
    /// its `key-pressed` signal (GTK 4 has no public way to synthesize a key
    /// event). Answers whether any controller took it.
    fn press(window: &gtk::Window, key: gdk::Key) -> bool {
        let controllers = window.observe_controllers();
        let keys: Vec<EventControllerKey> = (0..controllers.n_items())
            .filter_map(|index| controllers.item(index)?.downcast().ok())
            .collect();
        assert!(!keys.is_empty(), "the window has a key controller");
        // Every controller hears the key, as GTK would deliver it to each.
        let taken: Vec<bool> = keys
            .iter()
            .map(|keys| keys.emit_by_name::<bool>("key-pressed", &[&key.into_glib(), &0u32, &NONE]))
            .collect();
        taken.contains(&true)
    }

    /// A window that records whether its `close-request` ran.
    fn watched_window() -> (gtk::Window, Rc<Cell<bool>>) {
        let window = gtk::Window::new();
        let closed = Rc::new(Cell::new(false));
        window.connect_close_request({
            let closed = closed.clone();
            move |_| {
                closed.set(true);
                glib::Propagation::Proceed
            }
        });
        (window, closed)
    }

    #[gtk::test]
    fn gtk_ui_escape_runs_the_dialogs_close_request() {
        let (window, closed) = watched_window();
        close_on_escape(&window);
        // `close` does nothing to a window that was never shown.
        window.present();

        assert!(press(&window, gdk::Key::Escape), "Escape is taken");
        assert!(closed.get(), "close-request ran, as for the title bar");
        window.destroy();
    }

    #[gtk::test]
    fn gtk_ui_other_keys_leave_the_dialog_open() {
        let (window, closed) = watched_window();
        close_on_escape(&window);
        window.present();

        assert!(!press(&window, gdk::Key::Return), "Enter is not taken");
        assert!(!press(&window, gdk::Key::a));
        assert!(!closed.get());
        window.destroy();
    }

    fn children(row: &GtkBox) -> Vec<gtk::Widget> {
        let mut children = Vec::new();
        let mut child = row.first_child();
        while let Some(widget) = child {
            child = widget.next_sibling();
            children.push(widget);
        }
        children
    }

    #[gtk::test]
    fn gtk_ui_the_row_is_right_aligned_extras_then_cancel_then_primary() {
        let window = gtk::Window::new();
        let extra = Button::with_label("Draw new");
        let cancel = Button::with_label("Cancel");
        let primary = Button::with_label("Use");

        let row = action_row(&window, &[&extra], &cancel, &primary, Primary::Suggested);
        window.set_child(Some(&row));

        assert_eq!(row.halign(), Align::End);
        assert_eq!(row.spacing(), ACTION_SPACING);
        assert_eq!(
            children(&row),
            vec![
                extra.clone().upcast::<gtk::Widget>(),
                cancel.clone().upcast(),
                primary.clone().upcast(),
            ]
        );
        window.destroy();
    }

    #[gtk::test]
    fn gtk_ui_a_suggested_primary_is_styled_and_answers_enter() {
        let window = gtk::Window::new();
        let cancel = Button::with_label("Cancel");
        let primary = Button::with_label("Open");

        window.set_child(Some(&action_row(
            &window,
            &[],
            &cancel,
            &primary,
            Primary::Suggested,
        )));

        assert!(primary.has_css_class("suggested-action"));
        assert!(!primary.has_css_class("destructive-action"));
        assert!(!cancel.has_css_class("suggested-action"));
        assert_eq!(window.default_widget(), Some(primary.upcast()));
        window.destroy();
    }

    #[gtk::test]
    fn gtk_ui_a_destructive_primary_is_styled_and_never_the_default() {
        let window = gtk::Window::new();
        let cancel = Button::with_label("Cancel");
        let primary = Button::with_label("Delete");

        window.set_child(Some(&action_row(
            &window,
            &[],
            &cancel,
            &primary,
            Primary::Destructive,
        )));

        assert!(primary.has_css_class("destructive-action"));
        assert!(!primary.has_css_class("suggested-action"));
        assert_eq!(window.default_widget(), None);
        window.destroy();
    }
}

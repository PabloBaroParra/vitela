//! Right-click menus: one way to open them, one way to build them.
//!
//! Every menu in the window — a document tab, an Organize card, an
//! annotation, the page itself — is a list of [`Entry`]s handed to
//! [`popup`]. An entry only *runs* something: the function the matching
//! button, accelerator or palette entry already calls, so a permission
//! refusal, an undo step and a status message come out the same whichever
//! door was used. Nothing here decides a permission either; each caller
//! says whether an entry is [`Entry::enabled`], and a disabled entry is
//! shown greyed rather than left out, in every menu alike.
//!
//! ## Opening
//!
//! [`on_secondary_click`] answers the secondary button and
//! [`on_menu_key`] the Menu key and Shift+F10, the keyboard's way to the
//! same menu wherever the widget can hold the focus. The secondary button
//! is claimed, so nothing under it — a drag source, an armed tool, a
//! selection — sees the press.
//!
//! ## Where the popover lives
//!
//! Not on the widget that was clicked: on the window's content, the one
//! widget that is outside every scrolled area. A popover takes the focus
//! when it opens, and a `GtkViewport` scrolls to bring whatever holds the
//! focus into view — so a menu parented inside the canvas or the Organize
//! grid moved the very view it was opened over (see
//! `content_edit::editor::focus_without_scrolling` for the same trap on
//! the other side). Parented outside, it has no viewport above it to move.
//! It is also what lets an entry delete the card or close the tab it was
//! opened on: the popover is never a child of what it removes.
//!
//! The popover is built per opening and unparented once closed, the way
//! Home's recent cards have always done it.

#[cfg(test)]
use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib, graphene, EventControllerKey, GestureClick, PopoverMenu, Widget};

use crate::app::shortcuts::Shortcut;

/// The action group the entries' actions live in, on the popover itself.
const GROUP: &str = "context";

/// One line of a menu.
pub(crate) struct Entry {
    label: String,
    accel: Option<&'static str>,
    enabled: bool,
    run: Rc<dyn Fn()>,
}

impl Entry {
    /// An entry reading `label` that runs `run` when chosen. Enabled until
    /// [`Entry::enabled`] says otherwise.
    pub(crate) fn new(label: impl Into<String>, run: impl Fn() + 'static) -> Self {
        Self {
            label: label.into(),
            accel: None,
            enabled: true,
            run: Rc::new(run),
        }
    }

    /// Shows `shortcut`'s key beside the label. Only for an entry that runs
    /// exactly what the key does.
    pub(crate) fn shortcut(self, shortcut: Shortcut) -> Self {
        self.accel(shortcut.accel)
    }

    /// Shows `accel`, in GTK accelerator syntax, beside the label: for an
    /// entry that runs what a key the focused widget handles itself does.
    pub(crate) fn accel(mut self, accel: &'static str) -> Self {
        self.accel = Some(accel);
        self
    }

    /// Greys the entry out when `enabled` is false. It stays in the menu.
    pub(crate) fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

/// A menu: groups of entries, drawn with a separator between groups.
pub(crate) type Sections = Vec<Vec<Entry>>;

/// Whether `key` with `modifiers` asks for the focused widget's context menu:
/// the Menu key, or Shift+F10.
pub(crate) fn is_menu_key(key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
    // The modifiers a shortcut can be held with; Caps Lock and Num Lock
    // change nothing about which key was meant.
    let modifiers = modifiers
        & (gdk::ModifierType::SHIFT_MASK
            | gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SUPER_MASK
            | gdk::ModifierType::META_MASK);
    match key {
        gdk::Key::Menu => modifiers.is_empty(),
        gdk::Key::F10 => modifiers == gdk::ModifierType::SHIFT_MASK,
        _ => false,
    }
}

/// Calls `open` with `widget` and the press position in its coordinates when
/// the secondary button goes down on it. The press is claimed.
///
/// `widget` is handed back rather than captured: a closure holding the widget
/// it is attached to would keep it alive for ever.
pub(crate) fn on_secondary_click(
    widget: &impl IsA<Widget>,
    open: impl Fn(&Widget, f64, f64) + 'static,
) -> GestureClick {
    let click = GestureClick::new();
    click.set_button(gdk::BUTTON_SECONDARY);
    click.connect_pressed(move |gesture, _, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        if let Some(widget) = gesture.widget() {
            open(&widget, x, y);
        }
    });
    widget.add_controller(click.clone());
    click
}

/// Calls `open` with `widget` when the Menu key or Shift+F10 is pressed with
/// the focus on `widget` or inside it. The key is stopped when `open` says
/// it opened a menu, and left to go on otherwise.
pub(crate) fn on_menu_key(
    widget: &impl IsA<Widget>,
    open: impl Fn(&Widget) -> bool + 'static,
) -> EventControllerKey {
    let keys = EventControllerKey::new();
    keys.connect_key_pressed(move |controller, key, _, modifiers| {
        let Some(widget) = controller.widget() else {
            return glib::Propagation::Proceed;
        };
        if is_menu_key(key, modifiers) && open(&widget) {
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    widget.add_controller(keys.clone());
    keys
}

/// The secondary-button gesture [`on_secondary_click`] put on `widget`, for
/// a test to press.
#[cfg(test)]
fn secondary_click_of(widget: &impl IsA<Widget>) -> GestureClick {
    widget
        .observe_controllers()
        .into_iter()
        .filter_map(|controller| controller.ok()?.downcast::<GestureClick>().ok())
        .find(|click| click.button() == gdk::BUTTON_SECONDARY)
        .expect("a secondary-click gesture")
}

/// Presses the secondary button at `(x, y)` on `widget`, as far as the
/// gesture's handlers can tell.
#[cfg(test)]
pub(crate) fn right_click(widget: &impl IsA<Widget>, x: f64, y: f64) {
    secondary_click_of(widget).emit_by_name::<()>("pressed", &[&1i32, &x, &y]);
}

/// Presses the Menu key on `widget`'s [`on_menu_key`] controller; whether it
/// was taken.
#[cfg(test)]
pub(crate) fn press_menu_key(widget: &impl IsA<Widget>) -> bool {
    let keys = widget
        .observe_controllers()
        .into_iter()
        .filter_map(|controller| controller.ok()?.downcast::<EventControllerKey>().ok())
        .collect::<Vec<_>>();
    keys.iter().any(|keys| {
        keys.emit_by_name::<bool>(
            "key-pressed",
            &[
                &gtk::glib::translate::IntoGlib::into_glib(gdk::Key::Menu),
                &0u32,
                &gdk::ModifierType::empty(),
            ],
        )
    })
}

/// The middle of `widget`, in its own coordinates: where a menu opened from
/// the keyboard points.
pub(crate) fn middle_of(widget: &impl IsA<Widget>) -> (f64, f64) {
    (
        f64::from(widget.width()) / 2.0,
        f64::from(widget.height()) / 2.0,
    )
}

/// Opens `sections` as a menu pointing at `(x, y)` in `source`'s
/// coordinates. `None`, and nothing shown, when `source` is not in a window
/// or the menu would be empty.
pub(crate) fn popup(
    source: &impl IsA<Widget>,
    (x, y): (f64, f64),
    sections: Sections,
) -> Option<PopoverMenu> {
    if sections.iter().all(Vec::is_empty) {
        return None;
    }
    let window = source.root()?.downcast::<gtk::Window>().ok()?;
    let host = window.child()?;
    let point = source.compute_point(&host, &graphene::Point::new(x as f32, y as f32))?;

    let model = gio::Menu::new();
    let group = gio::SimpleActionGroup::new();
    let mut index = 0usize;
    #[cfg(test)]
    let mut items = Vec::new();
    for section in sections {
        if section.is_empty() {
            continue;
        }
        let part = gio::Menu::new();
        for entry in section {
            let name = format!("item-{index}");
            index += 1;
            let item = gio::MenuItem::new(Some(&entry.label), Some(&format!("{GROUP}.{name}")));
            if let Some(accel) = entry.accel {
                item.set_attribute_value("accel", Some(&accel.to_variant()));
            }
            part.append_item(&item);
            let action = gio::SimpleAction::new(&name, None);
            action.set_enabled(entry.enabled);
            group.add_action(&action);
            #[cfg(test)]
            items.push((entry.label.clone(), entry.accel, name.clone()));
            let run = entry.run;
            action.connect_activate(move |_, _| {
                // After the menu has gone: an entry may close the tab or
                // delete the card the menu was opened on, and the click that
                // chose it is still being delivered.
                let run = run.clone();
                glib::idle_add_local_once(move || run());
            });
        }
        model.append_section(None, &part);
    }

    let popover = PopoverMenu::from_model(Some(&model));
    popover.insert_action_group(GROUP, Some(&group));
    popover.set_has_arrow(false);
    popover.set_halign(gtk::Align::Start);
    popover.set_parent(&host);
    popover.set_pointing_to(Some(&gdk::Rectangle::new(
        point.x() as i32,
        point.y() as i32,
        1,
        1,
    )));
    let focused = gtk::prelude::GtkWindowExt::focus(&window);
    popover.connect_closed(move |popover| {
        give_focus_back(&window, popover, focused.as_ref());
        // Deferred: unparenting inside `closed` can run before the click
        // that caused the close has finished. Unparenting twice is a no-op.
        let popover = popover.clone();
        glib::idle_add_local_once(move || popover.unparent());
    });
    popover.popup();
    #[cfg(test)]
    OPENED.with_borrow_mut(|opened| {
        *opened = Some(Opened {
            popover: popover.clone(),
            group,
            items,
        });
    });
    Some(popover)
}

/// Puts the focus back where it was before the menu opened, when closing the
/// menu left it nowhere or still inside the menu. A focus left to GTK's own
/// fallback can land in a scrolled panel, which then scrolls to show it.
fn give_focus_back(window: &gtk::Window, popover: &PopoverMenu, before: Option<&Widget>) {
    let now = gtk::prelude::GtkWindowExt::focus(window);
    let lost = now
        .as_ref()
        .is_none_or(|now| now == popover.upcast_ref::<Widget>() || now.is_ancestor(popover));
    if !lost {
        return;
    }
    if let Some(before) = before.filter(|before| before.is_mapped()) {
        before.grab_focus();
    }
}

#[cfg(test)]
thread_local! {
    /// The menu [`popup`] opened last, for the tests to read and choose from.
    static OPENED: RefCell<Option<Opened>> = const { RefCell::new(None) };
}

/// A menu as the tests see it: its entries' labels, keys and whether each
/// can be chosen.
#[cfg(test)]
pub(crate) struct Opened {
    pub(crate) popover: PopoverMenu,
    group: gio::SimpleActionGroup,
    items: Vec<(String, Option<&'static str>, String)>,
}

#[cfg(test)]
impl Opened {
    pub(crate) fn labels(&self) -> Vec<String> {
        self.items
            .iter()
            .map(|(label, _, _)| label.clone())
            .collect()
    }

    fn item(&self, label: &str) -> &(String, Option<&'static str>, String) {
        self.items
            .iter()
            .find(|(candidate, _, _)| candidate == label)
            .unwrap_or_else(|| panic!("no {label:?} entry in {:?}", self.labels()))
    }

    pub(crate) fn is_enabled(&self, label: &str) -> bool {
        self.group.is_action_enabled(&self.item(label).2)
    }

    pub(crate) fn accel(&self, label: &str) -> Option<&'static str> {
        self.item(label).1
    }

    /// Chooses the entry `label`, as a click on it would, and closes the
    /// menu. The entry runs on the next main-loop turn.
    pub(crate) fn choose(&self, label: &str) {
        let name = self.item(label).2.clone();
        assert!(self.group.is_action_enabled(&name), "{label:?} is disabled");
        self.group.activate_action(&name, None);
        self.popover.popdown();
    }
}

#[cfg(test)]
impl Drop for Opened {
    fn drop(&mut self) {
        self.popover.popdown();
        self.popover.unparent();
    }
}

/// The menu opened since the last call, if any — taken, so a test that
/// expects none is not fooled by an earlier test's.
#[cfg(test)]
pub(crate) fn take_opened() -> Option<Opened> {
    OPENED.with_borrow_mut(Option::take)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::pump;
    use crate::app::ui_tests::built_ui;
    use std::cell::Cell;

    #[test]
    fn the_menu_key_and_shift_f10_ask_for_the_menu_and_nothing_else_does() {
        let none = gdk::ModifierType::empty();
        let shift = gdk::ModifierType::SHIFT_MASK;
        assert!(is_menu_key(gdk::Key::Menu, none));
        assert!(is_menu_key(gdk::Key::F10, shift));
        assert!(!is_menu_key(gdk::Key::F10, none));
        assert!(!is_menu_key(
            gdk::Key::F10,
            shift | gdk::ModifierType::CONTROL_MASK
        ));
        assert!(!is_menu_key(
            gdk::Key::Menu,
            gdk::ModifierType::CONTROL_MASK
        ));
        assert!(!is_menu_key(gdk::Key::F9, shift));
    }

    /// Entries keep their order across sections, show the key they were
    /// given, and a disabled one is shown greyed rather than left out.
    #[gtk::test]
    fn gtk_ui_a_menu_lists_every_entry_and_greys_the_disabled_ones() {
        let built = built_ui();
        take_opened();
        let source = &built.viewer.scroll;
        let menu = popup(
            source,
            (1.0, 1.0),
            vec![
                vec![Entry::new("First", || {}).shortcut(crate::app::shortcuts::SAVE)],
                vec![],
                vec![Entry::new("Second", || {}).enabled(false)],
            ],
        );
        assert!(menu.is_some(), "a menu opens over a widget in a window");
        let opened = take_opened().expect("the menu is recorded");
        assert_eq!(opened.labels(), ["First", "Second"]);
        assert_eq!(opened.accel("First"), Some("<Control>s"));
        assert_eq!(opened.accel("Second"), None);
        assert!(opened.is_enabled("First"));
        assert!(!opened.is_enabled("Second"));
        let host = built.window.child().expect("the window's content");
        assert_eq!(
            opened.popover.parent().as_ref(),
            Some(&host),
            "the popover lives outside every scrolled area"
        );
        drop(opened);
        built.window.close();
    }

    /// Choosing an entry runs it once, after the menu has closed.
    #[gtk::test]
    fn gtk_ui_choosing_an_entry_runs_it_after_the_menu_closes() {
        let built = built_ui();
        take_opened();
        let runs = Rc::new(Cell::new(0));
        popup(
            &built.viewer.scroll,
            (1.0, 1.0),
            vec![vec![Entry::new("Run", {
                let runs = runs.clone();
                move || runs.set(runs.get() + 1)
            })]],
        );
        let opened = take_opened().expect("a menu");
        opened.choose("Run");
        assert_eq!(runs.get(), 0, "not from inside the menu's own click");
        pump();
        assert_eq!(runs.get(), 1);
        drop(opened);
        built.window.close();
    }

    /// An empty menu, or a widget in no window, opens nothing.
    #[gtk::test]
    fn gtk_ui_nothing_opens_without_entries_or_a_window() {
        let built = built_ui();
        take_opened();
        assert!(popup(&built.viewer.scroll, (0.0, 0.0), vec![vec![]]).is_none());
        let loose = gtk::Button::new();
        assert!(popup(&loose, (0.0, 0.0), vec![vec![Entry::new("X", || {})]]).is_none());
        assert!(take_opened().is_none());
        built.window.close();
    }
}

//! Right-click menus: one way to open them, one way to build them.
//!
//! Every menu in the window — a document tab, an Organize card, an
//! annotation, the page itself — is a list of [`Entry`]s handed to
//! [`popup`]. An entry only *runs* something: the function the matching
//! button, accelerator or palette entry already calls, so a permission
//! refusal, an undo step and a status message come out the same whichever
//! door was used. Nothing here decides a permission either; each caller
//! says whether an entry is [`Entry::enabled`], and a disabled entry is
//! shown greyed rather than left out, in every menu alike. A caller that
//! knows why an entry is greyed says so with [`Entry::reason`]: the reason
//! becomes the entry's tooltip and its accessible description.
//!
//! An entry can also open a submenu ([`Entry::submenu`]) of further
//! entries, which slides in over the menu the way GTK's own menus do.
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
    /// Why the entry is greyed, shown while it is.
    reason: Option<String>,
    /// The entries the entry opens instead of running anything.
    submenu: Option<Sections>,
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
            reason: None,
            submenu: None,
            run: Rc::new(run),
        }
    }

    /// An entry reading `label` that opens `sections` as a submenu. An
    /// [`Entry::enabled`]`(false)` one opens nothing: it is drawn as a plain
    /// greyed entry, with its [`Entry::reason`].
    pub(crate) fn submenu(label: impl Into<String>, sections: Sections) -> Self {
        Self {
            submenu: Some(sections),
            ..Self::new(label, || {})
        }
    }

    /// Shows `shortcut`'s key beside the label. Only for an entry that runs
    /// exactly what the key does.
    pub(crate) fn shortcut(mut self, shortcut: Shortcut) -> Self {
        self.accel = Some(shortcut.accel);
        self
    }

    /// Shows the first of `keys` beside the label: for an entry that runs
    /// what a key the focused widget handles itself does. `keys` is the
    /// list the shortcut table prints for that control
    /// ([`Keys::Focused`](crate::app::shortcuts::table::Keys::Focused)), so
    /// the menu, the key handler and the shortcuts window read one list.
    pub(crate) fn focused_keys(mut self, keys: &'static [&'static str]) -> Self {
        self.accel = keys.first().copied();
        self
    }

    /// Greys the entry out when `enabled` is false. It stays in the menu.
    pub(crate) fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Greys the entry out when `refusal` holds a reason, and shows that
    /// reason as its tooltip; leaves it as it was otherwise.
    pub(crate) fn refused(mut self, refusal: Option<String>) -> Self {
        if let Some(reason) = refusal {
            self.enabled = false;
            self.reason = Some(reason);
        }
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
    let mut built = Built::default();
    append_sections(&model, &group, sections, None, &mut built);

    let popover = PopoverMenu::from_model(Some(&model));
    popover.insert_action_group(GROUP, Some(&group));
    explain_greyed(&popover, &built.reasons);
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
            items: built.items,
        });
    });
    Some(popover)
}

/// What [`append_sections`] collected on its way through the entries.
#[derive(Default)]
struct Built {
    /// How many actions have been named so far.
    index: usize,
    /// Each greyed entry's label and why it is greyed.
    reasons: Vec<(String, String)>,
    #[cfg(test)]
    items: Vec<Item>,
}

/// Appends `sections` to `menu`, one section each, registering an action in
/// `group` for every entry that runs something. `parent` names the submenu
/// they are in, for the tests.
fn append_sections(
    menu: &gio::Menu,
    group: &gio::SimpleActionGroup,
    sections: Sections,
    #[cfg_attr(not(test), allow(unused_variables))] parent: Option<&str>,
    built: &mut Built,
) {
    for section in sections {
        if section.is_empty() {
            continue;
        }
        let part = gio::Menu::new();
        for entry in section {
            if let Some(reason) = entry.reason.as_ref().filter(|_| !entry.enabled) {
                built.reasons.push((entry.label.clone(), reason.clone()));
            }
            if let Some(children) = entry.submenu.filter(|_| entry.enabled) {
                let submenu = gio::Menu::new();
                append_sections(&submenu, group, children, Some(&entry.label), built);
                part.append_submenu(Some(&entry.label), &submenu);
                #[cfg(test)]
                built.items.push(Item {
                    label: entry.label.clone(),
                    accel: None,
                    action: None,
                    parent: parent.map(str::to_owned),
                    reason: None,
                });
                continue;
            }
            let name = format!("item-{}", built.index);
            built.index += 1;
            let item = gio::MenuItem::new(Some(&entry.label), Some(&format!("{GROUP}.{name}")));
            #[cfg(test)]
            assert_hint_is_bound(&entry.label, entry.accel);
            if let Some(accel) = entry.accel {
                item.set_attribute_value("accel", Some(&accel.to_variant()));
            }
            part.append_item(&item);
            let action = gio::SimpleAction::new(&name, None);
            action.set_enabled(entry.enabled);
            group.add_action(&action);
            #[cfg(test)]
            built.items.push(Item {
                label: entry.label.clone(),
                accel: entry.accel,
                action: Some(name.clone()),
                parent: parent.map(str::to_owned),
                reason: entry.reason.clone().filter(|_| !entry.enabled),
            });
            let run = entry.run;
            action.connect_activate(move |_, _| {
                // After the menu has gone: an entry may close the tab or
                // delete the card the menu was opened on, and the click that
                // chose it is still being delivered.
                let run = run.clone();
                glib::idle_add_local_once(move || run());
            });
        }
        menu.append_section(None, &part);
    }
}

/// Fails a test that opens a menu showing a key the window does not answer
/// to, or one the shortcuts window spells another way: every hint is a key
/// the shortcut table binds and prints. Run on every menu any test opens.
#[cfg(test)]
fn assert_hint_is_bound(label: &str, accel: Option<&str>) {
    if let Some(accel) = accel {
        assert!(
            crate::app::shortcuts::table::printed_accels().any(|printed| printed == accel),
            "{label:?} shows {accel:?}, which the shortcut table does not print"
        );
    }
}

/// Gives each greyed entry of `popover` named in `reasons` its reason, as
/// the tooltip of the row GTK built for it and as that row's accessible
/// description. A menu model has no tooltip of its own, so the row is found
/// by its text.
fn explain_greyed(popover: &PopoverMenu, reasons: &[(String, String)]) {
    if reasons.is_empty() {
        return;
    }
    for (row, text) in rows(popover) {
        if let Some((_, reason)) = reasons.iter().find(|(label, _)| *label == text) {
            row.set_tooltip_text(Some(reason));
            row.update_property(&[gtk::accessible::Property::Description(reason)]);
        }
    }
}

/// The rows GTK built for `popover`'s entries, submenus' included, each with
/// the text it shows.
fn rows(popover: &PopoverMenu) -> Vec<(Widget, String)> {
    let mut rows = Vec::new();
    let mut pending = vec![popover.clone().upcast::<Widget>()];
    while let Some(widget) = pending.pop() {
        if widget.type_().name() == "GtkModelButton" {
            if let Some(text) = widget.property::<Option<String>>("text") {
                rows.push((widget.clone(), text));
            }
        }
        let mut child = widget.first_child();
        while let Some(current) = child {
            child = current.next_sibling();
            pending.push(current);
        }
    }
    rows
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
    items: Vec<Item>,
}

/// One entry of an [`Opened`] menu.
#[cfg(test)]
struct Item {
    label: String,
    accel: Option<&'static str>,
    /// `None` for an entry that opens a submenu.
    action: Option<String>,
    /// The submenu entry it is in, by label.
    parent: Option<String>,
    reason: Option<String>,
}

#[cfg(test)]
impl Opened {
    /// The top-level entries' labels, in order.
    pub(crate) fn labels(&self) -> Vec<String> {
        self.labels_in(None)
    }

    /// The labels of the entries in the submenu `parent` opens, in order.
    pub(crate) fn submenu_labels(&self, parent: &str) -> Vec<String> {
        self.labels_in(Some(parent))
    }

    fn labels_in(&self, parent: Option<&str>) -> Vec<String> {
        self.items
            .iter()
            .filter(|item| item.parent.as_deref() == parent)
            .map(|item| item.label.clone())
            .collect()
    }

    fn item(&self, label: &str) -> &Item {
        self.items
            .iter()
            .find(|item| item.label == label)
            .unwrap_or_else(|| panic!("no {label:?} entry in {:?}", self.labels()))
    }

    /// Whether `label` can be chosen. An entry that opens a submenu is
    /// enabled: a greyed one is drawn as a plain entry instead.
    pub(crate) fn is_enabled(&self, label: &str) -> bool {
        self.item(label)
            .action
            .as_ref()
            .is_none_or(|action| self.group.is_action_enabled(action))
    }

    /// Whether `label` opens a submenu.
    pub(crate) fn opens_submenu(&self, label: &str) -> bool {
        self.item(label).action.is_none()
    }

    pub(crate) fn accel(&self, label: &str) -> Option<&'static str> {
        self.item(label).accel
    }

    /// Why `label` is greyed, as its caller said.
    pub(crate) fn reason(&self, label: &str) -> Option<String> {
        self.item(label).reason.clone()
    }

    /// The tooltip of the row GTK drew for `label`, found by its text.
    pub(crate) fn tooltip(&self, label: &str) -> Option<String> {
        rows(&self.popover)
            .into_iter()
            .find(|(_, text)| text == label)
            .and_then(|(row, _)| row.tooltip_text())
            .map(String::from)
    }

    /// Chooses the entry `label`, as a click on it would, and closes the
    /// menu. The entry runs on the next main-loop turn.
    pub(crate) fn choose(&self, label: &str) {
        let name = self
            .item(label)
            .action
            .clone()
            .unwrap_or_else(|| panic!("{label:?} opens a submenu"));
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

    /// Every key the table prints may be shown; the shown one of each
    /// action, and the first of a focused control's keys.
    #[test]
    fn every_key_the_table_prints_may_be_hinted() {
        use crate::app::shortcuts::table::{Keys, TABLE};
        for row in TABLE {
            match row.keys {
                Keys::Action(shortcut) => assert_hint_is_bound(row.label_key, Some(shortcut.accel)),
                Keys::Focused(keys) => assert_hint_is_bound(row.label_key, keys.first().copied()),
                Keys::Canvas(_) | Keys::Gesture(_) => {}
            }
        }
        assert_hint_is_bound("no key", None);
    }

    /// A hint the table does not print — a key nothing binds — fails the
    /// test that opens the menu.
    #[test]
    #[should_panic(expected = "which the shortcut table does not print")]
    fn a_hint_nothing_binds_is_refused() {
        assert_hint_is_bound("Made up", Some("<Control><Alt>F12"));
    }

    /// An alternate key is bound, but it is not the one the table prints:
    /// a menu showing it would spell the command unlike the shortcuts
    /// window.
    #[test]
    #[should_panic(expected = "which the shortcut table does not print")]
    fn a_hint_that_is_not_the_printed_key_is_refused() {
        assert_hint_is_bound("Redo", crate::app::shortcuts::REDO.also.first().copied());
    }

    /// A focused control's keys are hinted from the table's own list.
    #[gtk::test]
    fn gtk_ui_a_focused_control_s_key_is_hinted_from_its_list() {
        let built = built_ui();
        take_opened();
        popup(
            &built.viewer.scroll,
            (1.0, 1.0),
            vec![vec![
                Entry::new("Later", || {}).focused_keys(crate::app::organize::MOVE_PAGE_LATER_KEYS)
            ]],
        );
        let opened = take_opened().expect("a menu");
        assert_eq!(
            opened.accel("Later"),
            crate::app::organize::MOVE_PAGE_LATER_KEYS.first().copied()
        );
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

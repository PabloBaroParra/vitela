//! Which key is which move: the bindings the canvas answers, and the lookup
//! from a key press to its move.

use gtk::gdk;

/// Where a key takes the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Nav {
    /// Back by most of a viewport.
    PageUp,
    /// On by most of a viewport.
    PageDown,
    /// The top of the first page.
    FirstPage,
    /// The top of the last page — and, from there on, the end of it.
    LastPage,
    LineUp,
    LineDown,
    Left,
    Right,
}

impl Nav {
    /// Whether this is an arrow key's move — the ones a focused button
    /// keeps for moving the focus.
    pub(super) fn is_arrow(self) -> bool {
        matches!(self, Nav::LineUp | Nav::LineDown | Nav::Left | Nav::Right)
    }
}

/// One key and where it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Binding {
    pub(crate) key: gdk::Key,
    /// Whether Ctrl is held. No other modifier may be.
    pub(crate) control: bool,
    pub(crate) nav: Nav,
    /// Whether the shortcuts window prints this key. The keypad's twins of
    /// the keys above them are bound and not listed.
    pub(crate) listed: bool,
}

const fn key(key: gdk::Key, nav: Nav) -> Binding {
    Binding {
        key,
        control: false,
        nav,
        listed: true,
    }
}

const fn keypad(key: gdk::Key, nav: Nav) -> Binding {
    Binding {
        key,
        control: false,
        nav,
        listed: false,
    }
}

const fn with_control(binding: Binding) -> Binding {
    Binding {
        control: true,
        ..binding
    }
}

/// Every key this module answers.
///
/// Ctrl+Home and Ctrl+End go where Home and End go: in a document, unlike
/// in a line of text, there is no nearer "start" for the bare key to mean.
pub(crate) const BINDINGS: [Binding; 20] = [
    key(gdk::Key::Page_Up, Nav::PageUp),
    key(gdk::Key::Page_Down, Nav::PageDown),
    key(gdk::Key::Home, Nav::FirstPage),
    key(gdk::Key::End, Nav::LastPage),
    with_control(key(gdk::Key::Home, Nav::FirstPage)),
    with_control(key(gdk::Key::End, Nav::LastPage)),
    key(gdk::Key::Up, Nav::LineUp),
    key(gdk::Key::Down, Nav::LineDown),
    key(gdk::Key::Left, Nav::Left),
    key(gdk::Key::Right, Nav::Right),
    keypad(gdk::Key::KP_Page_Up, Nav::PageUp),
    keypad(gdk::Key::KP_Page_Down, Nav::PageDown),
    keypad(gdk::Key::KP_Home, Nav::FirstPage),
    keypad(gdk::Key::KP_End, Nav::LastPage),
    with_control(keypad(gdk::Key::KP_Home, Nav::FirstPage)),
    with_control(keypad(gdk::Key::KP_End, Nav::LastPage)),
    keypad(gdk::Key::KP_Up, Nav::LineUp),
    keypad(gdk::Key::KP_Down, Nav::LineDown),
    keypad(gdk::Key::KP_Left, Nav::Left),
    keypad(gdk::Key::KP_Right, Nav::Right),
];

/// The modifiers that make a key press a different key press. Caps Lock and
/// Num Lock are not among them.
fn held(modifiers: gdk::ModifierType) -> gdk::ModifierType {
    modifiers
        & (gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::SHIFT_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SUPER_MASK
            | gdk::ModifierType::META_MASK
            | gdk::ModifierType::HYPER_MASK)
}

/// Where `key` with `modifiers` held goes, or `None` when it is not one of
/// this module's keys.
pub(crate) fn nav_for(key: gdk::Key, modifiers: gdk::ModifierType) -> Option<Nav> {
    let held = held(modifiers);
    let control = held == gdk::ModifierType::CONTROL_MASK;
    if !control && !held.is_empty() {
        return None;
    }
    BINDINGS
        .iter()
        .find(|binding| binding.key == key && binding.control == control)
        .map(|binding| binding.nav)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: gdk::ModifierType = gdk::ModifierType::empty();
    const CONTROL: gdk::ModifierType = gdk::ModifierType::CONTROL_MASK;

    #[test]
    fn the_paging_keys_and_the_arrows_each_name_a_move() {
        for (key, nav) in [
            (gdk::Key::Page_Up, Nav::PageUp),
            (gdk::Key::Page_Down, Nav::PageDown),
            (gdk::Key::Home, Nav::FirstPage),
            (gdk::Key::End, Nav::LastPage),
            (gdk::Key::Up, Nav::LineUp),
            (gdk::Key::Down, Nav::LineDown),
            (gdk::Key::Left, Nav::Left),
            (gdk::Key::Right, Nav::Right),
            (gdk::Key::KP_Page_Down, Nav::PageDown),
            (gdk::Key::KP_End, Nav::LastPage),
        ] {
            assert_eq!(nav_for(key, NONE), Some(nav), "{key:?}");
        }
    }

    #[test]
    fn control_home_and_control_end_go_where_home_and_end_go() {
        assert_eq!(nav_for(gdk::Key::Home, CONTROL), Some(Nav::FirstPage));
        assert_eq!(nav_for(gdk::Key::End, CONTROL), Some(Nav::LastPage));
        assert_eq!(nav_for(gdk::Key::KP_Home, CONTROL), Some(Nav::FirstPage));
    }

    /// Ctrl+Page Down is the next tab's, Shift+arrows extend a selection,
    /// Alt+arrows are another program's history: none of them scrolls.
    #[test]
    fn a_key_held_with_another_modifier_is_not_a_move() {
        assert_eq!(nav_for(gdk::Key::Page_Down, CONTROL), None);
        assert_eq!(nav_for(gdk::Key::Up, CONTROL), None);
        for modifiers in [
            gdk::ModifierType::SHIFT_MASK,
            gdk::ModifierType::ALT_MASK,
            gdk::ModifierType::SUPER_MASK,
            CONTROL | gdk::ModifierType::SHIFT_MASK,
        ] {
            assert_eq!(nav_for(gdk::Key::Down, modifiers), None, "{modifiers:?}");
            assert_eq!(nav_for(gdk::Key::Home, modifiers), None, "{modifiers:?}");
        }
    }

    #[test]
    fn caps_lock_and_num_lock_do_not_change_the_key() {
        let locks = gdk::ModifierType::LOCK_MASK;
        assert_eq!(nav_for(gdk::Key::Page_Down, locks), Some(Nav::PageDown));
        assert_eq!(nav_for(gdk::Key::End, locks | CONTROL), Some(Nav::LastPage));
    }

    #[test]
    fn other_keys_are_not_moves() {
        for key in [gdk::Key::space, gdk::Key::a, gdk::Key::Tab, gdk::Key::F3] {
            assert_eq!(nav_for(key, NONE), None, "{key:?}");
        }
    }

    #[test]
    fn no_key_is_bound_twice() {
        for (index, binding) in BINDINGS.iter().enumerate() {
            for other in &BINDINGS[index + 1..] {
                assert!(
                    (binding.key, binding.control) != (other.key, other.control),
                    "{binding:?}"
                );
            }
        }
    }
}

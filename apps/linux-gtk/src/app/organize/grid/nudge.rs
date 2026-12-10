//! Moving a page one place earlier or later without dragging it: the page
//! card's menu entries, and Alt+Left / Alt+Right on the focused card.
//!
//! The same move a drop makes — [`move_page`], one `Command::MovePage`, so
//! one undo step behind the same permission funnel — and the same card
//! reorder after it ([`reorder_cards`]), which re-sorts the grid without
//! re-parenting the card. The focus is put back on the moved card, so a
//! second press keeps moving the same page.
//!
//! One key controller on the grid rather than one per card, for the reason
//! [`super::menu`] gives: the grid knows which card has the focus.

use gtk::prelude::*;
use gtk::{gdk, glib, Box as GtkBox, EventControllerKey, FlowBox, FlowBoxChild};
use pdf_document::PageId;

use crate::app::state::Viewer;

use super::super::command::{move_page, page_list_refusal};
use super::drop::{page_count, page_position, reorder_cards};

/// The keys that move the focused page card one place earlier, in GTK
/// accelerator syntax — read by the key handler and by the shortcuts table,
/// so the help lists the key the grid answers to.
pub(crate) const EARLIER_KEYS: &[&str] = &["<Alt>Left"];
/// The keys that move the focused page card one place later.
pub(crate) const LATER_KEYS: &[&str] = &["<Alt>Right"];

/// One place in the page order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app::organize) enum Step {
    Earlier,
    Later,
}

impl Step {
    fn keys(self) -> &'static [&'static str] {
        match self {
            Step::Earlier => EARLIER_KEYS,
            Step::Later => LATER_KEYS,
        }
    }

    /// The step `key` held with `modifiers` asks for, if any. Caps Lock and
    /// Num Lock change nothing about which key was meant.
    fn pressed(key: gdk::Key, modifiers: gdk::ModifierType) -> Option<Step> {
        let modifiers = modifiers & gtk::accelerator_get_default_mod_mask();
        let key = key.to_lower();
        [Step::Earlier, Step::Later].into_iter().find(|step| {
            step.keys().iter().any(|accel| {
                gtk::accelerator_parse(*accel)
                    .is_some_and(|(bound, held)| bound.to_lower() == key && held == modifiers)
            })
        })
    }

    /// Where the page at `from` of `count` lands, or `None` when it is
    /// already at the end it would move past.
    pub(in crate::app::organize) fn destination(self, from: usize, count: usize) -> Option<usize> {
        match self {
            Step::Earlier => from.checked_sub(1),
            Step::Later => (from + 1 < count).then_some(from + 1),
        }
    }
}

/// Wires the move keys on the Pages grid.
pub(in crate::app::organize) fn connect_keys(viewer: &Viewer) {
    let keys = EventControllerKey::new();
    keys.connect_key_pressed({
        let viewer = viewer.clone();
        move |controller, key, _, modifiers| {
            let Some(step) = Step::pressed(key, modifiers) else {
                return glib::Propagation::Proceed;
            };
            let Some(card) = controller
                .widget()
                .and_downcast::<FlowBox>()
                .and_then(|grid| grid.focus_child())
                .and_downcast::<FlowBoxChild>()
                .and_then(|child| child.child())
                .and_downcast::<GtkBox>()
            else {
                return glib::Propagation::Proceed;
            };
            // Taken even where the page cannot move, so the key never falls
            // through to something else at the ends of the list.
            nudge(&viewer, &card, step);
            glib::Propagation::Stop
        }
    });
    viewer.organize.grid.add_controller(keys);
}

/// Whether the page `id` can take `step` right now: the move funnel would
/// let it, and it is not already at that end. What greys out the menu entry.
pub(in crate::app::organize) fn can_step(viewer: &Viewer, id: PageId, step: Step) -> bool {
    page_list_refusal(viewer).is_none()
        && page_position(viewer, id)
            .and_then(|from| step.destination(from, page_count(viewer)))
            .is_some()
}

/// Moves the page `card` shows one `step`, and its card with it; the focus
/// stays on the card. `false` when nothing moved — an end of the list, a
/// refusal (reported by the funnel), or a grid that has drifted from the
/// page list.
pub(in crate::app::organize) fn nudge(viewer: &Viewer, card: &GtkBox, step: Step) -> bool {
    // The whole page list on the grid before a position in it is trusted to
    // name the same page in the model, as for a drop.
    super::complete_build(viewer);
    let Some(id) = viewer
        .organize
        .cards
        .snapshot()
        .iter()
        .find(|candidate| &candidate.root == card)
        .map(|candidate| candidate.id)
    else {
        return false;
    };
    let Some(from) = page_position(viewer, id) else {
        return false;
    };
    let count = viewer.organize.cards.len();
    if count != page_count(viewer) {
        return false;
    }
    let Some(to) = step.destination(from, count) else {
        return false;
    };
    if !move_page(viewer, from, to) {
        return false;
    }
    reorder_cards(viewer, from, to);
    // The card keeps its grid slot through the re-sort, so this is the same
    // slot the key was pressed in — taken back from wherever a menu left it.
    if let Some(slot) = card.parent() {
        slot.grab_focus();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_moves_one_place_and_never_past_either_end() {
        assert_eq!(Step::Earlier.destination(2, 3), Some(1));
        assert_eq!(Step::Later.destination(1, 3), Some(2));
        assert_eq!(Step::Earlier.destination(0, 3), None);
        assert_eq!(Step::Later.destination(2, 3), None);
        assert_eq!(Step::Later.destination(0, 1), None);
    }

    #[gtk::test]
    fn gtk_ui_alt_and_an_arrow_is_a_step_and_nothing_else_is() {
        let alt = gdk::ModifierType::ALT_MASK;
        assert_eq!(Step::pressed(gdk::Key::Left, alt), Some(Step::Earlier));
        assert_eq!(Step::pressed(gdk::Key::Right, alt), Some(Step::Later));
        assert_eq!(
            Step::pressed(gdk::Key::Right, alt | gdk::ModifierType::LOCK_MASK),
            Some(Step::Later),
            "Caps Lock changes nothing"
        );
        assert_eq!(
            Step::pressed(gdk::Key::Left, gdk::ModifierType::empty()),
            None
        );
        assert_eq!(
            Step::pressed(gdk::Key::Left, alt | gdk::ModifierType::SHIFT_MASK),
            None
        );
        assert_eq!(Step::pressed(gdk::Key::Up, alt), None);
    }
}

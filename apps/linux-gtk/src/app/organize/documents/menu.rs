//! A block card's right-click menu: the five controls of its row — move up,
//! move down, the two turns and delete — as named entries.
//!
//! Each entry clicks the card's own button, so it runs exactly what that
//! button runs, refusals and status line included. An entry is greyed out
//! where its button is (the first block cannot move up) and where the
//! button's funnel would refuse it.

use gtk::prelude::*;
use gtk::{Box as GtkBox, Button};

use crate::app::context_menu::{self, Entry, Sections};
use crate::app::i18n::tr;
use crate::app::state::Viewer;

use super::super::command::{page_list_refusal, rotation_refusal};

/// A block card's five controls, in the order the row shows them.
pub(in crate::app::organize) struct BlockButtons {
    pub(in crate::app::organize) move_up: Button,
    pub(in crate::app::organize) move_down: Button,
    pub(in crate::app::organize) rotate_left: Button,
    pub(in crate::app::organize) rotate_right: Button,
    pub(in crate::app::organize) delete: Button,
}

impl BlockButtons {
    pub(in crate::app::organize) fn all(&self) -> [&Button; 5] {
        [
            &self.move_up,
            &self.move_down,
            &self.rotate_left,
            &self.rotate_right,
            &self.delete,
        ]
    }
}

/// Wires `card`'s menu: the secondary button anywhere on the card, and the
/// Menu key or Shift+F10 while the card or one of its controls has the focus.
///
/// The buttons are held weakly: they are the card's children, and the card
/// owns these handlers.
pub(in crate::app::organize) fn connect(card: &GtkBox, viewer: &Viewer, buttons: &BlockButtons) {
    let held = buttons.all().map(|button| button.downgrade());
    let open = {
        let viewer = viewer.clone();
        move |card: &gtk::Widget, at: (f64, f64)| {
            let [Some(up), Some(down), Some(left), Some(right), Some(delete)] =
                held.each_ref().map(|button| button.upgrade())
            else {
                return false;
            };
            let buttons = BlockButtons {
                move_up: up,
                move_down: down,
                rotate_left: left,
                rotate_right: right,
                delete,
            };
            context_menu::popup(card, at, entries(&viewer, &buttons)).is_some()
        }
    };
    let open = std::rc::Rc::new(open);
    context_menu::on_secondary_click(card, {
        let open = open.clone();
        move |card, x, y| {
            open(card, (x, y));
        }
    });
    context_menu::on_menu_key(card, move |card| open(card, context_menu::middle_of(card)));
}

/// The menu over `buttons`, as things stand when it opens.
pub(in crate::app::organize) fn entries(viewer: &Viewer, buttons: &BlockButtons) -> Sections {
    let list_edits = page_list_refusal(viewer).is_none();
    let turns = rotation_refusal(viewer).is_none();
    let entry = |label: &str, button: &Button, allowed: bool| {
        Entry::new(tr(label), {
            let button = button.downgrade();
            move || {
                if let Some(button) = button.upgrade() {
                    button.emit_clicked();
                }
            }
        })
        .enabled(allowed && button.is_sensitive())
    };
    vec![
        vec![
            entry("organize-menu-move-up", &buttons.move_up, list_edits),
            entry("organize-menu-move-down", &buttons.move_down, list_edits),
        ],
        vec![
            entry("organize-menu-rotate-left", &buttons.rotate_left, turns),
            entry("organize-menu-rotate-right", &buttons.rotate_right, turns),
        ],
        vec![entry("organize-menu-delete", &buttons.delete, list_edits)],
    ]
}

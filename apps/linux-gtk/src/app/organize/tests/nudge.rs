//! Reordering pages without a drag: Alt+Left / Alt+Right on the focused
//! card, and the card menu's Move page earlier / Move page later.

use gtk::glib::translate::IntoGlib;
use gtk::prelude::*;
use gtk::{gdk, EventControllerKey};

use super::{assert_grid, history_button, page_ids_of, session, with_organize};
use crate::app::context_menu::{press_menu_key, take_opened};
use crate::app::i18n::tr;
use crate::app::organize::{MOVE_PAGE_EARLIER_KEYS, MOVE_PAGE_LATER_KEYS};
use crate::app::state::{PageAssemblyAccess, Viewer};
use crate::app::test_support::pump;

/// Puts the focus on the grid slot of card `index`.
fn focus_card(viewer: &Viewer, index: usize) {
    let slot = viewer.organize.cards.snapshot()[index]
        .root
        .parent()
        .expect("the card's grid slot");
    assert!(slot.grab_focus(), "a card's slot takes the focus");
}

/// The page id on the card that has the focus.
fn focused_page(viewer: &Viewer) -> Option<u32> {
    let slot = viewer.organize.grid.focus_child()?;
    viewer
        .organize
        .cards
        .snapshot()
        .iter()
        .find(|card| card.root.parent().as_ref() == Some(&slot))
        .map(|card| card.id.0)
}

/// Presses `accel` on the grid's key controllers, as GTK delivers a key to
/// the focused card's ancestors; whether one took it.
fn press(viewer: &Viewer, accel: &str) -> bool {
    let (key, modifiers) = gtk::accelerator_parse(accel).expect("the key parses");
    viewer
        .organize
        .grid
        .observe_controllers()
        .into_iter()
        .filter_map(|controller| controller.ok()?.downcast::<EventControllerKey>().ok())
        .collect::<Vec<_>>()
        .iter()
        .any(|keys| {
            keys.emit_by_name::<bool>("key-pressed", &[&key.into_glib(), &0u32, &modifiers])
        })
}

fn earlier() -> &'static str {
    MOVE_PAGE_EARLIER_KEYS[0]
}

fn later() -> &'static str {
    MOVE_PAGE_LATER_KEYS[0]
}

/// The listed keys move the focused page, one place a press, and the focus
/// goes with it, so pressing again keeps moving the same page.
#[gtk::test]
fn gtk_ui_the_move_keys_move_the_focused_page_and_the_focus_follows() {
    with_organize(|viewer| {
        pump();
        focus_card(viewer, 0);

        assert!(press(viewer, later()), "the key is taken");
        assert_grid(viewer, &[1, 0, 2]);
        assert_eq!(focused_page(viewer), Some(0));

        assert!(press(viewer, later()));
        assert_grid(viewer, &[1, 2, 0]);
        assert_eq!(focused_page(viewer), Some(0));

        assert!(press(viewer, earlier()));
        assert_grid(viewer, &[1, 0, 2]);
        assert_eq!(focused_page(viewer), Some(0));
    });
}

/// A move from the keyboard is the drag's own command: one undo step each.
#[gtk::test]
fn gtk_ui_a_keyboard_move_is_one_undo_step() {
    with_organize(|viewer| {
        pump();
        focus_card(viewer, 2);
        assert!(press(viewer, earlier()));
        assert_eq!(page_ids_of(viewer), [0, 2, 1]);

        history_button(viewer, "Undo").emit_clicked();

        assert_eq!(page_ids_of(viewer), [0, 1, 2]);
        assert!(
            !viewer.undo_action.is_enabled(),
            "nothing else was recorded"
        );
    });
}

/// At either end the key is still taken, and nothing moves or is recorded.
#[gtk::test]
fn gtk_ui_the_move_keys_stop_at_the_ends_of_the_list() {
    with_organize(|viewer| {
        pump();
        focus_card(viewer, 0);
        assert!(press(viewer, earlier()));
        focus_card(viewer, 2);
        assert!(press(viewer, later()));

        assert_grid(viewer, &[0, 1, 2]);
        assert!(!viewer.undo_action.is_enabled());
    });
}

/// The keys go through the drag's permission funnel: a document that
/// forbids assembly keeps its order.
#[gtk::test]
fn gtk_ui_the_move_keys_respect_the_assembly_permission() {
    with_organize(|viewer| {
        pump();
        session(viewer).page_assembly_access = PageAssemblyAccess::Forbidden;
        focus_card(viewer, 0);

        press(viewer, later());

        assert_grid(viewer, &[0, 1, 2]);
        assert!(!viewer.undo_action.is_enabled());
    });
}

/// The card menu moves its page too, greys out the move past an end, and
/// leaves the focus on the moved card.
#[gtk::test]
fn gtk_ui_the_page_menu_moves_the_page_earlier_and_later() {
    with_organize(|viewer| {
        pump();
        take_opened();
        focus_card(viewer, 0);
        assert!(press_menu_key(&viewer.organize.grid));
        let menu = take_opened().expect("the first card's menu");
        assert!(
            !menu.is_enabled(&tr("organize-page-move-earlier")),
            "first page"
        );
        assert!(menu.is_enabled(&tr("organize-page-move-later")));
        assert_eq!(menu.accel(&tr("organize-page-move-later")), Some(later()));
        assert_eq!(
            menu.accel(&tr("organize-page-move-earlier")),
            Some(earlier())
        );
        menu.choose(&tr("organize-page-move-later"));
        pump();
        assert_grid(viewer, &[1, 0, 2]);
        assert_eq!(focused_page(viewer), Some(0));

        focus_card(viewer, 2);
        assert!(press_menu_key(&viewer.organize.grid));
        let menu = take_opened().expect("the last card's menu");
        assert!(
            !menu.is_enabled(&tr("organize-page-move-later")),
            "last page"
        );
        menu.choose(&tr("organize-page-move-earlier"));
        pump();
        assert_grid(viewer, &[1, 2, 0]);
    });
}

/// Both moves are greyed out where the drag would be refused.
#[gtk::test]
fn gtk_ui_the_page_menu_greys_out_moves_the_document_forbids() {
    with_organize(|viewer| {
        pump();
        take_opened();
        session(viewer).page_assembly_access = PageAssemblyAccess::Forbidden;
        focus_card(viewer, 1);
        assert!(press_menu_key(&viewer.organize.grid));
        let menu = take_opened().expect("the card's menu");
        assert!(!menu.is_enabled(&tr("organize-page-move-earlier")));
        assert!(!menu.is_enabled(&tr("organize-page-move-later")));
    });
}

/// Keys other than the listed ones are left to the grid.
#[gtk::test]
fn gtk_ui_a_plain_arrow_is_not_a_move() {
    with_organize(|viewer| {
        pump();
        focus_card(viewer, 0);
        let (key, _) = gtk::accelerator_parse(later()).unwrap();
        let taken = viewer
            .organize
            .grid
            .observe_controllers()
            .into_iter()
            .filter_map(|controller| controller.ok()?.downcast::<EventControllerKey>().ok())
            .collect::<Vec<_>>()
            .iter()
            .any(|keys| {
                keys.emit_by_name::<bool>(
                    "key-pressed",
                    &[&key.into_glib(), &0u32, &gdk::ModifierType::empty()],
                )
            });

        assert!(!taken);
        assert_grid(viewer, &[0, 1, 2]);
    });
}

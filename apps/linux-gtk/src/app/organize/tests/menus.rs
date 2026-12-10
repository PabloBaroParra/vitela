//! The cards' right-click menus, in both views: what they offer, what they
//! grey out, and that each entry runs what the card's own button runs.

use gtk::graphene;
use gtk::prelude::*;
use pdf_document::Rotation;

use super::documents::{cards as block_cards, two_blocks};
use super::{page_ids_of, session, with_documents, with_organize};
use crate::app::context_menu::{press_menu_key, right_click, take_opened, Opened};
use crate::app::i18n::tr;
use crate::app::state::{PageAssemblyAccess, Viewer};
use crate::app::test_support::pump;

fn rotations(viewer: &Viewer) -> Vec<Rotation> {
    session(viewer)
        .document_model
        .as_ref()
        .unwrap()
        .pages
        .iter()
        .map(|page| page.rotation)
        .collect()
}

/// Right-clicks the middle of Pages-view card `index`, the way the grid sees
/// the press, and returns the menu that opened.
fn right_click_page_card(viewer: &Viewer, index: usize) -> Opened {
    pump();
    take_opened();
    let card = viewer.organize.cards.snapshot()[index].root.clone();
    let middle = graphene::Point::new(card.width() as f32 / 2.0, card.height() as f32 / 2.0);
    let at = card
        .compute_point(&viewer.organize.grid, &middle)
        .expect("the card sits in the grid");
    right_click(&viewer.organize.grid, f64::from(at.x()), f64::from(at.y()));
    take_opened().expect("a card's menu opens")
}

#[gtk::test]
fn gtk_ui_a_page_card_s_menu_turns_and_deletes_that_page() {
    with_organize(|viewer| {
        let menu = right_click_page_card(viewer, 1);
        assert_eq!(
            menu.labels(),
            [
                tr("organize-page-move-earlier"),
                tr("organize-page-move-later"),
                tr("organize-page-rotate-left"),
                tr("organize-page-rotate-right"),
                tr("organize-page-delete"),
            ]
        );
        menu.choose(&tr("organize-page-rotate-right"));
        pump();
        assert_eq!(
            rotations(viewer),
            [Rotation::None, Rotation::Clockwise90, Rotation::None],
            "only the card's own page turns"
        );

        let menu = right_click_page_card(viewer, 1);
        menu.choose(&tr("organize-page-delete"));
        pump();
        assert_eq!(page_ids_of(viewer), [0, 2]);
        assert_eq!(viewer.organize.cards.len(), 2, "the card went with it");
    });
}

/// What the card's buttons would refuse is greyed out, not left out.
#[gtk::test]
fn gtk_ui_a_page_card_s_menu_greys_out_what_the_document_forbids() {
    with_organize(|viewer| {
        session(viewer).page_assembly_access = PageAssemblyAccess::Forbidden;
        let menu = right_click_page_card(viewer, 0);
        assert_eq!(menu.labels().len(), 5, "every entry is still listed");
        assert!(!menu.is_enabled(&tr("organize-page-rotate-left")));
        assert!(!menu.is_enabled(&tr("organize-page-rotate-right")));
        assert!(!menu.is_enabled(&tr("organize-page-delete")));
    });
}

/// The keyboard's way to the same menu: Menu with the focus on a card.
#[gtk::test]
fn gtk_ui_the_menu_key_opens_the_focused_page_card_s_menu() {
    with_organize(|viewer| {
        pump();
        take_opened();
        let child = viewer.organize.cards.snapshot()[2]
            .root
            .parent()
            .expect("the card's grid slot");
        child.grab_focus();
        assert!(press_menu_key(&viewer.organize.grid), "the key is taken");
        let menu = take_opened().expect("the focused card's menu");
        menu.choose(&tr("organize-page-rotate-left"));
        pump();
        assert_eq!(
            rotations(viewer),
            [Rotation::None, Rotation::None, Rotation::Clockwise270]
        );
    });
}

/// A block card's menu offers its five controls, greys out the move it
/// cannot make, and runs what the button runs.
#[gtk::test]
fn gtk_ui_a_block_card_s_menu_moves_turns_and_deletes_the_block() {
    with_documents(
        two_blocks(),
        vec![super::documents::source(7, "b.pdf")],
        |viewer| {
            pump();
            take_opened();
            let first = block_cards(viewer)[0].clone();
            right_click(&first, 4.0, 4.0);
            let menu = take_opened().expect("a block card's menu");
            assert_eq!(
                menu.labels(),
                [
                    tr("organize-menu-move-up"),
                    tr("organize-menu-move-down"),
                    tr("organize-menu-rotate-left"),
                    tr("organize-menu-rotate-right"),
                    tr("organize-menu-delete"),
                ]
            );
            assert!(
                !menu.is_enabled(&tr("organize-menu-move-up")),
                "first block"
            );
            assert!(menu.is_enabled(&tr("organize-menu-move-down")));
            menu.choose(&tr("organize-menu-move-down"));
            pump();
            assert_eq!(page_ids_of(viewer), [2, 3, 4, 0, 1]);

            let first = block_cards(viewer)[0].clone();
            assert!(press_menu_key(&first), "the Menu key opens it too");
            let menu = take_opened().expect("the block's menu from the keyboard");
            menu.choose(&tr("organize-menu-delete"));
            pump();
            assert_eq!(page_ids_of(viewer), [0, 1]);
        },
    );
}

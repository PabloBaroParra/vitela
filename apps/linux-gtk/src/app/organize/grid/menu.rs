//! A page card's right-click menu: a move one place earlier or later — the
//! keyboard's way to reorder, without a drag — then the card's own three
//! footer buttons, rotate left, rotate right and delete, reached without
//! aiming at a 16px icon.
//!
//! One secondary-click gesture and one key controller on the grid, not two
//! per card: a 1600-page document builds 1600 cards, and the grid can say
//! which card a press or the focus is on. The press is the secondary button
//! only; the cards' drag source answers the primary one, so opening the menu
//! never picks a card up.

use gtk::prelude::*;
use gtk::{Box as GtkBox, FlowBox, FlowBoxChild};
use pdf_document::PageId;

use crate::app::context_menu::{self, Entry, Sections};
use crate::app::i18n::tr;
use crate::app::state::Viewer;

use super::super::command::{page_list_refusal, rotate_page, rotation_refusal};
use super::card::{delete_card, QUARTER_TURN_DEGREES};
use super::nudge::{can_step, nudge, Step, EARLIER_KEYS, LATER_KEYS};

/// Wires the menu on the Pages grid.
pub(in crate::app::organize) fn connect_menu(viewer: &Viewer) {
    let grid = &viewer.organize.grid;
    context_menu::on_secondary_click(grid, {
        let viewer = viewer.clone();
        move |grid, x, y| {
            let Some(grid) = grid.downcast_ref::<FlowBox>() else {
                return;
            };
            // Between cards, or under a part-filled last row, is no card's.
            if let Some(child) = grid.child_at_pos(x as i32, y as i32) {
                open(&viewer, grid, &child, Some((x, y)));
            }
        }
    });
    context_menu::on_menu_key(grid, {
        let viewer = viewer.clone();
        move |grid| {
            let Some(grid) = grid.downcast_ref::<FlowBox>() else {
                return false;
            };
            let Some(child) = grid.focus_child().and_downcast::<FlowBoxChild>() else {
                return false;
            };
            open(&viewer, grid, &child, None)
        }
    });
}

/// Opens the menu of the card in `child`, at `at` in the grid's coordinates
/// or, from the keyboard, over the card's middle.
fn open(viewer: &Viewer, grid: &FlowBox, child: &FlowBoxChild, at: Option<(f64, f64)>) -> bool {
    let Some(card) = child.child().and_downcast::<GtkBox>() else {
        return false;
    };
    let Some(id) = viewer
        .organize
        .cards
        .snapshot()
        .iter()
        .find(|candidate| candidate.root == card)
        .map(|candidate| candidate.id)
    else {
        return false;
    };
    let sections = entries(viewer, id, &card);
    match at {
        Some(point) => context_menu::popup(grid, point, sections),
        None => context_menu::popup(child, context_menu::middle_of(child), sections),
    }
    .is_some()
}

/// The menu of the card showing page `id`. A move is greyed out at the end
/// of the list it would pass and where a drop would be refused, a turn
/// where the turn buttons would be, and a delete where the delete would be.
pub(in crate::app::organize) fn entries(viewer: &Viewer, id: PageId, card: &GtkBox) -> Sections {
    let turns = rotation_refusal(viewer).is_none();
    let turn = |label: &str, delta_degrees: i32| {
        Entry::new(tr(label), {
            let viewer = viewer.clone();
            move || {
                rotate_page(&viewer, id, delta_degrees);
            }
        })
        .enabled(turns)
    };
    let step = |label: &str, step: Step, keys: &[&'static str]| {
        let entry = Entry::new(tr(label), {
            let viewer = viewer.clone();
            let card = card.downgrade();
            move || {
                if let Some(card) = card.upgrade() {
                    nudge(&viewer, &card, step);
                }
            }
        })
        .enabled(can_step(viewer, id, step));
        match keys.first() {
            Some(accel) => entry.accel(accel),
            None => entry,
        }
    };
    let delete = Entry::new(tr("organize-page-delete"), {
        let viewer = viewer.clone();
        let card = card.downgrade();
        move || {
            if let Some(card) = card.upgrade() {
                let organize = &viewer.organize;
                delete_card(&viewer, &organize.grid, &organize.cards, &card);
            }
        }
    })
    .enabled(page_list_refusal(viewer).is_none());
    vec![
        vec![
            step("organize-page-move-earlier", Step::Earlier, EARLIER_KEYS),
            step("organize-page-move-later", Step::Later, LATER_KEYS),
        ],
        vec![
            turn("organize-page-rotate-left", -QUARTER_TURN_DEGREES),
            turn("organize-page-rotate-right", QUARTER_TURN_DEGREES),
        ],
        vec![delete],
    ]
}

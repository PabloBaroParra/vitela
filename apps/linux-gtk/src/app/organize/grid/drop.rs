//! Where a dragged page lands, and how the grid says so before it is
//! dropped (checklist §10).
//!
//! The drag carries the page's [`PageId`], never the position its card held
//! when the gesture began, and the drop resolves that id against
//! `Document.pages` as it stands at drop time. A captured index is only
//! correct while nothing else moves, and the Undo/Redo buttons sit in this
//! screen's own header.
//!
//! The destination is an *insertion slot* — `k` reads "before the page
//! currently at `k`", and `cards.len()` reads "after the last one", so a drop
//! past the final card has an answer. [`super::super::documents`] spells the
//! same idea out as slim gap widgets between its cards; that is not available
//! here, because this view's cards are the children of a homogeneous
//! `FlowBox` and a gap would have to be a child too — it would take a whole
//! grid cell and re-flow the rows around it. So the slot is derived from
//! which half of a card the pointer is over ([`slot_at`]), and
//! [`highlight_slot`] draws it on the card's near edge.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib, Box as GtkBox, DropTarget};
use pdf_document::PageId;

use crate::app::state::Viewer;

use super::super::command::move_page;
use super::card::show_order;

use slots::{card_rects, destination, slot_at};

mod slots;

/// The accent drawn on the edge of the card the dragged page would land
/// beside — see this module's header for why the slot is shown on a card
/// rather than in a gap of its own.
const DROP_BEFORE: &str = "organize-card-drop-before";
const DROP_AFTER: &str = "organize-card-drop-after";

/// Wires the grid's drag-and-drop: one target for the whole `FlowBox` rather
/// than one per card, since the slot the page lands in is a property of where
/// the pointer is, not of which widget it happens to be over.
pub(in crate::app::organize) fn connect_drop(viewer: &Viewer) {
    // The card currently wearing a drop accent, so a motion event clears one
    // class instead of walking every card in the grid to clear all of them.
    let highlighted: Rc<RefCell<Option<GtkBox>>> = Rc::new(RefCell::new(None));

    let target = DropTarget::new(u32::static_type(), gdk::DragAction::MOVE);
    target.connect_motion({
        let viewer = viewer.clone();
        let highlighted = highlighted.clone();
        move |_, x, y| {
            highlight_slot(&viewer, &highlighted, x, y);
            gdk::DragAction::MOVE
        }
    });
    target.connect_leave({
        let highlighted = highlighted.clone();
        move |_| clear_highlight(&highlighted)
    });
    target.connect_drop({
        let viewer = viewer.clone();
        move |_, value, x, y| {
            clear_highlight(&highlighted);
            handle_drop(&viewer, value, x, y)
        }
    });
    viewer.organize.grid.add_controller(target);
}

/// The grid's single drop handler: resolves the dragged page's id and the
/// pointer's insertion slot against the page order as it is *now*, records
/// the move as `Command::MovePage`, then moves the card to match.
pub(in crate::app::organize) fn handle_drop(
    viewer: &Viewer,
    value: &glib::Value,
    x: f64,
    y: f64,
) -> bool {
    let Ok(id) = value.get::<u32>() else {
        return false;
    };
    let Some(from) = page_position(viewer, PageId(id)) else {
        return false;
    };
    // The slot the accent showed: read by the same function, from the same
    // cells (see [`drop_slot`]).
    let slot = drop_slot(viewer, x, y);
    // Normally a no-op: the drag finished the build when the card was picked up
    // ([`drag_started`]). A drop that arrives some other way still needs the
    // whole page list on the grid before a position in it is trusted, and a
    // slot read from the cards already there means the same position after.
    super::complete_build(viewer);
    let cards = &viewer.organize.cards;
    // A grid that has drifted from the model has no position to move a card
    // to; refuse, and let the next `fill_grid` bring the cards back in line
    // with the page list (`build::reconcile`).
    if cards.len() != page_count(viewer) {
        return false;
    }
    let Some(to) = destination(from, slot, cards.len()) else {
        return false;
    };

    if !move_page(viewer, from, to) {
        return false;
    }
    reorder_cards(viewer, from, to);
    true
}

/// Where the page carrying `id` sits in `Document.pages` right now.
///
/// Read from the model rather than from `cards` on purpose: the model is what
/// [`move_page`] indexes into, so resolving the drag's payload anywhere else
/// would leave the command aimed at a position nothing had agreed on.
pub(super) fn page_position(viewer: &Viewer, id: PageId) -> Option<usize> {
    let state = viewer.state.borrow();
    let model = state.session.as_ref()?.document_model.as_ref()?;
    model.pages.iter().position(|page| page.id == id)
}

pub(super) fn page_count(viewer: &Viewer) -> usize {
    let state = viewer.state.borrow();
    state
        .session
        .as_ref()
        .and_then(|session| session.document_model.as_ref())
        .map_or(0, |model| model.pages.len())
}

/// A card has been picked up (its drag source's `prepare`, wired in
/// `card::build_card`): the cards a background build still owes are built
/// now (`build::complete_build`), so by the time the user drops — frames
/// later — every card exists and has been laid out, and the accent and the
/// landing are read from the whole grid.
pub(in crate::app::organize) fn drag_started(viewer: &Viewer) {
    super::complete_build(viewer);
}

/// The insertion slot under the pointer, for both the accent and the drop.
///
/// Read from the cards the grid has laid out ([`card_rects`]). Normally
/// that is every card; in the frame after cards were added and before they
/// were laid out it is a prefix of them, and the slot past the last one is
/// "right after the last card on screen" — which is where the accent says
/// and where the drop lands.
fn drop_slot(viewer: &Viewer, x: f64, y: f64) -> usize {
    slot_at(&card_rects(&viewer.organize.grid), x, y)
}

/// Paints the drop accent on the edge of the card the page would land beside,
/// and takes it off the card that wore it before.
pub(in crate::app::organize) fn highlight_slot(
    viewer: &Viewer,
    highlighted: &Rc<RefCell<Option<GtkBox>>>,
    x: f64,
    y: f64,
) {
    let cards = viewer.organize.cards.snapshot();
    let laid_out = card_rects(&viewer.organize.grid).len();
    let slot = drop_slot(viewer, x, y);
    let Some((card, class)) = (if slot < laid_out {
        cards.get(slot).map(|card| (card, DROP_BEFORE))
    } else {
        // Past the last card on screen: the accent goes on the trailing edge
        // of the one the page would land after.
        laid_out
            .checked_sub(1)
            .and_then(|last| cards.get(last))
            .map(|card| (card, DROP_AFTER))
    }) else {
        clear_highlight(highlighted);
        return;
    };

    let mut previous = highlighted.borrow_mut();
    if let Some(previous) = previous.as_ref() {
        if previous == &card.root && card.root.has_css_class(class) {
            return;
        }
        previous.remove_css_class(DROP_BEFORE);
        previous.remove_css_class(DROP_AFTER);
    }
    card.root.remove_css_class(DROP_BEFORE);
    card.root.remove_css_class(DROP_AFTER);
    card.root.add_css_class(class);
    *previous = Some(card.root.clone());
}

fn clear_highlight(highlighted: &Rc<RefCell<Option<GtkBox>>>) {
    if let Some(card) = highlighted.borrow_mut().take() {
        card.remove_css_class(DROP_BEFORE);
        card.remove_css_class(DROP_AFTER);
    }
}

/// Moves the card at `from` to `to`, mirroring what `Command::MovePage` just
/// did to `Document.pages` (see `state::Cards::move_card` for the mirroring
/// itself).
///
/// Nothing is re-rendered and no widget changes parent. `cards` is the sort
/// key (see `super::super::build_organize_panel`), so reordering the vector
/// *is* the reorder, and `invalidate_sort` is what tells the grid to read it
/// again. Each card keeps the `Picture` it was built with, which matters
/// twice over: the thumbnail it already painted is still that page's
/// thumbnail, and a render still in flight is still aimed at the card it was
/// started for.
///
/// The obvious alternative — pulling the card out of the grid and inserting
/// it at the new index — is not available. `gtk_flow_box_remove` on this GTK4
/// build does not release a widget's parent: not synchronously inside this
/// callback, and not a full main-loop iteration later via
/// `glib::idle_add_local_once` either (both tried, reproduced with 2 cards,
/// from=0 to=1 — moving a card to become the *last* one). Any `insert` or
/// `append` of that widget back into the same grid then fails
/// `gtk_flow_box_child_set_child`'s assertion and silently drops the card.
/// Sorting never asks the grid to move anything, so it never meets that bug.
///
/// Not `build::reconcile`, which ends the same way: that one rereads the
/// whole page list and matches every card by `PageId`, for a list that moved
/// behind the grid's back. Here the move is known exactly, and the order is
/// changed the way `Command::MovePage` changes the model, step for step.
pub(super) fn reorder_cards(viewer: &Viewer, from: usize, to: usize) {
    viewer.organize.cards.move_card(from, to);
    show_order(viewer);
}

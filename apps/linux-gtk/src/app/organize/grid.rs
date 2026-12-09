//! The Organize screen's "Pages" view: one card per model page, in
//! `Document.pages` order.
//!
//! Split out of `organize` alongside [`super::command`] — this half owns the
//! widgets and the gestures, that half owns the edits. Within it, [`card`]
//! owns what one card is made of, [`build`] which cards the grid holds,
//! [`drop`] where a dragged page lands, [`viewport`] which cards get a
//! thumbnail and [`thumbnail`] the pdfium render behind each one — the same
//! split [`super::documents`] makes for the block view, plus the two halves
//! a grid of a thousand pages needs and a list of three blocks does not —
//! [`nudge`], which moves a page one place from the keyboard or its menu,
//! and [`renders`], which keeps the renders a pass may take back and the
//! pictures it may empty. The screen's own build/connect/show stays in the
//! parent module.

use gtk::prelude::*;
use gtk::Box as GtkBox;
use pdf_document::PageId;

use crate::app::state::{Cards, Viewer};

pub(crate) use build::PendingCards;
pub(in crate::app::organize) use build::{cancel_build, complete_build, populate_grid};
use card::{relabel_sources, renumber};
/// Re-exported for the screen's tests, which need the size a page card asks
/// for to look its own thumbnail up in the cache.
pub(in crate::app::organize) use card::{CARD_HEIGHT_PX, CARD_WIDTH_PX};
pub(in crate::app::organize) use drop::connect_drop;
pub(in crate::app::organize) use menu::connect_menu;
pub(in crate::app::organize) use nudge::connect_keys;
pub(crate) use renders::CardRenders;
pub(crate) use request::ThumbnailRequest;
pub(in crate::app::organize) use request::{
    clear_pictures, forget_dropped_requests, forget_picture,
};

mod build;
mod card;
/// Visible to the screen's tests, which drive `drop::handle_drop` directly —
/// a synthetic `GtkDropTarget` drag is not something a `#[gtk::test]` can
/// stage.
pub(in crate::app::organize) mod drop;
mod menu;
pub(in crate::app::organize) mod nudge;
mod renders;
mod request;
pub(in crate::app::organize) mod thumbnail;
pub(in crate::app::organize) mod viewport;

/// Shows the Pages view's content: a full [`populate_grid`] for a grid that
/// holds another document's cards, and otherwise the cards already there,
/// brought in line with the page list and repainted where they must be.
///
/// Building a card is not free (see [`build`]'s header for the measured
/// cost), and on a 1600-page document a rebuild was more than a second of
/// blocked main loop — for a grid that had usually not changed by more than
/// one page. So the
/// cards are kept: [`build::reconcile`] reorders, adds and drops cards by
/// page identity when the page list moved behind the grid's back (an undo, a
/// redo, an import), and a repaint only empties their pictures for
/// [`viewport`] to fill again.
///
/// `cards_stale` is the one reason to rebuild: `PageId`s start over at 0 in
/// the next document, so a grid built for another document would match the
/// new page list card for card and show none of its pages.
pub(super) fn fill_grid(viewer: &Viewer) {
    if viewer.organize.cards_stale.get() {
        populate_grid(viewer);
        return;
    }
    if !grid_holds_the_model(viewer) {
        build::reconcile(viewer);
    }
    if viewer.organize.thumbnails_stale.replace(false) {
        clear_pictures(viewer);
    }
    // What a rebuild would have changed about a card that survives it: its
    // position label and its provenance line. Each is already maintained by
    // whichever path edits the grid, so in practice these find nothing to
    // do — they are here so that reusing the cards is equivalent to
    // rebuilding them without that being a claim about every caller.
    renumber(&viewer.organize.cards);
    relabel_sources(viewer);
    viewport::dispatch(viewer);
}

/// Whether the grid holds exactly one card per model page, in the model's
/// order — counting the cards a background build has yet to make, which are
/// the model's last pages by construction (see [`build`]).
///
/// Compares page identities and not lengths: a move keeps the count and
/// changes the order, which is precisely the case a length check would wave
/// through.
fn grid_holds_the_model(viewer: &Viewer) -> bool {
    let Some(model) = model_ids(viewer) else {
        // No model to compare against: let `populate_grid` decide what an
        // empty session leaves on the grid, rather than deciding it twice.
        return false;
    };
    let built = viewer.organize.cards.snapshot();
    let pending = viewer.organize.pending.ids();
    built.len() + pending.len() == model.len()
        && built
            .iter()
            .map(|card| card.id)
            .chain(pending)
            .zip(&model)
            .all(|(card, page)| card == *page)
}

/// A grid child's position in `cards` — the key [`super::build_organize_panel`]'s
/// sort function orders by.
///
/// A child that is not in `cards` sorts last rather than panicking: GTK is
/// free to compare a child at any point, including one [`populate_grid`] has
/// appended but not registered yet, and an arbitrary-but-stable answer there
/// is corrected by the `invalidate_sort` that follows any real reorder.
pub(super) fn sort_position(cards: &Cards, child: &gtk::FlowBoxChild) -> usize {
    child
        .child()
        .and_then(|widget| widget.downcast::<GtkBox>().ok())
        .and_then(|root| cards.position(&root))
        .unwrap_or(usize::MAX)
}

/// Every page of the current model, in `Document.pages` order — or `None`
/// when there is no session or no model to read, which leaves every caller's
/// grid as it found it.
fn model_ids(viewer: &Viewer) -> Option<Vec<PageId>> {
    let state = viewer.state.borrow();
    let model = state.session.as_ref()?.document_model.as_ref()?;
    Some(model.pages.iter().map(|page| page.id).collect())
}

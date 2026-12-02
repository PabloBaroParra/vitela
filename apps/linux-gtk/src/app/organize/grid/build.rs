//! Which cards the Pages grid holds: building them for a fresh grid, and
//! bringing an existing grid in line with a page list that changed under it.
//!
//! ## Why the cards past the first screen are built on idle
//!
//! A card is a `Box`, a `Picture`, two labels, three buttons and a drag
//! source — about 0.1 ms in the release build once its tooltips stopped
//! costing an X round trip each (see `card::footer_button`). That was still
//! 143 ms of blocked main loop for the 1600-page reference (measured,
//! `docs/perf-baseline.md`), paid before the view could paint at all. So
//! [`populate_grid`] builds the first
//! [`FIRST_BATCH`] cards — more than any window shows before the user
//! scrolls — and leaves the rest in [`PendingCards`], which an idle source
//! drains [`IDLE_BATCH`] cards at a time between frames.
//!
//! The pending cards are always the *tail* of the page list: the grid holds
//! the model's first `k` pages, in order, and `PendingCards` the rest. So a
//! position on the grid is a position in the model while the build runs, and
//! anything that needs every card — a drop, a delete, an edit that changed
//! the page list — calls [`complete_build`] first and pays for the remainder
//! once, rather than learning to reason about a half-built grid.
//!
//! ## Why an edit reconciles instead of rebuilding
//!
//! An undo that moves a page, or an import that appends some, used to tear
//! the grid down and build it again: every card, and — because a new card
//! has no picture — every thumbnail. [`reconcile`] keeps the card of every
//! page that is still in the list, builds cards only for pages it has never
//! held, and lets the grid's sort function put them in order. The widgets
//! are never re-appended, which is the GTK bug `drop::reorder_cards`
//! documents; removal and sorting are the only grid operations it uses.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::Instant;

use gtk::glib;
use pdf_document::PageId;

use crate::app::state::{Card, Viewer};

use super::card::{build_card, relabel_sources, show_order};
use super::viewport;

/// Cards built before [`populate_grid`] returns. A 1000x720 window lays the
/// grid out in 4 columns of ~200 px cards and shows two to three rows of
/// them (measured, `docs/perf-baseline.md`), so 60 is about five screens; a
/// larger window that shows more sees the rest arrive within the next few
/// idle batches.
const FIRST_BATCH: usize = 60;

/// Cards built per idle callback afterwards: about 10 ms of work, so a frame
/// is never held up by much more than that.
const IDLE_BATCH: usize = 100;

/// The pages whose cards are still to be built, in model order, after the
/// cards already on the grid — see this module's header.
#[derive(Clone, Default)]
pub(crate) struct PendingCards {
    ids: Rc<RefCell<VecDeque<PageId>>>,
    /// Bumped by every new build and every cancellation, so an idle source
    /// left over from an earlier build sees it is no longer the current one.
    epoch: Rc<Cell<u64>>,
    /// When the build started and how many pages it covers, for the
    /// `organize.cards` span.
    started: Rc<Cell<Option<Instant>>>,
    pages: Rc<Cell<usize>>,
}

impl PendingCards {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    fn restart(&self, ids: VecDeque<PageId>, started: Option<Instant>, pages: usize) -> u64 {
        *self.ids.borrow_mut() = ids;
        self.started.set(started);
        self.pages.set(pages);
        self.epoch.set(self.epoch.get() + 1);
        self.epoch.get()
    }

    /// Stops the build: whatever is pending is dropped, and the idle source
    /// stops at its next callback.
    fn cancel(&self) {
        self.take_all();
    }

    /// Ends the build and hands over everything still pending, for the
    /// caller to build now; the idle source stops at its next callback.
    fn take_all(&self) -> Vec<PageId> {
        self.epoch.set(self.epoch.get() + 1);
        self.started.set(None);
        self.ids.borrow_mut().drain(..).collect()
    }

    fn take(&self, count: usize) -> Vec<PageId> {
        let mut ids = self.ids.borrow_mut();
        let count = count.min(ids.len());
        ids.drain(..count).collect()
    }

    fn is_current(&self, epoch: u64) -> bool {
        self.epoch.get() == epoch
    }

    /// The pages still to be built, in order.
    pub(super) fn ids(&self) -> Vec<PageId> {
        self.ids.borrow().iter().copied().collect()
    }

    fn is_empty(&self) -> bool {
        self.ids.borrow().is_empty()
    }
}

/// Clears the grid and builds one card per page of the current session's
/// model, in `Document.pages` order: the first [`FIRST_BATCH`] now and the
/// rest on idle. Then asks for the thumbnails of the cards near the
/// viewport — never all of them (see [`viewport`]). Safe to call with no
/// session (leaves the grid empty) — `show`'s own refusal check keeps that
/// from happening on the path a user actually takes.
pub(in crate::app::organize) fn populate_grid(viewer: &Viewer) {
    let organize = &viewer.organize;
    organize.pending.cancel();
    organize.card_renders.clear();
    for card in organize.cards.take_all() {
        organize.grid.remove(&card.root);
    }
    // A rebuild builds fresh cards for the document as it is now, which is
    // exactly what both flags were asking for.
    organize.thumbnails_stale.set(false);
    organize.cards_stale.set(false);

    let Some(ids) = super::model_ids(viewer) else {
        return;
    };

    let started = crate::app::perf::now();
    let pages = ids.len();
    let mut ids: VecDeque<PageId> = ids.into();
    let first: Vec<PageId> = ids.drain(..pages.min(FIRST_BATCH)).collect();
    append_cards(viewer, &first);
    relabel_sources(viewer);
    crate::app::perf::finish(
        "organize.grid",
        started,
        &[("pages", pages.into()), ("built", first.len().into())],
    );
    if !ids.is_empty() {
        let epoch = organize.pending.restart(ids, started, pages);
        build_on_idle(viewer, epoch);
    }
    viewport::dispatch(viewer);
}

/// Builds whatever [`populate_grid`] left pending, now. Called by everything
/// that needs the whole page list on the grid before it acts on it.
pub(in crate::app::organize) fn complete_build(viewer: &Viewer) {
    if viewer.organize.pending.is_empty() {
        return;
    }
    let started = viewer.organize.pending.started.get();
    let pages = viewer.organize.pending.pages.get();
    let ids = viewer.organize.pending.take_all();
    append_cards(viewer, &ids);
    relabel_sources(viewer);
    finish_trace(started, pages);
}

/// Drops the cards a background build has yet to make, for a grid that now
/// belongs to another document: they would be cards of the one left behind.
pub(in crate::app::organize) fn cancel_build(viewer: &Viewer) {
    viewer.organize.pending.cancel();
}

/// Brings the grid in line with the model by page identity: the cards of
/// pages still in the list stay (and keep their thumbnails), pages new to the
/// list get new cards, cards of pages that left are removed, and the grid's
/// sort puts the survivors in the model's order.
pub(super) fn reconcile(viewer: &Viewer) {
    complete_build(viewer);
    let Some(ids) = super::model_ids(viewer) else {
        return;
    };
    let organize = &viewer.organize;
    let mut kept: HashMap<PageId, Card> = organize
        .cards
        .snapshot()
        .into_iter()
        .map(|card| (card.id, card))
        .collect();
    let mut order = Vec::with_capacity(ids.len());
    let mut added = Vec::new();
    for id in ids {
        match kept.remove(&id) {
            Some(card) => order.push(card),
            None => {
                let card = build_card(viewer, &organize.grid, &organize.cards, id);
                added.push(card.clone());
                order.push(card);
            }
        }
    }
    for gone in kept.into_values() {
        organize.grid.remove(&gone.root);
    }
    // In `cards` before any of them is appended: the sort function can only
    // place a card the order already holds.
    organize.cards.replace_all(order);
    for card in &added {
        organize.grid.append(&card.root);
    }
    show_order(viewer);
    relabel_sources(viewer);
}

/// Builds a card for each of `ids` after the cards on the grid, numbered by
/// the position each lands in.
fn append_cards(viewer: &Viewer, ids: &[PageId]) {
    let organize = &viewer.organize;
    for &id in ids {
        let card = build_card(viewer, &organize.grid, &organize.cards, id);
        card.number
            .set_text(&(organize.cards.len() + 1).to_string());
        // Registered before it is appended, not after: `grid.append` sorts the
        // new child by `sort_position`, which can only answer for a card
        // `cards` already holds.
        organize.cards.push(card.clone());
        organize.grid.append(&card.root);
    }
}

/// Drains the pending cards [`IDLE_BATCH`] at a time, one batch per idle
/// callback, until they are all built or a newer build (or a [`complete_build`])
/// has taken over.
fn build_on_idle(viewer: &Viewer, epoch: u64) {
    glib::idle_add_local({
        let viewer = viewer.clone();
        move || {
            let pending = &viewer.organize.pending;
            if !pending.is_current(epoch) {
                return glib::ControlFlow::Break;
            }
            let started = crate::app::perf::now();
            let batch = pending.take(IDLE_BATCH);
            append_cards(&viewer, &batch);
            relabel_sources(&viewer);
            crate::app::perf::finish(
                "organize.batch",
                started,
                &[
                    ("built", batch.len().into()),
                    ("cards", viewer.organize.cards.len().into()),
                ],
            );
            if !pending.is_empty() {
                return glib::ControlFlow::Continue;
            }
            let started = pending.started.take();
            finish_trace(started, pending.pages.get());
            // The cards just built may sit near the viewport of a user who
            // scrolled while they were being made.
            viewport::schedule(&viewer);
            glib::ControlFlow::Break
        }
    });
}

fn finish_trace(started: Option<Instant>, pages: usize) {
    crate::app::perf::finish("organize.cards", started, &[("pages", pages.into())]);
}

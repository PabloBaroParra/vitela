//! Which cards of the Pages grid get a thumbnail: the ones on screen first,
//! then a screen's worth below and above, and nothing further away.
//!
//! Every card used to ask pdfium for its page the moment it was built — on
//! the 1600-page reference, 1600 renders queued before the first one on
//! screen could land, and 3009 ms until the last did (the Phase 2 "before"
//! row of `docs/perf-baseline.md`). The render is the
//! expensive half of a card and the only half nobody sees off screen, so it
//! is now asked for by position: [`dispatch`] reads the scroll position and
//! the grid's row geometry, and renders the cards [`rows::wanted`] names.
//! It runs after every change that can bring a card into view — a scroll, a
//! layout that moved the rows, the background build's last batch — through
//! [`schedule`], which coalesces a burst of those into one pass after the
//! frame that caused them.
//!
//! A card remembers the width its thumbnail was asked for at
//! (`Card::thumbnail_request`), so a pass never asks again for a card already
//! painted, or in flight, at a width that still covers its cell.
//!
//! A pass also tidies up behind a scroll ([`super::renders`]): renders still
//! queued for cards it no longer wants are taken back, a render an earlier
//! pass queued behind this pass's nearest cards is sent again in its place
//! ([`order`]), and pictures far from the viewport ([`rows::kept`]) are
//! emptied so a long scroll does not keep every page's texture alive.
//!
//! Before the grid has been laid out there is no geometry to read. The
//! first [`rows::FIRST_SCREEN_CARDS`] cards are rendered then — the top of
//! the grid is where a view opens — at the card's logical width, and the
//! pass that follows the first layout renders whatever else the window
//! shows, and again any card the layout drew markedly wider than that. On
//! the 1600-page reference the first pass is [`rows::FIRST_SCREEN_CARDS`]
//! renders (`count=20` in `docs/perf-baseline.md`), and the pass after the
//! layout renders the cards near the viewport again at their real width.
//! Waiting a frame for the layout instead was tried and saved nothing: the
//! first textures reflow the grid anyway (a homogeneous `FlowBox` flows at
//! its children's natural width, which for a `Picture` is its texture's),
//! and it made the render timing depend on whether a frame had run, which
//! the GTK tests cannot control.

use std::collections::HashSet;

use gtk::glib;
use gtk::prelude::*;
use pdf_document::PageId;

use crate::app::state::Viewer;

use super::super::CARDS_PER_ROW;
use super::request::ThumbnailRequest;
use super::thumbnail::{display_width, spawn_thumbnail, ThumbnailJob};
use super::{CARD_HEIGHT_PX, CARD_WIDTH_PX};

use order::{steps, Slot, Step};
use rows::{kept, wanted, Window};

mod order;
mod rows;

/// Wires the pass to the Pages scroller: a scroll moves the window over the
/// grid, and a change of the adjustment's range or page size is a layout
/// that moved the rows under it.
pub(in crate::app::organize) fn connect(viewer: &Viewer) {
    let adjustment = viewer.organize.pages_scroll.vadjustment();
    adjustment.connect_value_changed({
        let viewer = viewer.clone();
        move |_| schedule(&viewer)
    });
    adjustment.connect_changed({
        let viewer = viewer.clone();
        move |_| schedule(&viewer)
    });
    crate::app::perf::watch_frames(&viewer.organize.pages_scroll, "organize.frame", {
        let viewer = viewer.clone();
        move || showing_pages(&viewer)
    });
}

/// Runs [`dispatch`] once the main loop is idle, however many times this is
/// called before then. Idle, not now: both signals that call it fire in the
/// middle of a layout, and painting a picture there would queue another.
pub(in crate::app::organize) fn schedule(viewer: &Viewer) {
    if viewer.organize.render_pass_scheduled.replace(true) {
        return;
    }
    glib::idle_add_local_once({
        let viewer = viewer.clone();
        move || {
            viewer.organize.render_pass_scheduled.set(false);
            dispatch(&viewer);
        }
    });
}

/// Asks for the thumbnail of every card near the viewport that does not
/// have one wide enough, on-screen cards first. Does nothing unless the
/// Pages grid is the view on show: a hidden grid is filled when it is shown.
///
/// Closes the `organize.thumbnails` batch a view switch opened once it has
/// asked for everything it is going to.
pub(in crate::app::organize) fn dispatch(viewer: &Viewer) {
    render(viewer);
    crate::app::perf::thumbnails_sealed();
}

fn render(viewer: &Viewer) {
    if !showing_pages(viewer) {
        return;
    }
    let started = crate::app::perf::now();
    let cards = viewer.organize.cards.snapshot();
    if cards.is_empty() {
        return;
    }
    let handle = {
        let state = viewer.state.borrow();
        let Some(session) = state.session.as_ref() else {
            return;
        };
        session.document
    };
    let window = window(viewer);
    let renders = &viewer.organize.card_renders;
    let wanted = wanted(cards.len(), window);

    // Renders for cards the user has scrolled away from first: whatever is
    // still queued for them only delays the ones on screen now.
    let wanted_pages: HashSet<PageId> = wanted.iter().map(|&index| cards[index].id).collect();
    let taken_back = renders.take_back_all_but(&wanted_pages);
    let kept: HashSet<PageId> = cards[kept(cards.len(), window)]
        .iter()
        .map(|card| card.id)
        .collect();
    let forgotten = renders.forget_all_but(&kept);

    // The grid is homogeneous: a card not laid out yet is about to be drawn
    // as wide as the first one, or at the card's logical width on a grid
    // nobody has laid out.
    let fallback = display_width(&cards[0].picture, CARD_WIDTH_PX);
    let mut asks = Vec::with_capacity(wanted.len());
    let mut slots = Vec::with_capacity(wanted.len());
    for &index in &wanted {
        let card = &cards[index];
        let width = display_width(&card.picture, fallback);
        let target = width * card.picture.scale_factor().max(1);
        let slot = if card.thumbnail_request.get().wants(target) {
            Slot::Missing
        } else if renders.is_queued(card.id) {
            Slot::Queued
        } else {
            Slot::Done
        };
        slots.push(slot);
        asks.push((index, width, target));
    }

    let mut asked = 0_usize;
    for step in steps(&slots) {
        let (index, width, target) = match step {
            Step::Ask(position) => asks[position],
            Step::Requeue(position) => {
                let ask = asks[position];
                // A render the actor has started is left to land.
                if !renders.take_back(cards[ask.0].id) {
                    continue;
                }
                ask
            }
        };
        let card = &cards[index];
        // The page's place in the open handle, looked up per card asked for
        // rather than for the whole grid: a pass runs on every scroll.
        let backend = viewer
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.backend_index(card.id));
        let Some(backend) = backend else {
            // A page the handle does not hold yet (an insert whose refresh
            // has not landed) keeps its placeholder until it does.
            continue;
        };
        card.thumbnail_request.set(ThumbnailRequest::new(target));
        asked += 1;
        spawn_thumbnail(
            viewer,
            handle,
            card.id,
            backend as u32,
            card.picture.clone(),
            ThumbnailJob {
                logical: (CARD_WIDTH_PX, CARD_HEIGHT_PX),
                display_width: width,
                request: Some(card.thumbnail_request.clone()),
            },
        );
    }
    if started.is_some() {
        let painted = cards
            .iter()
            .filter(|card| card.picture.paintable().is_some())
            .count();
        crate::app::perf::finish(
            "organize.pass",
            started,
            &[
                ("cards", cards.len().into()),
                ("at", crate::app::perf::since_start().into()),
                ("asked", asked.into()),
                ("taken_back", taken_back.into()),
                ("forgotten", forgotten.into()),
                ("painted", painted.into()),
            ],
        );
    }
}

fn showing_pages(viewer: &Viewer) -> bool {
    super::super::views::organize_on_show(viewer) && !super::super::views::showing_documents(viewer)
}

/// The rows on screen, or `None` before the grid has been laid out.
///
/// Read from the first card's cell: the grid is homogeneous, so every cell
/// has its size, and the cards in the first row are the ones sharing its
/// top edge.
fn window(viewer: &Viewer) -> Option<Window> {
    let adjustment = viewer.organize.pages_scroll.vadjustment();
    if adjustment.page_size() <= 0.0 {
        return None;
    }
    let grid = &viewer.organize.grid;
    let first = grid.child_at_index(0)?.allocation();
    if first.height() <= 0 || first.width() <= 0 {
        return None;
    }
    let columns = (0..CARDS_PER_ROW as i32)
        .filter_map(|index| grid.child_at_index(index))
        .take_while(|child| {
            let cell = child.allocation();
            cell.height() > 0 && cell.y() == first.y()
        })
        .count()
        .max(1);
    let top = adjustment.value() - f64::from(first.y());
    Some(Window {
        columns,
        row_height: f64::from(first.height() + grid.row_spacing() as i32),
        top,
        bottom: top + adjustment.page_size(),
    })
}

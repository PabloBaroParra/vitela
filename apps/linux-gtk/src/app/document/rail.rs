//! The page rail's thumbnails: which rows get one, and the renders behind
//! them.
//!
//! A document can run to thousands of pages, so the rail never renders all
//! of them. A pass ([`dispatch`]) reads the rail's scroll position, finds the
//! rows on screen by binary search over their allocations, and renders those
//! and a few either side ([`window`]), nearest first, off the main thread at
//! thumbnail priority — below every page the canvas asks for. It runs at idle
//! after whatever can bring a row into view or change what a row shows: a
//! scroll or a layout of the rail, the rail opening, a session installed (an
//! open, a reload, a tab switch), a preview refresh landing ([`schedule`]).
//!
//! What a row shows is the shared thumbnail cache's entry for the page it
//! holds now (`thumbnails`, keyed by `PageId`): a pass that finds the entry
//! gone — a content edit or a turned page emptied it, another document
//! cleared it — renders it again, keeping the old picture up until the new
//! one lands; a pass that finds the row holding another page (moved, deleted,
//! inserted before it) shows that page's entry. A render is taken back while
//! still queued once its row scrolls away, and one that lands after the cache
//! moved on, or for a handle no longer on screen, is dropped.
//!
//! Rows far from the viewport go back to their placeholder, so scrolling a
//! long rail does not keep every page's pixels alive. A rail that is not on
//! screen — folded away, or the editor not on show — renders nothing.

use std::cell::{Cell, Ref, RefCell, RefMut};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gtk::gdk_pixbuf::{self, Pixbuf};
use gtk::prelude::*;
use gtk::{glib, graphene, ScrolledWindow};
use pdf_document::PageId;
use pdf_render::{CancellationHandle, DocumentHandle, RenderError};

use super::PageColumn;
use crate::app::resident_pages::ResidentPages;
use crate::app::state::{RenderedPage, Viewer};
use crate::app::thumbnails::ThumbnailKey;

mod row;
mod send;
mod window;

pub(crate) use row::{thumbnail_size, RailRow};

/// One row's render, between asking and landing.
struct Queued {
    key: ThumbnailKey,
    generation: u64,
    request: u64,
    /// Takes it back while it is still queued. `None` in the tests, whose
    /// renders land before they could be.
    cancellation: Option<CancellationHandle>,
}

/// A column's rail rows and the renders out for them. Clones share them.
#[derive(Clone, Default)]
pub(crate) struct Rail(Rc<Inner>);

#[derive(Default)]
struct Inner {
    rows: RefCell<Vec<RailRow>>,
    queued: RefCell<HashMap<usize, Queued>>,
    /// The rows whose picture shows a thumbnail, so forgetting the far ones
    /// visits those and not the whole rail.
    painted: RefCell<ResidentPages>,
    next_request: Cell<u64>,
}

impl Rail {
    pub(crate) fn rows(&self) -> Ref<'_, Vec<RailRow>> {
        self.0.rows.borrow()
    }

    pub(crate) fn rows_mut(&self) -> RefMut<'_, Vec<RailRow>> {
        self.0.rows.borrow_mut()
    }

    /// Drops the rows from `count` on, with whatever was out for them.
    pub(crate) fn truncate(&self, count: usize) -> Vec<RailRow> {
        let surplus = {
            let mut rows = self.0.rows.borrow_mut();
            let kept = rows.len().min(count);
            rows.split_off(kept)
        };
        let gone: Vec<usize> = self
            .0
            .queued
            .borrow()
            .keys()
            .copied()
            .filter(|&row| row >= count)
            .collect();
        for row in gone {
            self.settle(row);
        }
        self.0.painted.borrow_mut().take_outside(0..count);
        surplus
    }

    /// Lets go of every thumbnail and every render: the rail is off the
    /// window (its tab parked), and costs no pixels there.
    pub(crate) fn release(&self) {
        self.take_back_all_but(&[]);
        self.forget_outside(0..0);
    }

    /// Whether `self` and `other` are the same rail.
    fn is(&self, other: &Rail) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    fn next_request(&self) -> u64 {
        let request = self.0.next_request.get() + 1;
        self.0.next_request.set(request);
        request
    }

    /// Takes back every queued render for a row `wanted` does not name.
    /// One the actor has started is left to land. Returns how many it took.
    fn take_back_all_but(&self, wanted: &[usize]) -> usize {
        let mut queued = self.0.queued.borrow_mut();
        let before = queued.len();
        queued.retain(|row, render| {
            wanted.contains(row)
                || !render
                    .cancellation
                    .as_ref()
                    .is_none_or(CancellationHandle::try_cancel)
        });
        before - queued.len()
    }

    /// Forgets `row`'s render: taken back if still queued, and in any case
    /// no longer the row's, so it paints nothing if it lands.
    fn settle(&self, row: usize) {
        if let Some(render) = self.0.queued.borrow_mut().remove(&row) {
            if let Some(cancellation) = render.cancellation {
                cancellation.cancel();
            }
        }
    }

    /// Puts every painted row outside `kept` back to its placeholder.
    fn forget_outside(&self, kept: Range<usize>) -> usize {
        let far = self.0.painted.borrow_mut().take_outside(kept);
        let mut rows = self.0.rows.borrow_mut();
        for &row in &far {
            if let Some(row) = rows.get_mut(row) {
                row.forget();
            }
        }
        far.len()
    }

    /// Shows `pixbuf`, the cache's entry for `key`, on `row`, and lets go of
    /// any render the row still had out for something else.
    fn show(&self, row: usize, key: ThumbnailKey, pixbuf: &Pixbuf) {
        if self
            .0
            .queued
            .borrow()
            .get(&row)
            .is_some_and(|render| render.key != key)
        {
            self.settle(row);
        }
        if let Some(rail_row) = self.0.rows.borrow_mut().get_mut(row) {
            rail_row.show(key, pixbuf);
            self.0.painted.borrow_mut().mark(row);
        }
    }

    /// Whether `row` needs no render for `key` in cache generation
    /// `generation`: one is out for exactly that, or one failed for it.
    fn is_settled(&self, row: usize, key: ThumbnailKey, generation: u64) -> bool {
        let out = self
            .0
            .queued
            .borrow()
            .get(&row)
            .is_some_and(|render| render.key == key && render.generation == generation);
        out || self
            .0
            .rows
            .borrow()
            .get(row)
            .is_some_and(|rail_row| rail_row.failed == Some((key, generation)))
    }

    /// Records the render `request` just sent for `row`, superseding the one
    /// the row had out before.
    fn queued(&self, row: usize, render: Queued) {
        self.settle(row);
        self.0.queued.borrow_mut().insert(row, render);
    }

    /// The render `request` for `row` is back. Whether it was still the
    /// row's — no later render, show or take-back replaced it.
    fn returned(&self, row: usize, request: u64) -> bool {
        let mut queued = self.0.queued.borrow_mut();
        let ours = queued
            .get(&row)
            .is_some_and(|render| render.request == request);
        if ours {
            queued.remove(&row);
        }
        ours
    }

    #[cfg(test)]
    fn queued_rows(&self) -> Vec<usize> {
        let mut rows: Vec<usize> = self.0.queued.borrow().keys().copied().collect();
        rows.sort_unstable();
        rows
    }
}

/// Wires the pass to the rail's scroller and to the rail coming on screen.
pub(crate) fn connect(viewer: &Viewer, scroll: &ScrolledWindow) {
    let adjustment = scroll.vadjustment();
    adjustment.connect_value_changed({
        let viewer = viewer.clone();
        move |_| schedule(&viewer)
    });
    adjustment.connect_changed({
        let viewer = viewer.clone();
        move |_| schedule(&viewer)
    });
    // Opening the folded rail, or coming back to the editor, maps it; the
    // other way round, the pass takes back what is still queued.
    viewer.page_navigation.connect_map({
        let viewer = viewer.clone();
        move |_| schedule(&viewer)
    });
    viewer.page_navigation.connect_unmap({
        let viewer = viewer.clone();
        move |_| schedule(&viewer)
    });
}

/// Runs [`dispatch`] once the main loop is idle, however many times this is
/// called before then — below the redraw and the canvas's own results.
pub(crate) fn schedule(viewer: &Viewer) {
    if viewer.rail_pass_scheduled.replace(true) {
        return;
    }
    glib::idle_add_local_once({
        let viewer = viewer.clone();
        move || {
            viewer.rail_pass_scheduled.set(false);
            dispatch(&viewer);
        }
    });
}

/// The rail of the session on screen, and what its renders are asked
/// against.
struct Target {
    rail: Rail,
    navigation: gtk::Box,
    handle: DocumentHandle,
    scale: i32,
}

impl Target {
    fn of(viewer: &Viewer) -> Option<Self> {
        let state = viewer.state.borrow();
        let session = state.session.as_ref()?;
        let column: &PageColumn = session.page_column.as_ref()?;
        Some(Self {
            rail: column.rail.clone(),
            navigation: column.navigation.clone(),
            handle: session.document,
            scale: session.scale_factor.max(1),
        })
    }
}

/// Renders the thumbnails of the rows near the rail's viewport that do not
/// show their page's, nearest first; takes back the renders of rows scrolled
/// away and empties the far rows. Takes back everything and renders nothing
/// while the rail is off screen.
///
/// Reports `rail.pass` when it did anything.
pub(crate) fn dispatch(viewer: &Viewer) {
    let started = crate::app::perf::now();
    let Some(target) = Target::of(viewer) else {
        return;
    };
    let rail = &target.rail;
    if !viewer.page_navigation.is_mapped() {
        let taken_back = rail.take_back_all_but(&[]);
        if taken_back > 0 {
            crate::app::perf::finish("rail.pass", started, &[("taken_back", taken_back.into())]);
        }
        return;
    }
    let count = rail.rows().len();
    let visible = visible_rows(viewer, &target);
    let wanted = window::wanted(count, visible);
    let taken_back = rail.take_back_all_but(&wanted);
    let forgotten = rail.forget_outside(window::kept(count, visible));

    let pages = pages_of(viewer, target.handle, &wanted);
    let generation = viewer.thumbnails.generation();
    let (mut asked, mut cached) = (0_usize, 0_usize);
    for (row, page, width_pt) in pages {
        let Some(size) = rail.rows().get(row).map(|rail_row| rail_row.size) else {
            continue;
        };
        let key = ThumbnailKey {
            page,
            width: size.0,
            height: size.1,
            scale: target.scale,
        };
        if let Some(pixbuf) = viewer.thumbnails.get(&key) {
            rail.show(row, key, &pixbuf);
            cached += 1;
            continue;
        }
        if rail.is_settled(row, key, generation) {
            continue;
        }
        asked += 1;
        send::send(
            viewer,
            rail,
            send::Ask {
                handle: target.handle,
                row,
                key,
                width_pt,
                generation,
            },
        );
    }
    if asked + taken_back + forgotten > 0 {
        let (first, last) = visible.unwrap_or_default();
        crate::app::perf::finish(
            "rail.pass",
            started,
            &[
                ("rows", count.into()),
                ("first", first.into()),
                ("last", last.into()),
                ("asked", asked.into()),
                ("cached", cached.into()),
                ("taken_back", taken_back.into()),
                ("forgotten", forgotten.into()),
            ],
        );
    }
}

/// The page each of `rows` holds in the open handle, with its width — rows
/// past the handle's pages (a document shrinking under the rail) left out.
fn pages_of(viewer: &Viewer, handle: DocumentHandle, rows: &[usize]) -> Vec<(usize, PageId, f32)> {
    let state = viewer.state.borrow();
    let Some(session) = state
        .session
        .as_ref()
        .filter(|session| session.document == handle)
    else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|&row| {
            let page = session.backend_page_id(row)?;
            let width_pt = session.pages.get(row)?.width_pt;
            Some((row, page, width_pt))
        })
        .collect()
}

/// The first and last rows on screen, or `None` before the rail has been
/// laid out. Only the rows laid out so far are searched: the ones built on
/// idle since the last layout have no allocation yet, and come at the end.
fn visible_rows(viewer: &Viewer, target: &Target) -> Option<(usize, usize)> {
    let scroll = viewer
        .page_navigation
        .ancestor(ScrolledWindow::static_type())?
        .downcast::<ScrolledWindow>()
        .ok()?;
    let adjustment = scroll.vadjustment();
    if adjustment.page_size() <= 0.0 {
        return None;
    }
    // Where the column starts in the scrolled content.
    let origin = f64::from(
        target
            .navigation
            .compute_point(&viewer.page_navigation, &graphene::Point::new(0.0, 0.0))?
            .y(),
    );
    let rows = target.rail.rows();
    let laid_out = rows.partition_point(|row| row.button.height() > 0);
    let top = adjustment.value();
    window::visible(
        laid_out,
        |row| {
            let cell = rows[row].button.allocation();
            let row_top = origin + f64::from(cell.y());
            (row_top, row_top + f64::from(cell.height()))
        },
        top,
        top + adjustment.page_size(),
    )
}

/// Where a render that has just come back goes: into the cache, and onto
/// its row if it is still the row's — unless the cache moved on while it
/// ran, or the handle it was rendered from is no longer on screen.
fn land(
    viewer: &Viewer,
    rail: &Rail,
    ask: &send::Ask,
    request: u64,
    result: Result<RenderedPage, RenderError>,
) {
    let ours = rail.returned(ask.row, request);
    if matches!(result, Err(RenderError::Cancelled)) {
        return;
    }
    if !is_current(viewer, rail, ask.generation, ask.handle) {
        // The row was asked against pixels that are gone; ask again.
        if ours {
            schedule(viewer);
        }
        return;
    }
    let rendered = match result {
        Ok(rendered) => rendered,
        Err(_) => {
            if let Some(row) = rail.rows_mut().get_mut(ask.row).filter(|_| ours) {
                row.failed = Some((ask.key, ask.generation));
            }
            return;
        }
    };
    let pixbuf = Pixbuf::from_bytes(
        &glib::Bytes::from_owned(rendered.pixels),
        gdk_pixbuf::Colorspace::Rgb,
        true,
        8,
        rendered.width as i32,
        rendered.height as i32,
        rendered.stride as i32,
    );
    viewer.thumbnails.insert(ask.key, &pixbuf);
    if ours {
        rail.show(ask.row, ask.key, &pixbuf);
    }
}

/// Whether a render asked at cache `generation` from `handle` for `rail`
/// may still be shown and cached: the cache has not been emptied since, and
/// the session on screen still holds that handle and that rail.
fn is_current(viewer: &Viewer, rail: &Rail, generation: u64, handle: DocumentHandle) -> bool {
    viewer.thumbnails.is_current(generation)
        && viewer
            .state
            .borrow()
            .session
            .as_ref()
            .is_some_and(|session| {
                session.document == handle
                    && session
                        .page_column
                        .as_ref()
                        .is_some_and(|column| column.rail.is(rail))
            })
}

#[cfg(test)]
pub(crate) mod tests;

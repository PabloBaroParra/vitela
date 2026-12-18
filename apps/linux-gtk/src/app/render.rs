//! Viewport-driven rendering: deciding which pages to rasterize on each
//! scroll tick, dispatching those renders to the core, and applying results.

use std::time::Duration;

use crate::app::i18n::tr_args;
use crate::app::perf;
use gtk::prelude::*;
use gtk::{gdk_pixbuf, gio, glib};
use pdf_render::{DocumentHandle, PdfiumRenderer, Priority, RenderError, Tile};

use super::layout::{render_range, tile_placement, tile_plan, ViewportRect};
use super::state::{ActiveRender, PageState, RenderedPage, Viewer};

const POINTS_PER_INCH: f64 = 72.0;
const PREFETCH_PAGES: usize = 1;
const CACHE_PAGES: usize = 3;
const MAX_RASTER_DIMENSION: u32 = 16_384;
const MAX_RASTER_PIXELS: u64 = 32 * 1024 * 1024;
const MAX_RASTER_BYTES: u64 = 128 * 1024 * 1024;

/// A viewport update quicker than this is not worth a trace line: the
/// function runs on every scroll tick.
const VIEWPORT_TRACE_FLOOR: Duration = Duration::from_millis(2);

pub(crate) fn update_viewport(viewer: &Viewer) {
    viewer.rulers.redraw();
    super::guides::sync_clear(viewer);
    let started = perf::now();
    let adjustment = viewer.scroll.vadjustment();
    let mut jobs = Vec::new();
    let mut tile_jobs = Vec::new();
    let mut rejected_visible_page = None;
    let visible = {
        let mut state = viewer.state.borrow_mut();
        // A wheel anchor will move the scroll offset this frame; its restore
        // runs the pass instead (`ViewerState::viewport_deferred`).
        if state.viewport_deferred {
            return;
        }
        let Some(session) = state.session.as_mut() else {
            return;
        };
        let Some((first, last)) = session
            .page_stack
            .visible_range(adjustment.value(), adjustment.page_size())
        else {
            return;
        };
        let page_count = session.pages.len();
        let visible_unsettled =
            (first..=last).any(|index| session.pages[index].state != PageState::Rendered);
        let render_range = render_range(first, last, page_count, visible_unsettled, PREFETCH_PAGES);
        let cache_range = super::layout::nearby_range(first, last, page_count, CACHE_PAGES);

        // Cancel and drop renders that scrolled out of the prefetch window;
        // `Range::contains` is an allocation-free membership test.
        session.active.retain(|page_index, active| {
            if render_range.contains(page_index) {
                true
            } else {
                active.cancellation.cancel();
                false
            }
        });
        session.active_tiles.retain(|page_index, active| {
            if (first..=last).contains(page_index) {
                true
            } else {
                active.cancellation.cancel();
                false
            }
        });
        // Only pages that may hold something are visited, not the whole
        // document: on a long one this pass runs on every scroll tick.
        for page_index in session.resident.take_outside(cache_range.clone()) {
            if let Some(page) = session.pages.get_mut(page_index) {
                evict(page);
            }
        }
        #[cfg(test)]
        for (page_index, page) in session.pages.iter().enumerate() {
            assert!(
                cache_range.contains(&page_index)
                    || !super::resident_pages::holds_resources(page),
                "page {page_index} holds resources outside the cache window {cache_range:?} but was never marked resident"
            );
        }
        let document = session.document;
        let scale_factor = f64::from(session.scale_factor);
        let zoom_generation = session.zoom_generation;
        let horizontal = viewer.scroll.hadjustment().value();
        // `pages` is centred (`Align::Center`), so a page narrower than the
        // column carries slack to its left. The scroll offset is in column
        // coordinates; the tile grid is page-local. Without subtracting that
        // slack the sharp tiles land beside the region actually on screen.
        let column_width = f64::from(viewer.pages.width().max(0));
        for page_index in first..=last {
            let page = &mut session.pages[page_index];
            let page_width = f64::from(page.width_pt) * page.budget.factor;
            let page_left = ((column_width - page_width) / 2.0).max(0.0);
            let plan = tile_plan(
                page.budget,
                page.width_pt,
                page.height_pt,
                ViewportRect::new(
                    (horizontal - page_left).max(0.0),
                    (adjustment.value() - session.page_stack.top(page_index)).max(0.0),
                    viewer.scroll.width().max(1) as f64,
                    adjustment.page_size(),
                ),
                scale_factor,
            );
            if !plan.uses_tiles
                || session.active_tiles.contains_key(&page_index)
                || page.tile_failed_dpi == plan.dpi
            {
                continue;
            }
            if page.tile_dpi != plan.dpi {
                session.resident.mark(page_index);
                page.tile_dpi = plan.dpi;
                page.tile_generation += 1;
                page.tile_failed_dpi = 0;
                for tile in page.tiles.drain().map(|(_, picture)| picture) {
                    page.overlay.remove_overlay(&tile);
                }
            }
            let missing: Vec<_> = plan
                .tiles
                .into_iter()
                .filter(|tile| !page.tiles.contains_key(tile))
                .collect();
            if !missing.is_empty() {
                tile_jobs.push((
                    document,
                    page_index,
                    plan.dpi,
                    missing,
                    page.tile_generation,
                    zoom_generation,
                ));
            }
        }
        for page_index in render_range {
            if session.pages[page_index].state != PageState::Idle
                || session.active.contains_key(&page_index)
            {
                continue;
            }
            let (width_pt, height_pt) = {
                let page = &session.pages[page_index];
                (page.width_pt, page.height_pt)
            };
            let dpi = session.pages[page_index].target_dpi;
            if raster_dimensions(width_pt, height_pt, dpi).is_some() {
                let priority = if (first..=last).contains(&page_index) {
                    Priority::Visible
                } else {
                    Priority::Prefetch
                };
                jobs.push((document, page_index, dpi, priority, zoom_generation));
            } else {
                // Terminal for this fit: don't re-detect it every tick, and
                // only report it if it is actually on screen (not merely a
                // prefetch neighbour hijacking the status line).
                session.pages[page_index].state = PageState::Skipped;
                if (first..=last).contains(&page_index) {
                    rejected_visible_page = Some(page_index);
                }
            }
        }

        let range_changed = session.last_visible != Some((first, last));
        session.last_visible = Some((first, last));
        if range_changed {
            if let Some(column) = &session.page_column {
                column.mark_current(first, &session.pages);
            }
        }
        range_changed.then(|| {
            let page = &session.pages[first];
            (first, last, page_count, page.width_pt, page.height_pt)
        })
    };

    if let Some((first, last, page_count, width_pt, height_pt)) = visible {
        show_page_dimensions(viewer, width_pt.into(), height_pt.into());
        super::content_edit::inspector::refresh(viewer);
        viewer.page_dimensions.set_visible(
            viewer.view_stack.visible_child_name().as_deref() == Some(super::EDITOR_PAGE),
        );
        viewer.info(&tr_args(
            "render-showing-pages",
            &[
                ("first", (first + 1).into()),
                ("last", (last + 1).into()),
                ("total", page_count.into()),
            ],
        ));
        super::page_field::show_page(viewer, first, page_count);
    }
    if let Some(page_index) = rejected_visible_page {
        viewer.info(&tr_args(
            "render-page-too-large",
            &[("page", (page_index + 1).into())],
        ));
    }
    let (render_count, tile_batch_count) = (jobs.len(), tile_jobs.len());
    for (document, page_index, dpi, tiles, tile_generation, zoom_generation) in tile_jobs {
        schedule_tiles(
            viewer,
            document,
            page_index,
            dpi,
            tiles,
            tile_generation,
            zoom_generation,
        );
    }
    for (document, page_index, dpi, priority, zoom_generation) in jobs {
        schedule_render(viewer, document, page_index, dpi, priority, zoom_generation);
    }
    // Content-edit outlines are parsed per page as it scrolls into view, not
    // all at once when the mode arms — see `load_visible_page_content`.
    if super::content_edit::mode_is_active(viewer) {
        super::content_edit::load_visible_page_content(viewer);
    }
    perf::finish_over(
        "viewport.update",
        started,
        VIEWPORT_TRACE_FLOOR,
        &[
            ("renders", render_count.into()),
            ("tile_batches", tile_batch_count.into()),
        ],
    );
}

fn show_page_dimensions(viewer: &Viewer, width_pt: f64, height_pt: f64) {
    let unit = viewer.page_grid.unit();
    viewer.page_dimensions.set_text(&super::i18n::dimensions(
        unit,
        width_pt,
        height_pt,
        unit.size_decimals(),
    ));
}

/// The footer's page size again, after the unit changed (issue #853).
pub(crate) fn relabel_page_dimensions(viewer: &Viewer) {
    let size = viewer.state.try_borrow().ok().and_then(|state| {
        let session = state.session.as_ref()?;
        let page = session.pages.get(session.last_visible?.0)?;
        Some((page.width_pt, page.height_pt))
    });
    if let Some((width_pt, height_pt)) = size {
        show_page_dimensions(viewer, width_pt.into(), height_pt.into());
    }
}

pub(crate) fn raster_dimensions(width_pt: f32, height_pt: f32, dpi: u32) -> Option<(u32, u32)> {
    let scale = f64::from(dpi) / POINTS_PER_INCH;
    let width = (f64::from(width_pt) * scale).round();
    let height = (f64::from(height_pt) * scale).round();
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return None;
    }
    let (width, height) = (width as u32, height as u32);
    let pixels = u64::from(width).checked_mul(u64::from(height))?;
    let bytes = pixels.checked_mul(4)?;
    (width <= MAX_RASTER_DIMENSION
        && height <= MAX_RASTER_DIMENSION
        && pixels <= MAX_RASTER_PIXELS
        && bytes <= MAX_RASTER_BYTES)
        .then_some((width, height))
}

fn schedule_render(
    viewer: &Viewer,
    document: DocumentHandle,
    page_index: usize,
    dpi: u32,
    priority: Priority,
    generation: u64,
) {
    #[cfg(test)]
    REQUESTED_RENDERS.with(|requested| requested.borrow_mut().push(page_index));
    let options = super::annotation_visibility::render_options(&viewer.state.borrow());
    let handle = PdfiumRenderer::new().render_page(
        document,
        page_index as u32,
        dpi,
        None,
        options,
        priority,
    );
    let cancellation = handle.cancellation_handle();
    // The session is identified by its document handle (pdfium hands out
    // monotonically increasing ids, so a replaced session never collides
    // with the one this render targets). That check alone tells a stale
    // render from a live one — no separate generation is threaded through.
    let render_id = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            cancellation.cancel();
            return;
        };
        if session.document != document {
            cancellation.cancel();
            return;
        }
        let render_id = session.next_render_id;
        session.next_render_id += 1;
        session.active.insert(
            page_index,
            ActiveRender {
                id: render_id,
                generation,
                cancellation,
            },
        );
        render_id
    };
    let started = perf::now();
    glib::spawn_future_local({
        let viewer = viewer.clone();
        async move {
            let result = gio::spawn_blocking(move || render_result(handle))
                .await
                .expect("page-render task panicked");
            perf::finish(
                "render.page",
                started,
                &[
                    ("page", page_index.into()),
                    ("dpi", dpi.into()),
                    ("visible", (priority == Priority::Visible).into()),
                    ("ok", result.is_ok().into()),
                ],
            );
            apply_render_result(
                &viewer, document, page_index, render_id, generation, dpi, result,
            );
        }
    });
}

pub(crate) fn render_result(handle: pdf_render::RenderHandle) -> Result<RenderedPage, RenderError> {
    rendered_page(&handle.wait()?)
}

/// A finished render's pixels, copied out of pdfium's bitmap registry.
pub(crate) fn rendered_page(
    bitmap: &pdf_render::BitmapHandle,
) -> Result<RenderedPage, RenderError> {
    Ok(RenderedPage {
        width: bitmap.width()?,
        height: bitmap.height()?,
        stride: bitmap.stride()?,
        pixels: bitmap.get_pixels()?,
    })
}

/// Lets `page` go of everything it holds once it leaves the cache window.
fn evict(page: &mut super::state::PageSlot) {
    if page.state == PageState::Rendered {
        page.state = PageState::Idle;
    }
    // Not keyed on `Rendered` alone: a preview refresh marks pages `Idle`
    // but leaves their old bitmap up until the re-render lands
    // (`write::preview::swap`), and that bitmap must leave too.
    if page.picture.paintable().is_some() {
        page.picture.set_pixbuf(None);
    }
    // Tiles are the deep-zoom surfaces: each full one pins `TILE_EDGE_PX`
    // squared pixels of RGBA. They leave with the page for the same reason
    // the base pixbuf does — otherwise every page ever zoomed into stays
    // resident until the next zoom change.
    for tile in page.tiles.drain().map(|(_, picture)| picture) {
        page.overlay.remove_overlay(&tile);
    }
    page.tile_dpi = 0;
    page.tile_failed_dpi = 0;
}

fn apply_render_result(
    viewer: &Viewer,
    document: DocumentHandle,
    page_index: usize,
    render_id: u64,
    generation: u64,
    dpi: u32,
    result: Result<RenderedPage, RenderError>,
) {
    let mut state = viewer.state.borrow_mut();
    let Some(session) = state.session.as_mut() else {
        return;
    };
    if session.document != document {
        return;
    }
    // Only the render currently recorded for this page may apply its
    // result; a superseded one (its slot re-scheduled after a refit) is
    // dropped. This is the same window `update_viewport` kept in the
    // `active` map, so the finished render is always still wanted — no
    // recompute of the visible range is needed to re-check that.
    if session
        .active
        .get(&page_index)
        .map(|active| (active.id, active.generation))
        != Some((render_id, generation))
        || session.zoom_generation != generation
        || session.pages.get(page_index).map(|page| page.target_dpi) != Some(dpi)
    {
        return;
    }
    session.active.remove(&page_index);
    let page_count = session.pages.len();
    let Some(slot) = session.pages.get_mut(page_index) else {
        return;
    };
    match result {
        Ok(page) => {
            let pixbuf = gdk_pixbuf::Pixbuf::from_bytes(
                &glib::Bytes::from_owned(page.pixels),
                gdk_pixbuf::Colorspace::Rgb,
                true,
                8,
                page.width as i32,
                page.height as i32,
                page.stride as i32,
            );
            slot.picture.set_pixbuf(Some(&pixbuf));
            slot.state = PageState::Rendered;
            session.resident.mark(page_index);
            perf::page_landed(document, page_index);
        }
        Err(RenderError::Cancelled) => {}
        Err(error) => {
            // Mark the slot failed so `update_viewport` doesn't re-queue the
            // same doomed render on every scroll tick. A refit resets it.
            slot.state = PageState::Failed;
            let message = tr_args(
                "render-page-failed",
                &[
                    ("page", (page_index + 1).into()),
                    ("total", page_count.into()),
                    ("error", error.to_string().into()),
                ],
            );
            // Released first: a status change re-queries the tooltip under
            // the pointer, and the page layer's tooltip reads the state.
            drop(state);
            viewer.info(&message);
        }
    }
}

fn schedule_tiles(
    viewer: &Viewer,
    document: DocumentHandle,
    page_index: usize,
    dpi: u32,
    tiles: Vec<super::layout::TileRect>,
    tile_generation: u64,
    generation: u64,
) {
    let core_tiles = tiles
        .iter()
        .map(|tile| Tile {
            left: tile.left,
            top: tile.top,
            width: tile.width,
            height: tile.height,
        })
        .collect();
    let options = super::annotation_visibility::render_options(&viewer.state.borrow());
    let handle = PdfiumRenderer::new().render_page_tiles(
        document,
        page_index as u32,
        dpi,
        core_tiles,
        options,
        Priority::Visible,
    );
    let cancellation = handle.cancellation_handle();
    let render_id = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            cancellation.cancel();
            return;
        };
        if session.document != document || session.zoom_generation != generation {
            cancellation.cancel();
            return;
        }
        let id = session.next_render_id;
        session.next_render_id += 1;
        session.active_tiles.insert(
            page_index,
            ActiveRender {
                id,
                generation,
                cancellation,
            },
        );
        id
    };
    let started = perf::now();
    glib::spawn_future_local({
        let viewer = viewer.clone();
        async move {
            let result: Result<Vec<RenderedPage>, RenderError> = gio::spawn_blocking(move || {
                handle
                    .wait()?
                    .into_iter()
                    .map(|bitmap| {
                        Ok(RenderedPage {
                            width: bitmap.width()?,
                            height: bitmap.height()?,
                            stride: bitmap.stride()?,
                            pixels: bitmap.get_pixels()?,
                        })
                    })
                    .collect()
            })
            .await
            .expect("tile-render task panicked");
            perf::finish(
                "render.tiles",
                started,
                &[
                    ("page", page_index.into()),
                    ("dpi", dpi.into()),
                    ("tiles", tiles.len().into()),
                    ("ok", result.is_ok().into()),
                ],
            );
            apply_tile_result(
                &viewer,
                TileBatch {
                    document,
                    page_index,
                    render_id,
                    generation,
                    dpi,
                    tile_generation,
                    tiles,
                },
                result,
            );
        }
    });
}

/// Identity of one dispatched tile batch. It rides across the async hop so
/// the result can be matched against the state the batch was scheduled from:
/// anything that moved on in the meantime makes the batch stale.
struct TileBatch {
    document: DocumentHandle,
    page_index: usize,
    render_id: u64,
    generation: u64,
    dpi: u32,
    tile_generation: u64,
    tiles: Vec<super::layout::TileRect>,
}

fn apply_tile_result(
    viewer: &Viewer,
    batch: TileBatch,
    result: Result<Vec<RenderedPage>, RenderError>,
) {
    let TileBatch {
        document,
        page_index,
        render_id,
        generation,
        dpi,
        tile_generation,
        tiles,
    } = batch;
    let mut state = viewer.state.borrow_mut();
    let Some(session) = state.session.as_mut() else {
        return;
    };
    if session.document != document
        || session.zoom_generation != generation
        || session
            .active_tiles
            .get(&page_index)
            .map(|active| (active.id, active.generation))
            != Some((render_id, generation))
    {
        return;
    }
    session.active_tiles.remove(&page_index);
    let page_count = session.pages.len();
    let Some(page) = session.pages.get_mut(page_index) else {
        return;
    };
    if page.tile_generation != tile_generation || page.tile_dpi != dpi {
        return;
    }
    // Already marked when its tile DPI was set; again here because every
    // outcome below leaves the page holding something (a failed DPI or
    // tiles), and the eviction must not depend on that earlier mark.
    session.resident.mark(page_index);
    let rendered = match result {
        Ok(rendered) => rendered,
        Err(RenderError::Cancelled) => return,
        Err(error) => {
            // Mirror the base-page path: make this DPI terminal so the next
            // scroll tick can't re-queue the same doomed batch, and tell the
            // user instead of leaving the page silently soft.
            page.tile_failed_dpi = dpi;
            let message = tr_args(
                "render-sharpen-failed",
                &[
                    ("page", (page_index + 1).into()),
                    ("total", page_count.into()),
                    ("error", error.to_string().into()),
                ],
            );
            // Released first, as in `apply_render_result`.
            drop(state);
            viewer.info(&message);
            return;
        }
    };
    // The batch contract is one bitmap per requested tile, in order. A
    // mismatch is a core-side defect, not a transient failure to retry.
    if rendered.len() != tiles.len() {
        page.tile_failed_dpi = dpi;
        let message = tr_args(
            "render-tile-mismatch",
            &[
                ("page", (page_index + 1).into()),
                ("returned", rendered.len().into()),
                ("requested", tiles.len().into()),
            ],
        );
        drop(state);
        viewer.info(&message);
        return;
    }
    let logical_per_pixel = page.budget.factor * POINTS_PER_INCH / f64::from(dpi);
    for (tile, bitmap) in tiles.into_iter().zip(rendered) {
        let pixbuf = gdk_pixbuf::Pixbuf::from_bytes(
            &glib::Bytes::from_owned(bitmap.pixels),
            gdk_pixbuf::Colorspace::Rgb,
            true,
            8,
            bitmap.width as i32,
            bitmap.height as i32,
            bitmap.stride as i32,
        );
        let picture = gtk::Picture::new();
        picture.set_pixbuf(Some(&pixbuf));
        picture.set_halign(gtk::Align::Start);
        picture.set_valign(gtk::Align::Start);
        let (left, top, width, height) = tile_placement(tile, logical_per_pixel);
        picture.set_margin_start(left);
        picture.set_margin_top(top);
        picture.set_width_request(width);
        picture.set_height_request(height);
        put_tile(&page.overlay, &page.highlights, &picture);
        page.tiles.insert(tile, picture);
    }
    perf::tiles_landed(document, page_index);
}

/// Adds `tile` to the page `overlay` just under its highlight layer.
///
/// `Overlay` paints, and picks, its children in order, and tiles arrive after
/// the page is up as the user zooms in. Appended, a tile covered the
/// highlights and anything laid over the page after them — an open text
/// editor among them, which it hid and whose clicks it took. Inserted under
/// the highlights, it covers only the page render and older tiles.
fn put_tile(overlay: &gtk::Overlay, highlights: &gtk::DrawingArea, tile: &gtk::Picture) {
    if highlights.parent().as_ref() == Some(overlay.upcast_ref()) {
        tile.insert_before(overlay, Some(highlights));
    } else {
        overlay.add_overlay(tile);
    }
}

#[cfg(test)]
thread_local! {
    /// Every page index `schedule_render` was asked for, in order. GTK tests
    /// share one thread, so a test drains it before the step it observes.
    static REQUESTED_RENDERS: std::cell::RefCell<Vec<usize>> = const {
        std::cell::RefCell::new(Vec::new())
    };
}

/// Drains the pages requested from the renderer since the last call.
#[cfg(test)]
pub(crate) fn take_requested_renders() -> Vec<usize> {
    REQUESTED_RENDERS.with(|requested| requested.take())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raster_dimensions_rejects_an_oversized_page() {
        assert_eq!(raster_dimensions(72.0, 72_000.0, 72), None);
    }
}

#[cfg(test)]
mod gtk_tests {
    use gtk::prelude::*;

    /// A sharp tile lands after the page is up — often after a text editor
    /// was opened over it. It has to go under the highlight layer and under
    /// that editor: on top, it hid the editor and took the clicks meant for
    /// it, so a click to place the caret closed the box instead.
    #[gtk::test]
    fn gtk_ui_a_tile_goes_under_the_highlights_and_an_open_editor() {
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&gtk::Picture::new()));
        let highlights = gtk::DrawingArea::new();
        overlay.add_overlay(&highlights);
        let editor = gtk::Fixed::new();
        overlay.add_overlay(&editor);

        let tile = gtk::Picture::new();
        super::put_tile(&overlay, &highlights, &tile);

        let order: Vec<gtk::Widget> =
            std::iter::successors(overlay.first_child(), |child| child.next_sibling()).collect();
        let at = |widget: &gtk::Widget| order.iter().position(|child| child == widget).unwrap();
        assert!(at(tile.upcast_ref()) < at(highlights.upcast_ref()));
        assert!(at(highlights.upcast_ref()) < at(editor.upcast_ref()));
    }
}

#[cfg(test)]
mod eviction_tests;

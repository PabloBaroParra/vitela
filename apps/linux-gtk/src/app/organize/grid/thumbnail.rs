//! Turning a page into a card's picture: the off-thread pdfium render and
//! the DPI that fits its result into the card that asked for it.
//!
//! Split from [`super`], which owns the cards themselves — both views of the
//! Organize screen render through this, at their own two different sizes.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk_pixbuf, gio, glib, Picture};
use pdf_document::PageId;
use pdf_render::{DocumentHandle, PdfiumRenderer, Priority, RenderOptions};

use super::request::{ThumbnailRequest, Unpainted};
use crate::app::organize::cache::ThumbnailKey;
use crate::app::render::render_result;
use crate::app::state::{RenderedPage, Viewer};

const POINTS_PER_INCH: f64 = 72.0;

/// How much smaller than the width it is drawn at a cached thumbnail may be
/// and still be used: down to 90 %. A cell up to about 11 % wider than the
/// one a thumbnail was rendered for does not need pdfium again; a wider one
/// does.
const REUSE_RATIO: f64 = 0.9;

/// Whether a render that has just come back off the thread pool still
/// belongs on screen: the thumbnail cache must not have been invalidated
/// while it ran, *and* the session must still hold the document it rendered.
/// Two conditions because they fail apart — a content edit bumps the
/// generation without touching the handle, and opening another document
/// replaces the handle without editing anything.
///
/// A free function rather than a closure inside [`spawn_thumbnail`] so the
/// gate can be tested on its own: the future around it needs a real pdfium
/// document, which the GTK tests do not have.
pub(in crate::app::organize) fn render_is_current(
    viewer: &Viewer,
    generation: u64,
    handle: DocumentHandle,
) -> bool {
    viewer.organize.thumbnails.is_current(generation)
        && viewer
            .state
            .borrow()
            .session
            .as_ref()
            .is_some_and(|session| session.document == handle)
}

/// Fills one card's `Picture` with its page's thumbnail: straight from the
/// cache when it holds one for this page at this size, and otherwise from a
/// pdfium render off the main thread that caches its result on the way in.
///
/// `page` and `pdfium_page_index` are deliberately both parameters and are
/// not interchangeable. The render is asked for by the index, because that
/// is the page's position in the open handle; the cache is keyed on the id,
/// because that is what the page still is after a move, an import or a
/// handle swap — see [`super::super::cache`] for why keying the cache on the
/// index would show a moved page somebody else's picture.
///
/// `logical` names the card size the cache files the thumbnail under; the
/// render itself is sized by `display_width`, the logical width the picture
/// is drawn at, times the monitor's scale factor. A page is drawn to fit its
/// cell's width (the grid is homogeneous, so a cell's height follows from
/// the tallest page's aspect, never limits the width), which makes that width
/// the most pixels the picture can show. Rendering more — this used to be
/// three times the card's logical size, to cover cells stretched past it —
/// was nine times the pixels on every card. The render width now follows the
/// width the cell is actually drawn at.
///
/// The `cfg(test)` seam below is the module's one test hook, and it is here
/// rather than in the tests because this is the only line where the pairing
/// under test — *which* pdfium page index a given card asked for — still
/// exists. A card that rendered by grid position instead of by page identity
/// would look right in the model and wrong on screen; capturing the request
/// is what tells the two apart. The tests cannot let the real path run: their
/// session carries no pdfium document. It sits *after* the cache lookup so
/// that a cached card is, in a test as on screen, a card that asks pdfium for
/// nothing.
pub(in crate::app::organize) fn spawn_thumbnail(
    viewer: &Viewer,
    handle: DocumentHandle,
    page: PageId,
    pdfium_page_index: u32,
    picture: Picture,
    job: ThumbnailJob,
) {
    let ThumbnailJob {
        logical: (width_px, height_px),
        display_width,
        request: asked_record,
    } = job;
    let key = ThumbnailKey {
        page,
        width: width_px,
        height: height_px,
        scale: picture.scale_factor().max(1),
    };
    let target_width = display_width.max(1) * key.scale;
    // A render that never paints settles its own request on the card: a
    // stale one hands the card back to the next pass, a failed one is
    // remembered until the next reopen (see `request`).
    let request = asked_record.as_ref().map(|record| record.get());
    let is_card = asked_record.is_some();
    let unpainted = move |how: Unpainted| {
        if let (Some(record), Some(request)) = (&asked_record, request) {
            record.set(record.get().settle(request, how));
        }
    };
    if let Some(pixbuf) = viewer.organize.thumbnails.get(&key) {
        if covers(pixbuf.width(), target_width) {
            picture.set_pixbuf(Some(&pixbuf));
            return;
        }
    }
    #[cfg(test)]
    if let Some(pixbuf) =
        super::super::tests::capture_thumbnail(pdfium_page_index, &picture, target_width)
    {
        viewer.organize.thumbnails.insert(key, &pixbuf);
        return;
    }
    // Captured before the render starts, checked when it lands: a content
    // edit between the two makes this result stale, and caching it would
    // outlive the card it was meant for.
    let generation = viewer.organize.thumbnails.generation();
    let traced = crate::app::perf::thumbnails_join();
    glib::spawn_future_local({
        let viewer = viewer.clone();
        async move {
            // Held to the end of the future, whichever way it ends — see
            // `perf::thumbnails_join`.
            let _traced = traced;
            let job = move || -> Result<RenderedPage, pdf_render::RenderError> {
                let renderer = PdfiumRenderer::new();
                let (width_pt, _) = renderer
                    .page_size(handle, pdfium_page_index, Priority::Thumbnail)
                    .wait()?;
                let dpi = thumbnail_dpi(width_pt, target_width);
                render_result(renderer.render_page(
                    handle,
                    pdfium_page_index,
                    dpi,
                    None,
                    RenderOptions::new(),
                    Priority::Thumbnail,
                ))
            };
            let result = gio::spawn_blocking(job).await;
            // Staleness first: a render asked against a handle a reopen has
            // since closed can fail *because* that handle is gone, and that
            // is not a page that cannot render.
            if !render_is_current(&viewer, generation, handle) {
                unpainted(Unpainted::Stale);
                // The card was handed back; ask for it again in the next
                // pass rather than leave it until the next scroll.
                if is_card {
                    super::viewport::schedule(&viewer);
                }
                return;
            }
            let Ok(Ok(page)) = result else {
                unpainted(Unpainted::Failed);
                return;
            };
            let pixbuf = gdk_pixbuf::Pixbuf::from_bytes(
                &glib::Bytes::from_owned(page.pixels),
                gdk_pixbuf::Colorspace::Rgb,
                true,
                8,
                page.width as i32,
                page.height as i32,
                page.stride as i32,
            );
            viewer.organize.thumbnails.insert(key, &pixbuf);
            picture.set_pixbuf(Some(&pixbuf));
        }
    });
}

/// One thumbnail to render: at what size, and which card request to settle
/// when it does not land.
pub(in crate::app::organize) struct ThumbnailJob {
    /// The card size the cache files the thumbnail under.
    pub(in crate::app::organize) logical: (i32, i32),
    /// The logical width the picture is drawn at ([`display_width`]).
    pub(in crate::app::organize) display_width: i32,
    /// The card's request record (`Card::thumbnail_request`), settled when the
    /// render never paints.
    pub(in crate::app::organize) request: Option<Rc<Cell<ThumbnailRequest>>>,
}

/// Whether a thumbnail `rendered_width` device pixels wide is sharp enough
/// to draw `target_width` pixels wide — within [`REUSE_RATIO`] of it.
pub(in crate::app::organize) fn covers(rendered_width: i32, target_width: i32) -> bool {
    f64::from(rendered_width) >= f64::from(target_width) * REUSE_RATIO
}

/// The logical width `picture` is drawn at: its allocation once it has one,
/// `fallback` before the first layout gives it any.
pub(in crate::app::organize) fn display_width(picture: &Picture, fallback: i32) -> i32 {
    match picture.width() {
        width if width > 0 => width,
        _ => fallback,
    }
}

/// The DPI that renders a `width_pt`-wide page `target_width` device
/// pixels wide — the organize-grid twin of `home::recents::thumbnail_dpi`,
/// which fits a frame instead. Kept as its own copy rather than shared: two
/// call sites and a few-line pure function is not worth an abstraction.
///
/// Clamped to 8–300 DPI: a postage-stamp page is not rendered at thousands
/// of DPI to fill a card, and a degenerate page size still gets a picture.
fn thumbnail_dpi(width_pt: f32, target_width: i32) -> u32 {
    (f64::from(target_width.max(1)) * POINTS_PER_INCH / f64::from(width_pt.max(1.0)))
        .floor()
        .clamp(8.0, 300.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_rendered_as_wide_as_the_cell_it_is_drawn_in() {
        // One inch wide: the DPI is the pixel width.
        assert_eq!(thumbnail_dpi(72.0, 180), 180);
        assert_eq!(thumbnail_dpi(72.0, 360), 300, "clamped at the top");
    }

    #[test]
    fn an_a4_page_in_a_typical_cell_is_not_rendered_three_times_over() {
        let dpi = thumbnail_dpi(595.0, 180);
        let width_px = 595.0 * f64::from(dpi) / POINTS_PER_INCH;
        assert!((170.0..=180.0).contains(&width_px), "{width_px}");
    }

    #[test]
    fn a_degenerate_page_or_cell_still_gets_a_picture() {
        assert_eq!(thumbnail_dpi(0.0, 180), 300, "a zero-width page");
        assert_eq!(thumbnail_dpi(595.0, 0), 8, "a cell with no width yet");
    }

    #[test]
    fn a_thumbnail_a_little_narrower_than_its_cell_is_reused_and_a_much_narrower_one_is_not() {
        assert!(covers(180, 180));
        assert!(covers(171, 190));
        assert!(!covers(140, 180));
    }
}

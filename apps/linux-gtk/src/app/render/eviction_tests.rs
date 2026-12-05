//! Scroll-time eviction over a real document: pages that leave the cache
//! window let go of what they hold, whichever path gave it to them.

use gtk::prelude::*;

use crate::app::layout::{set_zoom, Zoom};
use crate::app::state::{DocumentSource, PageState, Viewer};
use crate::app::test_support::{wait_until, FileDocument};

const PAGES: usize = 12;

/// `PAGES` blank A4 pages, enough that the last page's cache window (the
/// visible pages plus three either side) leaves the first ones out.
fn long_pdf() -> Vec<u8> {
    use pdf_document::{Orientation, PageSize};
    // The blank document starts with no page; each insert adds one.
    let mut document = pdf_manip::create_blank_document(PageSize::A4, Orientation::Portrait);
    for _ in 0..PAGES {
        document = pdf_manip::insert_blank_page(&document, 0, PageSize::A4, Orientation::Portrait)
            .expect("a blank page");
    }
    let mut bytes = Vec::new();
    document
        .as_lopdf()
        .clone()
        .save_to(&mut bytes)
        .expect("the blank document saves");
    bytes
}

fn holds_tiles(viewer: &Viewer, page_index: usize) -> bool {
    let state = viewer.state.borrow();
    let page = &state.session.as_ref().expect("a session").pages[page_index];
    page.state == PageState::Rendered && !page.tiles.is_empty()
}

/// Deep-zoomed, the first page carries a base render and sharp tiles from
/// the real render paths, and the second a bitmap a preview swap left up on
/// an `Idle` page. Scrolled to the end, both must be gone from both pages.
#[gtk::test]
fn gtk_ui_pages_scrolled_out_of_the_cache_window_let_go_of_bitmaps_and_tiles() {
    let fixture = FileDocument::new("evict-scrolled-out");
    fixture.open(DocumentSource::Bytes(long_pdf()));
    let viewer = &fixture.built.viewer;
    assert_eq!(
        viewer.state.borrow().session.as_ref().unwrap().pages.len(),
        PAGES
    );
    // Past the base-render pixel budget, so the visible page is tiled.
    set_zoom(viewer, Zoom::Custom(6.0));
    // Straddling the first two pages, so both are visible and rendered. The
    // offset clears the `PAGE_GAP` between them: just inside the gap, page 0
    // is off screen and its tiles are never requested.
    let straddle = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .unwrap()
        .page_stack
        .top(1)
        - f64::from(crate::app::PAGE_GAP)
        - 100.0;
    let vertical = viewer.scroll.vadjustment();
    assert!(
        wait_until(|| {
            vertical.set_value(straddle);
            (vertical.value() - straddle).abs() < 1.0
        }),
        "the zoomed column scrolls to the first page break"
    );
    assert!(
        wait_until(|| holds_tiles(viewer, 0)),
        "the first page renders and sharpens"
    );
    assert!(
        wait_until(|| {
            let state = viewer.state.borrow();
            state.session.as_ref().unwrap().pages[1].state == PageState::Rendered
        }),
        "the second page renders"
    );
    {
        // What `write::preview::swap::reset_slot` leaves: the old bitmap up
        // on an `Idle` page until the re-render lands.
        let mut state = viewer.state.borrow_mut();
        let page = &mut state.session.as_mut().unwrap().pages[1];
        page.state = PageState::Idle;
        assert!(page.picture.paintable().is_some());
    }

    vertical.set_value(vertical.upper() - vertical.page_size());

    assert!(
        wait_until(|| {
            let state = viewer.state.borrow();
            let session = state.session.as_ref().unwrap();
            session.pages[..2].iter().all(|page| {
                page.picture.paintable().is_none()
                    && page.tiles.is_empty()
                    && page.state == PageState::Idle
                    && page.tile_dpi == 0
                    && page.tile_failed_dpi == 0
            })
        }),
        "the pages scrolled away let go of their bitmaps and tiles"
    );
    let first_overlay_children = viewer.state.borrow().session.as_ref().unwrap().pages[0]
        .overlay
        .observe_children()
        .n_items();
    assert_eq!(
        first_overlay_children, 2,
        "only the page and its highlights stay on the overlay"
    );
}

//! A search over a long document against a real window: it must share the
//! pdfium worker with the pages on screen, show its matches as they arrive,
//! and stop when it is replaced or Find is closed.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use gtk::prelude::*;
use pdf_render::{PdfiumRenderer, Priority, RenderOptions};

use super::test_seam::{hold_after, watch};
use super::{find_again, show_find, submit_entry};
use crate::app::i18n::tr_args;
use crate::app::state::{DocumentSource, Viewer};
use crate::app::test_support::{pump_for, wait_until, FileDocument};

/// Long enough that a whole-document search takes a few hundred
/// milliseconds — far longer than one page render or one chunk of pages.
const PAGES: u32 = 300;

/// Every page's heading reads `Reference page N of M`: one match a page.
const ONE_PER_PAGE: &str = "Reference";

/// One generated reference document, shared by every case: generating it
/// is not what these cases measure.
fn reference() -> PathBuf {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let path = std::env::temp_dir().join(format!(
            "vitela-search-reference-{PAGES}-{}.pdf",
            std::process::id()
        ));
        gen_fixtures::perf_reference::generate_reference_pdf(&path, PAGES)
            .expect("write the reference document")
    })
    .clone()
}

fn open_reference(name: &str) -> FileDocument {
    let document = FileDocument::new(name);
    let path = document.folder.join("reference.pdf");
    std::fs::copy(reference(), &path).expect("copy the reference document");
    document.open(DocumentSource::File(path));
    document
}

fn search_for(viewer: &Viewer, query: &str) {
    viewer.search_entry.set_text(query);
    submit_entry(viewer);
}

/// The query on screen and how many of its matches have landed.
fn landed(viewer: &Viewer) -> Option<(String, usize)> {
    let state = viewer.state.borrow();
    let search = state.session.as_ref()?.search.as_ref()?;
    Some((search.query.clone(), search.matches.len()))
}

fn landed_for(viewer: &Viewer, query: &str) -> usize {
    landed(viewer)
        .filter(|(searched, _)| searched == query)
        .map_or(0, |(_, count)| count)
}

fn current(viewer: &Viewer) -> Option<usize> {
    let state = viewer.state.borrow();
    Some(state.session.as_ref()?.search.as_ref()?.current)
}

/// The matches show up while the search is still going: each chunk's
/// matches land and are counted before the next chunk's. Read from what the
/// status line said, not by polling the matches: answers that are ready
/// together land in one main-loop turn, so a poll can miss the partial
/// counts. Stepping through a partial set is
/// `gtk_ui_f3_after_closing_find_steps_through_the_kept_matches`.
#[gtk::test]
fn gtk_ui_matches_land_chunk_by_chunk() {
    let document = open_reference("search-progressive");
    let viewer = &document.built.viewer;

    search_for(viewer, ONE_PER_PAGE);

    assert!(
        wait_until(|| landed_for(viewer, ONE_PER_PAGE) == PAGES as usize),
        "{}",
        document.status()
    );
    let pages = super::job::CHUNK_PAGES;
    let first_chunk = tr_args(
        "search-match-progress",
        &[
            ("index", 1.into()),
            ("total", pages.into()),
            ("query", ONE_PER_PAGE.into()),
            ("page", pages.into()),
            ("pages", PAGES.into()),
        ],
    );
    assert_eq!(
        document.said_times(&first_chunk),
        1,
        "the first chunk's matches were counted on their own"
    );
    assert_eq!(current(viewer), Some(0));
}

/// Opens Find, as a user who then closes it would have.
fn open_find(viewer: &Viewer) -> gtk::Popover {
    show_find(viewer);
    let popover = viewer
        .search_entry
        .ancestor(gtk::Popover::static_type())
        .and_downcast::<gtk::Popover>()
        .expect("the Find entry lives in a popover");
    assert!(wait_until(|| popover.is_visible()), "Find is open");
    popover
}

/// Chunks a search of the reference takes.
fn chunks() -> usize {
    PAGES.div_ceil(super::job::CHUNK_PAGES) as usize
}

/// The defect: one job searched every page, and the pdfium worker ran
/// nothing else until it ended — a page scrolled to waited for the search.
/// Now a render queued during a search is answered before the search's
/// remaining chunks.
#[gtk::test]
fn gtk_ui_a_page_render_does_not_wait_for_a_running_search() {
    let document = open_reference("search-render");
    let viewer = &document.built.viewer;
    let handle = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .expect("a session")
        .document;
    let answers_seen = watch();

    search_for(viewer, ONE_PER_PAGE);
    // What `update_viewport` dispatches for a page scrolled into view.
    let render = PdfiumRenderer::new().render_page(
        handle,
        PAGES - 1,
        72,
        None,
        RenderOptions::default(),
        Priority::Visible,
    );
    let rendered_at = Arc::new(Mutex::new(None));
    std::thread::spawn({
        let rendered_at = Arc::clone(&rendered_at);
        move || {
            let result = render.wait();
            *rendered_at.lock().expect("lock") = Some((Instant::now(), result.is_ok()));
        }
    });
    assert!(
        wait_until(|| landed_for(viewer, ONE_PER_PAGE) == PAGES as usize),
        "{}",
        document.status()
    );

    let (rendered_at, ok) = rendered_at
        .lock()
        .expect("lock")
        .expect("the render was answered by the time the search was");
    assert!(ok, "the render succeeded");
    let answers = answers_seen.answers();
    assert_eq!(answers.len(), chunks());
    let before = answers
        .iter()
        .filter(|answer| answer.at < rendered_at)
        .count();
    assert!(
        before < answers.len(),
        "the render waited for all {before} chunks of the search"
    );
}

/// A new query stops the old one: the old search's queued chunks are
/// cancelled rather than run, and the old query's matches never come back
/// over the new one's.
#[gtk::test]
fn gtk_ui_a_new_query_cancels_the_running_search() {
    let document = open_reference("search-replace");
    let viewer = &document.built.viewer;
    let answers_seen = watch();

    search_for(viewer, "vellum");
    search_for(viewer, ONE_PER_PAGE);
    let stale = RefCell::new(false);
    let watch = || {
        if landed(viewer).is_some_and(|(query, count)| query == "vellum" && count > 0) {
            *stale.borrow_mut() = true;
        }
    };
    assert!(
        wait_until(|| {
            watch();
            landed_for(viewer, ONE_PER_PAGE) == PAGES as usize
        }),
        "{}",
        document.status()
    );
    pump_for(Duration::from_millis(300));
    watch();

    assert!(!*stale.borrow(), "the replaced query's matches never land");
    assert_eq!(landed_for(viewer, ONE_PER_PAGE), PAGES as usize);
    let answers = answers_seen.answers();
    let cancelled = answers.iter().filter(|answer| answer.cancelled).count();
    assert_eq!(answers.len(), 2 * chunks(), "both searches answered");
    assert!(
        cancelled > 0,
        "the replaced search's queued chunks were cancelled, not run"
    );
}

/// Closing Find is the user giving up on the search.
#[gtk::test]
fn gtk_ui_closing_find_stops_the_running_search() {
    let document = open_reference("search-close");
    let viewer = &document.built.viewer;
    let popover = open_find(viewer);
    let first_chunk = super::job::CHUNK_PAGES as usize;

    {
        let _hold = hold_after(1);
        search_for(viewer, ONE_PER_PAGE);
        assert!(
            wait_until(|| landed_for(viewer, ONE_PER_PAGE) == first_chunk),
            "{}",
            document.status()
        );
        popover.popdown();
    }
    pump_for(Duration::from_millis(300));

    assert_eq!(
        landed_for(viewer, ONE_PER_PAGE),
        first_chunk,
        "nothing lands after it stopped"
    );
    // The same query again is a new search, not a step through a partial
    // set of matches.
    search_for(viewer, ONE_PER_PAGE);
    assert!(
        wait_until(|| landed_for(viewer, ONE_PER_PAGE) == PAGES as usize),
        "{}",
        document.status()
    );
}

/// The matches kept when Find closes are on screen, and the Next button
/// steps through them; F3 and Ctrl+G used to start the whole search over
/// instead, back on the first match.
#[gtk::test]
fn gtk_ui_f3_after_closing_find_steps_through_the_kept_matches() {
    let document = open_reference("search-close-f3");
    let viewer = &document.built.viewer;
    let popover = open_find(viewer);
    let kept = super::job::CHUNK_PAGES as usize;

    {
        let _hold = hold_after(1);
        search_for(viewer, ONE_PER_PAGE);
        assert!(
            wait_until(|| landed_for(viewer, ONE_PER_PAGE) == kept),
            "{}",
            document.status()
        );
        popover.popdown();
    }

    find_again(viewer, 1);
    pump_for(Duration::from_millis(300));

    assert_eq!(current(viewer), Some(1), "F3 steps to the next kept match");
    assert_eq!(
        landed_for(viewer, ONE_PER_PAGE),
        kept,
        "F3 does not search again"
    );
}

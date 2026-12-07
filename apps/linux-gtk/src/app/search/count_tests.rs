//! The Find popover's "Match case" toggle, its match counter, and where a
//! step to a match leaves the canvas — against a real window and a real
//! search.

use gtk::prelude::*;

use super::reveal::{self, Span};
use super::{count_text, step_match, submit_entry};
use crate::app::state::{SearchProgress, Viewer};
use crate::app::test_support::{pump, wait_until, FileDocument};

/// The sample holds this word, in lower case, once on each of its pages.
const QUERY: &str = "vellum";

/// How many matches a finished search found for `query`; `Some(0)` once a
/// search for it found nothing (and so left no state behind).
fn finished(viewer: &Viewer, query: &str) -> Option<usize> {
    let state = viewer.state.borrow();
    match state.session.as_ref()?.search.as_ref() {
        Some(search) if search.query == query => {
            matches!(search.progress, SearchProgress::Done).then_some(search.matches.len())
        }
        Some(_) => None,
        None => (viewer.search_count.text() == count_text(0, 0, None)).then_some(0),
    }
}

fn search(document: &FileDocument, query: &str) -> usize {
    let viewer = &document.built.viewer;
    viewer.search_entry.set_text(query);
    submit_entry(viewer);
    assert!(
        wait_until(|| finished(viewer, query).is_some()),
        "the search for {query:?} ends: {}",
        document.status()
    );
    finished(viewer, query).expect("finished")
}

#[gtk::test]
fn gtk_ui_match_case_is_off_by_default_and_finds_any_case() {
    let document = FileDocument::new("find-case-default");
    document.open_file();
    let viewer = &document.built.viewer;

    assert!(!viewer.match_case.is_active());
    let exact = search(&document, QUERY);
    let shouted = search(&document, &QUERY.to_uppercase());

    assert!(exact > 2, "the sample holds {QUERY:?} several times");
    assert_eq!(shouted, exact, "case is ignored");
}

/// Turning "Match case" on searches the typed query again under the new
/// rule — it does not wait for another Enter, and it is not a step.
#[gtk::test]
fn gtk_ui_toggling_match_case_searches_again() {
    let document = FileDocument::new("find-case-toggle");
    document.open_file();
    let viewer = &document.built.viewer;
    let shouted = QUERY.to_uppercase();
    let ignoring_case = search(&document, &shouted);
    assert!(ignoring_case > 2);

    viewer.match_case.set_active(true);

    assert!(
        wait_until(|| {
            let state = viewer.state.borrow();
            let search = state.session.as_ref().and_then(|s| s.search.as_ref());
            search.is_none_or(|search| {
                search.case == pdf_render::MatchCase::Sensitive
                    && matches!(search.progress, SearchProgress::Done)
            })
        }),
        "the query is searched again: {}",
        document.status()
    );
    let exact = finished(viewer, &shouted).unwrap_or(0);
    assert!(
        exact < ignoring_case,
        "an exact search for {shouted:?} finds fewer: {exact} of {ignoring_case}"
    );

    // Enter on the same query is now a step again, under the new rule.
    viewer.match_case.set_active(false);
    assert!(wait_until(
        || finished(viewer, &shouted) == Some(ignoring_case)
    ));
    submit_entry(viewer);
    let current = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.search.as_ref())
        .map(|search| search.current);
    assert_eq!(current, Some(1));
}

#[gtk::test]
fn gtk_ui_the_counter_follows_the_current_match() {
    let document = FileDocument::new("find-counter");
    document.open_file();
    let viewer = &document.built.viewer;
    let total = search(&document, QUERY);

    assert_eq!(viewer.search_count.text(), count_text(0, total, None));
    step_match(viewer, 1);
    assert_eq!(viewer.search_count.text(), count_text(1, total, None));
    step_match(viewer, -2);
    assert_eq!(
        viewer.search_count.text(),
        count_text(total - 1, total, None)
    );
}

#[gtk::test]
fn gtk_ui_the_counter_says_when_nothing_matched_and_clears_with_the_query() {
    let document = FileDocument::new("find-counter-none");
    document.open_file();
    let viewer = &document.built.viewer;

    assert_eq!(search(&document, "no such words anywhere"), 0);
    assert_eq!(viewer.search_count.text(), "No matches");

    viewer.search_entry.set_text("");
    submit_entry(viewer);
    assert_eq!(viewer.search_count.text(), "");
}

/// The current match's box on the canvas, as `scroll_to_current_match`
/// computes it.
fn current_box(viewer: &Viewer) -> (Span, Span) {
    let state = viewer.state.borrow();
    let session = state.session.as_ref().expect("a document");
    let search = session.search.as_ref().expect("a search");
    let found = &search.matches[search.current];
    let page_index = found.page_index as usize;
    let placement = session.pages[page_index].placement();
    let page_width = (f64::from(placement.width_pt) * placement.scale).round();
    let page_left = reveal::page_left(viewer.scroll.hadjustment().upper(), page_width);
    reveal::match_box(
        &found.character_bounds,
        placement,
        page_left,
        session.page_stack.top(page_index),
    )
    .expect("a placed match")
}

/// A step lands the canvas on the match itself — wholly on screen — rather
/// than on the top of its page.
#[gtk::test]
fn gtk_ui_a_step_brings_the_match_itself_into_view() {
    let document = FileDocument::new("find-reveal");
    document.open_file();
    let viewer = &document.built.viewer;
    document.built.window.present();
    let total = search(&document, QUERY);
    let vertical = viewer.scroll.vadjustment();
    assert!(
        wait_until(|| vertical.page_size() > 0.0 && vertical.upper() > vertical.page_size()),
        "the canvas is laid out and scrolls"
    );

    for _ in 0..total {
        step_match(viewer, 1);
        pump();
        let (_, rows) = current_box(viewer);
        let (top, bottom) = (vertical.value(), vertical.value() + vertical.page_size());
        assert!(
            rows.start >= top && rows.end <= bottom,
            "match {:?} is inside the view {top}..{bottom}",
            rows
        );
    }
}

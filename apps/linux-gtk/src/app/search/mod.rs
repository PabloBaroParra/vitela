//! Document-wide text search: the Find entry and keys, and stepping
//! through matches. Running a query, a chunk of pages at a time, is
//! [`job`]'s.

use gtk::gio;
use gtk::prelude::*;
use pdf_render::MatchCase;

use super::home::EDITOR_PAGE;
use super::i18n::{tr, tr_args};
use super::shortcuts;
use super::state::{SearchProgress, Viewer};

pub(crate) mod job;
pub(crate) mod reveal;
#[cfg(test)]
pub(crate) mod test_seam;

/// What Enter in the Find entry does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Submit {
    /// Runs the search for what is typed.
    Search,
    /// Goes to the next match of the search already on screen.
    Next,
}

/// What Enter does with `typed` in the entry, to be matched as `case`
/// says, while the matches on screen — if any — are those of `searched`.
///
/// The same text again is "find the next one", the way every find field
/// reads a second Enter; running the search over would only put the user
/// back on the first match. Anything else typed is a new search, and so is
/// the same text under a changed "Match case", and a query whose last
/// search found nothing: there are no matches to step through, and the
/// document may have been edited since.
pub(crate) fn submit(typed: &str, case: MatchCase, searched: Option<(&str, MatchCase)>) -> Submit {
    if !typed.is_empty() && searched == Some((typed, case)) {
        Submit::Next
    } else {
        Submit::Search
    }
}

/// The query whose matches are on screen, or still landing.
///
/// A running search counts even before its first match: Enter again on it
/// waits for its matches rather than starting it over. A stopped one does
/// not: its matches cover only part of the document, so the same query
/// again searches it all.
fn searched(viewer: &Viewer) -> Option<(String, MatchCase)> {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.search.as_ref())
        .filter(|search| match search.progress {
            SearchProgress::Running(_) => true,
            SearchProgress::Done => !search.matches.is_empty(),
            SearchProgress::Stopped => false,
        })
        .map(|search| (search.query.clone(), search.case))
}

/// How the "Match case" toggle says to match: off ignores case.
pub(crate) fn match_case(viewer: &Viewer) -> MatchCase {
    if viewer.match_case.is_active() {
        MatchCase::Sensitive
    } else {
        MatchCase::Insensitive
    }
}

/// Enter in the Find entry: the next match of the same query, or a search
/// for a new one ([`submit`]).
pub(crate) fn submit_entry(viewer: &Viewer) {
    let typed = viewer.search_entry.text().to_string();
    let searched = searched(viewer);
    let searched = searched
        .as_ref()
        .map(|(query, case)| (query.as_str(), *case));
    match submit(&typed, match_case(viewer), searched) {
        Submit::Next => step_match(viewer, 1),
        Submit::Search => run_search(viewer),
    }
}

/// F3 and Shift+F3 (and Ctrl+G, Ctrl+Shift+G): the next or previous match.
///
/// With matches on screen it steps through them, whatever has been typed in
/// the entry since. With none, it does what can be done about that: runs the
/// search for a query that is typed but was never searched, and otherwise
/// opens Find to ask for one.
///
/// "On screen" includes the matches a search kept when Find was closed on
/// it: they are highlighted and the Next button steps through them, so the
/// key does too. Only Enter in the entry ([`searched`]) starts such a query
/// over.
pub(crate) fn find_again(viewer: &Viewer, delta: i32) {
    if searched(viewer).is_some() || has_matches(viewer) {
        step_match(viewer, delta);
    } else if viewer.search_entry.text().is_empty() {
        show_find(viewer);
    } else {
        run_search(viewer);
    }
}

/// Ctrl+F: opens the Find popover with the cursor in its entry.
///
/// The popover hangs off a toolbar button, and the toolbar is part of the
/// editor screen. From Organize — where a document is open and the key used
/// to do nothing at all — the editor is shown first, as the command
/// palette's Find entry always did. From a screen with no document behind
/// it there is no editor to show and nothing to search, and the key says so
/// instead of staying silent.
pub(crate) fn show_find(viewer: &Viewer) {
    if viewer.view_stack.visible_child_name().as_deref() != Some(EDITOR_PAGE) {
        if viewer.state.borrow().session.is_none() {
            viewer.refuse(&tr("search-open-first"));
            return;
        }
        super::home::show_editor(viewer);
    }
    let entry = &viewer.search_entry;
    if let Some(button) = entry
        .ancestor(gtk::MenuButton::static_type())
        .and_then(|widget| widget.downcast::<gtk::MenuButton>().ok())
        .filter(|button| button.is_mapped())
    {
        button.popup();
        entry.grab_focus();
    }
}

/// The query for a search on selected `text`: its words joined by single
/// spaces. A selection over several lines carries the page's line breaks
/// (and any run of spaces or tabs); a one-line Find entry cannot show them,
/// and a query reads as words, so every run of whitespace becomes one space
/// and the ends are trimmed.
pub(crate) fn selection_query(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Opens Find with `text` ([`selection_query`]) in its entry and searches
/// the document for it, from its first match — what "Find in document" on
/// selected text does. Refused, like any search, where the document
/// withholds text extraction.
pub(crate) fn find_text(viewer: &Viewer, text: &str) {
    if let Some(refusal) = viewer.text_extraction_refusal() {
        viewer.refuse(&refusal);
        return;
    }
    viewer.search_entry.set_text(&selection_query(text));
    show_find(viewer);
    run_search(viewer);
}

/// Wires the Find entry and its two buttons, installs `win.find`,
/// `win.find-next` and `win.find-previous`, and binds their keys.
pub(crate) fn connect(
    application: &gtk::Application,
    window: &gtk::ApplicationWindow,
    viewer: &Viewer,
) {
    viewer.search_entry.connect_activate({
        let viewer = viewer.clone();
        move |_| submit_entry(&viewer)
    });
    viewer.find_next.connect_clicked({
        let viewer = viewer.clone();
        move |_| step_match(&viewer, 1)
    });
    viewer.find_previous.connect_clicked({
        let viewer = viewer.clone();
        move |_| step_match(&viewer, -1)
    });
    viewer.match_case.connect_toggled({
        let viewer = viewer.clone();
        move |_| match_case_changed(&viewer)
    });
    // Closing Find gives up on a search still running.
    if let Some(popover) = viewer
        .search_entry
        .ancestor(gtk::Popover::static_type())
        .and_downcast::<gtk::Popover>()
    {
        popover.connect_closed({
            let viewer = viewer.clone();
            move |_| job::stop(&viewer)
        });
    }

    let find = gio::SimpleAction::new(shortcuts::FIND.action, None);
    find.connect_activate({
        let viewer = viewer.clone();
        move |_, _| {
            // With the focus in the comments column the key searches the
            // comments instead (issue #905).
            if !crate::app::comments::focus_search_from_column(&viewer) {
                show_find(&viewer);
            }
        }
    });
    window.add_action(&find);
    shortcuts::FIND.install(application);

    for (shortcut, delta) in [(shortcuts::FIND_NEXT, 1), (shortcuts::FIND_PREVIOUS, -1)] {
        let action = gio::SimpleAction::new(shortcut.action, None);
        action.connect_activate({
            let viewer = viewer.clone();
            move |_, _| find_again(&viewer, delta)
        });
        window.add_action(&action);
        shortcut.install(application);
    }
}

/// "Match case" turned on or off: the query in the entry is searched again
/// under the new rule, since its matches may no longer be the same ones.
/// With nothing typed there is nothing to search again.
pub(crate) fn match_case_changed(viewer: &Viewer) {
    if !viewer.search_entry.text().is_empty() {
        run_search(viewer);
    }
}

pub(crate) fn run_search(viewer: &Viewer) {
    let query = viewer.search_entry.text().to_string();
    if query.is_empty() {
        clear_search(viewer);
        viewer.info(&tr("search-enter-text"));
        return;
    }
    // Search reads the document's text, so it answers to the same
    // extraction permission a copy does — refused before any work is
    // queued, and before a match count could leak what the document
    // withholds. `PdfiumRenderer::search_pages` enforces nothing (it is
    // the raw capability); this is the shell's half of the contract.
    if let Some(refusal) = viewer.text_extraction_refusal() {
        clear_search(viewer);
        viewer.refuse(&refusal);
        return;
    }
    if job::start(viewer, query, match_case(viewer)).is_none() {
        viewer.refuse(&tr("search-open-first"));
    }
}

pub(crate) fn step_match(viewer: &Viewer, delta: i32) {
    let status = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        let Some(search) = session.search.as_mut() else {
            return;
        };
        if search.matches.is_empty() {
            return;
        }
        search.current = step_index(search.current, delta, search.matches.len());
        search_status(&search.query, search.current, search.matches.len())
    };

    update_search_count(viewer);
    scroll_to_current_match(viewer);
    // Only the accent moved, but it moved on two pages at once when the step
    // crossed a page boundary.
    super::selection::redraw(viewer);
    viewer.info(&status);
}

/// Scrolls the canvas so the current match is on screen — the match itself,
/// not the top of its page, sideways too when the page is zoomed wider than
/// the view. A match already wholly on screen leaves the view where it is
/// ([`reveal::reveal`]).
pub(super) fn scroll_to_current_match(viewer: &Viewer) {
    let (horizontal, vertical) = (viewer.scroll.hadjustment(), viewer.scroll.vadjustment());
    let axis = |adjustment: &gtk::Adjustment| reveal::Axis {
        value: adjustment.value(),
        page_size: adjustment.page_size(),
        upper: adjustment.upper(),
    };
    let (across, down) = (axis(&horizontal), axis(&vertical));
    let (left, top) = {
        let state = viewer.state.borrow();
        let Some(session) = state.session.as_ref() else {
            return;
        };
        let Some(search) = session.search.as_ref() else {
            return;
        };
        let Some(found) = search.matches.get(search.current) else {
            return;
        };
        let page_index = found.page_index as usize;
        let page_top = session.page_stack.top(page_index);
        let placed = session.pages.get(page_index).and_then(|page| {
            let placement = page.placement();
            let page_width = (f64::from(placement.width_pt) * placement.scale).round();
            let page_left = reveal::page_left(across.upper, page_width);
            reveal::match_box(&found.character_bounds, placement, page_left, page_top)
        });
        match placed {
            Some((columns, rows)) => (reveal::reveal(columns, across), reveal::reveal(rows, down)),
            // Nothing to place: the page, as before matches had a box.
            None => (None, (page_top != down.value).then_some(page_top)),
        }
    };
    // The borrow above must end before this: `set_value` synchronously
    // emits `value_changed`, whose handler borrows the state again.
    if let Some(left) = left {
        horizontal.set_value(left);
    }
    if let Some(top) = top {
        vertical.set_value(top);
    }
}

fn clear_search(viewer: &Viewer) {
    // Scoped explicitly: `update_search_controls` borrows the state again,
    // so this one must be released first.
    {
        let mut state = viewer.state.borrow_mut();
        if let Some(session) = state.session.as_mut() {
            session.search = None;
        }
    }
    update_search_controls(viewer);
    super::selection::redraw(viewer);
}

/// Whether any matches are highlighted, whatever their search's progress.
fn has_matches(viewer: &Viewer) -> bool {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.search.as_ref())
        .is_some_and(|search| !search.matches.is_empty())
}

pub(crate) fn update_search_controls(viewer: &Viewer) {
    let has_matches = has_matches(viewer);
    viewer.find_previous.set_sensitive(has_matches);
    viewer.find_next.set_sensitive(has_matches);
    update_search_count(viewer);
}

/// Puts the search's state in the counter beside the Find entry: which
/// match of how many, and how far a running search got. Blank with no
/// search; a search that found nothing says so itself (`job`), since it
/// leaves no state behind to read.
pub(crate) fn update_search_count(viewer: &Viewer) {
    let text = {
        let state = viewer.state.borrow();
        match state
            .session
            .as_ref()
            .and_then(|session| session.search.as_ref())
        {
            None => String::new(),
            Some(search) => {
                let searching = match &search.progress {
                    SearchProgress::Running(running) => Some(running.pages_searched()),
                    SearchProgress::Done | SearchProgress::Stopped => None,
                };
                count_text(search.current, search.matches.len(), searching)
            }
        }
    };
    viewer.search_count.set_text(&text);
}

/// The counter's text: `current` (0-based) of `total` matches, and, while
/// the search still runs, how many `(page, pages)` it has searched.
pub(super) fn count_text(current: usize, total: usize, searching: Option<(u32, u32)>) -> String {
    match (total, searching) {
        (0, None) => tr("search-count-none"),
        (0, Some((page, pages))) => tr_args(
            "search-count-searching",
            &[("page", page.into()), ("pages", pages.into())],
        ),
        (total, None) => tr_args(
            "search-count",
            &[("index", (current + 1).into()), ("total", total.into())],
        ),
        (total, Some((page, pages))) => tr_args(
            "search-count-progress",
            &[
                ("index", (current + 1).into()),
                ("total", total.into()),
                ("page", page.into()),
                ("pages", pages.into()),
            ],
        ),
    }
}

/// Steps a match index with wraparound, so Next on the last match returns
/// to the first.
fn step_index(current: usize, delta: i32, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    (current as i64 + i64::from(delta)).rem_euclid(len as i64) as usize
}

pub(super) fn search_status(query: &str, index: usize, total: usize) -> String {
    tr_args(
        "search-match",
        &[
            ("index", (index + 1).into()),
            ("total", total.into()),
            ("query", query.into()),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SENSITIVE: MatchCase = MatchCase::Sensitive;
    const INSENSITIVE: MatchCase = MatchCase::Insensitive;

    #[test]
    fn enter_on_the_query_already_searched_goes_to_the_next_match() {
        assert_eq!(
            submit("invoice", INSENSITIVE, Some(("invoice", INSENSITIVE))),
            Submit::Next
        );
        assert_eq!(
            submit("invoice", SENSITIVE, Some(("invoice", SENSITIVE))),
            Submit::Next
        );
    }

    #[test]
    fn enter_on_a_new_query_searches_for_it() {
        assert_eq!(
            submit("total", INSENSITIVE, Some(("invoice", INSENSITIVE))),
            Submit::Search
        );
        assert_eq!(submit("invoice", INSENSITIVE, None), Submit::Search);
    }

    /// The typed text is compared as typed, whatever the case rule.
    #[test]
    fn a_query_that_differs_only_in_case_or_spaces_is_a_new_one() {
        assert_eq!(
            submit("Invoice", SENSITIVE, Some(("invoice", SENSITIVE))),
            Submit::Search
        );
        assert_eq!(
            submit("invoice ", INSENSITIVE, Some(("invoice", INSENSITIVE))),
            Submit::Search
        );
    }

    /// The same text under the other case rule may match other text, so it
    /// is searched again rather than stepped through.
    #[test]
    fn the_same_query_with_match_case_changed_is_a_new_search() {
        assert_eq!(
            submit("invoice", SENSITIVE, Some(("invoice", INSENSITIVE))),
            Submit::Search
        );
        assert_eq!(
            submit("invoice", INSENSITIVE, Some(("invoice", SENSITIVE))),
            Submit::Search
        );
    }

    /// An empty entry is the "enter text" hint's to answer, not a step.
    #[test]
    fn enter_on_an_empty_entry_is_never_a_step() {
        assert_eq!(
            submit("", INSENSITIVE, Some(("", INSENSITIVE))),
            Submit::Search
        );
        assert_eq!(submit("", INSENSITIVE, None), Submit::Search);
    }

    /// A selection over several lines comes in with its line breaks; the
    /// query reads it as one line of words.
    #[test]
    fn a_selected_text_query_collapses_its_whitespace() {
        assert_eq!(
            selection_query("  Bottom\r\nline\t two \n"),
            "Bottom line two"
        );
        assert_eq!(selection_query("vellum"), "vellum");
        assert_eq!(selection_query(" \n\t"), "");
    }

    #[test]
    fn the_counter_reads_which_match_of_how_many() {
        assert_eq!(count_text(2, 12, None), "3 of 12");
    }

    #[test]
    fn the_counter_says_when_nothing_was_found() {
        assert_eq!(count_text(0, 0, None), "No matches");
    }

    #[test]
    fn the_counter_shows_how_far_a_running_search_got() {
        assert_eq!(
            count_text(0, 0, Some((16, 300))),
            "Searching… 16 of 300 pages"
        );
        assert_eq!(
            count_text(0, 16, Some((16, 300))),
            "1 of 16 (searched 16 of 300 pages)"
        );
    }

    #[test]
    fn spanish_counter() {
        let _spanish = crate::app::i18n::speak(crate::app::i18n::Language::Spanish);
        assert_eq!(count_text(2, 12, None), "3 de 12");
        assert_eq!(count_text(0, 0, None), "Sin coincidencias");
    }

    #[test]
    fn step_index_wraps_around_both_ends() {
        assert_eq!(step_index(2, 1, 3), 0);
        assert_eq!(step_index(0, -1, 3), 2);
        assert_eq!(step_index(0, 1, 3), 1);
    }

    #[test]
    fn step_index_is_safe_without_matches() {
        assert_eq!(step_index(0, 1, 0), 0);
    }

    #[test]
    fn search_status_is_one_based_for_humans() {
        assert_eq!(search_status("hi", 0, 3), "Match 1 of 3 for \"hi\".");
    }

    #[test]
    fn spanish_search_status_preserves_the_query_and_one_based_index() {
        let _spanish = crate::app::i18n::speak(crate::app::i18n::Language::Spanish);
        assert_eq!(
            search_status("{PDF} \"á\"", 1, 3),
            "Coincidencia 2 de 3 para «{PDF} \"á\"»."
        );
    }
}

/// The Find keys against a real window and a real search.
#[cfg(test)]
mod window_tests;

#[cfg(test)]
mod progress_tests;

#[cfg(test)]
mod count_tests;

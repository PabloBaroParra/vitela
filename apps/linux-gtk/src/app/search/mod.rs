//! Document-wide text search: the Find entry and keys, and stepping
//! through matches. Running a query, a chunk of pages at a time, is
//! [`job`]'s.

use gtk::gio;
use gtk::prelude::*;

use super::home::EDITOR_PAGE;
use super::i18n::{tr, tr_args};
use super::layout::page_top;
use super::shortcuts;
use super::state::{SearchProgress, Viewer};

pub(crate) mod job;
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

/// What Enter does with `typed` in the entry while the matches on screen —
/// if any — are those of `searched`.
///
/// The same text again is "find the next one", the way every find field
/// reads a second Enter; running the search over would only put the user
/// back on the first match. Anything else typed is a new search, and so is
/// a query whose last search found nothing: there are no matches to step
/// through, and the document may have been edited since.
pub(crate) fn submit(typed: &str, searched: Option<&str>) -> Submit {
    if !typed.is_empty() && searched == Some(typed) {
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
fn searched(viewer: &Viewer) -> Option<String> {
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
        .map(|search| search.query.clone())
}

/// Enter in the Find entry: the next match of the same query, or a search
/// for a new one ([`submit`]).
pub(crate) fn submit_entry(viewer: &Viewer) {
    let typed = viewer.search_entry.text().to_string();
    match submit(&typed, searched(viewer).as_deref()) {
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
        move |_, _| show_find(&viewer)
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
    if job::start(viewer, query).is_none() {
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

    scroll_to_current_match(viewer);
    // Only the accent moved, but it moved on two pages at once when the step
    // crossed a page boundary.
    super::selection::redraw(viewer);
    viewer.info(&status);
}

pub(super) fn scroll_to_current_match(viewer: &Viewer) {
    let target = {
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
        page_top(&session.page_heights, found.page_index as usize)
    };
    // The borrow above must end before this: `set_value` synchronously
    // emits `value_changed`, whose handler borrows the state again.
    viewer.scroll.vadjustment().set_value(target);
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

    #[test]
    fn enter_on_the_query_already_searched_goes_to_the_next_match() {
        assert_eq!(submit("invoice", Some("invoice")), Submit::Next);
    }

    #[test]
    fn enter_on_a_new_query_searches_for_it() {
        assert_eq!(submit("total", Some("invoice")), Submit::Search);
        assert_eq!(submit("invoice", None), Submit::Search);
    }

    /// The matcher is exact and case-sensitive, so the comparison is too.
    #[test]
    fn a_query_that_differs_only_in_case_or_spaces_is_a_new_one() {
        assert_eq!(submit("Invoice", Some("invoice")), Submit::Search);
        assert_eq!(submit("invoice ", Some("invoice")), Submit::Search);
    }

    /// An empty entry is the "enter text" hint's to answer, not a step.
    #[test]
    fn enter_on_an_empty_entry_is_never_a_step() {
        assert_eq!(submit("", Some("")), Submit::Search);
        assert_eq!(submit("", None), Submit::Search);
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

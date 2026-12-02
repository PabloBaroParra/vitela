//! The Find keys against a real window and a real search.

use gtk::prelude::*;

use super::{find_again, show_find, submit_entry};
use crate::app::home::EDITOR_PAGE;
use crate::app::i18n::tr;
use crate::app::organize::ORGANIZE_PAGE;
use crate::app::state::{SearchProgress, Viewer};
use crate::app::test_support::{wait_until, FileDocument};

/// The sample holds this word once on each of its three pages.
const QUERY: &str = "vellum";

/// The current match and how many there are, once a search has finished.
/// The sample is one chunk of pages, so its matches land all at once.
fn current(viewer: &Viewer) -> Option<(usize, usize)> {
    let state = viewer.state.borrow();
    let search = state.session.as_ref()?.search.as_ref()?;
    matches!(search.progress, SearchProgress::Done).then(|| (search.current, search.matches.len()))
}

/// A document with `QUERY` searched and its first match current.
fn searched(name: &str) -> FileDocument {
    let document = FileDocument::new(name);
    document.open_file();
    let viewer = &document.built.viewer;
    viewer.search_entry.set_text(QUERY);
    submit_entry(viewer);
    assert!(
        wait_until(|| current(viewer).is_some()),
        "the search must find something: {}",
        document.status()
    );
    let (index, total) = current(viewer).expect("a search");
    assert_eq!(index, 0);
    assert!(total > 2, "the sample must hold {QUERY:?} several times");
    document
}

/// The observed defect: every Enter ran the search again, so the
/// current match never left the first one.
#[gtk::test]
fn gtk_ui_enter_on_the_same_query_goes_to_the_next_match() {
    let document = searched("find-enter");
    let viewer = &document.built.viewer;

    submit_entry(viewer);
    assert_eq!(current(viewer).map(|(index, _)| index), Some(1));
    submit_entry(viewer);
    assert_eq!(current(viewer).map(|(index, _)| index), Some(2));
}

#[gtk::test]
fn gtk_ui_enter_on_a_changed_query_searches_again() {
    let document = searched("find-new-query");
    let viewer = &document.built.viewer;
    submit_entry(viewer);
    assert_eq!(current(viewer).map(|(index, _)| index), Some(1));

    viewer.search_entry.set_text("Page");
    submit_entry(viewer);

    assert!(
        wait_until(|| {
            let state = viewer.state.borrow();
            state
                .session
                .as_ref()
                .and_then(|session| session.search.as_ref())
                .is_some_and(|search| search.query == "Page")
                && current(viewer).is_some()
        }),
        "the new query is searched: {}",
        document.status()
    );
    assert_eq!(current(viewer).map(|(index, _)| index), Some(0));
}

#[gtk::test]
fn gtk_ui_f3_and_shift_f3_step_through_the_matches() {
    let document = searched("find-f3");
    let viewer = &document.built.viewer;
    let (_, total) = current(viewer).expect("a search");

    find_again(viewer, 1);
    assert_eq!(current(viewer).map(|(index, _)| index), Some(1));
    find_again(viewer, -1);
    assert_eq!(current(viewer).map(|(index, _)| index), Some(0));
    find_again(viewer, -1);
    assert_eq!(
        current(viewer).map(|(index, _)| index),
        Some(total - 1),
        "back from the first match is the last"
    );
}

/// The actions the keys are bound to reach the same step.
#[gtk::test]
fn gtk_ui_the_find_next_and_previous_actions_step() {
    let document = searched("find-actions");
    let viewer = &document.built.viewer;
    let window = &document.built.window;

    gtk::prelude::ActionGroupExt::activate_action(window, "find-next", None);
    assert_eq!(current(viewer).map(|(index, _)| index), Some(1));
    gtk::prelude::ActionGroupExt::activate_action(window, "find-previous", None);
    assert_eq!(current(viewer).map(|(index, _)| index), Some(0));
}

/// F3 with a query typed but never searched runs it.
#[gtk::test]
fn gtk_ui_f3_with_an_unsearched_query_runs_the_search() {
    let document = FileDocument::new("find-f3-first");
    document.open_file();
    let viewer = &document.built.viewer;
    viewer.search_entry.set_text(QUERY);

    find_again(viewer, 1);

    assert!(
        wait_until(|| current(viewer).is_some()),
        "{}",
        document.status()
    );
    assert_eq!(current(viewer).map(|(index, _)| index), Some(0));
}

/// Ctrl+F from Organize used to do nothing: the Find button lives on
/// the editor's toolbar, which was not on screen.
#[gtk::test]
fn gtk_ui_find_from_organize_shows_the_editor() {
    let document = FileDocument::new("find-organize");
    document.open_file();
    let viewer = &document.built.viewer;
    viewer.view_stack.set_visible_child_name(ORGANIZE_PAGE);

    gtk::prelude::ActionGroupExt::activate_action(&document.built.window, "find", None);

    assert_eq!(
        viewer.view_stack.visible_child_name().as_deref(),
        Some(EDITOR_PAGE)
    );
    let popover = viewer
        .search_entry
        .ancestor(gtk::Popover::static_type())
        .expect("the Find entry lives in a popover");
    assert!(
        wait_until(|| popover.is_visible()),
        "the Find popover is open"
    );
    let entry: &gtk::Widget = viewer.search_entry.upcast_ref();
    let focused = gtk::prelude::GtkWindowExt::focus(&document.built.window);
    assert!(
        focused
            .as_ref()
            .is_some_and(|focused| focused == entry || focused.is_ancestor(entry)),
        "the cursor is in the Find entry, not on {:?}",
        focused.map(|focused| focused.type_().name().to_owned())
    );
    if let Some(popover) = popover.downcast_ref::<gtk::Popover>() {
        popover.popdown();
    }
}

/// With no document the key says why nothing opened.
#[gtk::test]
fn gtk_ui_find_with_no_document_says_why() {
    let built = crate::app::ui_tests::built_ui();

    show_find(&built.viewer);

    assert_eq!(built.viewer.last_said(), tr("search-open-first"));
    built.window.close();
}

//! Show annotations (#903): the render option it asks for, and against a
//! real window what hiding lets go of, what it leaves alone, and what shows
//! the annotations again.

use gtk::prelude::*;
use gtk::ToggleButton;

use super::{options_for, shown};
use crate::app::annotations::{
    begin_annotation_drag, begin_placement, extend_placement, finish_placement, select_at,
};
use crate::app::home::{show_editor, show_home};
use crate::app::i18n::{has_message, tr, Language};
use crate::app::shortcuts::SHOW_ANNOTATIONS;
use crate::app::signature::test_support::{open_document, Built};
use crate::app::state::{PageState, Tool, Viewer};
use crate::app::test_support::{wait_until, FileDocument};

const KEYS: [&str; 5] = [
    "palette-view-annotations-keywords",
    "view-show-annotations",
    "view-annotations-hidden",
    "view-annotations-shown",
    "shortcuts-show-annotations",
];

/// Inside the shape [`place_a_shape`] draws.
const ON_THE_SHAPE: (f64, f64) = (100.0, 100.0);

#[test]
fn the_strings_exist_in_both_locales() {
    for key in KEYS {
        assert!(has_message(Language::English, key), "{key} in en");
        assert!(has_message(Language::Spanish, key), "{key} in es");
    }
}

#[test]
fn hidden_annotations_render_without_pdfiums_annotations_and_nothing_else_changes() {
    assert!(!options_for(false).hide_annotations);
    assert!(options_for(true).hide_annotations);
    assert!(!options_for(true).invert_content_colors);
}

fn tool_button(viewer: &Viewer, tool: Tool) -> ToggleButton {
    viewer
        .annotation_buttons
        .create
        .iter()
        .find(|(candidate, _)| *candidate == tool)
        .map(|(_, button)| button.clone())
        .expect("every tool has a button")
}

/// Draws one shape on page 0 with the Shape tool, which leaves it selected.
fn place_a_shape(viewer: &Viewer) {
    tool_button(viewer, Tool::Shape).set_active(true);
    assert!(begin_placement(viewer, 0, (40., 80.)));
    assert!(extend_placement(viewer, (160., 120.), false));
    finish_placement(viewer);
    assert!(selected(viewer), "a new annotation is selected");
}

fn selected(viewer: &Viewer) -> bool {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .is_some_and(|session| session.selected_annotation.is_some())
}

/// What the document holds, as far as hiding could ever change it: its
/// annotations, its undo depth, its unsaved mark and its edit revision.
fn document_facts(viewer: &Viewer) -> (usize, usize, bool, u64) {
    let state = viewer.state.borrow();
    let session = state.session.as_ref().expect("a document");
    let document = session.document_model.as_ref().expect("a model");
    (
        document.annotations.iter().count(),
        document.pending_edits.undo_depth(),
        session.unsaved_to_disk,
        session.edit_revision,
    )
}

/// The key, the menu item and the palette all activate this.
fn toggle(viewer: &Viewer) {
    let window = viewer.window().expect("a window");
    gtk::prelude::ActionGroupExt::activate_action(&window, SHOW_ANNOTATIONS.action, None);
}

fn action_state(viewer: &Viewer) -> Option<bool> {
    viewer
        .window()?
        .action_state(SHOW_ANNOTATIONS.action)?
        .get::<bool>()
}

#[gtk::test]
fn gtk_ui_hiding_is_view_only_and_lets_go_of_the_selected_annotation() {
    let built = Built::new();
    let viewer = built.viewer();
    open_document(viewer);
    show_editor(viewer);
    viewer.annotation_buttons.keep_tool.set_active(true);
    place_a_shape(viewer);
    let before = document_facts(viewer);
    assert!(shown(viewer));
    assert_eq!(action_state(viewer), Some(true));

    toggle(viewer);

    assert!(!shown(viewer));
    assert_eq!(action_state(viewer), Some(false), "the menu item unchecks");
    assert!(!selected(viewer), "nothing stays selected out of sight");
    assert_eq!(
        viewer.state.borrow().active_tool,
        None,
        "a kept tool is released"
    );
    assert!(!tool_button(viewer, Tool::Shape).is_active());
    assert_eq!(document_facts(viewer), before, "the document is untouched");
    assert!(viewer.status.text().starts_with("Annotations hidden."));

    // A press on a hidden annotation is not one: it is left to text.
    assert!(!select_at(viewer, 0, ON_THE_SHAPE));
    assert!(!begin_annotation_drag(viewer, 0, ON_THE_SHAPE, 6.0));
    assert!(!selected(viewer));

    toggle(viewer);

    assert!(shown(viewer));
    assert_eq!(action_state(viewer), Some(true));
    assert_eq!(viewer.status.text(), tr("view-annotations-shown"));
    assert_eq!(document_facts(viewer), before);
    assert!(select_at(viewer, 0, ON_THE_SHAPE), "and selectable again");
}

#[gtk::test]
fn gtk_ui_arming_a_tool_shows_hidden_annotations() {
    let built = Built::new();
    let viewer = built.viewer();
    open_document(viewer);
    show_editor(viewer);
    toggle(viewer);
    assert!(!shown(viewer));

    tool_button(viewer, Tool::Highlight).set_active(true);

    assert!(shown(viewer), "a tool makes what it places visible");
    assert_eq!(action_state(viewer), Some(true));
    assert_eq!(viewer.state.borrow().active_tool, Some(Tool::Highlight));
}

#[gtk::test]
fn gtk_ui_the_toggle_acts_only_on_the_editor() {
    let built = Built::new();
    let viewer = built.viewer();
    open_document(viewer);
    show_home(viewer);

    toggle(viewer);

    assert!(shown(viewer), "Home has no canvas to change");
    assert_eq!(action_state(viewer), Some(true));
}

/// Against a real file: hiding renders the pages in view again under the
/// new setting, keeping the old bitmap up until the new one lands, and
/// showing does the same.
#[gtk::test]
fn gtk_ui_hiding_renders_the_pages_again_without_a_blank_flash() {
    let opened = FileDocument::new("show-annotations-render");
    opened.open_file();
    let viewer = &opened.built.viewer;
    let first_page_rendered = || {
        viewer
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.pages.first().map(|page| page.state))
            == Some(PageState::Rendered)
    };
    assert!(wait_until(first_page_rendered));
    let _ = crate::app::render::take_requested_renders();

    for hide in [true, false] {
        toggle(viewer);

        assert_eq!(shown(viewer), !hide);
        assert!(
            crate::app::render::take_requested_renders().contains(&0),
            "page one is rendered again"
        );
        let kept = viewer
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.pages.first().map(|page| page.picture.paintable()))
            .flatten()
            .is_some();
        assert!(kept, "the old bitmap stays up until the new one lands");
        assert!(wait_until(first_page_rendered));
    }
    assert!(
        !opened.dirty(),
        "the toggle never marks the document unsaved"
    );
}

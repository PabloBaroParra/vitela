//! "Keep tool selected" (issue #835): with the toggle on, a creation tool
//! stays armed after each placement; with it off — the default — the tool
//! disarms after one annotation exactly as before.

use gtk::prelude::*;
use gtk::{Button, TextView, ToggleButton, Window};

use crate::app::i18n::{has_message, tr, Language};
use crate::app::signature::test_support::{open_document, Built};
use crate::app::state::{Tool, Viewer};
use crate::app::test_support::{accessible_label_mismatch, pump};

use super::{begin_placement, extend_placement, finish_placement};

const KEYS: [&str; 2] = ["annotate-keep-tool", "annotate-keep-tool-tooltip"];

fn tool_button(viewer: &Viewer, tool: Tool) -> ToggleButton {
    viewer
        .annotation_buttons
        .create
        .iter()
        .find(|(candidate, _)| *candidate == tool)
        .map(|(_, button)| button.clone())
        .expect("every tool has a button")
}

fn armed(viewer: &Viewer) -> Option<Tool> {
    viewer.state.borrow().active_tool
}

fn annotation_count(viewer: &Viewer) -> usize {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.document_model.as_ref())
        .map_or(0, |document| document.annotations.iter().count())
}

/// One drag on page 0, offset so consecutive placements do not overlap.
fn draw(viewer: &Viewer, offset: f64) {
    assert!(begin_placement(viewer, 0, (40., 80. + offset)));
    assert!(extend_placement(viewer, (160., 120. + offset), false));
    finish_placement(viewer);
}

/// The modal prompt a note or text box placement opened, destroyed when the
/// test ends (also on panic): `#[gtk::test]` cases share one thread.
struct Prompt(Window);

impl Drop for Prompt {
    fn drop(&mut self) {
        self.0.destroy();
    }
}

impl Prompt {
    fn opened(viewer: &Viewer) -> Self {
        let main = viewer.window().expect("the viewer has a window");
        let main: &Window = main.upcast_ref();
        let window = Window::list_toplevels()
            .into_iter()
            .filter_map(|widget| widget.downcast::<Window>().ok())
            .find(|window| window.is_visible() && window.transient_for().as_ref() == Some(main))
            .expect("the placement opened a prompt");
        Self(window)
    }

    fn descendants(&self) -> Vec<gtk::Widget> {
        let mut found = Vec::new();
        let mut stack = vec![self.0.clone().upcast::<gtk::Widget>()];
        while let Some(widget) = stack.pop() {
            let mut child = widget.first_child();
            while let Some(current) = child {
                child = current.next_sibling();
                stack.push(current.clone());
                found.push(current);
            }
        }
        found
    }

    fn button(&self, key: &str) -> Button {
        let label = tr(key);
        self.descendants()
            .into_iter()
            .filter_map(|widget| widget.downcast::<Button>().ok())
            .find(|button| button.label().as_deref() == Some(label.as_str()))
            .unwrap_or_else(|| panic!("the prompt has a {label} button"))
    }

    fn type_text(&self, text: &str) {
        self.descendants()
            .into_iter()
            .find_map(|widget| widget.downcast::<TextView>().ok())
            .expect("the prompt has a text field")
            .buffer()
            .set_text(text);
    }
}

#[test]
fn keep_tool_strings_exist_in_both_locales() {
    for key in KEYS {
        assert!(has_message(Language::English, key), "{key} in en");
        assert!(has_message(Language::Spanish, key), "{key} in es");
    }
}

#[gtk::test]
fn gtk_ui_keep_tool_is_off_by_default_and_labelled() {
    let built = Built::new();
    let viewer = built.viewer();
    let toggle = &viewer.annotation_buttons.keep_tool;

    assert!(!toggle.is_active());
    assert!(!viewer.state.borrow().keep_tool_armed);
    assert_eq!(
        toggle.tooltip_text().as_deref(),
        Some(tr("annotate-keep-tool-tooltip").as_str())
    );
    assert_eq!(
        accessible_label_mismatch(toggle, &tr("annotate-keep-tool")),
        None
    );
}

#[gtk::test]
fn gtk_ui_without_keep_tool_a_placement_disarms_the_tool() {
    let built = Built::new();
    let viewer = built.viewer();
    open_document(viewer);
    let button = tool_button(viewer, Tool::Shape);
    button.set_active(true);

    draw(viewer, 0.);

    assert_eq!(annotation_count(viewer), 1);
    assert_eq!(armed(viewer), None);
    assert!(!button.is_active());
    assert!(!begin_placement(viewer, 0, (40., 300.)));
}

#[gtk::test]
fn gtk_ui_keep_tool_keeps_ink_shape_and_highlight_armed_with_one_undo_step_each() {
    let built = Built::new();
    let viewer = built.viewer();
    open_document(viewer);
    viewer.annotation_buttons.keep_tool.set_active(true);

    for tool in [Tool::Ink, Tool::Shape, Tool::Highlight] {
        let before = annotation_count(viewer);
        let button = tool_button(viewer, tool);
        button.set_active(true);

        draw(viewer, 0.);
        let first = viewer
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.selected_annotation);
        assert!(first.is_some(), "{tool:?}: the new annotation is selected");
        assert_eq!(armed(viewer), Some(tool), "{tool:?} stays armed");
        assert!(button.is_active());
        // While armed, the style menus describe the next annotation, not the
        // one just selected: the drawing preset for ink and shapes, and
        // nothing for a markup tool, which has no preset — the same rule as
        // on first arm (`update_annotation_controls`).
        let has_preset = matches!(tool, Tool::Ink | Tool::Shape);
        let buttons = &viewer.annotation_buttons;
        assert_eq!(buttons.stroke_width.is_sensitive(), has_preset, "{tool:?}");
        assert_eq!(buttons.opacity.is_sensitive(), has_preset, "{tool:?}");
        assert_eq!(buttons.dash.is_sensitive(), has_preset, "{tool:?}");

        draw(viewer, 200.);
        let second = viewer
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.selected_annotation);
        assert_ne!(second, first, "{tool:?}: the second one is selected");
        assert_eq!(annotation_count(viewer), before + 2);
        assert_eq!(armed(viewer), Some(tool));

        viewer.undo_action.activate(None);
        assert_eq!(annotation_count(viewer), before + 1, "{tool:?}: one step");
        viewer.undo_action.activate(None);
        assert_eq!(annotation_count(viewer), before, "{tool:?}: another step");
        viewer.redo_action.activate(None);
        viewer.redo_action.activate(None);
        assert_eq!(annotation_count(viewer), before + 2);
    }
}

#[gtk::test]
fn gtk_ui_keep_tool_click_places_like_the_first_arm() {
    let built = Built::new();
    let viewer = built.viewer();
    open_document(viewer);
    viewer.annotation_buttons.keep_tool.set_active(true);
    tool_button(viewer, Tool::Shape).set_active(true);

    // A press-and-release with no drag, first armed and then still armed:
    // both take the same path and give the same default-sized annotation.
    for _ in 0..2 {
        assert!(begin_placement(viewer, 0, (50., 50.)));
        finish_placement(viewer);
    }

    let state = viewer.state.borrow();
    let document = state
        .session
        .as_ref()
        .and_then(|session| session.document_model.as_ref())
        .expect("a model");
    let rects: Vec<_> = document
        .annotations
        .iter()
        .map(|annotation| format!("{:?}", annotation.kind))
        .collect();
    assert_eq!(rects.len(), 2);
    assert_eq!(rects[0], rects[1]);
    assert_eq!(state.active_tool, Some(Tool::Shape));
}

#[gtk::test]
fn gtk_ui_keep_tool_escape_and_the_active_button_still_disarm() {
    let built = Built::new();
    let viewer = built.viewer();
    open_document(viewer);
    viewer.annotation_buttons.keep_tool.set_active(true);
    let escape = viewer
        .window()
        .and_then(|window| window.lookup_action(crate::app::escape::ACTION))
        .and_then(|action| action.downcast::<gtk::gio::SimpleAction>().ok())
        .expect("build_ui installs win.escape");

    let button = tool_button(viewer, Tool::Ink);
    button.set_active(true);
    draw(viewer, 0.);
    assert_eq!(armed(viewer), Some(Tool::Ink));
    pump();
    assert!(escape.is_enabled());
    escape.activate(None);
    assert_eq!(armed(viewer), None);
    assert!(!button.is_active());

    button.set_active(true);
    draw(viewer, 200.);
    assert_eq!(armed(viewer), Some(Tool::Ink));
    // A click on the lit button is a toggle back off.
    button.emit_clicked();
    assert_eq!(armed(viewer), None);
    assert!(!button.is_active());
    // Neither way out turns the preference itself off.
    assert!(viewer.annotation_buttons.keep_tool.is_active());
}

#[gtk::test]
fn gtk_ui_switching_tools_keeps_the_toggle_on() {
    let built = Built::new();
    let viewer = built.viewer();
    open_document(viewer);
    viewer.annotation_buttons.keep_tool.set_active(true);

    tool_button(viewer, Tool::Ink).set_active(true);
    draw(viewer, 0.);
    tool_button(viewer, Tool::Shape).set_active(true);

    assert!(viewer.annotation_buttons.keep_tool.is_active());
    assert!(!tool_button(viewer, Tool::Ink).is_active());
    draw(viewer, 200.);
    assert_eq!(armed(viewer), Some(Tool::Shape));
    assert_eq!(annotation_count(viewer), 2);
}

#[gtk::test]
fn gtk_ui_turning_keep_tool_off_restores_one_shot_placement() {
    let built = Built::new();
    let viewer = built.viewer();
    open_document(viewer);
    let keep = &viewer.annotation_buttons.keep_tool;
    keep.set_active(true);
    tool_button(viewer, Tool::Shape).set_active(true);
    draw(viewer, 0.);
    assert_eq!(armed(viewer), Some(Tool::Shape));

    keep.set_active(false);
    assert_eq!(
        armed(viewer),
        Some(Tool::Shape),
        "the armed tool is left alone"
    );
    draw(viewer, 200.);
    assert_eq!(armed(viewer), None);
    assert_eq!(annotation_count(viewer), 2);
}

#[gtk::test]
fn gtk_ui_keep_tool_note_and_text_box_stay_armed_after_add_and_cancel() {
    for tool in [Tool::TextNote, Tool::FreeText] {
        let built = Built::new();
        let viewer = built.viewer();
        open_document(viewer);
        viewer.annotation_buttons.keep_tool.set_active(true);
        tool_button(viewer, tool).set_active(true);

        // Cancel: nothing recorded, the tool still armed.
        draw(viewer, 0.);
        {
            let prompt = Prompt::opened(viewer);
            assert_eq!(armed(viewer), Some(tool), "{tool:?} armed under the prompt");
            prompt.button("annotate-dialog-cancel").emit_clicked();
            pump();
        }
        assert_eq!(annotation_count(viewer), 0);
        assert_eq!(armed(viewer), Some(tool), "{tool:?} armed after cancel");
        assert!(tool_button(viewer, tool).is_active());

        // Add: one annotation, the tool still armed for the next one.
        draw(viewer, 200.);
        {
            let prompt = Prompt::opened(viewer);
            prompt.type_text("Hello");
            prompt.button("annotate-dialog-add").emit_clicked();
            pump();
        }
        assert_eq!(annotation_count(viewer), 1);
        assert_eq!(armed(viewer), Some(tool), "{tool:?} armed after add");
        assert!(tool_button(viewer, tool).is_active());
    }
}

#[gtk::test]
fn gtk_ui_without_keep_tool_a_note_prompt_disarms_first() {
    let built = Built::new();
    let viewer = built.viewer();
    open_document(viewer);
    tool_button(viewer, Tool::TextNote).set_active(true);

    draw(viewer, 0.);
    let prompt = Prompt::opened(viewer);
    assert_eq!(armed(viewer), None);
    prompt.button("annotate-dialog-cancel").emit_clicked();
}

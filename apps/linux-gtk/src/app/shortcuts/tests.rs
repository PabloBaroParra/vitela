//! Tests over every shortcut constant.

use super::*;
use crate::app::i18n::tr;

const ALL: [Shortcut; 15] = [
    OPEN,
    SAVE,
    SAVE_AS,
    PRINT,
    FIND,
    NEW,
    UNDO,
    REDO,
    CUT,
    COPY,
    PASTE,
    COMMAND_PALETTE,
    BOLD,
    ITALIC,
    UNDERLINE,
];

#[test]
fn every_action_and_accelerator_is_used_once() {
    for (index, shortcut) in ALL.iter().enumerate() {
        for other in &ALL[index + 1..] {
            assert_ne!(shortcut.action, other.action);
            assert_ne!(shortcut.accel, other.accel);
        }
    }
}

/// Every tooltip that names a key: the words from the catalog, the key
/// from the table, in the one spelling ([`tooltip_for`]). None of the
/// catalog's tooltips types a key of its own.
#[gtk::test]
fn gtk_ui_every_tooltip_that_names_a_key_reads_it_from_the_table() {
    use crate::app::test_support::find_button;

    let built = crate::app::ui_tests::built_ui();
    let viewer = &built.viewer;
    let tooltip_of = |widget: &gtk::Widget| widget.tooltip_text().map(String::from);
    let find_button_widget = viewer
        .search_entry
        .ancestor(gtk::MenuButton::static_type())
        .expect("the Find entry sits behind a menu button");
    let home_open = find_button(built.window.upcast_ref(), &tr("home-open-file"))
        .expect("Home has an Open PDF… button");
    let quick = &viewer.content_quick_actions;
    let window: &gtk::Widget = built.window.upcast_ref();
    // The toolbar's Open shows a short label, and its Save as is the
    // arrow beside Save: neither is reachable by its accessible name.
    let toolbar_open = find_widget(window, &|widget| {
        widget.is::<gtk::Button>()
            && find_widget(widget, &|inner| {
                inner
                    .downcast_ref::<gtk::Label>()
                    .is_some_and(|label| label.text() == tr("editor-open-short"))
            })
            .is_some()
    })
    .expect("the toolbar has an Open button");
    let toolbar_save_as = find_widget(window, &|widget| {
        widget.is::<gtk::MenuButton>() && widget.has_css_class("toolbar-save-as")
    })
    .expect("the toolbar has a Save as arrow");
    let cases: Vec<(gtk::Widget, &str, Shortcut, &str)> = vec![
        (toolbar_open, "editor-open", OPEN, "Open PDF… (Ctrl+O)"),
        (
            toolbar_save_as,
            "editor-save-as",
            SAVE_AS,
            "Save as… (Ctrl+Shift+S)",
        ),
        (
            viewer.save_button.clone().upcast(),
            "editor-save",
            SAVE,
            "Save (Ctrl+S)",
        ),
        (
            viewer.print_button.clone().upcast(),
            "editor-print",
            PRINT,
            "Print (Ctrl+P)",
        ),
        (
            find_button_widget,
            "editor-find",
            FIND,
            "Find in document (Ctrl+F)",
        ),
        (
            home_open.upcast(),
            "home-open-file-tooltip",
            OPEN,
            "Open a PDF (Ctrl+O)",
        ),
        (
            viewer.style_toggles.bold.clone().upcast(),
            "edit-style-bold-tooltip",
            BOLD,
            "Make the selected text, or the text being retyped, bold (Ctrl+B)",
        ),
        (
            viewer.style_toggles.italic.clone().upcast(),
            "edit-style-italic-tooltip",
            ITALIC,
            "Make the selected text, or the text being retyped, italic (Ctrl+I)",
        ),
        (
            viewer.style_toggles.underline.clone().upcast(),
            "edit-style-underline-tooltip",
            UNDERLINE,
            "Underline the selected text, or the text being retyped (Ctrl+U)",
        ),
        (
            quick.retype.clone().upcast(),
            "edit-quick-retype-tooltip",
            RETYPE,
            "Retype the selected text in place (F2)",
        ),
        (
            quick.cut.clone().upcast(),
            "edit-quick-cut-tooltip",
            CUT,
            "Cut the selection to the clipboard (Ctrl+X)",
        ),
        (
            quick.copy.clone().upcast(),
            "edit-quick-copy-tooltip",
            COPY,
            "Copy the selection to the clipboard (Ctrl+C)",
        ),
        (
            quick.delete.clone().upcast(),
            "edit-quick-delete-tooltip",
            DELETE,
            "Remove the selection from the page (Delete)",
        ),
    ];
    for (widget, label_key, shortcut, english) in cases {
        assert!(
            !tr(label_key).contains('('),
            "{label_key} types a key of its own: {:?}",
            tr(label_key)
        );
        assert_eq!(
            tooltip_of(&widget).as_deref(),
            Some(tooltip_for(label_key, shortcut).as_str()),
            "{label_key}"
        );
        assert_eq!(tooltip_of(&widget).as_deref(), Some(english), "{label_key}");
    }
    built.window.close();
}

/// The first widget under `root`, `root` included, that `matches`.
fn find_widget(root: &gtk::Widget, matches: &dyn Fn(&gtk::Widget) -> bool) -> Option<gtk::Widget> {
    if matches(root) {
        return Some(root.clone());
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Some(found) = find_widget(&widget, matches) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

#[test]
fn the_detailed_name_is_in_the_window_group() {
    assert_eq!(OPEN.detailed_action(), "win.open");
}

#[gtk::test]
fn gtk_ui_every_accelerator_parses() {
    for shortcut in ALL {
        assert!(
            gtk::accelerator_parse(shortcut.accel).is_some(),
            "{shortcut:?}"
        );
    }
}

//! Deleting the shown comments at once (issue #909) against a real window:
//! the header's button asks with the count, deletes what the search and
//! the filter leave as one undo step, and skips what cannot go.

use gtk::prelude::*;
use pdf_document::{Annotation, AnnotationId, CommentMeta};

use super::{key, note, plain, prompts_over, reply, Window};
use crate::app::comments::column::WIDTH;
use crate::app::i18n::{tr, tr_args};
use crate::app::state::AnnotationAccess;
use crate::app::test_support::{pump, wait_until};

impl Window {
    fn owner(&self) -> gtk::Window {
        self.built.window.clone().upcast()
    }

    /// The visible prompts over the window.
    fn prompts(&self) -> Vec<gtk::Window> {
        let owner = self.owner();
        gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
            .filter(|window| window.is_visible() && window.transient_for().as_ref() == Some(&owner))
            .collect()
    }

    /// Presses the header's delete button and answers what was said.
    fn delete_shown(&self) -> crate::app::feedback::SaidLog {
        let said = self.viewer().said_log();
        let button = &self.column().delete_shown;
        assert!(button.is_sensitive(), "the button is enabled");
        button.emit_clicked();
        pump();
        said
    }

    /// Waits for the confirmation and presses its button reading `label`.
    fn answer(&self, label: &str) {
        assert!(wait_until(|| !self.prompts().is_empty()), "a prompt opened");
        let button = self
            .prompts()
            .iter()
            .flat_map(|dialog| buttons(dialog.upcast_ref()))
            .find(|button| button.label().as_deref() == Some(label))
            .unwrap_or_else(|| panic!("no {label:?} button"));
        button.emit_clicked();
        let owner = self.owner();
        assert!(
            wait_until(|| prompts_over(&owner) == 0),
            "the prompt closed"
        );
        pump();
    }

    /// Every label of the open prompts.
    fn prompt_text(&self) -> Vec<String> {
        self.prompts()
            .iter()
            .flat_map(|dialog| super::labels(dialog.upcast_ref()))
            .collect()
    }

    fn type_query(&self, query: &str) {
        self.column().search.set_text(query);
        pump();
    }

    fn ids(&self) -> Vec<u64> {
        let state = self.viewer().state.borrow();
        let document = state
            .session
            .as_ref()
            .and_then(|s| s.document_model.as_ref());
        document
            .expect("a model")
            .annotations
            .iter()
            .map(|a| a.id.0)
            .collect()
    }

    fn set_annotation_access(&self, access: AnnotationAccess) {
        let mut state = self.viewer().state.borrow_mut();
        state.session.as_mut().expect("a session").annotation_access = access;
    }
}

fn buttons(widget: &gtk::Widget) -> Vec<gtk::Button> {
    let mut found = Vec::new();
    if let Some(button) = widget.downcast_ref::<gtk::Button>() {
        found.push(button.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        found.extend(buttons(&current));
        child = current.next_sibling();
    }
    found
}

fn locked(id: u64, top: f64, text: &str) -> Annotation {
    note(
        id,
        0,
        top,
        text,
        CommentMeta {
            locked: true,
            ..CommentMeta::default()
        },
    )
}

/// Three threads, two with replies:
/// 1. "Totals" (+ reply 2);
/// 3. "Typo";
/// 4. "Totals again" (+ reply 5).
fn three() -> Window {
    Window::new(
        1,
        vec![
            plain(1, 0, 100.0, "Totals"),
            reply(2, 0, 1, "Done"),
            plain(3, 0, 300.0, "Typo"),
            plain(4, 0, 500.0, "Totals again"),
            reply(5, 0, 4, "Also done"),
        ],
    )
}

#[gtk::test]
fn gtk_ui_the_button_names_all_or_shown_and_fits_the_column() {
    let window = three();
    let button = &window.column().delete_shown;
    assert!(button.is_visible() && button.is_sensitive());
    assert_eq!(
        button.tooltip_text().as_deref(),
        Some("Delete all comments")
    );
    window.type_query("totals");
    assert_eq!(
        button.tooltip_text().as_deref(),
        Some("Delete shown comments")
    );
    window.type_query("nothing like this");
    assert!(!button.is_sensitive(), "nothing shown to delete");
    window.type_query("");
    assert!(button.is_sensitive());
    assert!(
        button.is_focusable() || button.can_focus(),
        "reachable by Tab"
    );
    let root = &window.column().root;
    assert!(wait_until(|| root.width() > 0), "the column is laid out");
    let width = root.width();
    assert!(width > WIDTH - 4 && width <= WIDTH, "{width}");
}

#[gtk::test]
fn gtk_ui_deleting_the_shown_threads_asks_with_the_count_and_one_undo_restores_them() {
    let window = three();
    window.type_query("totals");

    let said = window.delete_shown();
    let text = window.prompt_text();
    assert!(text.contains(&"Delete 2 comments?".to_string()), "{text:?}");
    assert!(
        text.contains(&"Their replies are deleted too. You can undo this.".to_string()),
        "{text:?}"
    );
    window.answer(&tr("comments-bulk-delete"));

    assert_eq!(window.ids(), [3], "both threads and their replies went");
    assert_eq!(window.undo_depth(), 1, "one undo step");
    assert!(said.borrow().contains(&"2 comments deleted.".to_string()));
    window.type_query("");
    assert_eq!(window.texts(), ["Typo"]);

    window.undo();
    assert_eq!(window.ids(), [1, 2, 3, 4, 5]);
    assert_eq!(window.texts(), ["Totals", "Typo", "Totals again"]);
}

#[gtk::test]
fn gtk_ui_with_nothing_narrowed_every_thread_goes() {
    let window = three();
    window.delete_shown();
    assert!(window
        .prompt_text()
        .contains(&"Delete 3 comments?".to_string()));
    window.answer(&tr("comments-bulk-delete"));
    assert!(window.ids().is_empty());
    assert!(!window.shown(), "the column hides with nothing in it");
}

#[gtk::test]
fn gtk_ui_cancel_deletes_nothing() {
    let window = three();
    window.delete_shown();
    window.answer(&tr("comments-cancel"));
    assert_eq!(window.ids(), [1, 2, 3, 4, 5]);
    assert_eq!(window.undo_depth(), 0);
}

#[gtk::test]
fn gtk_ui_locked_threads_are_skipped_and_said_so() {
    let window = Window::new(
        1,
        vec![
            plain(1, 0, 100.0, "Mine"),
            locked(2, 300.0, "Frozen"),
            locked(3, 500.0, "Also frozen"),
        ],
    );
    let said = window.delete_shown();
    let text = window.prompt_text();
    assert!(text.contains(&"Delete 1 comment?".to_string()), "{text:?}");
    assert!(
        text.iter()
            .any(|line| line.contains("2 comments that cannot be deleted will be kept.")),
        "{text:?}"
    );
    window.answer(&tr("comments-bulk-delete"));

    assert_eq!(window.ids(), [2, 3]);
    assert!(said
        .borrow()
        .contains(&"1 comment deleted. 2 locked comments were not deleted.".to_string()));
}

#[gtk::test]
fn gtk_ui_nothing_deletable_asks_nothing_and_says_why() {
    let window = Window::new(1, vec![locked(1, 100.0, "Frozen")]);
    // A locked thread alone greys the button out; pressed anyway (as a
    // stale header might allow), it refuses without a prompt.
    assert!(!window.column().delete_shown.is_sensitive());
    let said = window.viewer().said_log();
    window.column().delete_shown.emit_clicked();
    pump();
    assert!(window.prompts().is_empty());
    assert!(said.borrow().contains(
        &"None of the shown comments can be deleted. 1 locked comment was not deleted.".to_string()
    ));
    assert_eq!(window.ids(), [1]);
}

#[gtk::test]
fn gtk_ui_where_annotations_cannot_be_edited_it_refuses_before_asking() {
    let window = three();
    window.set_annotation_access(AnnotationAccess::Forbidden);
    let refusal = window
        .viewer()
        .annotation_editing_refusal()
        .expect("refused");
    let said = window.delete_shown();
    assert!(window.prompts().is_empty());
    assert!(said.borrow().contains(&refusal));
    assert_eq!(window.ids(), [1, 2, 3, 4, 5]);
}

#[gtk::test]
fn gtk_ui_a_certified_file_comment_is_kept() {
    let window = Window::new(
        1,
        vec![
            super::from_file(1, 100.0, "Carried"),
            plain(2, 0, 300.0, "Mine"),
        ],
    );
    {
        let mut state = window.viewer().state.borrow_mut();
        let document = state
            .session
            .as_mut()
            .and_then(|session| session.document_model.as_mut())
            .expect("a model");
        let lifted = document
            .annotations
            .get(AnnotationId(1))
            .cloned()
            .expect("there");
        document
            .file_annotations
            .insert(pdf_document::FileAnnotation {
                object: pdf_document::FileObjectId {
                    number: 7,
                    generation: 0,
                },
                subtype: "Text".to_string(),
                lifted,
                date: None,
            });
        document.file_annotations.set_certified_unchangeable(true);
    }
    let said = window.delete_shown();
    window.answer(&tr("comments-bulk-delete"));
    assert_eq!(window.ids(), [1]);
    let expected = format!(
        "{} {}",
        tr_args("comments-bulk-did-delete", &[("count", 1.into())]),
        tr_args("comments-bulk-kept-certified", &[("count", 1.into())]),
    );
    assert!(said.borrow().contains(&expected), "{:?}", said.borrow());
}

#[gtk::test]
fn gtk_ui_the_focused_card_and_selection_go_with_their_thread() {
    let window = three();
    super::super::focus_card(window.viewer(), key(1));
    pump();
    window.delete_shown();
    window.answer(&tr("comments-bulk-delete"));
    assert_eq!(window.focused(), None);
    assert_eq!(window.selected(), None);
}

#[gtk::test]
fn gtk_ui_the_bulk_delete_reads_in_spanish() {
    let _spanish = crate::app::i18n::speak(crate::app::i18n::Language::Spanish);
    let window = three();
    assert_eq!(
        window.column().delete_shown.tooltip_text().as_deref(),
        Some("Eliminar todos los comentarios")
    );
    let said = window.delete_shown();
    assert!(window
        .prompt_text()
        .contains(&"¿Eliminar 3 comentarios?".to_string()));
    window.answer("Eliminar");
    assert!(said
        .borrow()
        .contains(&"3 comentarios eliminados.".to_string()));
}

//! The comments search (issue #905) against a real window: the field over
//! the cards filters them live, view-only, and the steps skip what it hides.

use gtk::prelude::*;
use pdf_document::{Annotation, AnnotationKind, CommentMeta};

use super::{key, note, plain, reply, Window};
use crate::app::test_support::pump;

impl Window {
    fn search(&self, query: &str) {
        self.column().search.set_text(query);
        pump();
    }

    /// The texts of the cards the search leaves on screen, in column order.
    fn shown_texts(&self) -> Vec<String> {
        let state = self.column().state.borrow();
        state
            .cards
            .iter()
            .filter(|card| card.shown)
            .inspect(|card| assert!(card.root.is_visible(), "a shown card is visible"))
            .map(|card| card.model.text.clone())
            .collect()
    }

    fn hidden_cards_invisible(&self) -> bool {
        let state = self.column().state.borrow();
        state
            .cards
            .iter()
            .filter(|card| !card.shown)
            .all(|card| !card.root.is_visible())
    }

    /// Whether the keyboard focus is in the comments search.
    fn search_has_focus(&self) -> bool {
        gtk::prelude::GtkWindowExt::focus(&self.built.window)
            .is_some_and(|focused| super::super::search_contains(self.viewer(), &focused))
    }

    fn edit_revision(&self) -> u64 {
        let state = self.viewer().state.borrow();
        state.session.as_ref().expect("a session").edit_revision
    }
}

fn by(id: u64, page: u32, top: f64, author: &str, text: &str) -> Annotation {
    let meta = CommentMeta {
        author: Some(author.to_string()),
        ..CommentMeta::default()
    };
    note(id, page, top, text, meta)
}

fn reply_by(id: u64, page: u32, parent: u64, author: &str, text: &str) -> Annotation {
    let mut reply = reply(id, page, parent, text);
    if let AnnotationKind::Reply { meta, .. } = &mut reply.kind {
        meta.author = Some(author.to_string());
    }
    reply
}

fn three() -> Window {
    Window::new(
        2,
        vec![
            plain(1, 0, 100.0, "Falta la revisión del índice"),
            plain(2, 0, 500.0, "Totals do not add up"),
            plain(3, 1, 100.0, "Portada: revisar el logo"),
        ],
    )
}

#[gtk::test]
fn gtk_ui_the_search_field_is_labelled_and_empty() {
    let window = three();
    let search = &window.column().search;
    assert!(search.is_visible());
    assert_eq!(
        search.placeholder_text().as_deref(),
        Some("Search comments")
    );
    assert_eq!(
        search.tooltip_text().as_deref(),
        Some("Search comments (Ctrl+F)")
    );
    assert!(!window.column().matches.is_visible());
    assert!(!window.column().empty.is_visible());
    assert_eq!(window.shown_texts().len(), 3);
}

#[gtk::test]
fn gtk_ui_typing_filters_the_cards_case_and_accent_insensitively() {
    let window = three();
    window.search("REVISION");
    assert_eq!(window.shown_texts(), vec!["Falta la revisión del índice"]);
    assert!(window.hidden_cards_invisible());
    assert_eq!(window.column().matches.text(), "1 of 3");
    assert!(window.column().matches.is_visible());
    assert_eq!(
        window.column().title.text(),
        "Comments (3)",
        "the title still counts every thread"
    );

    window.search("revis");
    assert_eq!(
        window.shown_texts(),
        vec!["Falta la revisión del índice", "Portada: revisar el logo"]
    );
    assert_eq!(window.column().matches.text(), "2 of 3");
}

#[gtk::test]
fn gtk_ui_replies_and_authors_are_searched() {
    let window = Window::new(
        1,
        vec![
            by(1, 0, 100.0, "Ana Muñoz", "Check the totals"),
            by(2, 0, 400.0, "Pedro", "Typo here"),
            reply_by(3, 0, 2, "José", "Fixed in the annex"),
        ],
    );
    window.search("munoz");
    assert_eq!(window.shown_texts(), vec!["Check the totals"]);
    window.search("annex");
    assert_eq!(window.shown_texts(), vec!["Typo here"], "a reply's text");
    window.search("jose");
    assert_eq!(window.shown_texts(), vec!["Typo here"], "a reply's author");
    window.search("pedro typo");
    assert_eq!(
        window.shown_texts(),
        vec!["Typo here"],
        "every word, any field"
    );
}

#[gtk::test]
fn gtk_ui_no_match_says_so_and_clearing_brings_every_card_back() {
    let window = three();
    window.search("zzz");
    assert!(window.shown_texts().is_empty());
    assert!(window.column().empty.is_visible());
    assert_eq!(
        window.column().empty.text(),
        "No comments match your search."
    );
    assert_eq!(window.column().matches.text(), "0 of 3");
    assert!(!window.column().next.is_sensitive());
    assert!(!window.column().previous.is_sensitive());
    assert!(window.shown(), "the column stays, with its search");

    window.search("");
    assert_eq!(window.shown_texts().len(), 3);
    assert!(!window.column().empty.is_visible());
    assert!(!window.column().matches.is_visible());
    assert!(window.column().next.is_sensitive());
}

#[gtk::test]
fn gtk_ui_escape_clears_the_query_then_returns_to_the_canvas() {
    let window = three();
    let search = window.column().search.clone();
    search.grab_focus();
    window.search("totals");
    assert_eq!(window.shown_texts().len(), 1);

    search.emit_by_name::<()>("stop-search", &[]);
    pump();
    assert_eq!(search.text(), "");
    assert_eq!(window.shown_texts().len(), 3);
    assert!(window.search_has_focus(), "the first Escape only clears");

    search.emit_by_name::<()>("stop-search", &[]);
    pump();
    assert!(!window.search_has_focus());
    let focus = gtk::prelude::GtkWindowExt::focus(&window.built.window);
    assert_eq!(
        focus.as_ref(),
        Some(window.viewer().scroll.upcast_ref::<gtk::Widget>()),
        "the second gives the focus back to the canvas"
    );
}

/// While the field has the cursor the text-editing keys are the query's,
/// and the window's Escape action stands down even with a tool armed, as it
/// does for the page field: the key is the field's.
#[gtk::test]
fn gtk_ui_the_search_keeps_escape_and_the_text_editing_keys() {
    use crate::app::shortcuts::{COPY, CUT, PASTE, REDO, UNDO};
    let window = three();
    let app = window.built.window.application().expect("an application");
    let bound = || {
        [UNDO, REDO, CUT, COPY, PASTE]
            .map(|s| !app.accels_for_action(&s.detailed_action()).is_empty())
    };
    let escape = window
        .built
        .window
        .lookup_action(crate::app::escape::ACTION)
        .expect("win.escape");
    assert_eq!(bound(), [true; 5]);
    let ink = window
        .viewer()
        .annotation_buttons
        .create
        .iter()
        .find(|(tool, _)| *tool == crate::app::state::Tool::Ink)
        .map(|(_, button)| button.clone())
        .expect("an ink button");
    ink.set_active(true);
    pump();
    assert!(escape.is_enabled(), "the tool is Escape's");

    window.column().search.grab_focus();
    pump();
    assert!(window.search_has_focus());
    assert_eq!(bound(), [false; 5], "the query has the cursor");
    assert!(!escape.is_enabled(), "the key must reach the field");
    ink.set_active(false);
}

#[gtk::test]
fn gtk_ui_steps_skip_the_cards_the_search_hides() {
    let window = three();
    window.search("revis");
    window.activate("next-comment");
    assert_eq!(window.focused(), Some(key(1)));
    assert_eq!(window.column().position.text(), "Comment 1 of 2");
    window.activate("next-comment");
    assert_eq!(window.focused(), Some(key(3)), "card 2 is skipped");
    assert_eq!(window.column().position.text(), "Comment 2 of 2");
    window.activate("next-comment");
    assert_eq!(window.focused(), Some(key(1)), "wraps over the hidden card");
    window.column().previous.emit_clicked();
    pump();
    assert_eq!(window.focused(), Some(key(3)));
}

#[gtk::test]
fn gtk_ui_a_hidden_focused_card_shows_no_position() {
    let window = three();
    super::super::focus_card(window.viewer(), key(2));
    pump();
    assert_eq!(window.column().position.text(), "Comment 2 of 3");
    window.search("revis");
    assert!(!window.column().position.is_visible());
    window.activate("next-comment");
    assert!(
        matches!(window.focused(), Some(k) if k == key(1) || k == key(3)),
        "the step goes to a shown card"
    );
}

#[gtk::test]
fn gtk_ui_hovering_a_hidden_cards_anchor_raises_nothing() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A"), plain(2, 0, 500.0, "B")]);
    window.search("b");
    // Inside `rect_at(100.0)`: card 1's anchor, hidden.
    super::super::hover_anchor_at(window.viewer(), 0, Some((410.0, 730.0)));
    pump();
    assert_eq!(window.column().state.borrow().hovered, None);
}

#[gtk::test]
fn gtk_ui_searching_changes_nothing_in_the_document() {
    let window = three();
    let revision = window.edit_revision();
    window.search("totals");
    window.search("");
    assert_eq!(window.edit_revision(), revision);
    assert_eq!(window.undo_depth(), 0);
}

/// A card rebuilt while a query is typed — here, resolved — is searched by
/// what it says now, and stays hidden when it still does not match.
#[gtk::test]
fn gtk_ui_a_rebuilt_card_keeps_the_filter() {
    let window = three();
    window.search("revis");
    window.click(key(2), |card| card.resolve.clone());
    assert!(window.with_card(key(2), |card| card.model.resolved));
    assert_eq!(
        window.shown_texts(),
        vec!["Falta la revisión del índice", "Portada: revisar el logo"]
    );
    assert!(window.hidden_cards_invisible());
}

#[gtk::test]
fn gtk_ui_ctrl_f_in_the_column_focuses_the_comments_search() {
    let window = three();
    window.search("totals");
    window.with_card(key(2), |card| card.resolve.grab_focus());
    pump();
    window.activate("find");
    assert!(window.search_has_focus(), "the column's Ctrl+F");
    assert_eq!(
        window.column().search.selection_bounds(),
        Some((0, 6)),
        "the query is selected, ready to retype"
    );
}

#[gtk::test]
fn gtk_ui_ctrl_f_elsewhere_is_the_document_find() {
    let window = three();
    window.viewer().scroll.grab_focus();
    pump();
    window.activate("find");
    assert!(!window.search_has_focus());
}

#[gtk::test]
fn gtk_ui_the_search_reads_in_spanish() {
    let _spanish = crate::app::i18n::speak(crate::app::i18n::Language::Spanish);
    let window = three();
    let search = &window.column().search;
    assert_eq!(
        search.placeholder_text().as_deref(),
        Some("Buscar comentarios")
    );
    window.search("revis");
    assert_eq!(window.column().matches.text(), "2 de 3");
    window.search("zzz");
    assert_eq!(
        window.column().empty.text(),
        "Ningún comentario coincide con la búsqueda."
    );
}

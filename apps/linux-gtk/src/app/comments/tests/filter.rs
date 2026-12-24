//! The comments filter (issue #907) against a real window: the button
//! beside the search opens a popover of the authors, pages, colours and
//! types the column holds; picking values hides the cards that do not
//! match, view-only, through the search's hiding.

use gtk::prelude::*;
use pdf_document::{Annotation, AnnotationId, AnnotationKind, Color, CommentMeta, PageId};

use super::{key, note, rect_at, reply, Window};
use crate::app::comments::column::WIDTH;
use crate::app::test_support::{pump, wait_until};

const YELLOW: Color = Color {
    r: 255,
    g: 230,
    b: 0,
};
const RED: Color = Color {
    r: 230,
    g: 30,
    b: 30,
};

impl Window {
    /// Opens the filter popover, as a click on the button would.
    fn open_filter(&self) {
        self.column().filter.popup();
        pump();
        assert!(self.column().filter_popover.is_visible());
    }

    /// Every option of the open popover — check buttons by their name,
    /// swatches by theirs — in order.
    fn filter_options(&self) -> Vec<(String, bool)> {
        fn walk(widget: &gtk::Widget, found: &mut Vec<(String, bool)>) {
            if let Some(check) = widget.downcast_ref::<gtk::CheckButton>() {
                let name = check.tooltip_text().expect("a named option").to_string();
                found.push((name, check.is_active()));
                return;
            }
            if let Some(swatch) = widget.downcast_ref::<gtk::ToggleButton>() {
                let name = swatch.tooltip_text().expect("a named swatch").to_string();
                found.push((name, swatch.is_active()));
                return;
            }
            let mut child = widget.first_child();
            while let Some(current) = child {
                walk(&current, found);
                child = current.next_sibling();
            }
        }
        let mut found = Vec::new();
        walk(self.column().filter_list.upcast_ref(), &mut found);
        found
    }

    /// The section headings of the open popover, in order.
    fn filter_headings(&self) -> Vec<String> {
        let mut found = Vec::new();
        let mut child = self.column().filter_list.first_child();
        while let Some(current) = child {
            if let Some(label) = current.downcast_ref::<gtk::Label>() {
                found.push(label.text().to_string());
            }
            child = current.next_sibling();
        }
        found
    }

    /// Toggles the option named `name` in the open popover.
    fn pick(&self, name: &str) {
        fn find(widget: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
            if widget.tooltip_text().as_deref() == Some(name)
                && (widget.is::<gtk::CheckButton>() || widget.is::<gtk::ToggleButton>())
            {
                return Some(widget.clone());
            }
            let mut child = widget.first_child();
            while let Some(current) = child {
                if let Some(found) = find(&current, name) {
                    return Some(found);
                }
                child = current.next_sibling();
            }
            None
        }
        let option = find(self.column().filter_list.upcast_ref(), name)
            .unwrap_or_else(|| panic!("an option named {name}"));
        if let Some(check) = option.downcast_ref::<gtk::CheckButton>() {
            check.set_active(!check.is_active());
        } else {
            let swatch = option
                .downcast_ref::<gtk::ToggleButton>()
                .expect("a swatch");
            swatch.set_active(!swatch.is_active());
        }
        pump();
    }

    fn kept_texts(&self) -> Vec<String> {
        let state = self.column().state.borrow();
        state
            .cards
            .iter()
            .filter(|card| card.shown)
            .inspect(|card| assert!(card.root.is_visible(), "a shown card is visible"))
            .map(|card| card.model.text.clone())
            .collect()
    }

    fn filter_label(&self) -> String {
        self.column().filter.label().expect("a label").to_string()
    }

    fn filter_active(&self) -> bool {
        self.column().filter.has_css_class("comments-filter-active")
    }

    fn revision(&self) -> u64 {
        let state = self.viewer().state.borrow();
        state.session.as_ref().expect("a session").edit_revision
    }
}

fn meta(author: Option<&str>) -> CommentMeta {
    CommentMeta {
        author: author.map(str::to_string),
        ..CommentMeta::default()
    }
}

fn by(id: u64, page: u32, top: f64, author: &str, text: &str) -> Annotation {
    note(id, page, top, text, meta(Some(author)))
}

/// A highlight carrying a comment: a thread root with a colour.
fn highlight(id: u64, page: u32, top: f64, color: Color, author: &str, text: &str) -> Annotation {
    pdf_annotate::highlight_comment(
        AnnotationId(id),
        PageId(page),
        rect_at(top),
        color,
        text,
        meta(Some(author)),
    )
}

fn reply_by(id: u64, page: u32, parent: u64, author: &str, text: &str) -> Annotation {
    let mut reply = reply(id, page, parent, text);
    if let AnnotationKind::Reply { meta, .. } = &mut reply.kind {
        meta.author = Some(author.to_string());
    }
    reply
}

/// Four threads on two pages:
/// 1. page 1, Ana's note;
/// 2. page 1, Bea's yellow highlight, answered by José;
/// 3. page 2, Ana's red highlight;
/// 4. page 2, an anonymous note.
fn review() -> Window {
    Window::new(
        2,
        vec![
            by(1, 0, 100.0, "Ana", "Check the totals"),
            highlight(2, 0, 500.0, YELLOW, "Bea", "Source?"),
            reply_by(5, 0, 2, "José", "Annex B"),
            highlight(3, 1, 100.0, RED, "Ana", "Typo in the logo"),
            note(4, 1, 500.0, "Unsigned remark", CommentMeta::default()),
        ],
    )
}

#[gtk::test]
fn gtk_ui_the_filter_button_is_labelled_and_inactive() {
    let window = review();
    let filter = &window.column().filter;
    assert!(filter.is_visible());
    assert_eq!(window.filter_label(), "Filter");
    assert_eq!(
        filter.tooltip_text().as_deref(),
        Some("Filter comments by author, page, color and type")
    );
    assert!(!window.filter_active());
    assert!(!window.column().clear_filters.is_visible());
    assert!(!window.column().matches.is_visible());
}

#[gtk::test]
fn gtk_ui_the_popover_offers_the_values_the_column_holds() {
    let window = review();
    window.open_filter();
    assert_eq!(
        window.filter_headings(),
        vec!["Author", "Page", "Color", "Type"]
    );
    let names: Vec<String> = window
        .filter_options()
        .into_iter()
        .map(|(name, on)| {
            assert!(!on, "nothing is picked yet");
            name
        })
        .collect();
    assert_eq!(
        names,
        vec![
            "Ana",
            "Bea",
            "José",
            "No author",
            "Page 1",
            "Page 2",
            "Color #E61E1E",
            "Color #FFE600",
            "Note",
            "Highlight",
        ]
    );
}

#[gtk::test]
fn gtk_ui_a_facet_without_values_gets_no_section() {
    let window = Window::new(1, vec![by(1, 0, 100.0, "Ana", "Plain note")]);
    window.open_filter();
    assert_eq!(window.filter_headings(), vec!["Author", "Page", "Type"]);
}

#[gtk::test]
fn gtk_ui_picking_an_author_hides_the_other_threads() {
    let window = review();
    window.open_filter();
    window.pick("Ana");
    assert_eq!(
        window.kept_texts(),
        vec!["Check the totals", "Typo in the logo"]
    );
    assert_eq!(window.column().matches.text(), "2 of 4");
    assert_eq!(window.filter_label(), "Filter (1)");
    assert!(window.filter_active());
    assert!(window.column().clear_filters.is_visible());
    assert_eq!(
        window.column().title.text(),
        "Comments (4)",
        "the title still counts every thread"
    );

    window.pick("José");
    assert_eq!(
        window.kept_texts(),
        vec!["Check the totals", "Source?", "Typo in the logo"],
        "OR within a facet; a reply's author counts"
    );
    assert_eq!(window.filter_label(), "Filter (2)");
}

#[gtk::test]
fn gtk_ui_facets_combine_with_each_other_and_with_the_search() {
    let window = review();
    window.open_filter();
    window.pick("Ana");
    window.pick("Highlight");
    assert_eq!(
        window.kept_texts(),
        vec!["Typo in the logo"],
        "AND across facets"
    );
    window.pick("Highlight");
    window.pick("Page 1");
    assert_eq!(window.kept_texts(), vec!["Check the totals"]);
    window.pick("Page 1");

    window.column().search.set_text("typo");
    pump();
    assert_eq!(
        window.kept_texts(),
        vec!["Typo in the logo"],
        "the search and the filter must both keep a card"
    );
    assert_eq!(window.column().matches.text(), "1 of 4");
}

#[gtk::test]
fn gtk_ui_a_colour_swatch_keeps_its_colour_and_no_note() {
    let window = review();
    window.open_filter();
    window.pick("Color #FFE600");
    assert_eq!(window.kept_texts(), vec!["Source?"]);
    window.pick("Color #E61E1E");
    assert_eq!(window.kept_texts(), vec!["Source?", "Typo in the logo"]);
    assert!(window
        .filter_options()
        .contains(&("Color #FFE600".to_string(), true)));
}

#[gtk::test]
fn gtk_ui_no_author_picks_the_anonymous_thread() {
    let window = review();
    window.open_filter();
    window.pick("No author");
    assert_eq!(window.kept_texts(), vec!["Unsigned remark"]);
}

#[gtk::test]
fn gtk_ui_nothing_left_says_so_and_clear_filters_brings_every_card_back() {
    let window = review();
    window.open_filter();
    window.pick("Bea");
    window.pick("Page 2");
    assert!(window.kept_texts().is_empty());
    assert!(window.column().empty.is_visible());
    assert_eq!(
        window.column().empty.text(),
        "No comments match the filters."
    );
    assert_eq!(window.column().matches.text(), "0 of 4");
    assert!(!window.column().next.is_sensitive());
    window.column().filter_popover.popdown();
    pump();

    window.column().clear_filters.emit_clicked();
    pump();
    assert_eq!(window.kept_texts().len(), 4);
    assert!(!window.column().empty.is_visible());
    assert!(!window.column().matches.is_visible());
    assert!(!window.column().clear_filters.is_visible());
    assert_eq!(window.filter_label(), "Filter");
    assert!(!window.filter_active());
    let focus = gtk::prelude::GtkWindowExt::focus(&window.built.window);
    assert!(
        focus.is_some_and(|focus| focus.is_ancestor(&window.column().filter)
            || focus == *window.column().filter.upcast_ref::<gtk::Widget>()),
        "the focus goes to the filter button, not wherever GTK falls back to"
    );

    window.open_filter();
    assert!(
        window.filter_options().iter().all(|(_, on)| !on),
        "the popover reopens with nothing picked"
    );
}

#[gtk::test]
fn gtk_ui_the_popovers_clear_unpicks_every_option() {
    let window = review();
    window.open_filter();
    let clear = window.column().filter_popover_clear.clone();
    assert!(!clear.is_sensitive());
    window.pick("Ana");
    window.pick("Note");
    assert!(clear.is_sensitive());
    clear.emit_clicked();
    pump();
    assert_eq!(window.kept_texts().len(), 4);
    assert!(window.filter_options().iter().all(|(_, on)| !on));
    assert!(!clear.is_sensitive());
}

#[gtk::test]
fn gtk_ui_steps_skip_the_cards_the_filter_hides() {
    let window = review();
    window.open_filter();
    window.pick("Ana");
    window.column().filter_popover.popdown();
    pump();
    window.activate("next-comment");
    assert_eq!(window.focused(), Some(key(1)));
    assert_eq!(window.column().position.text(), "Comment 1 of 2");
    window.activate("next-comment");
    assert_eq!(window.focused(), Some(key(3)), "card 2 is skipped");
    window.activate("next-comment");
    assert_eq!(window.focused(), Some(key(1)), "wraps over hidden cards");
}

#[gtk::test]
fn gtk_ui_hovering_a_filtered_cards_anchor_raises_nothing() {
    let window = review();
    window.open_filter();
    window.pick("Page 2");
    // Inside `rect_at(100.0)` on page 1: card 1's anchor, hidden.
    super::super::hover_anchor_at(window.viewer(), 0, Some((410.0, 730.0)));
    pump();
    assert_eq!(window.column().state.borrow().hovered, None);
}

#[gtk::test]
fn gtk_ui_filtering_changes_nothing_in_the_document() {
    let window = review();
    let revision = window.revision();
    window.open_filter();
    window.pick("Ana");
    window.pick("Color #FFE600");
    window.column().filter_popover_clear.emit_clicked();
    pump();
    assert_eq!(window.revision(), revision);
    assert_eq!(window.undo_depth(), 0);
}

/// Deleting the only thread by Bea drops "Bea" from the filter instead of
/// leaving a filter nothing can match; the popover, open, follows.
#[gtk::test]
fn gtk_ui_a_value_that_no_longer_exists_drops_out() {
    let window = review();
    window.open_filter();
    window.pick("Bea");
    window.pick("Ana");
    assert_eq!(window.kept_texts().len(), 3);

    window.click(key(2), |card| card.delete.clone());

    assert_eq!(
        window.kept_texts(),
        vec!["Check the totals", "Typo in the logo"]
    );
    assert_eq!(window.filter_label(), "Filter (1)", "Bea dropped out");
    let names: Vec<String> = window
        .filter_options()
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert!(!names.contains(&"Bea".to_string()));
    assert!(!names.contains(&"José".to_string()));
    assert!(window.filter_options().contains(&("Ana".to_string(), true)));
}

#[gtk::test]
fn gtk_ui_the_column_keeps_its_width_with_a_filter_active() {
    let window = Window::new(
        1,
        vec![
            by(1, 0, 100.0, "Ana", "A"),
            by(
                2,
                0,
                400.0,
                "Maximiliano Fernández de la Peña y Rodríguez-Montenegro",
                "B",
            ),
        ],
    );
    window.open_filter();
    for name in ["Ana", "Page 1", "Note"] {
        window.pick(name);
    }
    window
        .column()
        .search
        .set_text("a long query that does not fit");
    pump();
    assert_eq!(window.filter_label(), "Filter (3)");
    // `width()` is the content box: the column's 1px left border is not in it.
    let root = &window.column().root;
    assert!(wait_until(|| root.width() > 0), "the column is laid out");
    let width = root.width();
    assert!(width > WIDTH - 4 && width <= WIDTH, "{width}");
    let filter = &window.column().filter;
    assert!(filter.width() > 0 && filter.width() < WIDTH / 2);
}

#[gtk::test]
fn gtk_ui_the_filter_reads_in_spanish() {
    let _spanish = crate::app::i18n::speak(crate::app::i18n::Language::Spanish);
    let window = review();
    assert_eq!(window.filter_label(), "Filtrar");
    window.open_filter();
    assert_eq!(
        window.filter_headings(),
        vec!["Autor", "Página", "Color", "Tipo"]
    );
    window.pick("Sin autor");
    window.pick("Nota");
    assert_eq!(window.filter_label(), "Filtrar (2)");
    assert_eq!(
        window.column().clear_filters.label().as_deref(),
        Some("Quitar filtros")
    );
    window.pick("Sin autor");
    window.pick("Nota");
    window.pick("Resaltado");
    window.pick("Página 2");
    window.pick("Color #FFE600");
    assert_eq!(
        window.column().empty.text(),
        "Ningún comentario coincide con los filtros."
    );
}

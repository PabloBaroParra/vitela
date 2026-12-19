//! The page headings (issue #914) against a real window: one heading over
//! each page's shown cards, counting them, that scrolls the canvas to its
//! page and leaves every card beside its anchor.

use gtk::prelude::*;

use super::{key, plain, settled, top_in_area, Window};
use crate::app::comments::column::WIDTH;
use crate::app::comments::filter::Facet;
use crate::app::i18n::{speak, Language};
use crate::app::test_support::{pump, wait_until};

impl Window {
    /// Each heading's page (an index) and text, in column order.
    fn headings(&self) -> Vec<(usize, String)> {
        self.column()
            .headings
            .borrow()
            .iter()
            .map(|heading| {
                let label = heading
                    .button
                    .child()
                    .and_downcast::<gtk::Label>()
                    .expect("a labelled heading");
                (heading.page, label.text().to_string())
            })
            .collect()
    }

    fn heading_button(&self, page: usize) -> gtk::Button {
        self.column()
            .headings
            .borrow()
            .iter()
            .find(|heading| heading.page == page)
            .map(|heading| heading.button.clone())
            .expect("a heading for the page")
    }

    fn search_for(&self, text: &str) {
        self.column().search.set_text(text);
        pump();
    }

    fn page_top(&self, page: usize) -> f64 {
        let state = self.viewer().state.borrow();
        super::super::refresh::page_top(state.session.as_ref().expect("a session"), page)
            .expect("the page is on the canvas")
    }
}

/// Two comments on the first page, one on the third, one on the fourth.
fn review() -> Window {
    Window::new(
        4,
        vec![
            plain(1, 0, 100.0, "Alpha"),
            plain(2, 0, 400.0, "Beta"),
            plain(3, 2, 300.0, "Gamma"),
            plain(4, 3, 200.0, "Alpha again"),
        ],
    )
}

#[gtk::test]
fn gtk_ui_each_page_with_comments_gets_a_heading_counting_them() {
    let window = review();
    assert_eq!(
        window.headings(),
        vec![
            (0, "Page 1 · 2 comments".to_string()),
            (2, "Page 3 · 1 comment".to_string()),
            (3, "Page 4 · 1 comment".to_string()),
        ]
    );
    let heading = window.heading_button(2);
    assert_eq!(heading.tooltip_text().as_deref(), Some("Go to page 3"));
    assert!(heading.is_focusable(), "Tab reaches it");
    // Read before its page's first card, whatever order the cards came in.
    let state = window.column().state.borrow();
    assert_eq!(
        heading.next_sibling().as_ref(),
        Some(state.cards[2].root.upcast_ref::<gtk::Widget>())
    );
}

#[gtk::test]
fn gtk_ui_headings_follow_the_search_and_the_filter() {
    let window = review();
    window.search_for("alpha");
    assert_eq!(
        window.headings(),
        vec![
            (0, "Page 1 · 1 comment".to_string()),
            (3, "Page 4 · 1 comment".to_string()),
        ],
        "counts are the shown cards; a page with none has no heading"
    );
    window.search_for("nothing matches this");
    assert!(window.headings().is_empty());
    window.search_for("");
    assert_eq!(window.headings().len(), 3);
    let first_heading = window.heading_button(0);

    super::super::set_facet(window.viewer(), Facet::Page(2), true);
    pump();
    assert_eq!(
        window.headings(),
        vec![(2, "Page 3 · 1 comment".to_string())]
    );
    assert!(
        first_heading.parent().is_none(),
        "a dropped heading leaves the column"
    );
}

#[gtk::test]
fn gtk_ui_a_heading_leaves_its_card_at_its_anchor() {
    let window = review();
    let column = window.column();
    let viewer = window.viewer();
    assert!(wait_until(
        || column.area.height() > 0 && viewer.scroll.height() > 0
    ));
    assert!(settled(viewer));
    let placed = || {
        let anchors = super::super::refresh::anchors(viewer);
        let state = column.state.borrow();
        let origin = viewer
            .scroll
            .compute_point(&column.area, &gtk::graphene::Point::new(0.0, 0.0))
            .map_or(0.0, |point| f64::from(point.y()));
        let card_y = top_in_area(column, &state.cards[0].root);
        let expected = anchors[0] - viewer.scroll.vadjustment().value() + origin;
        (card_y, expected)
    };
    let aligned = wait_until(|| {
        let (actual, expected) = placed();
        (actual - expected).abs() < 0.5
    });
    assert!(aligned, "{:?}", placed());
    let heading = window.heading_button(0);
    assert!(wait_until(|| heading.height() > 0));
    let state = column.state.borrow();
    let heading_bounds = heading
        .compute_bounds(&column.area)
        .expect("the heading is in the area");
    let card_y = top_in_area(column, &state.cards[0].root);
    assert!(
        f64::from(heading_bounds.y() + heading_bounds.height()) <= card_y,
        "the heading sits above its card: {heading_bounds:?} vs {card_y}"
    );
}

#[gtk::test]
fn gtk_ui_pressing_a_heading_scrolls_the_canvas_to_its_page() {
    let window = review();
    let viewer = window.viewer();
    assert!(wait_until(|| viewer.scroll.height() > 0));
    assert!(settled(viewer));
    let heading = window.heading_button(2);
    let heading_top = window
        .column()
        .headings
        .borrow()
        .iter()
        .find(|heading| heading.page == 2)
        .map(|heading| heading.top.get())
        .expect("a heading");
    let expected = heading_top.min(window.page_top(2));
    heading.emit_clicked();
    pump();
    let value = viewer.scroll.vadjustment().value();
    assert!((value - expected).abs() < 0.5, "{value} vs {expected}");
    assert!(value <= window.page_top(2), "the page's top is on screen");
    assert_eq!(window.focused(), None, "no card is focused");
    assert_eq!(window.selected(), None, "nothing is selected");
    // The heading is on screen with the page.
    let column = window.column();
    let on_screen = wait_until(|| {
        let visible = f64::from(column.sensor.height());
        heading.is_child_visible()
            && heading.compute_bounds(&column.area).is_some_and(|bounds| {
                bounds.y() >= -0.5 && f64::from(bounds.y() + bounds.height()) <= visible
            })
    });
    assert!(on_screen, "{:?}", heading.compute_bounds(&column.area));
}

#[gtk::test]
fn gtk_ui_the_steps_go_through_cards_only() {
    let window = review();
    let heading = window.heading_button(0);
    assert!(wait_until(|| heading.height() > 0));
    heading.grab_focus();
    window.activate("next-comment");
    assert_eq!(window.focused(), Some(key(1)));
    assert_eq!(window.column().position.text(), "Comment 1 of 4");
    for _ in 0..3 {
        window.activate("next-comment");
    }
    assert_eq!(window.focused(), Some(key(4)));
    assert_eq!(window.column().position.text(), "Comment 4 of 4");
}

#[gtk::test]
fn gtk_ui_headings_fit_the_column() {
    let window = Window::new(
        12,
        vec![
            plain(1, 11, 100.0, "One"),
            plain(2, 11, 200.0, "Two"),
            plain(3, 11, 300.0, "Three"),
        ],
    );
    let heading = window.heading_button(11);
    assert!(wait_until(
        || window.column().root.width() > 0 && heading.width() > 0
    ));
    let width = window.column().root.width();
    assert!(width > WIDTH - 4 && width <= WIDTH, "{width}");
    assert!(
        heading.width() <= super::super::card::WIDTH,
        "{}",
        heading.width()
    );
}

#[gtk::test]
fn gtk_ui_headings_read_in_spanish() {
    let _spanish = speak(Language::Spanish);
    let window = review();
    assert_eq!(
        window.headings()[..2],
        [
            (0, "Página 1 · 2 comentarios".to_string()),
            (2, "Página 3 · 1 comentario".to_string()),
        ]
    );
    let heading = window.heading_button(2);
    assert_eq!(heading.tooltip_text().as_deref(), Some("Ir a la página 3"));
}

//! The comments column against a real window over a model-only session:
//! notes made in this session are threads the core lists without a file.

use gtk::prelude::*;
use gtk::{Overlay, Picture};
use pdf_document::{
    Annotation, AnnotationId, AnnotationKind, CommentMeta, Document, Orientation, Page, PageId,
    PageSize, PdfDate, PdfDateOffset, Rect, ReviewStatus, Rotation,
};
use pdf_render::{PageCharacters, TextRect, TextRun};

use super::model::CardKey;
use crate::app::dialog::test_support::{button_labelled, dialog_titled};
use crate::app::i18n::{tr, tr_args};
use crate::app::state::{Selection, Viewer};
use crate::app::test_fixtures::{model_session, page_slot};
use crate::app::test_support::{pump, wait_until};
use crate::app::ui_tests::built_ui;
use crate::app::BuiltUi;

/// How tall the test window asks to be, in pixels.
const WINDOW_HEIGHT: i32 = 900;

/// How tall each page is drawn, in pixels.
const PAGE_HEIGHT: i32 = 842;

struct Window {
    built: BuiltUi,
}

impl Window {
    /// `pages` A4 pages holding `annotations`, drawn 1:1.
    fn new(pages: usize, annotations: Vec<Annotation>) -> Self {
        let built = built_ui();
        built.window.set_default_size(1400, WINDOW_HEIGHT);
        built.viewer.view_stack.set_visible_child_name("editor");
        built.window.present();
        let mut document = Document::with_pages(
            (0..pages)
                .map(|index| {
                    Page::base(
                        PageId(index as u32),
                        index as u32,
                        PageSize::A4,
                        Orientation::Portrait,
                        Rotation::None,
                    )
                })
                .collect(),
        );
        let next = annotations.iter().map(|a| a.id.0 + 1).max().unwrap_or(0);
        for annotation in annotations {
            document.annotations.insert(annotation);
        }
        let mut session = model_session(document);
        session.next_annotation_id = next;
        for index in 0..pages {
            let overlay = Overlay::new();
            overlay.set_child(Some(&Picture::new()));
            overlay.set_size_request(595, PAGE_HEIGHT);
            built.viewer.pages.append(&overlay);
            let layer = crate::app::selection::build_highlight_layer(&built.viewer, index);
            overlay.add_overlay(&layer);
            let mut slot = page_slot(overlay);
            slot.highlights = layer;
            session.pages.push(slot);
            session.page_stack.push(PAGE_HEIGHT);
        }
        built.viewer.state.borrow_mut().session = Some(session);
        crate::app::annotations::update_annotation_controls(&built.viewer);
        pump();
        Self { built }
    }

    fn viewer(&self) -> &Viewer {
        &self.built.viewer
    }

    fn column(&self) -> &super::Column {
        &self.viewer().comments
    }

    fn shown(&self) -> bool {
        self.column().root.is_visible()
    }

    fn texts(&self) -> Vec<String> {
        self.column()
            .state
            .borrow()
            .cards
            .iter()
            .map(|card| card.model.text.clone())
            .collect()
    }

    fn focused(&self) -> Option<CardKey> {
        self.column().state.borrow().focused
    }

    fn selected(&self) -> Option<AnnotationId> {
        self.viewer()
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.selected_annotation)
    }

    /// Every label text under the card for `key`.
    fn card_labels(&self, key: CardKey) -> Vec<String> {
        let state = self.column().state.borrow();
        let card = state
            .cards
            .iter()
            .find(|card| card.model.key == key)
            .expect("a card");
        labels(card.root.upcast_ref())
    }

    fn activate(&self, action: &str) {
        let action = self
            .built
            .window
            .lookup_action(action)
            .expect("the window has the action");
        assert!(action.is_enabled(), "{} is enabled", action.name());
        action.activate(None);
        pump();
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // The session goes first so the close raises no unsaved-changes
        // prompt: a case that ran a command leaves its document dirty, and a
        // prompt nobody answers outlives the case on the shared GTK thread
        // (the recovery cases wait for the "Discard" prompt they raise
        // themselves to go away).
        self.built.viewer.state.borrow_mut().session = None;
        self.built.window.close();
    }
}

fn labels(widget: &gtk::Widget) -> Vec<String> {
    let mut found = Vec::new();
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        found.push(label.text().to_string());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        found.extend(labels(&current));
        child = current.next_sibling();
    }
    found
}

fn rect_at(top: f64) -> Rect {
    Rect {
        x: 400.0,
        y: 842.0 - top - 20.0,
        width: 20.0,
        height: 20.0,
    }
}

/// A session note `top` points below its page's top edge.
fn note(id: u64, page: u32, top: f64, text: &str, meta: CommentMeta) -> Annotation {
    let mut note = pdf_annotate::text_note(AnnotationId(id), PageId(page), rect_at(top), text);
    if let AnnotationKind::TextNote { meta: slot, .. } = &mut note.kind {
        *slot = meta;
    }
    note
}

fn plain(id: u64, page: u32, top: f64, text: &str) -> Annotation {
    note(id, page, top, text, CommentMeta::default())
}

fn reply(id: u64, page: u32, parent: u64, text: &str) -> Annotation {
    Annotation {
        id: AnnotationId(id),
        page: PageId(page),
        kind: AnnotationKind::Reply {
            parent: AnnotationId(parent),
            contents: text.to_string(),
            meta: CommentMeta::default(),
        },
    }
}

fn resolved(id: u64, page: u32, parent: u64) -> Annotation {
    Annotation {
        id: AnnotationId(id),
        page: PageId(page),
        kind: AnnotationKind::ReviewState {
            parent: AnnotationId(parent),
            status: ReviewStatus::Completed,
            meta: CommentMeta::default(),
        },
    }
}

/// Every visible window over `owner`: a prompt still waiting for an answer.
fn prompts_over(owner: &gtk::Window) -> usize {
    gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
        .filter(|window| window.is_visible() && window.transient_for().as_ref() == Some(owner))
        .count()
}

fn key(id: u64) -> CardKey {
    CardKey::Annotation(AnnotationId(id))
}

#[gtk::test]
fn gtk_ui_the_column_is_hidden_without_comments() {
    let window = Window::new(1, Vec::new());
    assert!(!window.shown());
    assert!(!window.column().toggle.is_sensitive());
    assert!(!window.column().toggle.is_active());
}

#[gtk::test]
fn gtk_ui_the_column_shows_itself_for_one_comment() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "Check this")]);
    assert!(window.shown());
    assert!(window.column().toggle.is_active());
    assert_eq!(window.texts(), vec!["Check this"]);
    assert_eq!(window.column().title.text(), "Comments (1)");
}

#[gtk::test]
fn gtk_ui_the_toggle_hides_and_shows_the_column() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "Check this")]);
    window.column().toggle.set_active(false);
    pump();
    assert!(!window.shown());
    // A later refresh — any command — keeps it hidden.
    crate::app::annotations::update_annotation_controls(window.viewer());
    pump();
    assert!(!window.shown());
    assert!(window.column().toggle.is_sensitive());
    window.column().toggle.set_active(true);
    pump();
    assert!(window.shown());
}

#[gtk::test]
fn gtk_ui_cards_are_in_page_order_and_placed_down_the_column() {
    let window = Window::new(
        3,
        vec![
            plain(1, 2, 100.0, "Third page"),
            plain(2, 0, 300.0, "First page"),
            plain(3, 1, 50.0, "Second page"),
        ],
    );
    assert_eq!(
        window.texts(),
        vec!["First page", "Second page", "Third page"]
    );
    // The window fits the pages to its width; each anchor is its page's
    // top on the canvas plus the note's own distance from it, at that zoom.
    let expected: Vec<f64> = {
        let state = window.viewer().state.borrow();
        let session = state.session.as_ref().expect("a session");
        [(0, 300.0), (1, 50.0), (2, 100.0)]
            .into_iter()
            .map(|(page, top)| {
                session.page_stack.top(page) + top * session.pages[page].budget.factor
            })
            .collect()
    };
    let anchors = super::refresh::anchors(window.viewer());
    assert_eq!(anchors.len(), 3);
    for (anchor, expected) in anchors.iter().zip(&expected) {
        assert!(
            (anchor - expected).abs() < 1e-6,
            "{anchors:?} vs {expected:?}"
        );
    }
}

#[gtk::test]
fn gtk_ui_a_card_shows_author_date_replies_and_state() {
    let today = gtk::glib::DateTime::now_local().expect("a clock");
    let written = PdfDate {
        year: today.year() as u16,
        month: today.month() as u8,
        day: today.day_of_month() as u8,
        hour: 0,
        minute: 1,
        second: 0,
        offset: PdfDateOffset::Utc,
    };
    let signed = CommentMeta {
        author: Some("Ana García".into()),
        created: Some(written),
        locked: true,
        ..CommentMeta::default()
    };
    let window = Window::new(
        1,
        vec![
            note(1, 0, 100.0, "Signed", signed),
            plain(2, 0, 400.0, "Anonymous"),
            reply(3, 0, 2, "First"),
            reply(4, 0, 2, "Second"),
            resolved(5, 0, 2),
        ],
    );
    let signed = window.card_labels(key(1));
    assert!(signed.contains(&"AG".to_string()), "{signed:?}");
    assert!(signed.contains(&"Ana García".to_string()), "{signed:?}");
    let expected_date = super::date::local(written)
        .zip(super::date::now())
        .map(|(date, now)| super::date::label(super::date::classify(date, now)))
        .expect("a date");
    assert!(signed.contains(&expected_date), "{signed:?}");

    let anonymous = window.card_labels(key(2));
    assert!(!anonymous.contains(&"AG".to_string()), "{anonymous:?}");
    assert!(!anonymous.contains(&expected_date), "{anonymous:?}");
    assert!(
        anonymous.contains(&"Anonymous".to_string()),
        "{anonymous:?}"
    );
    assert!(
        anonymous.contains(&"2 replies".to_string()),
        "{anonymous:?}"
    );
    let state = window.column().state.borrow();
    assert!(state.cards[1].root.has_css_class("comment-card-resolved"));
    assert!(state.cards[1].resolve.has_css_class("comment-resolve-on"));
    assert!(!state.cards[0].root.has_css_class("comment-card-resolved"));
    assert!(!state.cards[0].resolve.has_css_class("comment-resolve-on"));
}

#[gtk::test]
fn gtk_ui_next_and_previous_step_in_order_and_wrap() {
    let window = Window::new(
        2,
        vec![
            plain(1, 0, 100.0, "A"),
            plain(2, 0, 500.0, "B"),
            plain(3, 1, 100.0, "C"),
        ],
    );
    assert_eq!(window.focused(), None);
    assert!(!window.column().position.is_visible());

    window.activate("next-comment");
    assert_eq!(window.focused(), Some(key(1)), "from the top of the view");
    assert_eq!(window.column().position.text(), "Comment 1 of 3");
    window.activate("next-comment");
    window.activate("next-comment");
    assert_eq!(window.focused(), Some(key(3)));
    assert_eq!(window.column().position.text(), "Comment 3 of 3");
    window.activate("next-comment");
    assert_eq!(window.focused(), Some(key(1)), "wraps to the first");
    window.column().previous.emit_clicked();
    pump();
    assert_eq!(window.focused(), Some(key(3)), "and back to the last");
    assert!(window.column().state.borrow().cards[2].is_focused());
    assert!(!window.column().state.borrow().cards[0].is_focused());
}

/// Whether the canvas's size and scroll hold still across a few frames
/// before the deadline: the window's first layout passes can still be
/// resizing it.
fn settled(viewer: &Viewer) -> bool {
    // The width counts too: fit-to-width refits the pages (and so the
    // anchors) on a width change alone, which `zoom_generation` records.
    let read = || {
        let adjustment = viewer.scroll.vadjustment();
        let refits = viewer
            .state
            .borrow()
            .session
            .as_ref()
            .map(|session| session.zoom_generation);
        (
            (viewer.scroll.width(), viewer.scroll.height()),
            viewer.scroll.hadjustment().page_size(),
            adjustment.page_size(),
            adjustment.upper(),
            adjustment.value(),
            refits,
        )
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut last = read();
    let mut steady = 0;
    while std::time::Instant::now() < deadline {
        crate::app::test_support::pump_for(std::time::Duration::from_millis(50));
        let now = read();
        steady = if now == last { steady + 1 } else { 0 };
        if steady >= 4 {
            return true;
        }
        last = now;
    }
    false
}

/// Cards far down the document sit far down the column's area. The area
/// must not ask for room to hold them: a column as tall as the document
/// stretches the canvas beside it with it, so the canvas has nothing left
/// to scroll and a step to a far comment shows neither it nor its card.
#[gtk::test]
fn gtk_ui_a_step_to_a_far_comment_scrolls_the_canvas_to_it_and_shows_its_card() {
    let window = Window::new(
        6,
        vec![plain(1, 0, 100.0, "Near"), plain(2, 5, 600.0, "Far")],
    );
    let viewer = window.viewer();
    let laid_out = wait_until(|| window.built.window.height() > 0 && viewer.scroll.height() > 0);
    assert!(laid_out);
    // Step only once the window and the canvas stop resizing: a layout pass
    // still running after the step moves the scroll it set (seen on CI with
    // the whole suite on one GTK thread).
    assert!(settled(viewer), "the layout never settled");
    // And fitted to the size it settled at, whether or not a resize notify
    // has reached the layout yet.
    crate::app::layout::refresh_layout(viewer);
    assert!(settled(viewer), "the layout never settled after the refit");
    window.activate("next-comment");
    window.activate("next-comment");
    assert_eq!(window.focused(), Some(key(2)));
    let column = window.column();
    let seen = || {
        let adjustment = viewer.scroll.vadjustment();
        let anchors = super::refresh::anchors(viewer);
        let state = column.state.borrow();
        let card = &state.cards[1];
        let card_y = top_in_area(column, &card.root);
        (
            window.built.window.height(),
            adjustment.page_size(),
            adjustment.value(),
            anchors[1],
            card.root.is_child_visible(),
            card_y,
            column.area.parent().map_or(0, |stage| stage.height()),
        )
    };
    let shown = wait_until(|| {
        let (window_height, page_size, value, anchor, card_shown, card_y, stage_height) = seen();
        window_height <= WINDOW_HEIGHT
            && page_size <= f64::from(window_height)
            && anchor >= value
            && anchor <= value + page_size
            && card_shown
            && card_y >= 0.0
            && card_y < f64::from(stage_height)
    });
    assert!(
        shown,
        "(window height, page size, scrolled, anchor, card shown, card y, stage height) = {:?}",
        seen()
    );
}

/// Reply on a far comment while the user has the column hidden: shown
/// again, the column takes its width back from the canvas, whose pages
/// re-fit narrower — and shorter — on the next layout. The anchor is
/// revealed on the pages as they are after that, not before, so it and its
/// card stay on screen and the reply field keeps the keyboard. Revealed
/// before, the shrink left the anchor above the view, the column hid its
/// card, and GTK moved the focus out of the hidden reply field.
#[gtk::test]
fn gtk_ui_reply_on_a_far_comment_in_the_hidden_column_keeps_the_reply_field_focused() {
    let window = Window::new(6, vec![plain(1, 4, 600.0, "Far")]);
    let viewer = window.viewer();
    assert!(wait_until(|| viewer.scroll.height() > 0));
    assert!(settled(viewer), "the layout never settled");
    crate::app::layout::refresh_layout(viewer);
    assert!(settled(viewer), "the layout never settled after the refit");
    let column = window.column();
    column.toggle.set_active(false);
    assert!(!window.shown(), "the user hid the column");
    assert!(settled(viewer), "the canvas never re-fit to the wider view");

    assert!(super::open_card_for(
        viewer,
        AnnotationId(1),
        super::CardRequest::Reply
    ));

    let seen = || {
        let adjustment = viewer.scroll.vadjustment();
        let anchor = super::refresh::anchors(viewer)[0];
        let shown = column.state.borrow().cards[0].root.is_child_visible();
        (
            adjustment.value(),
            adjustment.page_size(),
            anchor,
            shown,
            super::card_probe(viewer, AnnotationId(1)),
        )
    };
    let replying = wait_until(|| {
        let (value, page_size, anchor, shown, probe) = seen();
        anchor >= value
            && anchor <= value + page_size
            && shown
            && probe.is_some_and(|(focused, _, replying)| focused && replying)
    });
    assert!(
        replying,
        "(scrolled, page size, anchor, card shown, (focused, editing, replying)) = {:?}",
        seen()
    );
    // And it stays there once the column's own size has settled.
    assert!(settled(viewer));
    let (_, _, _, shown, probe) = seen();
    assert!(
        shown && probe.is_some_and(|(_, _, replying)| replying),
        "{:?}",
        seen()
    );
}

/// Zoomed in until the page is wider than the view, a comment can sit off
/// its side: a step brings it into view sideways too, as search does.
#[gtk::test]
fn gtk_ui_a_step_scrolls_sideways_to_a_comment_off_the_side_of_a_zoomed_page() {
    // `rect_at` puts the note 400 points in from the page's left edge.
    let window = Window::new(1, vec![plain(1, 0, 100.0, "Right")]);
    let viewer = window.viewer();
    crate::app::layout::set_zoom(viewer, crate::app::layout::Zoom::Custom(4.0));
    // The fixture's pages are fixed-size stand-ins: size them as the zoom
    // sizes a real page.
    let scale = {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().expect("a session");
        let page = &session.pages[0];
        let placement = page.placement();
        let width = (f64::from(placement.width_pt) * placement.scale).round() as i32;
        let height = (f64::from(placement.height_pt) * placement.scale).round() as i32;
        page.overlay.set_size_request(width, height);
        placement.scale
    };
    let horizontal = viewer.scroll.hadjustment();
    let wide = wait_until(|| horizontal.upper() > horizontal.page_size() + 400.0);
    assert!(wide, "{} vs {}", horizontal.upper(), horizontal.page_size());
    assert_eq!(horizontal.value(), 0.0);
    window.activate("next-comment");
    assert_eq!(window.focused(), Some(key(1)));
    let overlay = {
        let state = viewer.state.borrow();
        state.session.as_ref().expect("a session").pages[0]
            .overlay
            .clone()
    };
    let note_x = || {
        overlay
            .compute_point(
                &viewer.scroll,
                &gtk::graphene::Point::new((400.0 * scale) as f32, 0.0),
            )
            .map_or(f64::NAN, |point| f64::from(point.x()))
    };
    let shown = wait_until(|| {
        let x = note_x();
        x >= 0.0 && x + 20.0 * scale <= f64::from(viewer.scroll.width())
    });
    assert!(
        shown,
        "note at x {} in a view {} wide (scrolled {})",
        note_x(),
        viewer.scroll.width(),
        horizontal.value()
    );
}

/// ‹ and › stay where they are when "Comment X of N" appears: a second
/// click where the first one landed must step again, not hit empty header.
#[gtk::test]
fn gtk_ui_the_step_buttons_stay_put_when_a_card_is_focused() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A"), plain(2, 0, 500.0, "B")]);
    let column = window.column();
    let at = |button: &gtk::Button| {
        let settled = wait_until(|| button.width() > 0);
        assert!(settled);
        button
            .compute_point(&column.root, &gtk::graphene::Point::new(0.0, 0.0))
            .map(|point| (point.x(), point.y()))
    };
    let before = (at(&column.previous), at(&column.next));
    column.next.emit_clicked();
    pump();
    assert_eq!(window.focused(), Some(key(1)));
    let settled = wait_until(|| (at(&column.previous), at(&column.next)) == before);
    assert!(
        settled,
        "{before:?} -> {:?}",
        (at(&column.previous), at(&column.next))
    );
}

#[gtk::test]
fn gtk_ui_clicking_a_card_selects_its_note_on_the_canvas() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A"), plain(2, 0, 500.0, "B")]);
    let card = window.column().state.borrow().cards[1].root.clone();
    let click = card
        .observe_controllers()
        .into_iter()
        .find_map(|controller| controller.ok()?.downcast::<gtk::GestureClick>().ok())
        .expect("a click gesture");
    click.emit_by_name::<()>("released", &[&1i32, &5.0f64, &5.0f64]);
    pump();
    assert_eq!(window.focused(), Some(key(2)));
    assert_eq!(window.selected(), Some(AnnotationId(2)));
}

#[gtk::test]
fn gtk_ui_selecting_a_note_on_the_canvas_focuses_its_card() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A"), plain(2, 0, 500.0, "B")]);
    window
        .viewer()
        .state
        .borrow_mut()
        .session
        .as_mut()
        .expect("a session")
        .selected_annotation = Some(AnnotationId(2));
    crate::app::annotations::update_annotation_controls(window.viewer());
    pump();
    assert_eq!(window.focused(), Some(key(2)));
}

#[gtk::test]
fn gtk_ui_the_focused_card_sits_at_its_anchor() {
    // Two notes close enough that their cards would overlap.
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A"), plain(2, 0, 110.0, "B")]);
    window.activate("next-comment");
    window.activate("next-comment");
    assert_eq!(window.focused(), Some(key(2)));
    let column = window.column();
    // Where the focused card should be, and where it is, once the window
    // has laid out and the column has followed.
    let placed = || {
        let anchors = super::refresh::anchors(window.viewer());
        let state = column.state.borrow();
        let focused_y = top_in_area(column, &state.cards[1].root);
        let origin = window
            .viewer()
            .scroll
            .compute_point(&column.area, &gtk::graphene::Point::new(0.0, 0.0))
            .map_or(0.0, |point| f64::from(point.y()));
        let scrolled = window.viewer().scroll.vadjustment().value();
        (focused_y, anchors[1] - scrolled + origin)
    };
    let settled = wait_until(|| {
        let (actual, expected) = placed();
        column.area.height() > 0 && (actual - expected).abs() < 0.5
    });
    assert!(settled, "{:?}", placed());
    let state = column.state.borrow();
    let focused_y = top_in_area(column, &state.cards[1].root);
    let above_y = top_in_area(column, &state.cards[0].root);
    assert!(above_y + state.cards[0].height() <= focused_y, "pushed up");
}

#[gtk::test]
fn gtk_ui_adding_a_note_rebuilds_the_column() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "First")]);
    {
        let mut state = window.viewer().state.borrow_mut();
        let session = state.session.as_mut().expect("a session");
        session.pages[0].characters = Some(PageCharacters::from_runs(&[TextRun {
            text: "A".into(),
            font_name: "Test".into(),
            font_size_pt: 10.0,
            character_bounds: vec![TextRect {
                x_pt: 100.0,
                y_pt: 400.0,
                width_pt: 10.0,
                height_pt: 10.0,
            }],
        }]));
        session.selection = Some(Selection {
            page_index: 0,
            anchor: (101.0, 405.0),
            focus: (109.0, 405.0),
        });
    }
    assert!(crate::app::annotations::prompt_for_note_on_selection(
        window.viewer()
    ));
    pump();
    let dialog = dialog_titled(&tr_args("annotate-note-title", &[("page", 1.into())]));
    type_into(&dialog, "Second");
    button_labelled(&dialog, &tr("annotate-dialog-add")).emit_clicked();
    pump();

    assert_eq!(window.texts(), vec!["First", "Second"]);
    assert_eq!(window.column().title.text(), "Comments (2)");

    window.viewer().undo_action.activate(None);
    pump();
    assert_eq!(window.texts(), vec!["First"], "undo rebuilds it too");
}

/// Spec §3.2 / decision 2: a comment on selected text highlights that text
/// (`/Highlight` + `/Contents`), and the highlight is the card's anchor —
/// focusing the card selects it on the canvas, over the words it is about.
#[gtk::test]
fn gtk_ui_a_comment_on_selected_text_highlights_it() {
    let window = Window::new(1, Vec::new());
    {
        let mut state = window.viewer().state.borrow_mut();
        let session = state.session.as_mut().expect("a session");
        let glyph = |x: f32, y: f32| TextRect {
            x_pt: x,
            y_pt: y,
            width_pt: 10.0,
            height_pt: 10.0,
        };
        session.pages[0].characters = Some(PageCharacters::from_runs(&[
            TextRun {
                text: "AB".into(),
                font_name: "Test".into(),
                font_size_pt: 10.0,
                character_bounds: vec![glyph(100.0, 400.0), glyph(110.0, 400.0)],
            },
            TextRun {
                text: "CD".into(),
                font_name: "Test".into(),
                font_size_pt: 10.0,
                character_bounds: vec![glyph(100.0, 380.0), glyph(110.0, 380.0)],
            },
        ]));
        session.selection = Some(Selection {
            page_index: 0,
            anchor: (101.0, 405.0),
            focus: (119.0, 385.0),
        });
    }
    assert!(crate::app::annotations::prompt_for_note_on_selection(
        window.viewer()
    ));
    pump();
    let dialog = dialog_titled(&tr_args("annotate-note-title", &[("page", 1.into())]));
    type_into(&dialog, "Check these words");
    button_labelled(&dialog, &tr("annotate-dialog-add")).emit_clicked();
    pump();

    let recorded: Vec<Annotation> = {
        let state = window.viewer().state.borrow();
        let session = state.session.as_ref().expect("a session");
        let document = session.document_model.as_ref().expect("a model");
        document.annotations.iter().cloned().collect()
    };
    let [highlight] = recorded.as_slice() else {
        panic!("one annotation: {recorded:?}");
    };
    let AnnotationKind::Highlight {
        rect,
        comment: Some(comment),
        ..
    } = &highlight.kind
    else {
        panic!("a highlight carrying the comment: {highlight:?}");
    };
    assert_eq!(comment.contents, "Check these words");
    // Over both selected lines, and nothing beyond them.
    assert_eq!(
        (rect.x, rect.y, rect.width, rect.height),
        (100.0, 380.0, 20.0, 30.0)
    );
    assert!(
        window
            .viewer()
            .state
            .borrow()
            .session
            .as_ref()
            .unwrap()
            .selection
            .is_none(),
        "the selection has become the highlight"
    );
    assert_eq!(window.texts(), vec!["Check these words"]);
    assert_eq!(window.undo_depth(), 1, "one undo step");

    window
        .viewer()
        .state
        .borrow_mut()
        .session
        .as_mut()
        .unwrap()
        .selected_annotation = None;
    super::focus_card(window.viewer(), key(highlight.id.0));
    pump();
    assert_eq!(
        window.selected(),
        Some(highlight.id),
        "the anchor is selected"
    );
}

/// Another tab's document starts unfocused, even where its ids match.
#[gtk::test]
fn gtk_ui_another_session_drops_the_focus() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A")]);
    super::focus_card(window.viewer(), key(1));
    assert_eq!(window.focused(), Some(key(1)));
    {
        let mut state = window.viewer().state.borrow_mut();
        state.session_id += 1;
        state
            .session
            .as_mut()
            .expect("a session")
            .selected_annotation = None;
    }
    crate::app::annotations::update_annotation_controls(window.viewer());
    pump();
    assert_eq!(window.focused(), None);
}

#[gtk::test]
fn gtk_ui_a_kept_card_keeps_its_widget() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A")]);
    let before = window.column().state.borrow().cards[0].root.clone();
    {
        let mut state = window.viewer().state.borrow_mut();
        let session = state.session.as_mut().expect("a session");
        let model = session.document_model.as_mut().expect("a model");
        model.annotations.insert(plain(2, 0, 500.0, "B"));
        session.edit_revision += 1;
    }
    crate::app::annotations::update_annotation_controls(window.viewer());
    pump();
    assert_eq!(window.texts(), vec!["A", "B"]);
    assert_eq!(window.column().state.borrow().cards[0].root, before);
}

#[gtk::test]
fn gtk_ui_the_toolbar_names_the_column_in_spanish() {
    let _spanish = crate::app::i18n::speak(crate::app::i18n::Language::Spanish);
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A"), reply(2, 0, 1, "B")]);
    assert_eq!(window.column().title.text(), "Comentarios (1)");
    assert!(window
        .card_labels(key(1))
        .contains(&"1 respuesta".to_string()));
    window.activate("next-comment");
    assert_eq!(window.column().position.text(), "Comentario 1 de 1");
}

/// A new generation may have swapped the pages: the focus goes.
#[gtk::test]
fn gtk_ui_a_new_generation_drops_the_focus() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A"), plain(2, 0, 500.0, "B")]);
    super::focus_card(window.viewer(), key(2));
    let mut state = window.viewer().state.borrow_mut();
    state.generation += 1;
    state.session.as_mut().unwrap().selected_annotation = None;
    drop(state);
    crate::app::annotations::update_annotation_controls(window.viewer());
    pump();
    assert_eq!(window.focused(), None);
}

/// A focused composer takes Ctrl+Z/Y/X/C/V: none reaches the document.
#[gtk::test]
fn gtk_ui_a_focused_composer_takes_the_text_editing_keys() {
    use crate::app::shortcuts::{COPY, CUT, PASTE, REDO, UNDO};
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A")]);
    window.click(key(1), |card| card.resolve.clone());
    let app = window.built.window.application().expect("an application");
    let bound = || {
        [UNDO, REDO, CUT, COPY, PASTE]
            .map(|s| !app.accels_for_action(&s.detailed_action()).is_empty())
    };
    assert_eq!(bound(), [true; 5]);
    window.click(key(1), |card| card.edit.clone());
    assert_eq!(bound(), [false; 5], "the editor has the cursor");
    assert_eq!(window.undo_depth(), 1);
}

/// Copying a comment's text is extracting text: refused where `/P` forbids it.
#[gtk::test]
fn gtk_ui_copy_is_refused_where_text_extraction_is() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "Secret")]);
    let mut state = window.viewer().state.borrow_mut();
    state.session.as_mut().unwrap().text_access = crate::app::state::TextAccess::Forbidden;
    drop(state);
    let said = window.click(key(1), |card| card.copy.clone());
    let refusal = window.viewer().text_extraction_refusal().unwrap();
    assert!(said.borrow().contains(&refusal));
}

impl Window {
    /// Runs `f` with the card for `key`.
    fn with_card<R>(&self, key: CardKey, f: impl FnOnce(&super::card::Card) -> R) -> R {
        let state = self.column().state.borrow();
        f(state
            .cards
            .iter()
            .find(|card| card.model.key == key)
            .expect("a card"))
    }

    /// Clicks the button `pick` names on the card for `key`, then lets the
    /// column refresh.
    ///
    /// Answers what the shell said meanwhile: the model-only session's
    /// page renders may speak after it, so the last word is not the click's.
    fn click(
        &self,
        key: CardKey,
        pick: impl FnOnce(&super::card::Card) -> gtk::Button,
    ) -> crate::app::feedback::SaidLog {
        let said = self.viewer().said_log();
        let button = self.with_card(key, pick);
        assert!(button.is_sensitive(), "{:?} is enabled", button.label());
        button.emit_clicked();
        pump();
        said
    }

    fn undo(&self) {
        self.viewer().undo_action.activate(None);
        pump();
    }

    fn undo_depth(&self) -> usize {
        let state = self.viewer().state.borrow();
        let session = state.session.as_ref().expect("a session");
        session
            .document_model
            .as_ref()
            .expect("a model")
            .pending_edits
            .undo_depth()
    }
}

#[gtk::test]
fn gtk_ui_resolve_then_undo_reopens() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A")]);
    let said = window.click(key(1), |card| card.resolve.clone());
    window.with_card(key(1), |card| {
        assert!(card.model.resolved);
        assert!(card.root.has_css_class("comment-card-resolved"));
        assert_eq!(card.resolve.tooltip_text().as_deref(), Some("Reopen"));
    });
    assert!(said.borrow().contains(&tr("comments-did-resolve")));

    window.click(key(1), |card| card.resolve.clone());
    assert!(
        !window.with_card(key(1), |card| card.model.resolved),
        "reopened"
    );

    window.undo();
    assert!(window.with_card(key(1), |card| card.model.resolved));
    window.undo();
    assert!(!window.with_card(key(1), |card| card.model.resolved));
}

#[gtk::test]
fn gtk_ui_a_reply_shows_in_the_focused_card_and_one_undo_removes_it() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "Root")]);
    super::focus_card(window.viewer(), key(1));
    assert!(window.with_card(key(1), |card| card.reply.root.is_mapped()));

    window.with_card(key(1), |card| card.reply.set_text("Agreed"));
    window.click(key(1), |card| card.reply.confirm.clone());

    assert_eq!(window.focused(), Some(key(1)), "the card stays focused");
    let replies = window.with_card(key(1), |card| card.model.replies.clone());
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].text, "Agreed");
    assert_eq!((replies[0].author.clone(), replies[0].date), (None, None));
    assert!(window.card_labels(key(1)).contains(&"Agreed".to_string()));
    assert_eq!(window.undo_depth(), 1);

    window.undo();
    assert!(window.with_card(key(1), |card| card.model.replies.is_empty()));
}

#[gtk::test]
fn gtk_ui_an_empty_reply_does_nothing() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "Root")]);
    super::focus_card(window.viewer(), key(1));
    window.with_card(key(1), |card| card.reply.set_text("  \n "));
    window.click(key(1), |card| card.reply.confirm.clone());
    assert_eq!(window.undo_depth(), 0);
}

#[gtk::test]
fn gtk_ui_ctrl_enter_posts_a_reply_and_escape_cancels_it() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "Root")]);
    super::focus_card(window.viewer(), key(1));
    let view = window.with_card(key(1), |card| card.reply.view.clone());

    view.buffer().set_text("Gone");
    press(
        &view,
        gtk::gdk::Key::Escape,
        gtk::gdk::ModifierType::empty(),
    );
    assert_eq!(window.with_card(key(1), |card| card.reply.text()), "");

    // Escape collapsed the card; open it again to reply.
    super::focus_card(window.viewer(), key(1));
    view.buffer().set_text("Posted");
    press(
        &view,
        gtk::gdk::Key::Return,
        gtk::gdk::ModifierType::CONTROL_MASK,
    );
    pump();
    let replies = window.with_card(key(1), |card| card.model.replies.clone());
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].text, "Posted");
}

/// A focused card on a three-page canvas scrolled down a little, its reply
/// field holding `text` and the keyboard focus, as a user replying leaves it.
fn replying(text: &str) -> (Window, f64) {
    let window = Window::new(3, vec![plain(1, 0, 100.0, "Root")]);
    super::focus_card(window.viewer(), key(1));
    pump();
    let vertical = window.viewer().scroll.vadjustment();
    vertical.set_value(40.0);
    pump();
    let top = vertical.value();
    assert!(top > 0.0, "the canvas scrolls in this window");
    let view = window.with_card(key(1), |card| card.reply.view.clone());
    assert!(view.grab_focus(), "the test window takes focus");
    view.buffer().set_text(text);
    assert_eq!(window.selected(), Some(AnnotationId(1)));
    (window, top)
}

/// What cancelling a reply leaves: the field empty, the card collapsed and
/// unfocused, the canvas where it was and holding the keyboard focus.
fn assert_collapsed(window: &Window, top: f64) {
    pump();
    assert_eq!(window.with_card(key(1), |card| card.reply.text()), "");
    assert_eq!(window.focused(), None, "the card lets go of the focus");
    window.with_card(key(1), |card| {
        assert!(!card.is_focused());
        assert!(!card.reply.root.is_mapped(), "the reply field is hidden");
    });
    assert!(
        !window.column().position.is_visible(),
        "the header names no position"
    );
    assert_eq!(window.viewer().scroll.vadjustment().value(), top);
    let focus = gtk::prelude::RootExt::focus(&window.built.window).expect("something has focus");
    assert!(
        focus == *window.viewer().scroll.upcast_ref::<gtk::Widget>(),
        "the canvas holds the focus, not {focus:?}"
    );
    // The canvas selection the card made goes with it, so nothing pulls the
    // card open again.
    assert_eq!(window.selected(), None);
    pump();
    assert_eq!(window.focused(), None, "nothing focuses the card again");
}

#[gtk::test]
fn gtk_ui_cancelling_a_reply_collapses_the_card() {
    let (window, top) = replying("asd");
    window.click(key(1), |card| card.reply.cancel.clone());
    assert_collapsed(&window, top);
}

#[gtk::test]
fn gtk_ui_cancelling_an_empty_reply_collapses_the_card() {
    let (window, top) = replying("");
    window.click(key(1), |card| card.reply.cancel.clone());
    assert_collapsed(&window, top);
}

#[gtk::test]
fn gtk_ui_escape_in_the_reply_field_collapses_the_card() {
    let (window, top) = replying("asd");
    let view = window.with_card(key(1), |card| card.reply.view.clone());
    press(
        &view,
        gtk::gdk::Key::Escape,
        gtk::gdk::ModifierType::empty(),
    );
    assert_collapsed(&window, top);
}

#[gtk::test]
fn gtk_ui_selecting_the_note_again_reopens_a_collapsed_card() {
    let (window, top) = replying("asd");
    window.click(key(1), |card| card.reply.cancel.clone());
    assert_collapsed(&window, top);

    window
        .viewer()
        .state
        .borrow_mut()
        .session
        .as_mut()
        .expect("a session")
        .selected_annotation = Some(AnnotationId(1));
    crate::app::annotations::update_annotation_controls(window.viewer());
    pump();
    assert_eq!(window.focused(), Some(key(1)));
    assert!(window.with_card(key(1), |card| card.reply.root.is_mapped()));
}
#[gtk::test]
fn gtk_ui_editing_retypes_the_comment_keeps_its_author_and_undoes() {
    let signed = CommentMeta {
        author: Some("Ana García".into()),
        ..CommentMeta::default()
    };
    let window = Window::new(1, vec![note(1, 0, 100.0, "Before", signed)]);
    window.click(key(1), |card| card.edit.clone());
    assert!(window.with_card(key(1), |card| card.is_editing()));
    assert_eq!(window.focused(), Some(key(1)));
    assert_eq!(
        window.with_card(key(1), |card| card.editor.text()),
        "Before"
    );

    window.with_card(key(1), |card| card.editor.set_text("After"));
    window.click(key(1), |card| card.editor.confirm.clone());

    assert_eq!(window.texts(), vec!["After"]);
    assert!(!window.with_card(key(1), |card| card.is_editing()));
    assert_eq!(
        window.with_card(key(1), |card| card.model.author.clone()),
        Some("Ana García".into())
    );
    window.undo();
    assert_eq!(window.texts(), vec!["Before"]);
}

#[gtk::test]
fn gtk_ui_cancelling_an_edit_keeps_the_text() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "Before")]);
    window.click(key(1), |card| card.edit.clone());
    window.with_card(key(1), |card| card.editor.set_text("Discarded"));
    window.click(key(1), |card| card.editor.cancel.clone());
    assert!(!window.with_card(key(1), |card| card.is_editing()));
    assert_eq!(window.texts(), vec!["Before"]);
    assert_eq!(window.undo_depth(), 0);
}

#[gtk::test]
fn gtk_ui_locking_freezes_the_thread_until_unlocked() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A")]);
    super::focus_card(window.viewer(), key(1));
    let said = window.click(key(1), |card| card.lock.clone());
    window.with_card(key(1), |card| {
        assert!(card.model.locked);
        assert!(!card.edit.is_sensitive());
        assert!(!card.delete.is_sensitive());
        assert!(!card.resolve.is_sensitive(), "no resolve while locked");
        assert_eq!(
            card.resolve.tooltip_text().as_deref(),
            Some(tr("annotate-comment-locked-change").as_str())
        );
        assert!(
            !card.reply.root.get_visible(),
            "no reply field while locked"
        );
        assert!(card.copy.is_sensitive());
        assert!(card.lock.is_sensitive(), "unlocking stays allowed");
        assert_eq!(card.lock.label().as_deref(), Some("Unlock"));
        assert_eq!(
            card.lock.tooltip_text().as_deref(),
            Some(tr("comments-lock-tooltip").as_str())
        );
    });
    assert!(said.borrow().contains(&tr("comments-did-lock")));

    window.click(key(1), |card| card.lock.clone());
    window.with_card(key(1), |card| {
        assert!(!card.model.locked);
        assert!(card.edit.is_sensitive());
        assert!(card.delete.is_sensitive());
        assert!(card.resolve.is_sensitive());
        assert_eq!(card.resolve.tooltip_text().as_deref(), Some("Resolve"));
        assert!(card.reply.root.is_mapped(), "the reply field is back");
        assert_eq!(card.lock.label().as_deref(), Some("Lock"));
    });
}

#[gtk::test]
fn gtk_ui_deleting_a_thread_removes_its_replies_and_one_undo_restores_it() {
    let window = Window::new(
        1,
        vec![
            plain(1, 0, 100.0, "Root"),
            reply(2, 0, 1, "First"),
            plain(3, 0, 500.0, "Other"),
            reply(4, 0, 1, "Second"),
        ],
    );
    super::focus_card(window.viewer(), key(1));
    window.click(key(1), |card| card.delete.clone());
    assert_eq!(window.texts(), vec!["Other"]);
    assert_eq!(window.focused(), None);
    assert_eq!(window.selected(), None, "the selection went with it");
    assert_eq!(window.undo_depth(), 1);

    window.undo();
    assert_eq!(window.texts(), vec!["Root", "Other"]);
    let replies: Vec<String> = window.with_card(key(1), |card| {
        card.model.replies.iter().map(|r| r.text.clone()).collect()
    });
    assert_eq!(replies, ["First", "Second"]);
}

/// A sticky note the file carried, `top` points below its page's top edge.
fn from_file(id: u64, top: f64, text: &str) -> Annotation {
    crate::app::test_fixtures::a_file_comment(id, PageId(0), rect_at(top), text)
}

/// The icon of a comment the file carried is in pdfium's page bitmap, so
/// deleting its thread must ask for a fresh render, and so must the undo
/// that puts it back — an overlay repaint alone leaves the icon on screen.
#[gtk::test]
fn gtk_ui_deleting_a_file_thread_refreshes_the_page_render_and_so_does_undo() {
    let window = Window::new(1, vec![from_file(1, 100.0, "Saved note")]);
    // Held, so the request is recorded rather than run.
    window.viewer().state.borrow_mut().preview_refresh_in_flight = true;

    window.click(key(1), |card| card.delete.clone());
    assert!(window.texts().is_empty());
    assert!(
        window
            .viewer()
            .state
            .borrow_mut()
            .preview_refresh_pending
            .take()
            .is_some(),
        "the delete asked for a page render"
    );

    window.undo();
    assert_eq!(window.texts(), vec!["Saved note"]);
    assert!(
        window
            .viewer()
            .state
            .borrow()
            .preview_refresh_pending
            .is_some(),
        "the undo asked for one too"
    );
}

/// A session's own note is painted by the overlay: no page render needed.
#[gtk::test]
fn gtk_ui_deleting_a_session_thread_needs_no_page_render() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "Mine")]);
    window.viewer().state.borrow_mut().preview_refresh_in_flight = true;

    window.click(key(1), |card| card.delete.clone());
    window.undo();

    assert!(window
        .viewer()
        .state
        .borrow()
        .preview_refresh_pending
        .is_none());
}

/// Clicking the card of a comment the file carried selects its icon on the
/// canvas, as it does a session note's.
#[gtk::test]
fn gtk_ui_focusing_a_file_comment_selects_its_icon() {
    let window = Window::new(1, vec![from_file(1, 100.0, "Saved note")]);
    super::focus_card(window.viewer(), key(1));
    pump();
    assert_eq!(window.selected(), Some(AnnotationId(1)));
}

#[gtk::test]
fn gtk_ui_copy_puts_the_text_on_the_clipboard() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "Copy me")]);
    let said = window.click(key(1), |card| card.copy.clone());
    let copied = window
        .viewer()
        .scroll
        .clipboard()
        .content()
        .and_then(|content| content.value(gtk::glib::Type::STRING).ok())
        .and_then(|value| value.get::<String>().ok());
    assert_eq!(copied.as_deref(), Some("Copy me"));
    assert!(said.borrow().contains(&tr("comments-did-copy")));
}

#[gtk::test]
fn gtk_ui_a_read_only_thread_offers_only_copy() {
    let card = super::card::Card::build(
        super::model::CardModel {
            key: CardKey::File {
                page: 0,
                ordinal: 0,
            },
            annotation: None,
            page: 0,
            rect: rect_at(100.0),
            author: None,
            date: None,
            text: "Imported".into(),
            replies: Vec::new(),
            resolved: false,
            locked: false,
            text_editable: false,
            kind: super::filter::CommentKind::Note,
            color: None,
        },
        None,
    );
    assert!(!card.resolve.is_sensitive());
    assert!(!card.edit.is_sensitive());
    assert!(!card.lock.is_sensitive());
    assert!(!card.delete.is_sensitive());
    assert!(card.copy.is_sensitive());
    assert!(!card.reply.root.get_visible(), "no reply field");
}

#[gtk::test]
fn gtk_ui_the_card_actions_read_in_spanish() {
    let _spanish = crate::app::i18n::speak(crate::app::i18n::Language::Spanish);
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A")]);
    window.with_card(key(1), |card| {
        let labels = [&card.edit, &card.copy, &card.lock, &card.delete]
            .map(|button| button.label().map(|label| label.to_string()));
        assert_eq!(
            labels,
            [
                Some("Editar".into()),
                Some("Copiar texto".into()),
                Some("Bloquear".into()),
                Some("Eliminar hilo".into()),
            ]
        );
        assert_eq!(card.reply.confirm.label().as_deref(), Some("Responder"));
        // The entries live in the ⋮ button's popover, in the card's header.
        let more = card
            .edit
            .ancestor(gtk::MenuButton::static_type())
            .and_downcast::<gtk::MenuButton>()
            .expect("in the ⋮ menu");
        assert!(more.is_ancestor(&card.root));
        assert_eq!(more.tooltip_text().as_deref(), Some("Más acciones"));
    });
}

/// Sends `key` to `view`'s key controller, as a key press does.
fn press(view: &gtk::TextView, key: gtk::gdk::Key, modifiers: gtk::gdk::ModifierType) {
    use gtk::glib::translate::IntoGlib;
    let controller = view
        .observe_controllers()
        .into_iter()
        .find_map(|controller| controller.ok()?.downcast::<gtk::EventControllerKey>().ok())
        .expect("a key controller");
    controller.emit_by_name::<bool>("key-pressed", &[&key.into_glib(), &0u32, &modifiers]);
}

/// Where `card`'s border box starts in the column's card area, as laid out.
fn top_in_area(column: &super::Column, card: &gtk::Box) -> f64 {
    card.compute_bounds(&column.area)
        .map_or(f64::NAN, |bounds| f64::from(bounds.y()))
}

fn type_into(window: &gtk::Window, text: &str) {
    fn find(widget: &gtk::Widget) -> Option<gtk::TextView> {
        if let Some(view) = widget.downcast_ref::<gtk::TextView>() {
            return Some(view.clone());
        }
        let mut child = widget.first_child();
        while let Some(current) = child {
            if let Some(found) = find(&current) {
                return Some(found);
            }
            child = current.next_sibling();
        }
        None
    }
    find(window.upcast_ref())
        .expect("the note dialog has a text field")
        .buffer()
        .set_text(text);
}

/// A case that leaves its document dirty must not leave the unsaved-changes
/// prompt behind when its window closes: every `gtk_ui_` case shares one
/// thread, and a later case waiting for its own prompt to go away would wait
/// on this one forever.
#[gtk::test]
fn gtk_ui_closing_the_fixture_with_unsaved_work_leaves_no_prompt() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A")]);
    window
        .viewer()
        .state
        .borrow_mut()
        .session
        .as_mut()
        .expect("a session")
        .unsaved_to_disk = true;
    let owner: gtk::Window = window.built.window.clone().upcast();
    drop(window);
    pump();
    assert_eq!(prompts_over(&owner), 0);
}

/// With no document open, a refresh queues nothing further: the main loop
/// drains.
#[gtk::test]
fn gtk_ui_a_refresh_without_a_document_lets_the_main_loop_drain() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A")]);
    window.viewer().state.borrow_mut().session = None;
    crate::app::annotations::update_annotation_controls(window.viewer());
    pump();
    assert!(!window.shown());
    super::schedule_refresh(window.viewer());
    pump();
    assert!(!window.column().state.borrow().scheduled);
}

impl Window {
    /// The anchors the canvas tints on page 0 now (spec §3.2).
    fn tinted(&self) -> Vec<Rect> {
        let state = self.viewer().state.borrow();
        let session = state.session.as_ref().expect("a session");
        super::anchor_look(self.column(), session)
            .emphasised_on(PageId(0))
            .collect()
    }

    fn anchor_faded(&self, id: u64) -> bool {
        let state = self.viewer().state.borrow();
        let session = state.session.as_ref().expect("a session");
        super::anchor_look(self.column(), session).is_resolved(AnnotationId(id))
    }

    fn hovered_classes(&self) -> Vec<CardKey> {
        let state = self.column().state.borrow();
        state
            .cards
            .iter()
            .filter(|card| card.root.has_css_class("comment-card-hovered"))
            .map(|card| card.model.key)
            .collect()
    }

    /// The pointer motion controller on the card for `key`.
    fn card_motion(&self, key: CardKey) -> gtk::EventControllerMotion {
        self.with_card(key, |card| {
            card.root
                .observe_controllers()
                .into_iter()
                .find_map(|controller| {
                    controller
                        .ok()?
                        .downcast::<gtk::EventControllerMotion>()
                        .ok()
                })
                .expect("a motion controller")
        })
    }
}

/// Spec §3.2: "Hovering a card tints its anchor … Clicking either focuses
/// the pair." The focused card's anchor and the hovered card's anchor are
/// tinted on the canvas, and the canvas repaints when that changes.
#[gtk::test]
fn gtk_ui_a_focused_or_hovered_card_tints_its_anchor() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A"), plain(2, 0, 500.0, "B")]);
    assert!(window.tinted().is_empty(), "nothing focused or hovered");

    let drawn = crate::app::selection::highlight_draws(0);
    super::focus_card(window.viewer(), key(2));
    pump();
    assert_eq!(window.tinted(), vec![rect_at(500.0)]);
    assert!(
        wait_until(|| crate::app::selection::highlight_draws(0) > drawn),
        "the canvas repaints the tint"
    );

    let motion = window.card_motion(key(1));
    motion.emit_by_name::<()>("enter", &[&5.0f64, &5.0f64]);
    pump();
    assert_eq!(window.tinted(), vec![rect_at(100.0), rect_at(500.0)]);
    assert_eq!(window.hovered_classes(), vec![key(1)]);

    motion.emit_by_name::<()>("leave", &[]);
    pump();
    assert_eq!(window.tinted(), vec![rect_at(500.0)]);
    assert!(window.hovered_classes().is_empty());

    super::collapse_card(window.viewer(), key(2));
    pump();
    assert!(window.tinted().is_empty(), "unfocused, untinted");

    // A hidden column tints nothing, whatever it last focused, and the
    // canvas repaints to take the tint away.
    super::focus_card(window.viewer(), key(1));
    super::hover_card(window.viewer(), Some(key(2)));
    pump();
    let drawn = crate::app::selection::highlight_draws(0);
    window.column().toggle.set_active(false);
    pump();
    assert!(!window.shown());
    assert!(window.tinted().is_empty());
    assert!(
        wait_until(|| crate::app::selection::highlight_draws(0) > drawn),
        "hiding the column repaints the canvas"
    );
    assert_eq!(
        window.column().state.borrow().hovered,
        None,
        "hover cleared"
    );

    // Shown again, the focused card's anchor is tinted and repainted.
    let drawn = crate::app::selection::highlight_draws(0);
    window.column().toggle.set_active(true);
    pump();
    assert_eq!(window.tinted(), vec![rect_at(100.0)]);
    assert!(
        wait_until(|| crate::app::selection::highlight_draws(0) > drawn),
        "showing the column repaints the canvas"
    );
}

/// A rebuild holds the column while it unparents stale cards, and GTK sends
/// a leave to the card under the pointer right then: hovering must not
/// panic on a busy column.
#[gtk::test]
fn gtk_ui_a_hover_change_while_the_column_is_busy_is_skipped() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A")]);
    super::hover_card(window.viewer(), Some(key(1)));
    pump();
    let busy = window.column().state.borrow_mut();
    assert!(!window.column().set_hovered(None), "nothing changes");
    drop(busy);
    assert_eq!(window.column().state.borrow().hovered, Some(key(1)));
}

/// Spec §3.2: "A resolved comment's anchor is drawn faded" — and drawn
/// plainly again once reopened.
#[gtk::test]
fn gtk_ui_a_resolved_comments_anchor_is_faded() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A"), plain(2, 0, 500.0, "B")]);
    assert!(!window.anchor_faded(1));

    window.click(key(1), |card| card.resolve.clone());
    assert!(window.anchor_faded(1));
    assert!(!window.anchor_faded(2), "only the resolved thread");

    window.undo();
    assert!(!window.anchor_faded(1), "reopened by the undo");
}

/// Spec §3.2: "hovering an anchor raises its card" — the pointer over a
/// note on the canvas marks its card hovered, and tints the note.
#[gtk::test]
fn gtk_ui_hovering_an_anchor_raises_its_card() {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "A"), plain(2, 0, 500.0, "B")]);
    // Inside `rect_at(100.0)`, in PDF page space.
    super::hover_anchor_at(window.viewer(), 0, Some((410.0, 730.0)));
    pump();
    assert_eq!(window.hovered_classes(), vec![key(1)]);
    assert_eq!(window.tinted(), vec![rect_at(100.0)]);

    super::hover_anchor_at(window.viewer(), 0, Some((100.0, 100.0)));
    pump();
    assert!(window.hovered_classes().is_empty(), "off every anchor");
    assert!(window.tinted().is_empty());

    super::hover_anchor_at(window.viewer(), 0, Some((410.0, 730.0)));
    super::hover_anchor_at(window.viewer(), 0, None);
    pump();
    assert!(window.hovered_classes().is_empty(), "off the page");
}

mod bulk;
mod export;
mod filter;
mod flatten;
mod headings;
mod search;
mod tabs;

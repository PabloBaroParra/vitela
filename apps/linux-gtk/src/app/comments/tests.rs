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

/// How tall each page is drawn, in pixels.
const PAGE_HEIGHT: i32 = 842;

struct Window {
    built: BuiltUi,
}

impl Window {
    /// `pages` A4 pages holding `annotations`, drawn 1:1.
    fn new(pages: usize, annotations: Vec<Annotation>) -> Self {
        let built = built_ui();
        built.window.set_default_size(1400, 900);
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
    assert_eq!(
        anonymous,
        vec!["✓".to_string(), "Anonymous".into(), "2 replies".into()],
        "no initials, author or date; the resolved mark, text and replies"
    );
    let state = window.column().state.borrow();
    assert!(state.cards[1].root.has_css_class("comment-card-resolved"));
    assert!(!state.cards[0].root.has_css_class("comment-card-resolved"));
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

//! What is typed in a card stays with the document it was typed for: a
//! file's copy in another tab has the same comments, and so the same cards.

use std::cell::{Cell, Ref};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::Button;
use lopdf::{dictionary, Object};
use pdf_document::{AnnotationKind, Command, Rect};

use super::super::card::{Card, Composer};
use crate::app::content_edit::tracked::testing::{entries, save_and_wait};
use crate::app::organize::{self, Side};
use crate::app::state::Viewer;
use crate::app::test_support::{pump, pump_for, wait_until, FileDocument};
use crate::app::write::save_then;

/// A page per entry of `pages`, with a note for each text on it, from the top
/// down. Notes with the same text are the same in everything: one spot too.
fn noted(pages: &[&[&str]]) -> lopdf::Document {
    let mut document = gen_fixtures::build_multi_page_document(pages.len() as u32, "Noted");
    let ids = document.get_pages();
    for (texts, page) in pages.iter().zip(ids.values()) {
        let notes: Vec<Object> = texts
            .iter()
            .map(|text| {
                let row = texts.iter().position(|other| other == text);
                let y = 700 - 60 * row.expect("its own text") as i64;
                document
                    .add_object(dictionary! {
                        "Type" => "Annot",
                        "Subtype" => "Text",
                        "Rect" => vec![100.into(), y.into(), 120.into(), (y + 20).into()],
                        "Contents" => Object::string_literal(*text),
                    })
                    .into()
            })
            .collect();
        document
            .get_dictionary_mut(*page)
            .expect("a page")
            .set("Annots", notes);
    }
    document
}

/// The only card.
fn card(viewer: &Viewer) -> Ref<'_, Card> {
    let state = viewer.comments.state.borrow();
    assert_eq!(state.cards.len(), 1);
    Ref::map(state, |state| &state.cards[0])
}

fn has_focus(viewer: &Viewer, field: fn(&Card) -> &Composer) -> bool {
    let view = field(&card(viewer)).view.clone();
    let focused = view.root().and_then(|root| root.focus());
    focused.is_some_and(|focused| focused == view)
}

/// The file and its copy, the copy in front with its card open.
fn opened(name: &str) -> FileDocument {
    let files = FileDocument::with_a_copy(name, &mut noted(&[&["A note"]]));
    let viewer = &files.built.viewer;
    pump();
    let key = card(viewer).model.key;
    super::super::focus_card(viewer, key);
    pump();
    files
}

fn type_reply(viewer: &Viewer) {
    let view = card(viewer).reply.view.clone();
    assert!(view.grab_focus());
    view.buffer().set_text("A reply");
}

/// As its menu's Edit does, then types.
fn type_edit(viewer: &Viewer) {
    let edit = card(viewer).edit.clone();
    edit.emit_clicked();
    let view = card(viewer).editor.view.clone();
    view.buffer().set_text("A change");
}

#[gtk::test]
fn gtk_ui_a_reply_typed_in_one_tab_is_not_sent_in_another() {
    let files = opened("comment-reply-tabs");
    let viewer = &files.built.viewer;
    type_reply(viewer);

    crate::app::tabs::switch_to(viewer, 0);
    // The column follows from an idle.
    pump();
    let confirm = card(viewer).reply.confirm.clone();
    confirm.emit_clicked();
    pump();
    assert!(entries(viewer).is_empty(), "{:?}", entries(viewer));
    assert_eq!(card(viewer).reply.text(), "");
}

#[gtk::test]
fn gtk_ui_an_edit_typed_in_one_tab_is_not_open_in_another() {
    let files = opened("comment-edit-tabs");
    let viewer = &files.built.viewer;
    type_edit(viewer);
    assert!(card(viewer).is_editing());

    crate::app::tabs::switch_to(viewer, 0);
    pump();
    assert!(!card(viewer).is_editing());
    assert_eq!(card(viewer).editor.text(), "");
}

/// A save opens the file it wrote in place of the document on screen, which
/// is still the one the reply is for.
#[gtk::test]
fn gtk_ui_a_reply_being_typed_survives_a_save() {
    let files = opened("comment-reply-save");
    let viewer = &files.built.viewer;
    type_reply(viewer);
    let before = viewer.state.borrow().session_id;
    save_and_wait(&files);
    assert_ne!(viewer.state.borrow().session_id, before);
    assert_eq!(card(viewer).reply.text(), "A reply");
    assert!(has_focus(viewer, |card| &card.reply));
}

#[gtk::test]
fn gtk_ui_an_edit_being_typed_survives_a_save() {
    let files = opened("comment-edit-save");
    let viewer = &files.built.viewer;
    type_edit(viewer);
    let before = viewer.state.borrow().session_id;
    save_and_wait(&files);
    assert_ne!(viewer.state.borrow().session_id, before);
    assert!(card(viewer).is_editing());
    assert_eq!(card(viewer).editor.text(), "A change");
    assert!(has_focus(viewer, |card| &card.editor));
}

/// So does a page more, which lays the document out again without a save.
#[gtk::test]
fn gtk_ui_a_reply_being_typed_survives_a_page_being_added() {
    let files = opened("comment-reply-page");
    let viewer = &files.built.viewer;
    type_reply(viewer);
    let before = viewer.state.borrow().session_id;
    assert!(organize::insert_blank_beside_shown_page(
        viewer,
        0,
        Side::After
    ));
    let pages = || {
        let state = viewer.state.borrow();
        state.session.as_ref().map(|session| session.pages.len())
    };
    assert!(wait_until(|| pages() == Some(2)));
    pump();
    assert_ne!(viewer.state.borrow().session_id, before);
    assert_eq!(card(viewer).reply.text(), "A reply");
    assert!(has_focus(viewer, |card| &card.reply));
}

/// What is typed in a card, for the cases below.
#[derive(Clone, Copy, Debug)]
enum Typed {
    Reply,
    Edit,
}

impl Typed {
    const BOTH: [Self; 2] = [Self::Reply, Self::Edit];

    fn field(self, card: &Card) -> &Composer {
        match self {
            Self::Reply => &card.reply,
            Self::Edit => &card.editor,
        }
    }

    /// Opens the `at`th card and types "Typed" in it.
    fn into_card(self, viewer: &Viewer, at: usize) {
        let (key, edit) = nth(viewer, at, |card| (card.model.key, card.edit.clone()));
        super::super::focus_card(viewer, key);
        if matches!(self, Self::Edit) {
            edit.emit_clicked();
        }
        let view = nth(viewer, at, |card| self.field(card).view.clone());
        assert!(view.grab_focus());
        view.buffer().set_text("Typed");
        view.buffer().place_cursor(&view.buffer().iter_at_offset(2));
    }

    /// The cards that are open, hold something typed or are being edited: the
    /// text of each comment, and what is typed for it.
    fn held(self, viewer: &Viewer) -> Vec<(String, String)> {
        let state = viewer.comments.state.borrow();
        let cards = state.cards.iter();
        cards
            .filter(|card| card.is_focused() || card.is_editing() || !card.reply.text().is_empty())
            .map(|card| (card.model.text.clone(), self.field(card).text()))
            .collect()
    }
}

fn nth<R>(viewer: &Viewer, at: usize, read: impl FnOnce(&Card) -> R) -> R {
    read(&viewer.comments.state.borrow().cards[at])
}

/// Deletes the first card's comment and waits for the page to be drawn without
/// it: until then the canvas is laid out again under whatever is typed.
fn delete_first(viewer: &Viewer) {
    nth(viewer, 0, |card| card.delete.clone()).emit_clicked();
    assert!(wait_until(|| !viewer
        .state
        .borrow()
        .preview_refresh_in_flight));
    pump_for(std::time::Duration::from_millis(50));
}

fn noted_file(name: &str, pages: &[&[&str]]) -> FileDocument {
    let files = FileDocument::with_a_copy(name, &mut noted(pages));
    pump();
    files
}

/// The `at`th card still holds what was typed, cursor and all, and sends it to
/// its own comment, whatever that is numbered now.
fn assert_kept(viewer: &Viewer, typed: Typed, at: usize, text: &str) {
    assert_eq!(
        typed.held(viewer),
        [(text.to_string(), "Typed".to_string())],
        "{typed:?}"
    );
    let (id, view, confirm) = nth(viewer, at, |card| {
        let field = typed.field(card);
        (
            card.model.annotation.expect("one of the document's"),
            field.view.clone(),
            field.confirm.clone(),
        )
    });
    let focused = view.root().and_then(|root| root.focus());
    assert!(focused.is_some_and(|focused| focused == view), "{typed:?}");
    assert_eq!(view.buffer().cursor_position(), 2);
    confirm.emit_clicked();
    pump();
    match (typed, entries(viewer).as_slice()) {
        (Typed::Reply, [Command::AddAnnotation(added)]) => {
            assert!(
                matches!(added.kind, AnnotationKind::Reply { parent, .. } if parent == id),
                "{added:?}"
            );
        }
        (Typed::Edit, [_]) => assert_eq!(nth(viewer, at, |card| card.model.text.clone()), "Typed"),
        (_, other) => panic!("{typed:?} {other:?}"),
    }
}

/// A save numbers the comments again from the file it wrote.
#[gtk::test]
fn gtk_ui_what_is_typed_stays_with_its_comment_when_a_save_renumbers_them() {
    for typed in Typed::BOTH {
        let files = noted_file("comment-save-delete", &[&["A", "B", "C"]]);
        let viewer = &files.built.viewer;
        delete_first(viewer);
        typed.into_card(viewer, 0);
        save_and_wait(&files);
        assert_kept(viewer, typed, 0, "B");
    }
}

/// So it does when what was added to a comment is counted before the others.
#[gtk::test]
fn gtk_ui_what_is_typed_survives_a_save_that_counts_a_new_reply_first() {
    for typed in Typed::BOTH {
        let files = noted_file("comment-save-resolve", &[&["A"], &["B"]]);
        let viewer = &files.built.viewer;
        nth(viewer, 0, |card| card.resolve.clone()).emit_clicked();
        pump();
        let (reply, confirm) = nth(viewer, 1, |card| {
            (card.reply.view.clone(), card.reply.confirm.clone())
        });
        // On the very comment too: its thread is not the one the file had.
        reply.buffer().set_text("Sent");
        confirm.emit_clicked();
        pump();
        typed.into_card(viewer, 1);
        save_and_wait(&files);
        assert_kept(viewer, typed, 1, "B");
    }
}

/// Two comments alike in everything cannot be told apart once they are
/// numbered again: what was typed for one is not put on the other.
#[gtk::test]
fn gtk_ui_what_is_typed_on_one_of_two_equal_comments_is_dropped_by_a_save() {
    for typed in Typed::BOTH {
        let files = noted_file("comment-save-twins", &[&["A", "B", "B"]]);
        let viewer = &files.built.viewer;
        delete_first(viewer);
        typed.into_card(viewer, 0);
        assert_eq!(typed.held(viewer).len(), 1);
        save_and_wait(&files);
        assert_eq!(viewer.comments.state.borrow().cards.len(), 2);
        assert_eq!(typed.held(viewer), [], "{typed:?}");
        assert_eq!(viewer.comments.state.borrow().focused, None);
    }
}

/// A comment written in this session is lifted from the file by the save, with
/// its colour and its place as the file has them.
#[gtk::test]
fn gtk_ui_what_is_typed_on_a_new_comment_survives_the_save_that_writes_it() {
    for typed in Typed::BOTH {
        let files = noted_file("comment-save-new", &[&["A"]]);
        let viewer = &files.built.viewer;
        crate::app::annotations::command::command_if(viewer, |session| {
            let id = pdf_document::AnnotationId(session.next_annotation_id);
            session.next_annotation_id += 1;
            let document = session.document_model.as_mut().expect("a model");
            let rect = Rect {
                x: 100.123,
                y: 300.0 / 7.0,
                width: 20.0,
                height: 20.0,
            };
            let note = pdf_annotate::text_note(id, document.pages[0].id, rect, "New");
            let mut log = std::mem::take(&mut document.pending_edits);
            log.apply(document, Command::AddAnnotation(note));
            document.pending_edits = log;
            Ok(Some("added".to_string()))
        });
        pump();
        typed.into_card(viewer, 1);
        save_and_wait(&files);
        assert_kept(viewer, typed, 1, "New");
    }
}

/// A key pressed as the save lands is handled before the column's idle
/// refresh: it acts on the comment its card shows all the same.
#[gtk::test]
fn gtk_ui_a_card_acts_on_its_own_comment_as_soon_as_a_save_renumbers_them() {
    let buttons: [fn(&Card) -> Button; 2] = [
        |card| card.reply.confirm.clone(),
        |card| card.delete.clone(),
    ];
    for (pick, deletes) in buttons.into_iter().zip([false, true]) {
        let files = noted_file("comment-save-at-once", &[&["A", "B", "C"]]);
        let viewer = &files.built.viewer;
        delete_first(viewer);
        Typed::Reply.into_card(viewer, 0);
        let button = nth(viewer, 0, pick);
        // Runs where the save ends, with no turn of the main loop between.
        let pressed = Rc::new(Cell::new(false));
        let press = {
            let pressed = pressed.clone();
            move || {
                button.emit_clicked();
                pressed.set(true);
            }
        };
        save_then(&files.built.window, viewer, Some(Rc::new(press)));
        assert!(wait_until(|| pressed.get()));
        pump();
        let texts: Vec<_> = {
            let state = viewer.comments.state.borrow();
            let models = state.cards.iter().map(|card| &card.model);
            models
                .map(|model| (model.text.clone(), model.replies.len()))
                .collect()
        };
        let expected: &[(&str, usize)] = if deletes {
            &[("C", 0)]
        } else {
            &[("B", 1), ("C", 0)]
        };
        let texts: Vec<_> = texts.iter().map(|(text, n)| (text.as_str(), *n)).collect();
        assert_eq!(texts, expected);
    }
}

/// The save lays the pages out from the top before it goes back to where the
/// reader was: the card is not hidden, and the cursor lost, on the way.
#[gtk::test]
fn gtk_ui_what_is_typed_down_a_zoomed_document_survives_a_save() {
    for typed in Typed::BOTH {
        let pages: &[&[&str]] = &[&["A"], &[], &[], &["B"]];
        let files = noted_file("comment-save-zoomed", pages);
        let viewer = &files.built.viewer;
        crate::app::layout::set_zoom(viewer, crate::app::layout::Zoom::Custom(1.5));
        pump_for(std::time::Duration::from_millis(100));
        typed.into_card(viewer, 1);
        pump_for(std::time::Duration::from_millis(100));
        let top = viewer.scroll.vadjustment().value();
        assert!(top > 1000.0, "scrolled to the comment: {top}");
        save_and_wait(&files);
        assert!((viewer.scroll.vadjustment().value() - top).abs() < 2.0);
        assert_kept(viewer, typed, 1, "B");
    }
}

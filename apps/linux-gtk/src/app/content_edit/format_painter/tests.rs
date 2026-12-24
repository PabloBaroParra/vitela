//! Copying a format and giving it to another text, through the button, the
//! presses and the keys.

mod presses;
mod refusals;

use gtk::prelude::*;
use lopdf::{dictionary, Object, Stream};
use pdf_document::{Color, PageId, TextRunLook};
use pdf_render::{place_rect, PageRotation, TextRect};

use super::*;
use crate::app::arming::{self, Armed};
use crate::app::content_edit::style_toggles::{toggle, Style};
use crate::app::content_edit::test_support::Fixture;
use crate::app::content_edit::tracked::testing::{
    click, document_of, entries, group, held, items, open, redo, save_and_wait, shift_click, undo,
    with_session,
};
use crate::app::content_edit::{begin_drag, editor, handle_drag_end};
use crate::app::i18n::{has_message, speak, Language};
use crate::app::state::ContentInsertKind;
use crate::app::tabs::switch_to;
use crate::app::test_fixtures::saved_bytes;
use crate::app::test_support::{accessible_label_mismatch, pump_for, wait_until, FileDocument};

/// A red heading at 30 with its letters 1 point apart, a black line at 12, a
/// paragraph of three lines at 10, and a square.
const PAGE: &[u8] = b"1 0 0 rg BT /F1 30 Tf 1 Tc 100 700 Td (Source) Tj ET \
0 g BT /F1 12 Tf 0 Tc 100 600 Td (Target words) Tj ET \
BT /F1 10 Tf 12 TL 100 500 Td (The first line of it) Tj \
T* (the second line of) Tj T* (the third) Tj ET \
0 0 1 rg 400 300 60 40 re f";
const SECOND_PAGE: &[u8] = b"BT /F1 14 Tf 100 700 Td (Other page) Tj ET";
const SOURCE: (f64, f64) = (120.0, 708.0);
const TARGET: (f64, f64) = (120.0, 604.0);
const PARAGRAPH: (f64, f64) = (120.0, 503.0);
const SQUARE: (f64, f64) = (430.0, 320.0);
const NOTHING: (f64, f64) = (300.0, 60.0);
const RED: Color = Color { r: 255, g: 0, b: 0 };
const BLACK: Color = Color { r: 0, g: 0, b: 0 };

fn page() -> Fixture {
    opened(document_of(PAGE))
}

fn opened(document: lopdf::Document) -> Fixture {
    let fixture = Fixture::opened_document(document, PageRotation::None);
    // An edit queues its refresh instead of reopening the file.
    fixture
        .viewer()
        .state
        .borrow_mut()
        .preview_refresh_in_flight = true;
    fixture
}

/// [`PAGE`] and then [`SECOND_PAGE`].
fn two_pages() -> lopdf::Document {
    let mut base = document_of(PAGE);
    let first = base.get_pages()[&1];
    let mut page = base.get_dictionary(first).unwrap().clone();
    let parent = page.get(b"Parent").unwrap().as_reference().unwrap();
    let content = Stream::new(dictionary! {}, SECOND_PAGE.to_vec());
    page.set("Contents", base.add_object(content));
    let second = base.add_object(page);
    let tree = base.get_dictionary_mut(parent).unwrap();
    tree.set("Count", 2);
    tree.set("Kids", vec![Object::Reference(first), second.into()]);
    base
}

/// A press of the main button at `point` of a page let go at `to`, as the
/// page's gesture brings it here.
fn drag_on(viewer: &Viewer, page: usize, point: (f64, f64), to: (f64, f64)) {
    let on_screen = |(x, y): (f64, f64)| {
        with_session(viewer, |session| {
            let rect = TextRect {
                x_pt: x as f32,
                y_pt: y as f32,
                width_pt: 0.0,
                height_pt: 0.0,
            };
            let placed = place_rect(rect, session.pages[page].placement());
            (placed.left, placed.top)
        })
    };
    begin_drag(viewer, page, point, 4.0, false);
    let (start, end) = (on_screen(point), on_screen(to));
    handle_drag_end(viewer, page, Some(start), end.0 - start.0, end.1 - start.1);
}

fn press_on(viewer: &Viewer, page: usize, point: (f64, f64)) {
    drag_on(viewer, page, point, point);
}

fn choose(fixture: &Fixture, point: (f64, f64)) {
    click(fixture, point);
    update_content_edit_controls(fixture.viewer());
}

/// A press of the button, by hand or by the space bar.
fn press_button(viewer: &Viewer) {
    assert!(viewer.copy_format.is_sensitive(), "the button is offered");
    viewer.copy_format.emit_clicked();
}

fn armed(viewer: &Viewer) -> bool {
    let armed = arming::armed(&viewer.state.borrow()) == Some(Armed::Format);
    assert_eq!(viewer.copy_format.is_active(), armed, "the button says so");
    armed
}

fn enabled(viewer: &Viewer, shortcut: Shortcut) -> bool {
    action(viewer, shortcut).is_enabled()
}

fn action(viewer: &Viewer, shortcut: Shortcut) -> gio::SimpleAction {
    (viewer.window())
        .and_then(|window| window.lookup_action(shortcut.action))
        .and_then(|action| action.downcast().ok())
        .expect("the action is there")
}

fn key(viewer: &Viewer, shortcut: Shortcut) {
    assert!(enabled(viewer, shortcut), "the key is live");
    action(viewer, shortcut).activate(None);
}

/// What the selected block says.
fn selected(viewer: &Viewer) -> Option<(usize, String)> {
    with_session(viewer, |session| {
        let held = session.selected_text_block.as_ref()?;
        Some((held.page_index, held.run.text.clone()))
    })
}

/// A text in the saved file: its size, letter spacing and colour, and how
/// it is written.
#[derive(Debug, PartialEq)]
struct Written {
    size: f64,
    letters: f64,
    color: Color,
    look: TextRunLook,
}

fn saved(viewer: &Viewer, page: u32, text: &str) -> Written {
    let bytes = with_session(viewer, |session| saved_bytes(session));
    let file = lopdf::Document::load_mem(&bytes).expect("the file loads");
    let object = file.get_pages()[&page];
    let mut runs = pdf_edit::read_page_content(&file, PageId(page - 1))
        .expect("the page reads")
        .text_runs;
    runs.retain(|run| run.text == text);
    assert_eq!(runs.len(), 1, "{text:?} is in the file once");
    let offer = &pdf_edit::text_style_offer(&file, object, &runs).expect("the run is there")[0];
    let look = pdf_edit::text_run_look(&file, object, &runs[0]).expect("its look reads");
    Written {
        size: offer.style.font_size,
        letters: offer.letter_spacing,
        color: crate::app::content_edit::text_look::color_of(offer.style.fill_rgb),
        look: look.look,
    }
}

fn plain(size: f64, letters: f64, color: Color) -> Written {
    Written {
        size,
        letters,
        color,
        look: TextRunLook::default(),
    }
}

const BOLD: TextRunLook = TextRunLook {
    bold: true,
    italic: false,
    underline: false,
    strike: false,
};

#[gtk::test]
fn gtk_ui_the_button_copies_the_format_and_the_next_press_gives_it() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, SOURCE);
    toggle(viewer, Style::Bold);
    choose(&fixture, SOURCE);

    press_button(viewer);
    assert!(armed(viewer));
    assert_eq!(viewer.last_said(), tr("edit-format-armed"));
    assert_eq!(selected(viewer), Some((0, "Source".into())), "still seen");
    assert_eq!(entries(viewer).len(), 1, "copying is no edit");

    press_on(viewer, 0, TARGET);

    assert!(!armed(viewer), "once");
    assert_eq!(selected(viewer), Some((0, "Target words".into())));
    assert_eq!(entries(viewer).len(), 2, "one step");
    let with_format = Written {
        look: BOLD,
        ..plain(30.0, 1.0, RED)
    };
    assert_eq!(saved(viewer, 1, "Target words"), with_format);
    assert_eq!(saved(viewer, 1, "Source"), with_format, "and its own");
    assert_eq!(saved(viewer, 1, "the third"), plain(10.0, 0.0, BLACK));

    undo(viewer);
    assert_eq!(saved(viewer, 1, "Target words"), plain(12.0, 0.0, BLACK));
    redo(viewer);
    assert_eq!(saved(viewer, 1, "Target words"), with_format);

    // The next press is an ordinary one.
    press_on(viewer, 0, PARAGRAPH);
    assert_eq!(entries(viewer).len(), 2);
}

#[gtk::test]
fn gtk_ui_a_press_gives_a_whole_paragraph_the_format() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, TARGET);
    press_button(viewer);
    press_on(viewer, 0, PARAGRAPH);
    assert_eq!(entries(viewer).len(), 1);
    for line in ["The first line of it", "the second line of", "the third"] {
        assert_eq!(saved(viewer, 1, line), plain(12.0, 0.0, BLACK), "{line}");
    }
    let held = with_session(viewer, |session| {
        session
            .selected_text_block
            .as_ref()
            .map(|held| held.block.len())
    });
    assert_eq!(held, Some(3), "all of it is selected");
}

#[gtk::test]
fn gtk_ui_a_press_on_another_page_gives_the_format_there() {
    let file = open("painter-pages", &mut two_pages());
    let viewer = &file.built.viewer;
    file.set_preview_in_flight(true);
    press_on(viewer, 0, SOURCE);
    press_button(viewer);
    press_on(viewer, 1, (120.0, 704.0));
    assert!(!armed(viewer));
    assert_eq!(selected(viewer), Some((1, "Other page".into())));
    assert_eq!(saved(viewer, 2, "Other page"), plain(30.0, 1.0, RED));
    assert_eq!(saved(viewer, 1, "Target words"), plain(12.0, 0.0, BLACK));
}

/// The refresh and the save read the page again.
#[gtk::test]
fn gtk_ui_the_text_stays_selected_over_the_refresh_and_the_format_over_a_save() {
    let file = open("painter-refresh", &mut two_pages());
    let viewer = &file.built.viewer;
    press_on(viewer, 0, SOURCE);
    press_button(viewer);
    press_on(viewer, 0, TARGET);
    assert!(wait_until(|| !viewer
        .state
        .borrow()
        .preview_refresh_in_flight));
    pump_for(std::time::Duration::from_millis(50));
    assert!(file.said(&tr("edit-format-done")));
    assert_eq!(selected(viewer), Some((0, "Target words".into())));
    save_and_wait(&file);
    assert!(entries(viewer).is_empty(), "the queue was written");
    assert_eq!(saved(viewer, 1, "Target words"), plain(30.0, 1.0, RED));
    // What was copied is still there for the next text.
    press_on(viewer, 0, PARAGRAPH);
    key(viewer, PASTE_FORMAT);
    assert_eq!(saved(viewer, 1, "the third"), plain(30.0, 1.0, RED));
}

#[gtk::test]
fn gtk_ui_a_press_on_no_text_changes_nothing_and_stays_armed() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, SOURCE);
    press_button(viewer);
    for point in [NOTHING, SQUARE] {
        viewer.info("");
        press_on(viewer, 0, point);
        assert!(armed(viewer), "{point:?}");
        assert_eq!(viewer.last_said(), tr("edit-no-text-there"));
        assert_eq!(selected(viewer), Some((0, "Source".into())));
        with_session(viewer, |session| assert!(session.selected_path.is_none()));
    }
    // A press that slips is still one of the text it began on.
    drag_on(viewer, 0, TARGET, (160.0, 640.0));
    assert!(!armed(viewer));
    assert_eq!(entries(viewer).len(), 1);
    assert_eq!(saved(viewer, 1, "Target words"), plain(30.0, 1.0, RED));
}

#[gtk::test]
fn gtk_ui_escape_and_the_button_let_go() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, SOURCE);
    let escape = action_named(viewer, crate::app::escape::ACTION);
    type LetGo<'a> = &'a dyn Fn();
    let ways: [LetGo; 2] = [&|| escape.activate(None), &|| press_button(viewer)];
    for let_go in ways {
        press_button(viewer);
        assert!(armed(viewer));
        let cursor = with_session(viewer, |session| session.pages[0].highlights.cursor());
        let cursor = cursor.and_then(|cursor| cursor.name());
        assert_eq!(cursor.as_deref(), Some(arming::TYPE));
        let_go();
        assert!(!armed(viewer));
        assert_eq!(viewer.last_said(), tr("edit-mode-armed"));
        assert!(viewer.state.borrow().content_edit_mode);
        assert_eq!(selected(viewer), Some((0, "Source".into())));
        let cursor = with_session(viewer, |session| session.pages[0].highlights.cursor());
        assert!(cursor.is_none());
    }
    press_on(viewer, 0, TARGET);
    assert!(entries(viewer).is_empty(), "an ordinary press");
}

fn action_named(viewer: &Viewer, name: &str) -> gio::SimpleAction {
    (viewer.window())
        .and_then(|window| window.lookup_action(name))
        .and_then(|action| action.downcast().ok())
        .expect("the action is there")
}

#[gtk::test]
fn gtk_ui_doing_something_else_lets_go() {
    type Other = fn(&Viewer);
    let others: [(&str, Other); 6] = [
        ("leaving the mode", |viewer| {
            super::super::set_mode(viewer, false)
        }),
        ("an insert", |viewer| {
            super::super::set_insert_mode(viewer, Some(ContentInsertKind::Text))
        }),
        ("an annotation tool", |viewer| {
            viewer.annotation_buttons.create[0].1.set_active(true)
        }),
        ("a form field", |viewer| {
            crate::app::forms::set_field_kind(viewer, Some(crate::app::state::FieldKind::Text))
        }),
        ("an editor", |viewer| {
            block::retype_selected(viewer);
        }),
        ("a drawn signature", |viewer| {
            assert!(crate::app::signature::arm_a_blank_one(viewer))
        }),
    ];
    for (what, act) in others {
        let fixture = page();
        let viewer = fixture.viewer();
        choose(&fixture, SOURCE);
        press_button(viewer);
        assert!(armed(viewer));
        act(viewer);
        assert!(!armed(viewer), "{what}");
    }
}

#[gtk::test]
fn gtk_ui_the_painter_takes_over_from_an_armed_insert() {
    let fixture = page();
    let viewer = fixture.viewer();
    super::super::set_insert_mode(viewer, Some(ContentInsertKind::Image));
    // The page's menu selects while an insert is armed.
    let run = fixture.runs[0].clone();
    block::select(viewer, 0, run, Vec::new());
    press_button(viewer);
    assert!(armed(viewer));
    assert!(viewer.state.borrow().content_insert_mode.is_none());
    assert!(!viewer.insert_image_button.is_active());
}

/// No item gesture, handle or bar offers what the press will not do.
#[gtk::test]
fn gtk_ui_an_armed_press_moves_opens_and_offers_nothing() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, SOURCE);
    let offered = || super::super::quick_actions::target(&viewer.state.borrow()).is_some();
    assert!(offered());
    press_button(viewer);
    assert!(!offered());
    assert!(!begin_drag(viewer, 0, SQUARE, 4.0, false));
    assert!(!begin_drag(viewer, 0, SQUARE, 4.0, true));
    block::open_editor_at(viewer, 0, TARGET);
    with_session(viewer, |session| {
        assert!(session.content_editor.is_none());
        assert!(session.selected_path.is_none() && session.path_drag.is_none());
    });
}

/// The keys copy and give without arming, to one block or to several texts.
#[gtk::test]
fn gtk_ui_the_keys_copy_and_give_to_all_of_the_selected_text() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, SOURCE);
    key(viewer, COPY_FORMAT);
    assert!(!armed(viewer));
    let copied = viewer.last_said().to_string();
    assert_eq!(copied, with_keys("edit-format-copied", PASTE_FORMAT));
    assert!(copied.contains("Ctrl+Alt+V"), "{copied}");

    choose(&fixture, NOTHING);
    for point in [TARGET, PARAGRAPH, SQUARE] {
        shift_click(&fixture, point);
    }
    update_content_edit_controls(viewer);
    key(viewer, PASTE_FORMAT);

    assert_eq!(entries(viewer).len(), 1, "one step");
    for text in ["Target words", "The first line of it", "the third"] {
        assert_eq!(saved(viewer, 1, text), plain(30.0, 1.0, RED), "{text}");
    }
    let still = held(viewer);
    assert_eq!((still.runs.len(), still.paths.len()), (4, 1));
    undo(viewer);
    assert_eq!(saved(viewer, 1, "Target words"), plain(12.0, 0.0, BLACK));
    assert_eq!(saved(viewer, 1, "the third"), plain(10.0, 0.0, BLACK));
}

/// What the source has two of is not copied, and the text keeps its own.
#[gtk::test]
fn gtk_ui_what_is_mixed_in_the_source_is_left_as_it_is() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, TARGET);
    toggle(viewer, Style::Bold);
    choose(&fixture, NOTHING);
    for point in [TARGET, PARAGRAPH] {
        shift_click(&fixture, point);
    }
    update_content_edit_controls(viewer);
    key(viewer, COPY_FORMAT);
    choose(&fixture, SOURCE);
    key(viewer, PASTE_FORMAT);
    assert_eq!(saved(viewer, 1, "Source"), plain(30.0, 0.0, BLACK));
}

/// A colour that cannot be told is not copied as black.
#[gtk::test]
fn gtk_ui_a_colour_that_cannot_be_told_is_left_out() {
    let odd = b" /Pattern cs /P1 scn BT /F1 20 Tf 100 400 Td (Odd) Tj ET";
    let fixture = opened(document_of(&[PAGE, odd].concat()));
    let viewer = fixture.viewer();
    choose(&fixture, (110.0, 405.0));
    press_button(viewer);
    press_on(viewer, 0, SOURCE);
    assert_eq!(saved(viewer, 1, "Source"), plain(20.0, 0.0, RED));
}

#[gtk::test]
fn gtk_ui_the_same_format_again_is_no_step() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, SOURCE);
    key(viewer, COPY_FORMAT);
    key(viewer, PASTE_FORMAT);
    assert!(entries(viewer).is_empty(), "its own");
    choose(&fixture, TARGET);
    key(viewer, PASTE_FORMAT);
    assert_eq!(entries(viewer).len(), 1);
    let revision = with_session(viewer, |session| session.edit_revision);
    key(viewer, PASTE_FORMAT);
    assert_eq!(viewer.last_said(), tr("edit-format-same"));
    press_button(viewer);
    press_on(viewer, 0, SOURCE);
    assert_eq!(viewer.last_said(), tr("edit-format-same"));
    assert!(!armed(viewer), "the text has it, so the press did its work");
    assert_eq!(entries(viewer).len(), 1);
    let now = with_session(viewer, |session| session.edit_revision);
    assert_eq!(now, revision);
}

/// A look alone folds into the one the run has in the queue, where the last
/// entry is about another text: the right one stays selected.
#[gtk::test]
fn gtk_ui_a_look_that_folds_into_an_older_step_keeps_its_own_text_selected() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, TARGET);
    key(viewer, COPY_FORMAT);
    toggle(viewer, Style::Bold);
    choose(&fixture, SOURCE);
    key(viewer, PASTE_FORMAT);
    assert_eq!(entries(viewer).len(), 2);
    assert_eq!(selected(viewer), Some((0, "Source".into())));

    choose(&fixture, TARGET);
    key(viewer, PASTE_FORMAT);
    assert_eq!(entries(viewer).len(), 2, "folded into the first");
    assert_eq!(selected(viewer), Some((0, "Target words".into())));
    assert_eq!(saved(viewer, 1, "Target words"), plain(12.0, 0.0, BLACK));
    toggle(viewer, Style::Italic);
    assert!(saved(viewer, 1, "Target words").look.italic);
    assert!(!saved(viewer, 1, "Source").look.italic);
}

/// Format, another format, size, bold off, undone and done again.
#[gtk::test]
fn gtk_ui_formats_and_other_edits_follow_each_other_on_the_same_text() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, SOURCE);
    toggle(viewer, Style::Bold);
    toggle(viewer, Style::Underline);
    choose(&fixture, SOURCE);
    key(viewer, COPY_FORMAT);
    choose(&fixture, TARGET);
    key(viewer, PASTE_FORMAT);
    let first = saved(viewer, 1, "Target words");
    assert!(first.look.bold && first.look.underline && first.size == 30.0);
    toggle(viewer, Style::Bold);
    let regular = |size| Written {
        look: TextRunLook {
            bold: false,
            ..first.look
        },
        ..plain(size, 1.0, RED)
    };
    assert_eq!(saved(viewer, 1, "Target words"), regular(30.0));
    let size = &viewer.edit_panel.text_look.size;
    update_content_edit_controls(viewer);
    size.set_text("18");
    size.emit_activate();
    assert_eq!(saved(viewer, 1, "Target words"), regular(18.0));
    key(viewer, PASTE_FORMAT);
    assert_eq!(saved(viewer, 1, "Target words"), first);
    let steps = with_session(viewer, |session| {
        let document = session.document_model.as_ref().expect("a model");
        document.pending_edits.undo_depth()
    });
    let mut undone = 0;
    while with_session(viewer, |session| {
        let document = session.document_model.as_ref().expect("a model");
        document.pending_edits.undo_depth() > 0
    }) {
        undo(viewer);
        undone += 1;
    }
    assert_eq!(undone, steps);
    assert_eq!(saved(viewer, 1, "Target words"), plain(12.0, 0.0, BLACK));
    for _ in 0..steps {
        redo(viewer);
    }
    assert_eq!(saved(viewer, 1, "Target words"), first);
}

#[gtk::test]
fn gtk_ui_the_open_editor_is_copied_from_while_its_text_is_as_it_was() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, SOURCE);
    block::retype_selected(viewer);
    update_content_edit_controls(viewer);
    key(viewer, COPY_FORMAT);
    with_session(viewer, |session| assert!(session.content_editor.is_some()));

    press_button(viewer);
    assert!(armed(viewer));
    with_session(viewer, |session| assert!(session.content_editor.is_none()));
    assert_eq!(selected(viewer), Some((0, "Source".into())));
    press_on(viewer, 0, TARGET);
    assert_eq!(entries(viewer).len(), 1);
    assert_eq!(saved(viewer, 1, "Target words"), plain(30.0, 1.0, RED));
}

#[gtk::test]
fn gtk_ui_a_text_of_a_group_is_given_the_format_alone_and_the_group_is_selected() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[TARGET, PARAGRAPH]);
    choose(&fixture, NOTHING);
    choose(&fixture, SOURCE);
    press_button(viewer);
    press_on(viewer, 0, TARGET);
    assert_eq!(entries(viewer).len(), 1);
    assert_eq!(saved(viewer, 1, "Target words"), plain(30.0, 1.0, RED));
    assert_eq!(saved(viewer, 1, "the third"), plain(10.0, 0.0, BLACK));
    assert_eq!(held(viewer).runs.len(), 4, "the whole group");
}

/// The format goes along to another tab; the armed painter does not, nor is
/// it armed again back in the first.
#[gtk::test]
fn gtk_ui_another_tab_takes_the_format_but_not_the_armed_painter() {
    let files = FileDocument::with_a_copy("painter-tabs", &mut document_of(PAGE));
    let viewer = &files.built.viewer;
    crate::app::content_edit::open_edit_pdf(viewer);
    press_on(viewer, 0, SOURCE);
    press_button(viewer);
    assert!(armed(viewer));

    switch_to(viewer, 0);
    assert!(!armed(viewer));
    press_on(viewer, 0, TARGET);
    assert!(entries(viewer).is_empty(), "an ordinary press");
    files.set_preview_in_flight(true);
    key(viewer, PASTE_FORMAT);
    assert_eq!(saved(viewer, 1, "Target words"), plain(30.0, 1.0, RED));
    files.set_preview_in_flight(false);
    assert_eq!(items(viewer, 0).runs.len(), 5);

    switch_to(viewer, 1);
    assert!(!armed(viewer));
    assert!(entries(viewer).is_empty());
}

/// A field takes its own keys; the button stays, since a click moves no
/// focus.
#[gtk::test]
fn gtk_ui_the_keys_stand_down_for_a_field_and_without_text() {
    let fixture = page();
    let viewer = fixture.viewer();
    update_content_edit_controls(viewer);
    for shortcut in [COPY_FORMAT, PASTE_FORMAT] {
        assert!(!enabled(viewer, shortcut), "nothing is selected");
    }
    assert!(!viewer.copy_format.is_sensitive());
    let tooltip = viewer.copy_format.tooltip_text().unwrap_or_default();
    assert!(tooltip.ends_with(&tr("edit-format-no-text")), "{tooltip}");

    crate::app::content_edit::open_edit_pdf(viewer);
    choose(&fixture, SOURCE);
    assert!(enabled(viewer, COPY_FORMAT) && enabled(viewer, PASTE_FORMAT));
    assert!(viewer.edit_panel.text_look.size.grab_focus());
    assert!(!enabled(viewer, COPY_FORMAT) && !enabled(viewer, PASTE_FORMAT));
    assert!(viewer.copy_format.is_sensitive());

    choose(&fixture, SQUARE);
    assert!(!viewer.copy_format.is_sensitive(), "a shape has no format");
}

#[gtk::test]
fn gtk_ui_the_button_is_named_in_both_languages_and_does_not_widen_the_panel() {
    for language in [Language::English, Language::Spanish] {
        let _language = speak(language);
        let fixture = page();
        let viewer = fixture.viewer();
        crate::app::content_edit::open_edit_pdf(viewer);
        choose(&fixture, SOURCE);
        let button = &viewer.copy_format;
        let name = match language {
            Language::English => "Copy format",
            Language::Spanish => "Copiar formato",
        };
        assert_eq!(button.label().as_deref(), Some(name));
        assert_eq!(accessible_label_mismatch(button, name), None);
        let width = || {
            pump_for(std::time::Duration::from_millis(50));
            let card = button.parent().expect("the card");
            card.measure(gtk::Orientation::Horizontal, -1).0
        };
        let with = width();
        button.set_visible(false);
        assert!(with <= width(), "{language:?}");
    }
}

#[test]
fn every_message_exists_in_both_languages() {
    for key in [
        "edit-format-copy",
        "edit-format-copy-tooltip",
        "edit-format-paste",
        "edit-format-copied",
        "edit-format-armed",
        "edit-format-done",
        "edit-format-same",
        "edit-format-none",
        "edit-format-no-text",
        "edit-format-editing",
        "edit-format-mixed",
        refusal_key(TextStyleRefusal::SizeOutOfRange),
        refusal_key(TextStyleRefusal::LetterSpacingOutOfRange),
    ] {
        for language in [Language::English, Language::Spanish] {
            assert!(has_message(language, key), "{key} in {language:?}");
        }
    }
}

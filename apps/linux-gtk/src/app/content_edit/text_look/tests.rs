//! The rows through their widgets: what they say of each selection, one undo
//! step per change, what stays selected, and what greys them.

use gtk::prelude::*;
use pdf_document::Color;
use pdf_render::PageRotation;

use super::*;
use crate::app::content_edit::duplicate::duplicate_by;
use crate::app::content_edit::locks::act::toggle as toggle_lock;
use crate::app::content_edit::test_support::Fixture;
use crate::app::content_edit::tracked::testing::{
    click, deselect, document_of, generation, group, held, open, redo, run, settle, shift_click,
    undo, with_session,
};
use crate::app::content_edit::{block, editor, offers};
use crate::app::i18n::{has_message, speak, Language};
use crate::app::test_fixtures::{forbid_checkpoints, saved_bytes};
use crate::app::test_support::{accessible_label_mismatch, pump_for, wait_until};

const RED: Color = Color { r: 255, g: 0, b: 0 };
const BLUE: Color = Color { r: 0, g: 0, b: 255 };
const BLACK: Color = Color { r: 0, g: 0, b: 0 };

/// A three-line paragraph at 12 on 15, a blue word at 20, a word in a colour
/// with no RGB, an invisible one, and a square.
const PAGE: &[u8] = b"BT /F1 12 Tf 15 TL 100 700 Td (The first line of it) Tj \
T* (the second line of) Tj T* (the third) Tj ET \
0 0 1 rg BT /F1 20 Tf 100 500 Td (Blue) Tj ET \
/Pattern cs /P1 scn BT /F1 20 Tf 300 500 Td (Odd) Tj ET 0 g \
BT 3 Tr /F1 20 Tf 100 400 Td (Ghost) Tj ET BT 0 Tr ET 200 300 60 40 re f";
const PARAGRAPH: (f64, f64) = (120.0, 704.0);
const WORD: (f64, f64) = (110.0, 505.0);
const ODD: (f64, f64) = (310.0, 505.0);
const GHOST: (f64, f64) = (110.0, 405.0);
const SQUARE: (f64, f64) = (230.0, 320.0);

fn page() -> Fixture {
    let fixture = Fixture::opened_page(PAGE, PageRotation::None);
    hold_refresh(fixture.viewer());
    fixture
}

/// Held back so an edit queues its refresh instead of reopening the file.
fn hold_refresh(viewer: &Viewer) {
    viewer.state.borrow_mut().preview_refresh_in_flight = true;
}

fn rows(viewer: &Viewer) -> &TextLookRows {
    &viewer.edit_panel.text_look
}

fn choose(fixture: &Fixture, point: (f64, f64)) {
    click(fixture, point);
    update_content_edit_controls(fixture.viewer());
}

/// Selects the items at `points` together.
fn pick(fixture: &Fixture, points: &[(f64, f64)]) {
    deselect(fixture);
    for point in points {
        shift_click(fixture, *point);
    }
}

/// What the card says, row by row; a hidden row is nothing.
fn said(viewer: &Viewer) -> [String; 5] {
    let rows = rows(viewer);
    let of = |reading: &Reading| {
        let shown = reading.value.get_visible() && reading.caption.get_visible();
        if shown {
            reading.value.text().to_string()
        } else {
            String::new()
        }
    };
    [
        of(&rows.font),
        rows.size.text().to_string(),
        rows.color_text.text().to_string(),
        of(&rows.alignment),
        of(&rows.spacing),
    ]
}

fn type_size(viewer: &Viewer, text: &str) {
    rows(viewer).size.set_text(text);
    rows(viewer).size.emit_activate();
}

fn color(viewer: &Viewer, color: Color) {
    let (runs, look) = still_selected(viewer).expect("a text");
    let now = match look.color {
        Shared::One(color) => color,
        Shared::Mixed => None,
    };
    apply_color(viewer, &runs, now, color);
}

fn steps(viewer: &Viewer) -> usize {
    with_session(viewer, |session| {
        let document = session.document_model.as_ref().expect("a model");
        document.pending_edits.undo_depth()
    })
}

fn is_open(viewer: &Viewer) -> [bool; 2] {
    let rows = rows(viewer);
    [rows.size.is_sensitive(), rows.color.is_sensitive()]
}

/// How each text of the saved file looks: what it says, size and colour.
fn saved(viewer: &Viewer) -> Vec<(String, f64, Option<Color>)> {
    let bytes = with_session(viewer, |session| saved_bytes(session));
    let file = lopdf::Document::load_mem(&bytes).expect("the file loads");
    let page = file.get_pages()[&1];
    let runs = pdf_edit::read_page_content(&file, pdf_document::PageId(0))
        .expect("the page reads")
        .text_runs;
    let offers = pdf_edit::text_style_offer(&file, page, &runs).expect("the runs are there");
    (runs.into_iter().zip(offers))
        .map(|(run, offer)| {
            let known = offer.style.fill_known;
            let color = known.then(|| read::color_of(offer.style.fill_rgb));
            (run.text, offer.style.font_size, color)
        })
        .collect()
}

fn saved_as(viewer: &Viewer, text: &str) -> (f64, Option<Color>) {
    let saved = saved(viewer);
    let found = saved.iter().find(|(says, ..)| says == text);
    let (_, size, color) = found.expect("the text is in the file");
    (*size, *color)
}

#[gtk::test]
fn gtk_ui_the_rows_say_what_the_selected_text_looks_like() {
    let fixture = page();
    let viewer = fixture.viewer();
    update_content_edit_controls(viewer);
    assert!(!rows(viewer).root.get_visible(), "nothing is selected");

    choose(&fixture, PARAGRAPH);
    assert!(rows(viewer).root.get_visible());
    assert_eq!(
        said(viewer),
        ["Helvetica", "12", "#000000", "Left", "15 pt"]
    );
    assert_eq!(is_open(viewer), [true, true]);
    assert!(!rows(viewer).refusal.get_visible());

    choose(&fixture, WORD);
    assert_eq!(said(viewer), ["Helvetica", "20", "#0000FF", "", ""]);
    choose(&fixture, SQUARE);
    assert!(!rows(viewer).root.get_visible(), "a shape has no font");
}

#[gtk::test]
fn gtk_ui_a_size_and_a_colour_are_one_step_each_and_the_text_stays_selected() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, WORD);

    type_size(viewer, "20");
    type_size(viewer, " 20,00 pt");
    color(viewer, BLUE);
    assert_eq!(steps(viewer), 0, "what it has already is no edit");

    type_size(viewer, "30,5");
    assert_eq!(steps(viewer), 1);
    assert_eq!(said(viewer)[..3], ["Helvetica", "30.5", "#0000FF"]);
    color(viewer, RED);
    assert_eq!(steps(viewer), 2);
    assert_eq!(said(viewer)[..3], ["Helvetica", "30.5", "#FF0000"]);
    assert_eq!(saved_as(viewer, "Blue"), (30.5, Some(RED)));
    assert_eq!(viewer.state.borrow().recent_colors.colors()[0], RED);

    // The selection is the text as it is now, so it can be moved on.
    let height = with_session(viewer, |session| {
        session
            .selected_text_block
            .as_ref()
            .expect("a block")
            .run
            .bbox
            .height
    });
    assert!((height - 30.5).abs() < 1e-6);
    assert_eq!(saved_as(viewer, "The first line of it").0, 12.0);
}

#[gtk::test]
fn gtk_ui_a_paragraph_grows_with_its_line_spacing() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, PARAGRAPH);
    for (size, spacing) in [("24", "30 pt"), ("4", "5 pt"), ("12", "15 pt")] {
        type_size(viewer, size);
        assert_eq!(said(viewer)[1..], [size, "#000000", "Left", spacing]);
        land_refresh(viewer);
        assert_eq!(said(viewer)[1], size, "and once the page is read again");
    }
    assert_eq!(steps(viewer), 3);
}

/// What a landed refresh does to the session (`write::preview::swap`), then
/// the pages read again.
fn land_refresh(viewer: &Viewer) {
    with_session(viewer, |session| {
        for page in &mut session.pages {
            page.content = None;
        }
        session.selected_text_block = None;
    });
    update_content_edit_controls(viewer);
    crate::app::content_edit::reload_after_refresh(viewer);
}

#[gtk::test]
fn gtk_ui_what_is_no_size_puts_the_field_back() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, WORD);
    for typed in ["", "big", "0", "1001", "-3"] {
        type_size(viewer, typed);
        assert_eq!(rows(viewer).size.text(), "20", "{typed:?}");
        assert_eq!(viewer.last_said(), tr("edit-text-look-size-invalid"));
    }
    assert_eq!(steps(viewer), 0);

    // Typed for one text, it does not land on the next.
    rows(viewer).size.set_text("40");
    choose(&fixture, PARAGRAPH);
    rows(viewer).size.emit_activate();
    assert_eq!((steps(viewer), said(viewer)[1].as_str()), (0, "12"));
}

/// The field commits a moment after the focus leaves it: by then another
/// text may be selected, or another document in front, and the rows may not
/// have been written for it yet.
#[gtk::test]
fn gtk_ui_a_size_typed_for_one_text_does_not_land_on_the_next() {
    type Next = fn(&Viewer);
    let nexts: [(&str, Next); 3] = [
        ("another text", |viewer| {
            let run = run(viewer, "Odd");
            with_session(viewer, |session| {
                let held = session.selected_text_block.as_mut().expect("a block");
                (held.run, held.block) = (run, Vec::new());
            });
        }),
        ("another document", |viewer| {
            viewer.state.borrow_mut().session_id += 1;
        }),
        ("an open editor", |viewer| {
            let (field, written) = (rows(viewer).size.clone(), &rows(viewer).written);
            let held = written.of.borrow().clone();
            block::retype_selected(viewer);
            *written.of.borrow_mut() = held;
            field.set_sensitive(true);
            field.set_text("40");
        }),
    ];
    for (name, next) in nexts {
        let fixture = page();
        let viewer = fixture.viewer();
        choose(&fixture, WORD);
        rows(viewer).size.set_text("40");
        next(viewer);
        rows(viewer).size.emit_activate();
        assert_eq!(steps(viewer), 0, "{name}");
        assert_ne!(rows(viewer).size.text(), "40", "{name}");
    }
}

/// The dialog that asks for a colour, once it is up.
#[allow(deprecated)]
fn color_dialog(viewer: &Viewer) -> gtk::ColorChooserDialog {
    let find = || {
        let window = viewer.window().expect("a window");
        gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk::ColorChooserDialog>().ok())
            .find(|dialog| {
                dialog.is_visible() && dialog.transient_for().as_ref() == Some(window.upcast_ref())
            })
    };
    assert!(wait_until(|| find().is_some()), "the dialog comes up");
    find().expect("the dialog")
}

/// The colour picked goes to the text it was asked for, or to nothing when
/// that was edited or another file opened while the dialog was up.
#[gtk::test]
#[allow(deprecated)]
fn gtk_ui_a_colour_picked_too_late_is_dropped() {
    type Meanwhile = fn(&Viewer);
    let cases: [(Meanwhile, usize); 3] = [
        (|_| {}, 1),
        (|viewer| type_size(viewer, "30"), 1),
        (|viewer| viewer.state.borrow_mut().generation += 1, 0),
    ];
    for (at, (meanwhile, expected)) in cases.into_iter().enumerate() {
        let fixture = page();
        let viewer = fixture.viewer();
        fixture.built.window.present();
        choose(&fixture, WORD);
        rows(viewer).color.emit_clicked();
        let dialog = color_dialog(viewer);
        let title = dialog.title().unwrap_or_default();
        assert_eq!(title, tr("edit-text-look-color-title"));
        meanwhile(viewer);
        dialog.set_rgba(&gtk::gdk::RGBA::new(1.0, 0.0, 0.0, 1.0));
        dialog.response(gtk::ResponseType::Ok);
        pump_for(std::time::Duration::from_millis(100));
        assert_eq!(steps(viewer), expected, "{at}");
        let red = saved_as(viewer, "Blue").1 == Some(RED);
        assert_eq!(red, at == 0, "{at}");
    }
}

#[gtk::test]
fn gtk_ui_a_document_that_may_not_be_edited_greys_the_rows() {
    use crate::app::state::ContentEditAccess;
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, WORD);
    let runs = still_selected(viewer).expect("a text").0;
    with_session(viewer, |session| {
        session.content_edit_access = ContentEditAccess::Forbidden;
    });
    let reason = viewer.content_edit_refusal().expect("a reason");
    refresh(viewer);
    assert_eq!(said(viewer)[1], "20", "still there to read");
    assert_eq!(is_open(viewer), [false, false]);
    assert_eq!(rows(viewer).refusal.text(), reason);
    assert!(!change(viewer, &runs, Some(30.0), None));
    assert_eq!(steps(viewer), 0);
    assert_eq!(viewer.last_said(), reason);
}

/// A word that comes to cover a smaller one is still the one that is
/// selected.
#[gtk::test]
fn gtk_ui_a_word_grown_over_a_smaller_one_stays_selected() {
    // The small one is where the middle of the large one will be.
    let fixture = Fixture::opened_page(
        b"BT /F1 12 Tf 100 500 Td (Grows) Tj ET BT /F1 8 Tf 168 512.5 Td (tiny word here) Tj ET",
        PageRotation::None,
    );
    let viewer = fixture.viewer();
    hold_refresh(viewer);
    choose(&fixture, (110.0, 505.0));
    for size in ["60", "70"] {
        type_size(viewer, size);
        assert_eq!(said(viewer)[1], size);
        land_refresh(viewer);
        assert_eq!(said(viewer)[1], size);
    }
    assert_eq!(steps(viewer), 2);
    assert_eq!(saved_as(viewer, "Grows").0, 70.0);
    assert_eq!(saved_as(viewer, "tiny word here").0, 8.0);
}

/// A heading given the size of the text under it reads as its first line, and
/// is still all that is selected, for the rows and for the toggles.
#[gtk::test]
fn gtk_ui_a_heading_resized_to_its_text_is_changed_alone() {
    let fixture = Fixture::opened_page(
        b"BT /F1 18 Tf 15 TL 100 700 Td (A heading of it) Tj /F1 12 Tf \
T* (the first line of) Tj T* (the second one) Tj ET",
        PageRotation::None,
    );
    let viewer = fixture.viewer();
    hold_refresh(viewer);
    choose(&fixture, (110.0, 705.0));
    let held = || {
        with_session(viewer, |session| {
            target(session).expect("a text").runs.len()
        })
    };
    assert_eq!(held(), 1);
    type_size(viewer, "12");
    assert_eq!(held(), 1);
    land_refresh(viewer);
    assert_eq!(held(), 1);
    crate::app::content_edit::style_toggles::toggle(
        viewer,
        crate::app::content_edit::style_toggles::Style::Underline,
    );
    land_refresh(viewer);
    assert_eq!(held(), 1);
    color(viewer, RED);
    assert_eq!(saved_as(viewer, "A heading of it"), (12.0, Some(RED)));
    assert_eq!(saved_as(viewer, "the first line of"), (12.0, Some(BLACK)));
}

/// What is clicked before the refresh lands is what is selected then.
#[gtk::test]
fn gtk_ui_a_shape_clicked_before_the_refresh_lands_stays_selected() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, WORD);
    type_size(viewer, "30");
    choose(&fixture, SQUARE);
    assert!(!rows(viewer).root.get_visible(), "the rows are for text");
    crate::app::content_edit::style_toggles::restore_selection(viewer);
    with_session(viewer, |session| {
        assert!(session.selected_path.is_some());
        assert!(session.selected_text_block.is_none());
    });
    assert!(!rows(viewer).root.get_visible());
}

/// Texts, and a shape with them: the rows are about the texts, and what was
/// selected stays selected where it is.
#[gtk::test]
fn gtk_ui_several_texts_that_differ_are_mixed_until_a_value_is_set() {
    let fixture = page();
    let viewer = fixture.viewer();
    pick(&fixture, &[PARAGRAPH, WORD, SQUARE]);
    update_content_edit_controls(viewer);
    assert_eq!(said(viewer), ["Helvetica", "", "Mixed", "", ""]);
    let placeholder = rows(viewer).size.placeholder_text();
    assert_eq!(placeholder.as_deref(), Some("Mixed"));
    type_size(viewer, "");
    assert_eq!(steps(viewer), 0);

    type_size(viewer, "16");
    assert_eq!((steps(viewer), said(viewer)[1].as_str()), (1, "16"));
    color(viewer, RED);
    assert_eq!((steps(viewer), said(viewer)[2].as_str()), (2, "#FF0000"));
    for text in ["The first line of it", "the third", "Blue"] {
        assert_eq!(saved_as(viewer, text), (16.0, Some(RED)), "{text}");
    }
    assert_eq!(saved_as(viewer, "Odd").0, 20.0);
    with_session(viewer, |session| {
        let held = &session.content_selection.as_ref().expect("kept").members;
        assert_eq!((held.runs.len(), held.paths.len()), (4, 1));
        let shown = image::pending_content(session, held.runs[0].page).expect("the page");
        for run in &held.runs {
            assert_eq!(shown.text_run(run.id), Some(run));
        }
    });
}

/// The same where the edit has to write the queue first, which gives every
/// item another name.
#[gtk::test]
fn gtk_ui_a_selection_outlives_a_checkpoint() {
    let fixture = page();
    let viewer = fixture.viewer();
    let line = Selection {
        runs: vec![run(viewer, "Blue")],
        ..Selection::default()
    };
    duplicate_by(viewer, 0, &line, (0.0, 100.0));
    settle(viewer);
    pick(&fixture, &[(105.0, 605.0), WORD, SQUARE]);
    update_content_edit_controls(viewer);
    let before = generation(viewer);

    type_size(viewer, "17");

    assert!(generation(viewer) > before, "{}", viewer.last_said());
    assert_eq!(said(viewer)[1], "17");
    let held = with_session(viewer, |session| {
        let held = session.content_selection.as_ref().expect("kept");
        (held.members.runs.len(), held.members.paths.len())
    });
    assert_eq!(held, (2, 1));
    let saved = saved(viewer);
    let both = saved.iter().filter(|(text, ..)| text == "Blue");
    assert_eq!(
        both.map(|(_, size, _)| *size).collect::<Vec<_>>(),
        [17.0; 2]
    );
}

/// A group is found again however its text grows, and undone with it.
#[gtk::test]
fn gtk_ui_grouped_text_stays_grouped() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[WORD, SQUARE]);
    type_size(viewer, "35");
    assert_eq!((steps(viewer), said(viewer)[1].as_str()), (1, "35"));
    let members = |viewer: &Viewer| {
        deselect(&fixture);
        click(&fixture, WORD);
        let held = held(viewer);
        (held.runs.len(), held.paths.len())
    };
    settle(viewer);
    assert_eq!(members(viewer), (1, 1));
    undo(viewer);
    assert_eq!(members(viewer), (1, 1));
}

/// Each document's own text is on the card, whatever tab is in front.
#[gtk::test]
fn gtk_ui_the_rows_follow_the_tab_in_front() {
    let mut first = document_of(PAGE);
    let files = open("text-look-tabs", &mut first);
    let viewer = &files.built.viewer;
    crate::app::content_edit::open_edit_pdf(viewer);
    select_line(viewer, "Blue");
    let path = files.folder.join("second.pdf");
    let mut second = document_of(b"BT /F1 9 Tf 100 500 Td (Nine) Tj ET");
    second.save(&path).expect("the file is written");
    files.open(crate::app::state::DocumentSource::File(path));
    assert!(!rows(viewer).root.get_visible(), "nothing selected here");
    crate::app::content_edit::open_edit_pdf(viewer);
    select_line(viewer, "Nine");
    assert_eq!(said(viewer)[1], "9");
    rows(viewer).size.set_text("50");

    crate::app::tabs::switch_to(viewer, 0);
    select_line(viewer, "Blue");
    assert_eq!(said(viewer)[1], "20", "what was half typed is dropped");
    rows(viewer).size.emit_activate();
    assert_eq!(steps(viewer), 0, "typed for the other document");
}

/// A block waited for in one document says nothing of the next one, even at
/// the same edit.
#[gtk::test]
fn gtk_ui_the_rows_do_not_wait_for_another_documents_text() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, WORD);
    type_size(viewer, "30");
    with_session(viewer, |session| session.selected_text_block = None);
    refresh(viewer);
    assert!(rows(viewer).root.get_visible(), "about to be back");
    viewer.state.borrow_mut().session_id += 1;
    refresh(viewer);
    assert!(!rows(viewer).root.get_visible());
}

fn select_line(viewer: &Viewer, text: &str) {
    let run = run(viewer, text);
    block::select(viewer, 0, run.clone(), vec![run]);
}

/// A colour that cannot be told is said to be unknown, and can be replaced.
#[gtk::test]
fn gtk_ui_an_unknown_colour_is_not_called_black() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, ODD);
    assert_eq!(said(viewer)[2], "Unknown");
    assert!(!rows(viewer).chip.get_visible());
    color(viewer, BLACK);
    assert_eq!((steps(viewer), said(viewer)[2].as_str()), (1, "#000000"));
}

#[gtk::test]
fn gtk_ui_text_that_cannot_change_keeps_its_values_and_says_why() {
    let fixture = page();
    let viewer = fixture.viewer();
    let says = |key: &str| {
        let rows = rows(viewer);
        assert_eq!(is_open(viewer), [false, false], "{key}");
        assert!(rows.refusal.get_visible());
        assert_eq!(rows.refusal.text(), tr(key));
        for control in [
            rows.size.upcast_ref::<gtk::Widget>(),
            rows.color.upcast_ref(),
        ] {
            let tooltip = control.tooltip_text().unwrap_or_default();
            assert!(tooltip.contains(&tr(key)), "{tooltip}");
        }
    };
    choose(&fixture, GHOST);
    says("edit-text-look-invisible");
    assert_eq!(said(viewer)[1], "20");

    choose(&fixture, WORD);
    let runs = still_selected(viewer).expect("a text").0;
    toggle_lock(viewer);
    update_content_edit_controls(viewer);
    says(locks::LOCKED);
    assert_eq!(said(viewer)[..3], ["Helvetica", "20", "#0000FF"]);
    assert!(!change(viewer, &runs, Some(30.0), None));
    assert_eq!(steps(viewer), 0);
    assert_eq!(viewer.last_said(), tr(locks::LOCKED));
    toggle_lock(viewer);
    update_content_edit_controls(viewer);
    assert_eq!(is_open(viewer), [true, true]);
}

/// The values of the text in the open editor are there to read, and what is
/// typed in it is not touched.
#[gtk::test]
fn gtk_ui_the_open_editor_greys_the_rows_and_keeps_its_text() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, WORD);
    block::retype_selected(viewer);
    update_content_edit_controls(viewer);
    let field = with_session(viewer, |session| {
        session
            .content_editor
            .as_ref()
            .expect("an editor")
            .field
            .clone()
    });
    let crate::app::state::EditorField::Line(entry) = field else {
        panic!("one line opens an entry");
    };
    entry.set_text("Bluer");
    update_content_edit_controls(viewer);
    assert_eq!(said(viewer)[..3], ["Helvetica", "20", "#0000FF"]);
    assert_eq!(is_open(viewer), [false, false]);
    assert_eq!(rows(viewer).refusal.text(), tr("edit-text-look-editing"));
    type_size(viewer, "40");
    assert_eq!((steps(viewer), entry.text().as_str()), (0, "Bluer"));
    editor::cancel(viewer);
}

/// The box opens at the size and in the colour the text has now, not the
/// file's.
#[gtk::test]
fn gtk_ui_the_editor_opens_in_the_new_look() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, WORD);
    type_size(viewer, "40");
    color(viewer, RED);
    block::retype_selected(viewer);
    with_session(viewer, |session| {
        let editor = session.content_editor.as_ref().expect("an editor");
        let look = &editor.camouflage.as_ref().expect("camouflaged").look;
        assert_eq!(look.colour, [1.0, 0.0, 0.0]);
        assert_eq!(look.size_pt, 40.0);
    });
    editor::cancel(viewer);
}

#[gtk::test]
fn gtk_ui_undo_and_redo_are_read_again() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, WORD);
    type_size(viewer, "40");
    for (forth, size) in [(false, "20"), (true, "40")] {
        (if forth { redo } else { undo })(viewer);
        choose(&fixture, WORD);
        assert_eq!(said(viewer)[1], size);
    }
}

/// Without a checkpoint the queue still takes one change after another.
#[gtk::test]
fn gtk_ui_a_session_that_may_not_checkpoint_changes_text_too() {
    let fixture = page();
    let viewer = fixture.viewer();
    with_session(viewer, forbid_checkpoints);
    choose(&fixture, WORD);
    for size in ["40", "10"] {
        type_size(viewer, size);
        assert_eq!(said(viewer)[1], size, "{}", viewer.last_said());
    }
    assert_eq!(steps(viewer), 2);
}

/// Asking copies the document: once for each selection and edit, with what
/// the rest of the panel asks.
#[gtk::test]
fn gtk_ui_the_page_is_asked_once_and_not_while_typing() {
    let fixture = page();
    let viewer = fixture.viewer();
    assert_eq!(offers::queries_of(|| choose(&fixture, WORD)), 1);
    let typing = offers::queries_of(|| {
        for text in ["2", "24", "24.5"] {
            rows(viewer).size.set_text(text);
            update_content_edit_controls(viewer);
        }
    });
    assert_eq!(typing, 0);
    assert_eq!(
        rows(viewer).size.text(),
        "24.5",
        "a refresh leaves it alone"
    );
    assert_eq!(offers::queries_of(|| rows(viewer).size.emit_activate()), 1);
}

/// Leaving the field commits, and nothing takes the cursor or scrolls.
#[gtk::test]
fn gtk_ui_the_field_commits_on_leaving_and_keeps_the_cursor_on_enter() {
    let fixture = page();
    let viewer = fixture.viewer();
    let window = &fixture.built.window;
    crate::app::content_edit::open_edit_pdf(viewer);
    let focus = || gtk::prelude::GtkWindowExt::focus(window);
    let before = focus();
    choose(&fixture, WORD);
    assert_eq!(focus(), before, "showing the rows leaves the focus alone");
    let entry = &rows(viewer).size;
    assert!(entry.grab_focus());
    type_size(viewer, "30");
    entry.set_text("35");
    land_refresh(viewer);
    assert!(rows(viewer).has_cursor(), "kept over the refresh");
    assert_eq!(entry.text(), "35", "with what was typed since");
    gtk::prelude::RootExt::set_focus(window, None::<&gtk::Widget>);
    assert!(
        wait_until(|| steps(viewer) == 2),
        "the focus leaving commits"
    );
    assert_eq!(said(viewer)[1], "35");
}

#[gtk::test]
fn gtk_ui_the_rows_are_named_in_both_languages_and_do_not_widen_the_panel() {
    for language in [Language::English, Language::Spanish] {
        let _language = speak(language);
        let fixture = page();
        let viewer = fixture.viewer();
        let width = || {
            pump_for(std::time::Duration::from_millis(50));
            viewer
                .edit_panel
                .text_hint
                .parent()
                .expect("the card")
                .measure(Orientation::Horizontal, -1)
                .0
        };
        let before = width();
        for point in [PARAGRAPH, GHOST, ODD] {
            choose(&fixture, point);
            assert!(width() <= before, "{language:?}: {} > {before}", width());
        }
        choose(&fixture, WORD);
        let rows = rows(viewer);
        let color = tr_args("edit-text-look-color-name", &[("color", "#0000FF".into())]);
        for (control, name) in [
            (
                rows.size.upcast_ref::<gtk::Widget>(),
                tr("edit-text-look-size-name"),
            ),
            (rows.color.upcast_ref(), color),
        ] {
            assert_eq!(accessible_label_mismatch(control, &name), None);
        }
    }
}

#[test]
fn every_message_exists_in_both_languages() {
    let more = [
        "edit-text-look-reading",
        "edit-text-look-size-name",
        "edit-text-look-size-name-mixed",
        "edit-text-look-color-name",
        "edit-text-look-done",
        "edit-text-look-color-title",
        "edit-text-look-editing",
    ];
    for key in message_keys().into_iter().chain(more) {
        for language in [Language::English, Language::Spanish] {
            assert!(has_message(language, key), "{key} in {language:?}");
        }
    }
}

/// A block alone, a copy still in the queue: the first size has to write the
/// queue first, and the ones after it still go to that same text.
#[gtk::test]
fn gtk_ui_a_block_outlives_a_checkpoint_and_takes_another_size() {
    let fixture = page();
    let viewer = fixture.viewer();
    let line = Selection {
        runs: vec![run(viewer, "Blue")],
        ..Selection::default()
    };
    duplicate_by(viewer, 0, &line, (0.0, 100.0));
    settle(viewer);
    deselect(&fixture);
    choose(&fixture, (105.0, 605.0));
    let before = generation(viewer);
    let sizes = || {
        let blue = saved(viewer)
            .into_iter()
            .filter(|(says, ..)| says == "Blue");
        blue.map(|(_, size, _)| size).collect::<Vec<_>>()
    };
    let at = || {
        with_session(viewer, |session| {
            let held = session.selected_text_block.as_ref().expect("a block");
            (held.run.text.clone(), held.run.bbox.y > 550.0)
        })
    };

    type_size(viewer, "17");

    assert!(generation(viewer) > before, "{}", viewer.last_said());
    assert_eq!(said(viewer)[1], "17");
    assert_eq!(at(), ("Blue".to_string(), true));
    assert_eq!(sizes(), [20.0, 17.0]);
    type_size(viewer, "23");
    assert_eq!(sizes(), [20.0, 23.0]);
    land_refresh(viewer);
    assert_eq!(said(viewer)[1], "23");
    assert_eq!(at(), ("Blue".to_string(), true));
    type_size(viewer, "31");
    assert_eq!(sizes(), [20.0, 31.0]);
}

//! The rows through their widgets: what they say of each selection, one undo
//! step per change, what stays selected, and what greys them.

mod family;
mod spacing;

use gtk::prelude::*;
use pdf_document::Color;
use pdf_edit::Alignment;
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
    let font = rows
        .font
        .selected_item()
        .and_downcast::<gtk::StringObject>();
    [
        font.expect("a font").string().to_string(),
        rows.size.text().to_string(),
        rows.color_text.text().to_string(),
        aligned(rows).unwrap_or_default(),
        if rows.spacing.get_visible() {
            rows.spacing.text().to_string()
        } else {
            String::new()
        },
    ]
}

/// What the one button that is down says; none is down where none is shown.
fn aligned(rows: &TextLookRows) -> Option<String> {
    let down = rows.alignment.iter().filter(|button| button.is_active());
    let down: Vec<_> = down.filter(|button| button.is_visible()).collect();
    assert!(down.len() <= 1, "one edge at a time");
    let shown = down
        .first()
        .filter(|button| button.parent().is_some_and(|row| row.get_visible()));
    shown.and_then(|button| Some(button.label()?.to_string()))
}

/// A press of the button of `alignment`, as a click or the space bar makes.
fn press(viewer: &Viewer, alignment: Alignment) {
    rows(viewer).alignment[alignment as usize].emit_clicked();
}

fn type_spacing(viewer: &Viewer, text: &str) {
    rows(viewer).spacing.set_text(text);
    rows(viewer).spacing.emit_activate();
}

fn type_size(viewer: &Viewer, text: &str) {
    rows(viewer).size.set_text(text);
    rows(viewer).size.emit_activate();
}

fn sized(size: f64) -> Change {
    Change {
        size: Some(size),
        ..Change::default()
    }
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
    assert_eq!(said(viewer), ["Helvetica", "12", "#000000", "Left", "15"]);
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
    for (size, spacing) in [("24", "30"), ("4", "5"), ("12", "15")] {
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
        viewer.info("");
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
    assert!(!change(viewer, &runs, sized(30.0)));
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
    family::pick_family(viewer, pdf_document::FontFamily::Courier);
    // A refresh under way holds the tab.
    let idle = || !viewer.state.borrow().preview_refresh_in_flight;
    assert!(wait_until(idle));
    assert_eq!(said(viewer)[0], "Courier");
    rows(viewer).size.set_text("50");

    crate::app::tabs::switch_to(viewer, 0);
    select_line(viewer, "Blue");
    assert_eq!(said(viewer)[0], "Helvetica");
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
    assert!(!change(viewer, &runs, sized(30.0)));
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
        "edit-text-look-font-name",
        "edit-text-look-size-name",
        "edit-text-look-size-name-mixed",
        "edit-text-look-spacing-name",
        "edit-text-look-letters-name",
        "edit-text-look-letters-name-mixed",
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

fn step_of(alignment: Alignment) -> &'static str {
    match alignment {
        Alignment::Left => "Left",
        Alignment::Center => "Center",
        Alignment::Right => "Right",
    }
}

/// The boxes of the paragraph's lines in the saved file, from the top.
fn saved_lines(viewer: &Viewer) -> Vec<pdf_document::Rect> {
    let bytes = with_session(viewer, |session| saved_bytes(session));
    let file = lopdf::Document::load_mem(&bytes).expect("the file loads");
    let runs = pdf_edit::read_page_content(&file, pdf_document::PageId(0))
        .expect("the page reads")
        .text_runs;
    ["The first line of it", "the second line of", "the third"]
        .map(|text| {
            let found = runs.iter().find(|run| run.text == text);
            found.expect("the line is in the file").bbox
        })
        .to_vec()
}

fn lines_at(viewer: &Viewer, alignment: Alignment) -> bool {
    let edges = saved_lines(viewer).into_iter().map(|line| match alignment {
        Alignment::Left => line.x,
        Alignment::Center => line.x + line.width / 2.0,
        Alignment::Right => line.x + line.width,
    });
    let edges: Vec<f64> = edges.collect();
    edges.iter().all(|edge| (edge - edges[0]).abs() < 1e-6)
}

/// How many texts are selected.
fn held_runs(viewer: &Viewer) -> usize {
    with_session(viewer, |session| {
        target(session).map_or(0, |members| members.runs.len())
    })
}

#[gtk::test]
fn gtk_ui_a_press_puts_the_lines_to_that_edge_in_one_step() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, PARAGRAPH);
    press(viewer, Alignment::Left);
    assert_eq!(steps(viewer), 0, "that is where they are");
    assert_eq!(said(viewer)[3], "Left", "and the button stays down");
    let presses = [Alignment::Right, Alignment::Center, Alignment::Left];
    for (at, alignment) in presses.into_iter().enumerate() {
        press(viewer, alignment);
        press(viewer, alignment);
        assert_eq!(steps(viewer), at + 1, "{}", viewer.last_said());
        assert_eq!(
            said(viewer)[1..],
            ["12", "#000000", step_of(alignment), "15"]
        );
        assert!(lines_at(viewer, alignment), "{alignment:?}");
        assert_eq!(held_runs(viewer), 3);
        land_refresh(viewer);
        assert_eq!(
            said(viewer)[3],
            step_of(alignment),
            "and once it is read again"
        );
        assert_eq!(held_runs(viewer), 3);
    }
    undo(viewer);
    assert!(lines_at(viewer, Alignment::Center));
    choose(&fixture, PARAGRAPH);
    assert_eq!(said(viewer)[3], "Center");
    redo(viewer);
    choose(&fixture, PARAGRAPH);
    assert_eq!(said(viewer)[3], "Left");
}

#[gtk::test]
fn gtk_ui_a_spacing_is_one_step_and_what_is_none_puts_the_field_back() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, PARAGRAPH);
    type_spacing(viewer, "15");
    type_spacing(viewer, " 15,00 pt");
    assert_eq!(steps(viewer), 0, "what it has already is no edit");
    for typed in ["", "wide", "0", "-3", "10.7", "28.9"] {
        viewer.info("");
        type_spacing(viewer, typed);
        assert_eq!(rows(viewer).spacing.text(), "15", "{typed:?}");
        assert_eq!(viewer.last_said(), tr("edit-text-look-spacing-invalid"));
    }
    assert_eq!(steps(viewer), 0);
    for (at, (typed, shown)) in [("20,5", "20.5"), ("10.8", "10.8"), ("28.8", "28.8")]
        .into_iter()
        .enumerate()
    {
        type_spacing(viewer, typed);
        assert_eq!(steps(viewer), at + 1, "{}", viewer.last_said());
        assert_eq!(said(viewer)[3..], ["Left", shown]);
        let lines = saved_lines(viewer);
        let spacing: f64 = shown.parse().unwrap();
        assert!((lines[0].y - lines[1].y - spacing).abs() < 1e-6);
        assert!((lines[1].y - lines[2].y - spacing).abs() < 1e-6);
        land_refresh(viewer);
        assert_eq!((held_runs(viewer), said(viewer)[4].as_str()), (3, shown));
    }
    // Typed for one text, it does not land on the next.
    rows(viewer).spacing.set_text("16");
    choose(&fixture, WORD);
    rows(viewer).spacing.emit_activate();
    assert_eq!(steps(viewer), 3);
}

/// Lines so nearly of one width that they are close to every edge at once.
#[gtk::test]
fn gtk_ui_lines_of_nearly_one_width_show_the_edge_that_was_pressed() {
    let fixture = Fixture::opened_page(
        b"BT /F1 12 Tf 15 TL 100 700 Td (some lines) Tj T* (some line) Tj ET \
BT /F1 12 Tf 15 TL 100 500 Td (level) Tj T* (level) Tj ET",
        PageRotation::None,
    );
    let viewer = fixture.viewer();
    hold_refresh(viewer);
    choose(&fixture, (110.0, 704.0));
    for alignment in [Alignment::Center, Alignment::Right, Alignment::Left] {
        press(viewer, alignment);
        assert_eq!(said(viewer)[3], step_of(alignment));
        press(viewer, alignment);
        land_refresh(viewer);
        assert_eq!(said(viewer)[3], step_of(alignment));
    }
    assert_eq!(steps(viewer), 3);
    // Of one width, they are at every edge: no press moves anything.
    choose(&fixture, (110.0, 504.0));
    press(viewer, Alignment::Right);
    assert_eq!((steps(viewer), said(viewer)[3].as_str()), (3, "Left"));
}

/// The lines that follow a paragraph are left where they are, and it is still
/// all that is selected when they come to read as one with it.
#[gtk::test]
fn gtk_ui_a_paragraph_drawn_over_the_next_one_stays_selected_alone() {
    let fixture = Fixture::opened_page(
        b"BT /F1 12 Tf 15 TL 100 700 Td (some lines) Tj T* (of it) Tj ET \
BT /F1 12 Tf 15 TL 100 670 Td 0 -10 Td (the next) Tj T* (one) Tj ET",
        PageRotation::None,
    );
    let viewer = fixture.viewer();
    hold_refresh(viewer);
    choose(&fixture, (110.0, 704.0));
    for spacing in ["28", "15"] {
        type_spacing(viewer, spacing);
        assert_eq!(said(viewer)[4], spacing, "{}", viewer.last_said());
        land_refresh(viewer);
        assert_eq!(held_runs(viewer), 2);
    }
    assert_eq!(steps(viewer), 2);
}

#[gtk::test]
fn gtk_ui_lines_that_cannot_move_are_greyed_and_say_why() {
    let fixture = Fixture::opened_page(
        b"BT /F1 12 Tf 15 TL 100 700 Td (some lines) Tj T* (of it) Tj /F1 8 Tf ( small) Tj ET \
q 90 480 200 40 re 95 480 9 9 re W n BT /F1 12 Tf 15 TL 100 500 Td (other lines) Tj T* (of it) Tj ET Q",
        PageRotation::None,
    );
    let viewer = fixture.viewer();
    hold_refresh(viewer);
    for (point, key) in [
        ((110.0, 704.0), "edit-text-look-shared-line"),
        ((110.0, 504.0), "edit-text-look-clipped"),
    ] {
        choose(&fixture, point);
        assert_eq!(is_open(viewer), [true, true], "the rest can change");
        assert_eq!(said(viewer)[3..], ["Left", "15"], "still there to read");
        assert_eq!(rows(viewer).refusal.text(), tr(key));
        for control in lines_controls(viewer) {
            assert!(!control.is_sensitive(), "{key}");
            let tooltip = control.tooltip_text().unwrap_or_default();
            assert!(tooltip.contains(&tr(key)), "{tooltip}");
        }
        press(viewer, Alignment::Right);
        assert_eq!((steps(viewer), said(viewer)[3].as_str()), (0, "Left"));
    }
}

fn lines_controls(viewer: &Viewer) -> Vec<gtk::Widget> {
    let rows = rows(viewer);
    let buttons = rows.alignment.iter().map(|button| button.clone().upcast());
    buttons.chain([rows.spacing.clone().upcast()]).collect()
}

/// A page the reader sees turned, a locked paragraph, and one that is being
/// retyped.
#[gtk::test]
fn gtk_ui_what_holds_all_of_the_text_holds_its_lines() {
    let greyed = |viewer: &Viewer| lines_controls(viewer).iter().all(|it| !it.is_sensitive());
    let fixture = page();
    let viewer = fixture.viewer();
    with_session(viewer, |session| {
        let document = session.document_model.as_mut().expect("a model");
        document.pages[0].rotation = pdf_document::Rotation::Clockwise90;
    });
    choose(&fixture, PARAGRAPH);
    assert!(greyed(viewer));
    assert_eq!(rows(viewer).refusal.text(), tr("edit-text-look-not-level"));

    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, PARAGRAPH);
    let runs = still_selected(viewer).expect("a text").0;
    toggle_lock(viewer);
    update_content_edit_controls(viewer);
    assert!(greyed(viewer));
    assert_eq!(rows(viewer).refusal.text(), tr(locks::LOCKED));
    let right = Change::arrange(Arrange {
        align: Some(Alignment::Right.into()),
        leading: None,
    });
    assert!(!change(viewer, &runs, right));
    assert_eq!(steps(viewer), 0);
    assert_eq!(viewer.last_said(), tr(locks::LOCKED));
    toggle_lock(viewer);
    update_content_edit_controls(viewer);
    assert!(!greyed(viewer));

    block::retype_selected(viewer);
    update_content_edit_controls(viewer);
    assert!(greyed(viewer));
    assert_eq!(rows(viewer).refusal.text(), tr("edit-text-look-editing"));
    editor::cancel(viewer);
}

/// Without a checkpoint too, and with other things selected with it.
#[gtk::test]
fn gtk_ui_the_lines_move_in_the_queue_and_beside_a_shape() {
    let fixture = page();
    let viewer = fixture.viewer();
    with_session(viewer, forbid_checkpoints);
    pick(&fixture, &[PARAGRAPH, SQUARE]);
    update_content_edit_controls(viewer);
    press(viewer, Alignment::Right);
    type_spacing(viewer, "20");
    assert_eq!(steps(viewer), 2, "{}", viewer.last_said());
    assert_eq!(said(viewer)[3..], ["Right", "20"]);
    let held = with_session(viewer, |session| {
        let members = &session.content_selection.as_ref().expect("kept").members;
        (members.runs.len(), members.paths.len())
    });
    assert_eq!(held, (3, 1));
    assert!(lines_at(viewer, Alignment::Right));
}

/// A group is found again wherever its lines went, and undone with them.
#[gtk::test]
fn gtk_ui_a_grouped_paragraph_stays_grouped_when_its_lines_move() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[PARAGRAPH, SQUARE]);
    press(viewer, Alignment::Right);
    type_spacing(viewer, "20");
    assert_eq!(steps(viewer), 2, "{}", viewer.last_said());
    let members = |viewer: &Viewer| {
        deselect(&fixture);
        click(&fixture, SQUARE);
        let held = held(viewer);
        (held.runs.len(), held.paths.len())
    };
    settle(viewer);
    assert_eq!(members(viewer), (3, 1));
    undo(viewer);
    undo(viewer);
    assert_eq!(members(viewer), (3, 1));
}

#[gtk::test]
fn gtk_ui_the_lines_ask_the_page_no_more_than_the_rest() {
    let fixture = page();
    let viewer = fixture.viewer();
    assert_eq!(offers::queries_of(|| choose(&fixture, PARAGRAPH)), 1);
    assert_eq!(offers::queries_of(|| press(viewer, Alignment::Right)), 1);
    assert_eq!(offers::queries_of(|| press(viewer, Alignment::Right)), 0);
    let typing = offers::queries_of(|| {
        rows(viewer).spacing.set_text("2");
        update_content_edit_controls(viewer);
    });
    assert_eq!((typing, rows(viewer).spacing.text().as_str()), (0, "2"));
}

/// The keyboard: a button pressed with it keeps the focus, and so does the
/// field, which also commits when it is left.
#[gtk::test]
fn gtk_ui_the_lines_can_be_arranged_from_the_keyboard() {
    let fixture = page();
    let viewer = fixture.viewer();
    let window = &fixture.built.window;
    crate::app::content_edit::open_edit_pdf(viewer);
    choose(&fixture, PARAGRAPH);
    let button = &rows(viewer).alignment[Alignment::Right as usize];
    assert!(button.grab_focus());
    press(viewer, Alignment::Right);
    land_refresh(viewer);
    assert!(button.is_focus(), "kept over the refresh");
    let entry = &rows(viewer).spacing;
    assert!(entry.grab_focus());
    type_spacing(viewer, "18");
    entry.set_text("20");
    land_refresh(viewer);
    assert!(rows(viewer).has_cursor());
    assert_eq!(entry.text(), "20", "with what was typed since");
    gtk::prelude::RootExt::set_focus(window, None::<&gtk::Widget>);
    assert!(
        wait_until(|| steps(viewer) == 3),
        "the focus leaving commits"
    );
    assert_eq!(said(viewer)[3..], ["Right", "20"]);
    // With nothing left to arrange, the row lets go of the focus it had, and
    // nothing after it is handed that.
    assert!(button.grab_focus());
    choose(&fixture, WORD);
    assert_eq!(gtk::prelude::GtkWindowExt::focus(window), None);
}

#[gtk::test]
fn gtk_ui_the_lines_controls_are_named_in_both_languages() {
    for (language, center, name) in [
        (Language::English, "Center", "Center the lines"),
        (Language::Spanish, "Centro", "Centrar las líneas"),
    ] {
        let _language = speak(language);
        let fixture = page();
        let viewer = fixture.viewer();
        choose(&fixture, PARAGRAPH);
        press(viewer, Alignment::Center);
        assert_eq!(said(viewer)[3], center);
        let rows = rows(viewer);
        let button = &rows.alignment[Alignment::Center as usize];
        assert_eq!(accessible_label_mismatch(button, name), None);
        let tooltip = button.tooltip_text().unwrap_or_default();
        assert_eq!(tooltip, name, "the word on it may be cut off");
        let row: gtk::Widget = button.parent().expect("a row");
        assert_eq!(row.accessible_role(), gtk::AccessibleRole::Group);
        assert_eq!(accessible_label_mismatch(&row, &tr(ALIGNMENT)), None);
        let name = tr("edit-text-look-spacing-name");
        assert_eq!(accessible_label_mismatch(&rows.spacing, &name), None);
    }
}

/// A click on an edge leaves the focus in the field, with what was typed
/// there not committed yet: that goes first, as a step of its own.
#[gtk::test]
fn gtk_ui_what_was_being_typed_is_committed_before_the_lines_are_aligned() {
    type Field = fn(&TextLookRows) -> &gtk::Entry;
    let size: Field = |rows| &rows.size;
    let spacing: Field = |rows| &rows.spacing;
    for (field, typed, after) in [
        (size, "14", ["14", "#000000", "Right", "17.5"]),
        (spacing, "20", ["12", "#000000", "Right", "20"]),
    ] {
        let fixture = page();
        let viewer = fixture.viewer();
        crate::app::content_edit::open_edit_pdf(viewer);
        choose(&fixture, PARAGRAPH);
        assert!(field(rows(viewer)).grab_focus());
        field(rows(viewer)).set_text(typed);
        press(viewer, Alignment::Right);
        assert_eq!(steps(viewer), 2, "{typed}: {}", viewer.last_said());
        assert_eq!(said(viewer)[1..], after);
        assert!(lines_at(viewer, Alignment::Right), "{typed}");
        // And not once more when the focus leaves.
        assert!(rows(viewer).has_cursor(), "a click leaves it there");
        gtk::prelude::RootExt::set_focus(&fixture.built.window, None::<&gtk::Widget>);
        pump_for(std::time::Duration::from_millis(50));
        assert_eq!(steps(viewer), 2);
        undo(viewer);
        choose(&fixture, PARAGRAPH);
        assert_eq!(said(viewer)[3], "Left", "one step each");
    }
}

/// What is no value is put back and said, and the lines are aligned.
#[gtk::test]
fn gtk_ui_a_half_typed_value_that_is_none_does_not_stop_the_alignment() {
    type Field = fn(&TextLookRows) -> &gtk::Entry;
    let size: Field = |rows| &rows.size;
    let spacing: Field = |rows| &rows.spacing;
    for (field, typed, was, key) in [
        (size, "1x", "12", "edit-text-look-size-invalid"),
        (spacing, "", "15", "edit-text-look-spacing-invalid"),
        (spacing, "99", "15", "edit-text-look-spacing-invalid"),
    ] {
        let fixture = page();
        let viewer = fixture.viewer();
        choose(&fixture, PARAGRAPH);
        assert!(field(rows(viewer)).grab_focus());
        field(rows(viewer)).set_text(typed);
        let log = viewer.said_log();
        press(viewer, Alignment::Right);
        assert_eq!(field(rows(viewer)).text(), was, "{typed:?}");
        assert_eq!(steps(viewer), 1, "{typed:?}");
        assert_eq!(said(viewer)[3], "Right");
        assert!(log.borrow().contains(&tr(key)), "{typed:?}");
    }
}

/// The spacing shown is that of the lines on average: typed, it is what all
/// of them get.
#[gtk::test]
fn gtk_ui_the_spacing_shown_evens_uneven_lines_out() {
    let fixture = Fixture::opened_page(
        b"BT /F1 12 Tf 100 700 Td (some lines) Tj 0 -15 Td (of it) Tj 0 -14 Td (last) Tj ET",
        PageRotation::None,
    );
    let viewer = fixture.viewer();
    hold_refresh(viewer);
    choose(&fixture, (110.0, 704.0));
    assert_eq!(said(viewer)[4], "14.5");
    crate::app::content_edit::open_edit_pdf(viewer);
    assert!(rows(viewer).spacing.grab_focus());
    gtk::prelude::RootExt::set_focus(&fixture.built.window, None::<&gtk::Widget>);
    pump_for(std::time::Duration::from_millis(50));
    assert_eq!(steps(viewer), 0, "passed by, it asks for nothing");
    for typed in ["wide", "99"] {
        viewer.info("");
        type_spacing(viewer, typed);
        assert_eq!(viewer.last_said(), tr("edit-text-look-spacing-invalid"));
        assert_eq!((steps(viewer), said(viewer)[4].as_str()), (0, "14.5"));
    }
    type_spacing(viewer, "14.5");
    assert_eq!(steps(viewer), 1, "{}", viewer.last_said());
    assert_eq!(said(viewer)[4], "14.5");
    type_spacing(viewer, "14.5");
    assert_eq!(steps(viewer), 1, "and then they are even");
}

/// In columns the lines go to an edge, and keep the rows they share with the
/// text beside them.
#[gtk::test]
fn gtk_ui_only_the_spacing_is_greyed_with_text_beside_each_line() {
    let fixture = Fixture::opened_page(
        b"BT /F1 12 Tf 15 TL 100 700 Td (some long lines) Tj T* (of it) Tj ET \
BT /F1 12 Tf 15 TL 300 700 Td (the other) Tj T* (column) Tj ET",
        PageRotation::None,
    );
    let viewer = fixture.viewer();
    hold_refresh(viewer);
    pick(&fixture, &[(110.0, 704.0), (110.0, 689.0)]);
    update_content_edit_controls(viewer);
    let key = "edit-text-look-text-beside";
    for step in 0..2 {
        assert_eq!(is_open(viewer), [true, true]);
        assert!(rows(viewer).alignment.iter().all(|it| it.is_sensitive()));
        assert!(!rows(viewer).spacing.is_sensitive());
        let tooltip = rows(viewer).spacing.tooltip_text().unwrap_or_default();
        assert!(tooltip.contains(&tr(key)), "{tooltip}");
        assert_eq!(rows(viewer).refusal.text(), tr(key));
        assert_eq!(said(viewer)[4], "15", "still there to read");
        assert_eq!(steps(viewer), step);
        press(viewer, Alignment::Right);
        assert_eq!((steps(viewer), said(viewer)[3].as_str()), (1, "Right"));
    }
}

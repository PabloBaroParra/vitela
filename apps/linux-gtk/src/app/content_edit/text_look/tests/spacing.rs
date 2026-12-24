//! The letter spacing and the Justified button (#970), through their widgets.

use super::*;

const FIRST: &str = "The first line of it";

fn letters(viewer: &Viewer) -> String {
    rows(viewer).letters.text().to_string()
}

fn type_letters(viewer: &Viewer, text: &str) {
    rows(viewer).letters.set_text(text);
    rows(viewer).letters.emit_activate();
}

fn justified(viewer: &Viewer) -> &ToggleButton {
    let at = ALIGNMENTS.iter().position(|a| *a == LineAlign::Justified);
    &rows(viewer).alignment[at.expect("a button for it")]
}

fn justify(viewer: &Viewer) {
    justified(viewer).emit_clicked();
}

fn saved_width(viewer: &Viewer, text: &str) -> f64 {
    let bytes = with_session(viewer, |session| saved_bytes(session));
    let file = lopdf::Document::load_mem(&bytes).expect("the file loads");
    let content = pdf_edit::read_page_content(&file, pdf_document::PageId(0));
    let runs = content.expect("the page reads").text_runs;
    let found = runs.iter().find(|run| run.text == text);
    found.expect("the text is in the file").bbox.width
}

/// Whether the first two lines end together in the saved file.
fn is_filled(viewer: &Viewer) -> bool {
    let lines = saved_lines(viewer);
    let end = |line: &pdf_document::Rect| line.x + line.width;
    (end(&lines[0]) - end(&lines[1])).abs() < 1e-6 && lines.iter().all(|line| line.x == 100.0)
}

fn leave(fixture: &Fixture) {
    gtk::prelude::RootExt::set_focus(&fixture.built.window, None::<&gtk::Widget>);
    pump_for(std::time::Duration::from_millis(50));
}

#[gtk::test]
fn gtk_ui_a_letter_spacing_is_one_step_and_what_is_none_puts_the_field_back() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, WORD);
    let width = saved_width(viewer, "Blue");
    assert_eq!(letters(viewer), "0");
    type_letters(viewer, "0");
    type_letters(viewer, " 0,00 pt");
    assert_eq!(steps(viewer), 0, "what it has already is no edit");
    for typed in ["", "wide", "20.5", "-4.5"] {
        viewer.info("");
        type_letters(viewer, typed);
        assert_eq!(letters(viewer), "0", "{typed:?}");
        assert_eq!(viewer.last_said(), tr("edit-text-look-letters-invalid"));
    }
    assert_eq!(steps(viewer), 0);
    let typed = [("1,5", "1.5", 1.5), ("-0.5", "-0.5", -0.5), ("0", "0", 0.0)];
    for (at, (typed, shown, points)) in typed.into_iter().enumerate() {
        type_letters(viewer, typed);
        assert_eq!(steps(viewer), at + 1, "{}", viewer.last_said());
        assert_eq!(letters(viewer), shown);
        let now = saved_width(viewer, "Blue");
        assert!((now - width - 4.0 * points).abs() < 1e-6, "{typed}");
        land_refresh(viewer);
        assert_eq!((held_runs(viewer), letters(viewer).as_str()), (1, shown));
    }
    undo(viewer);
    choose(&fixture, WORD);
    assert_eq!(letters(viewer), "-0.5");
    redo(viewer);
    choose(&fixture, WORD);
    assert_eq!(letters(viewer), "0");

    // Typed for one text, it does not land on the next.
    rows(viewer).letters.set_text("2");
    choose(&fixture, PARAGRAPH);
    rows(viewer).letters.emit_activate();
    assert_eq!((steps(viewer), letters(viewer).as_str()), (3, "0"));
}

#[gtk::test]
fn gtk_ui_letter_spacings_that_differ_are_mixed_until_one_is_set() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, WORD);
    type_letters(viewer, "2");
    pick(&fixture, &[PARAGRAPH, WORD, SQUARE]);
    update_content_edit_controls(viewer);
    let entry = &rows(viewer).letters;
    assert_eq!(entry.text(), "");
    assert_eq!(entry.placeholder_text().unwrap_or_default(), tr(MIXED));
    let name = tr("edit-text-look-letters-name-mixed");
    assert_eq!(accessible_label_mismatch(entry, &name), None);
    entry.emit_activate();
    assert_eq!(steps(viewer), 1, "nothing was typed");
    type_letters(viewer, "1");
    assert_eq!(steps(viewer), 2, "{}", viewer.last_said());
    assert_eq!(letters(viewer), "1");
    assert_eq!(entry.placeholder_text().unwrap_or_default(), "");
    assert_eq!(held_runs(viewer), 4);
}

/// Enter commits once, and so does leaving; a refresh keeps what is typed and
/// asks the page nothing.
#[gtk::test]
fn gtk_ui_the_letter_spacing_field_commits_on_enter_and_on_leaving() {
    let fixture = page();
    let viewer = fixture.viewer();
    crate::app::content_edit::open_edit_pdf(viewer);
    choose(&fixture, WORD);
    let entry = &rows(viewer).letters;
    assert!(entry.grab_focus());
    assert!(rows(viewer).has_cursor());
    let typing = offers::queries_of(|| {
        entry.set_text("3");
        update_content_edit_controls(viewer);
    });
    assert_eq!((typing, entry.text().as_str()), (0, "3"));
    assert_eq!(offers::queries_of(|| entry.emit_activate()), 1);
    pump_for(std::time::Duration::from_millis(50));
    assert_eq!(steps(viewer), 1);
    entry.set_text("4");
    land_refresh(viewer);
    assert_eq!(entry.text(), "4", "with what was typed since");
    leave(&fixture);
    assert_eq!((steps(viewer), letters(viewer).as_str()), (2, "4"));
}

#[gtk::test]
fn gtk_ui_a_paragraph_is_justified_and_taken_back_in_one_step_each() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, PARAGRAPH);
    let before = saved_lines(viewer);
    assert!(!is_filled(viewer));
    for (at, back) in [Alignment::Left, Alignment::Right].into_iter().enumerate() {
        justify(viewer);
        justify(viewer);
        assert_eq!(steps(viewer), 2 * at + 1, "{}", viewer.last_said());
        assert_eq!(said(viewer)[3], "Justified");
        assert!(is_filled(viewer));
        assert_eq!(held_runs(viewer), 3);
        land_refresh(viewer);
        assert_eq!(said(viewer)[3], "Justified", "and once it is read again");
        press(viewer, back);
        assert_eq!(steps(viewer), 2 * at + 2, "{}", viewer.last_said());
        assert_eq!(said(viewer)[3], step_of(back));
        for (now, before) in saved_lines(viewer).iter().zip(&before) {
            assert!((now.width - before.width).abs() < 1e-6);
        }
    }
    undo(viewer);
    choose(&fixture, PARAGRAPH);
    assert_eq!(said(viewer)[3], "Justified");
    redo(viewer);
    choose(&fixture, PARAGRAPH);
    assert_eq!(said(viewer)[3], "Right");
}

/// Only what cannot be done is greyed: the lines still go to an edge.
#[gtk::test]
fn gtk_ui_lines_that_cannot_be_filled_grey_only_justified() {
    let fixture = Fixture::opened_page(
        b"BT /F1 12 Tf 15 TL 100 700 Td (some long lines) Tj T* (word) Tj T* (end) Tj ET \
BT /F1 12 Tf 15 TL 100 500 Td (some long lines) Tj T* (a b) Tj T* (end) Tj ET",
        PageRotation::None,
    );
    let viewer = fixture.viewer();
    hold_refresh(viewer);
    for (step, (point, key)) in [
        ((110.0, 704.0), "edit-text-look-no-spaces"),
        ((110.0, 504.0), "edit-text-look-gaps-too-wide"),
    ]
    .into_iter()
    .enumerate()
    {
        choose(&fixture, point);
        let button = justified(viewer);
        assert!(!button.is_sensitive());
        let tooltip = button.tooltip_text().unwrap_or_default();
        assert!(tooltip.contains(&tr(key)), "{tooltip}");
        assert_eq!(rows(viewer).refusal.text(), tr(key));
        justify(viewer);
        assert_eq!((steps(viewer), said(viewer)[3].as_str()), (step, "Left"));
        press(viewer, Alignment::Right);
        assert_eq!(steps(viewer), step + 1, "{}", viewer.last_said());
    }
}

/// Justified by putting the words apart, with no spaces between them, it stays
/// that way: the edges are greyed and say so.
#[gtk::test]
fn gtk_ui_words_put_apart_without_spaces_grey_the_edges() {
    let fixture = Fixture::opened_page(
        b"BT /F1 12 Tf 15 TL 100 700 Td [(one) -400 (two) -400 (six)] TJ \
T* [(two) -400 (one) -400 (six)] TJ T* [(an) -300 (end)] TJ ET",
        PageRotation::None,
    );
    let viewer = fixture.viewer();
    hold_refresh(viewer);
    choose(&fixture, (105.0, 704.0));
    assert_eq!(said(viewer)[3], "Justified");
    let why = tr("edit-text-look-words-put-apart");
    assert_eq!(rows(viewer).refusal.text(), why);
    for (button, align) in rows(viewer).alignment.iter().zip(ALIGNMENTS) {
        let tooltip = button.tooltip_text().unwrap_or_default();
        let is_edge = align != LineAlign::Justified;
        assert_eq!(button.is_sensitive(), !is_edge, "{align:?}");
        assert_eq!(tooltip.contains(&why), is_edge, "{tooltip}");
    }
    assert!(rows(viewer).spacing.is_sensitive());
    justify(viewer);
    assert_eq!((steps(viewer), said(viewer)[3].as_str()), (0, "Justified"));
}

/// A letter spacing and a size leave a justified paragraph justified, in the
/// one step each of them is.
#[gtk::test]
fn gtk_ui_a_justified_paragraph_stays_so_when_its_letters_change() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, PARAGRAPH);
    justify(viewer);
    type_letters(viewer, "0.5");
    assert_eq!((steps(viewer), said(viewer)[3].as_str()), (2, "Justified"));
    assert!(is_filled(viewer));
    type_size(viewer, "14");
    assert_eq!((steps(viewer), said(viewer)[3].as_str()), (3, "Justified"));
    assert!(is_filled(viewer));
}

/// Two by two, they are gone through as they are read.
#[gtk::test]
fn gtk_ui_tab_goes_from_left_to_justified() {
    let fixture = page();
    let viewer = fixture.viewer();
    crate::app::content_edit::open_edit_pdf(viewer);
    choose(&fixture, PARAGRAPH);
    let buttons = &rows(viewer).alignment;
    let grid = buttons[0].parent().expect("they are in a grid");
    assert!(buttons[0].grab_focus());
    let mut reached = Vec::new();
    while grid.child_focus(gtk::DirectionType::TabForward) {
        let focused = buttons.iter().position(|button| button.is_focus());
        reached.push(ALIGNMENTS[focused.expect("one of the buttons")]);
    }
    assert_eq!(reached, ALIGNMENTS[1..]);
}

/// What is half typed goes first, as a step of its own, and what is no value
/// is put back and does not stop the press.
#[gtk::test]
fn gtk_ui_a_letter_spacing_being_typed_is_committed_before_the_lines_are_justified() {
    for (typed, shown, count) in [("1", "1", 2), ("99", "0", 1), ("x", "0", 1)] {
        let fixture = page();
        let viewer = fixture.viewer();
        crate::app::content_edit::open_edit_pdf(viewer);
        choose(&fixture, PARAGRAPH);
        assert!(rows(viewer).letters.grab_focus());
        rows(viewer).letters.set_text(typed);
        let log = viewer.said_log();
        justify(viewer);
        assert_eq!(steps(viewer), count, "{typed}: {}", viewer.last_said());
        assert_eq!(letters(viewer), shown);
        assert_eq!(said(viewer)[3], "Justified");
        let invalid = tr("edit-text-look-letters-invalid");
        assert_eq!(log.borrow().contains(&invalid), count == 1);
        leave(&fixture);
        assert_eq!(steps(viewer), count, "and not once more on leaving");
    }
}

#[gtk::test]
fn gtk_ui_a_lock_and_text_that_takes_no_size_hold_the_letter_spacing() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, GHOST);
    assert!(!rows(viewer).letters.is_sensitive());
    assert_eq!(rows(viewer).refusal.text(), tr("edit-text-look-invisible"));

    choose(&fixture, PARAGRAPH);
    let runs = still_selected(viewer).expect("a text").0;
    toggle_lock(viewer);
    update_content_edit_controls(viewer);
    assert!(!rows(viewer).letters.is_sensitive() && !justified(viewer).is_sensitive());
    let asked = Change {
        letters: Some(1.0),
        ..Change::default()
    };
    assert!(!change(viewer, &runs, asked));
    assert_eq!(viewer.last_said(), tr(locks::LOCKED));
    assert_eq!(steps(viewer), 0);
    toggle_lock(viewer);
    update_content_edit_controls(viewer);
    assert!(rows(viewer).letters.is_sensitive() && justified(viewer).is_sensitive());
}

/// The field commits a moment after it is left: by then another document can
/// be in front.
#[gtk::test]
fn gtk_ui_a_letter_spacing_typed_in_one_tab_does_not_land_in_the_next() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, WORD);
    rows(viewer).letters.set_text("3");
    viewer.state.borrow_mut().session_id += 1;
    rows(viewer).letters.emit_activate();
    assert_eq!((steps(viewer), letters(viewer).as_str()), (0, "0"));
}

/// Without a checkpoint, and with the other changes in between.
#[gtk::test]
fn gtk_ui_every_change_follows_the_others_in_the_queue() {
    let fixture = page();
    let viewer = fixture.viewer();
    with_session(viewer, forbid_checkpoints);
    choose(&fixture, PARAGRAPH);
    let width = saved_width(viewer, FIRST);
    type_letters(viewer, "0.5");
    type_size(viewer, "24");
    justify(viewer);
    type_spacing(viewer, "28");
    assert_eq!(steps(viewer), 4, "{}", viewer.last_said());
    assert_eq!(said(viewer)[1..], ["24", "#000000", "Justified", "28"]);
    press(viewer, Alignment::Left);
    type_letters(viewer, "0");
    type_size(viewer, "12");
    assert_eq!(steps(viewer), 7, "{}", viewer.last_said());
    assert!((saved_width(viewer, FIRST) - width).abs() < 1e-6);
}

#[gtk::test]
fn gtk_ui_the_letter_spacing_and_justified_are_named_in_both_languages() {
    for (language, word, decimal) in [
        (Language::English, "Justified", "1.5"),
        (Language::Spanish, "Justificado", "1,5"),
    ] {
        let _language = speak(language);
        let fixture = page();
        let viewer = fixture.viewer();
        choose(&fixture, PARAGRAPH);
        justify(viewer);
        assert_eq!(said(viewer)[3], word);
        let name = tr("edit-text-look-align-justified");
        assert_eq!(accessible_label_mismatch(justified(viewer), &name), None);
        choose(&fixture, WORD);
        type_letters(viewer, "1.5");
        assert_eq!(letters(viewer), decimal);
        let name = tr("edit-text-look-letters-name");
        let entry = &rows(viewer).letters;
        assert_eq!(accessible_label_mismatch(entry, &name), None);
    }
}

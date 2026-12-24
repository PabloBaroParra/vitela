//! What a press of the armed painter is, and what the painter outlasts.

use gtk::{gdk, GestureClick};

use super::*;
use crate::app::organize::{insert_blank_beside_shown_page, Side};
use crate::app::selection;

/// A value that is typed but not entered is the source's before it is copied.
#[gtk::test]
fn gtk_ui_a_value_being_typed_is_committed_before_it_is_copied() {
    let fixture = page();
    let viewer = fixture.viewer();
    crate::app::content_edit::open_edit_pdf(viewer);
    choose(&fixture, SOURCE);
    let rows = &viewer.edit_panel.text_look;
    assert!(rows.size.grab_focus());
    rows.size.set_text("22");
    press_button(viewer);
    assert!(armed(viewer));
    assert_eq!(saved(viewer, 1, "Source"), plain(22.0, 1.0, RED));
    press_on(viewer, 0, TARGET);
    assert_eq!(saved(viewer, 1, "Target words"), plain(22.0, 1.0, RED));

    // By the key, for a value whose field was just left.
    choose(&fixture, SOURCE);
    rows.letters.set_text("2");
    key(viewer, COPY_FORMAT);
    choose(&fixture, TARGET);
    key(viewer, PASTE_FORMAT);
    assert_eq!(saved(viewer, 1, "Target words"), plain(22.0, 2.0, RED));
}

#[gtk::test]
fn gtk_ui_a_value_that_is_refused_arms_and_copies_nothing() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, PARAGRAPH);
    let rows = &viewer.edit_panel.text_look;
    for (field, reason) in [
        (&rows.size, "edit-text-look-size-invalid"),
        (&rows.letters, "edit-text-look-letters-invalid"),
        (&rows.spacing, "edit-text-look-spacing-invalid"),
    ] {
        let was = field.text();
        field.set_text("much");
        press_button(viewer);
        assert!(!armed(viewer), "{reason}");
        assert_eq!(viewer.last_said(), tr(reason));
        assert_eq!(field.text(), was);
        assert!(viewer.state.borrow().format_painter.copied.is_none());
    }
    assert!(entries(viewer).is_empty());
}

/// The document that is saved comes back as a new session, and is the same.
#[gtk::test]
fn gtk_ui_the_painter_stays_armed_over_a_save() {
    let file = open("painter-save", &mut two_pages());
    let viewer = &file.built.viewer;
    press_on(viewer, 0, SOURCE);
    press_button(viewer);
    save_and_wait(&file);
    assert!(armed(viewer));
    let cursor = with_session(viewer, |session| session.pages[0].highlights.cursor());
    let cursor = cursor.and_then(|cursor| cursor.name());
    assert_eq!(cursor.as_deref(), Some(arming::TYPE));
    press_on(viewer, 1, (120.0, 704.0));
    assert!(!armed(viewer));
    assert_eq!(saved(viewer, 2, "Other page"), plain(30.0, 1.0, RED));
}

/// A page put in and taken out again builds the page widgets anew.
#[gtk::test]
fn gtk_ui_the_painter_stays_armed_over_a_page_put_in_and_its_undo() {
    let file = open("painter-undo", &mut two_pages());
    let viewer = &file.built.viewer;
    let pages = |count| {
        let there = || with_session(viewer, |session| session.pages.len()) == count;
        let idle = || !viewer.state.borrow().preview_refresh_in_flight;
        assert!(wait_until(|| there() && idle()), "{count} pages");
    };
    press_on(viewer, 0, SOURCE);
    press_button(viewer);
    insert_blank_beside_shown_page(viewer, 1, Side::After);
    pages(3);
    assert!(armed(viewer), "put in");
    crate::app::annotations::update_annotation_controls(viewer);
    viewer.undo_action.activate(None);
    pages(2);
    assert!(armed(viewer), "taken out");
    press_on(viewer, 0, TARGET);
    assert_eq!(saved(viewer, 1, "Target words"), plain(30.0, 1.0, RED));
}

/// A touch scroll that begins on a text is taken over by the scroller: GTK
/// cancels the page's gesture, and ends it as if it had been let go of.
#[gtk::test]
fn gtk_ui_a_press_taken_away_from_the_page_gives_nothing() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, SOURCE);
    press_button(viewer);
    let start = fixture.on_screen(TARGET);
    let none = gdk::ModifierType::empty();
    for offset in [(0.0, -40.0), (0.0, 0.0)] {
        selection::press(viewer, 0, start, none);
        selection::grab_lost(viewer);
        selection::release(viewer, 0, None, Some(start), offset, none);
        assert!(armed(viewer), "{offset:?}");
        assert!(entries(viewer).is_empty());
        assert_eq!(selected(viewer), Some((0, "Source".into())));
    }
    // The next one is the page's own.
    selection::press(viewer, 0, start, none);
    selection::release(viewer, 0, None, Some(start), (0.0, 0.0), none);
    assert_eq!(entries(viewer).len(), 1);
}

/// The outline of a text goes round its box, and a click on it is the text's.
#[gtk::test]
fn gtk_ui_a_press_on_the_band_round_a_text_is_for_that_text() {
    let fixture = page();
    let viewer = fixture.viewer();
    let bbox = (fixture.runs.iter())
        .find(|run| run.text == "Target words")
        .expect("the line")
        .bbox;
    choose(&fixture, SOURCE);
    press_button(viewer);
    let scale = with_session(viewer, |session| session.pages[0].budget.factor);
    let band = (bbox.x - 3.0 / scale, bbox.y + bbox.height / 2.0);
    assert!(matches!(
        block::text_block_at(viewer, 0, band),
        block::TextHit::Miss
    ));
    press_on(viewer, 0, band);
    assert!(!armed(viewer), "{}", viewer.last_said());
    assert_eq!(saved(viewer, 1, "Target words"), plain(30.0, 1.0, RED));
}

/// The second press of a double click is part of the first.
#[gtk::test]
fn gtk_ui_a_double_click_gives_the_format_and_opens_no_editor() {
    let fixture = page();
    let viewer = fixture.viewer();
    let layer = with_session(viewer, |session| session.pages[0].highlights.clone());
    block::connect_double_click(&layer, viewer, 0);
    let clicks = (layer.observe_controllers().into_iter())
        .filter_map(|controller| controller.ok()?.downcast::<GestureClick>().ok())
        .last()
        .expect("the double click's gesture");
    let double_click = || {
        for n in 1..=2 {
            // The window settles between the two, and may rescale the page.
            let (x, y) = fixture.on_screen(TARGET);
            clicks.emit_by_name::<()>("pressed", &[&n, &x, &y]);
            press_on(viewer, 0, TARGET);
            clicks.emit_by_name::<()>("released", &[&n, &x, &y]);
        }
        pump_for(std::time::Duration::from_millis(50));
        with_session(viewer, |session| session.content_editor.is_some())
    };
    choose(&fixture, SOURCE);
    press_button(viewer);
    assert!(!double_click());
    assert_eq!(entries(viewer).len(), 1);
    assert_eq!(selected(viewer), Some((0, "Target words".into())));
    assert!(double_click(), "the next one is an ordinary one");
}

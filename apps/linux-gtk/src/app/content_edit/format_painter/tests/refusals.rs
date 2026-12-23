//! What cannot be copied or given: the reason is said and nothing changes.

use pdf_document::Command;
use pdf_edit::Selection;

use super::*;
use crate::app::content_edit::clipboard::current_selection;
use crate::app::content_edit::locks::{self, act::toggle as toggle_lock};
use crate::app::content_edit::tracked::testing::{run, settle};
use crate::app::state::{ContentEditAccess, EditorField};
use crate::app::test_fixtures::forbid_checkpoints;

/// What a refusal leaves as it was.
fn state_of(viewer: &Viewer) -> (Vec<Command>, u64, u64) {
    let entries = entries(viewer);
    with_session(viewer, |session| {
        let generation = session.content_checkpoints.generation();
        (entries, session.edit_revision, generation)
    })
}

/// Copies from `source` and presses the button and then `target`, which has
/// to be refused with `reason`; and gives it by the key as well.
fn refused(fixture: &Fixture, source: (f64, f64), target: (f64, f64), reason: &str) {
    let viewer = fixture.viewer();
    choose(fixture, source);
    press_button(viewer);
    let before = state_of(viewer);
    press_on(viewer, 0, target);
    assert_eq!(viewer.last_said(), reason);
    assert_eq!(state_of(viewer), before);
    assert!(armed(viewer), "for a text that does take it");
    disarm(viewer);
    viewer.info("");
    choose(fixture, target);
    key(viewer, PASTE_FORMAT);
    assert_eq!(viewer.last_said(), reason, "by the key");
    assert_eq!(state_of(viewer), before);
}

#[gtk::test]
fn gtk_ui_with_nothing_copied_the_key_says_so() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, TARGET);
    key(viewer, PASTE_FORMAT);
    let said = viewer.last_said().to_string();
    assert_eq!(said, with_keys("edit-format-none", COPY_FORMAT));
    assert!(said.contains("Ctrl+Alt+C"), "{said}");
    assert!(entries(viewer).is_empty());
}

#[gtk::test]
fn gtk_ui_a_locked_text_is_copied_from_but_not_given_to() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, SOURCE);
    toggle_lock(viewer);
    refused(&fixture, TARGET, SOURCE, &tr(locks::LOCKED));

    choose(&fixture, SOURCE);
    press_button(viewer);
    press_on(viewer, 0, TARGET);
    assert_eq!(saved(viewer, 1, "Target words"), plain(30.0, 1.0, RED));
}

#[gtk::test]
fn gtk_ui_text_that_takes_no_such_format_says_why() {
    let ghost = b" BT 3 Tr /F1 20 Tf 100 400 Td (Ghost) Tj ET";
    let fixture = opened(document_of(&[PAGE, ghost].concat()));
    refused(
        &fixture,
        SOURCE,
        (110.0, 405.0),
        &tr("edit-text-look-invisible"),
    );
}

#[gtk::test]
fn gtk_ui_a_font_that_is_bold_itself_is_not_made_regular() {
    let content = [PAGE, b" BT /F2 20 Tf 100 400 Td (Heavy) Tj ET"].concat();
    let mut document = document_of(&content);
    let first = document.get_pages()[&1];
    let mut resources = document.get_page_resources(first).unwrap().1;
    let resources = document
        .get_dictionary_mut(resources.remove(0))
        .expect("the page's resources");
    // The only font there is to write "Heavy" in.
    resources.set(
        "Font",
        dictionary! {
            "F1" => dictionary! {
                "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Times-Roman",
            },
            "F2" => dictionary! {
                "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica-Bold",
            },
        },
    );
    let fixture = opened(document);
    refused(
        &fixture,
        SOURCE,
        (110.0, 405.0),
        &tr("edit-style-bold-fixed"),
    );
}

/// Bold in a face of its own pushes the second word, and the lines of both are
/// drawn again: the first one's, which is locked, longer.
#[gtk::test]
fn gtk_ui_a_locked_line_holds_a_bold_format_that_draws_it_again() {
    let under = |x: f64, y: f64, width: f64| {
        format!(
            " /VUnderline BMC q 1 0 0 1 0 0 cm 1 0 0 1 {x} {y} cm 0 0 0 rg \
             0 -1.8 {width} 0.6 re f Q EMC"
        )
    };
    let content = [
        "BT /F2 12 Tf 100 700 Td (Source) Tj ET \
         BT /F1 12 Tf 100 600 Td (Hello) Tj ( world) Tj ET",
        &under(100.0, 700.0, 40.0),
        &under(100.0, 600.0, 27.336),
        &under(127.336, 600.0, 32.004),
    ]
    .concat();
    let mut document = document_of(content.as_bytes());
    let first = document.get_pages()[&1];
    let mut resources = document.get_page_resources(first).unwrap().1;
    let resources = document
        .get_dictionary_mut(resources.remove(0))
        .expect("the page's resources");
    let font = |name: &str| {
        dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => name,
            "Encoding" => "WinAnsiEncoding",
        }
    };
    let fonts = dictionary! { "F1" => font("Helvetica"), "F2" => font("Helvetica-Bold") };
    resources.set("Font", fonts);
    let fixture = opened(document);
    let viewer = fixture.viewer();
    let line = Selection {
        paths: vec![items(viewer, 0).paths[1].clone()],
        ..Selection::default()
    };
    assert_eq!(line.paths[0].bbox.width.round(), 27.0);
    let keys = [crate::app::content_edit::tracked::keys(&line)];
    let page = line.paths[0].page;
    let lock = |session: &mut DocumentSession| session.content_tracked.lock(page, &keys);
    assert_eq!(with_session(viewer, lock), 1);
    let (source, target) = ((110.0, 704.0), (110.0, 604.0));
    refused(&fixture, source, target, &tr(locks::LINE_LOCKED));

    with_session(viewer, |session| {
        session.content_tracked.unlock(page, &keys[0])
    });
    choose(&fixture, source);
    press_button(viewer);
    press_on(viewer, 0, target);
    assert_eq!(entries(viewer).len(), 1, "{}", viewer.last_said());
}

/// Letters 30 points apart in text at 30 are too far apart in none of it but
/// a text whose size stays at 12.
#[gtk::test]
fn gtk_ui_a_spacing_the_size_does_not_take_is_refused_in_its_own_words() {
    let content = b"BT /F1 30 Tf 30 Tc 100 700 Td (Wide) Tj ET \
BT /F1 40 Tf 100 640 Td (Large) Tj ET BT 0 Tc /F1 12 Tf 100 500 Td (Small) Tj ET";
    let fixture = opened(document_of(content));
    let viewer = fixture.viewer();
    choose(&fixture, NOTHING);
    shift_click(&fixture, (110.0, 708.0));
    shift_click(&fixture, (110.0, 650.0));
    update_content_edit_controls(viewer);
    key(viewer, COPY_FORMAT);
    choose(&fixture, (110.0, 504.0));
    key(viewer, PASTE_FORMAT);
    assert_eq!(
        viewer.last_said(),
        tr("edit-format-letters-out-of-range"),
        "nothing of a field"
    );
    assert!(entries(viewer).is_empty());
}

#[gtk::test]
fn gtk_ui_a_document_that_may_not_be_edited_offers_nothing() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, SOURCE);
    press_button(viewer);
    let denied = ContentEditAccess::Forbidden;
    let reason = denied.refusal().expect("a reason");
    with_session(viewer, |session| session.content_edit_access = denied);
    press_on(viewer, 0, TARGET);
    assert_eq!(viewer.last_said(), reason);
    assert!(entries(viewer).is_empty());

    disarm(viewer);
    assert!(!viewer.copy_format.is_sensitive());
    let tooltip = viewer.copy_format.tooltip_text().unwrap_or_default();
    assert!(tooltip.ends_with(&reason), "{tooltip}");
    assert!(!enabled(viewer, COPY_FORMAT) && !enabled(viewer, PASTE_FORMAT));
}

/// A copy that is not saved yet is given the format through a checkpoint, and
/// where none may be taken it is refused.
#[gtk::test]
fn gtk_ui_what_the_queue_hides_goes_through_a_checkpoint_or_is_refused() {
    for allowed in [true, false] {
        let fixture = page();
        let viewer = fixture.viewer();
        let line = Selection {
            runs: vec![run(viewer, "Target words")],
            ..Selection::default()
        };
        crate::app::content_edit::duplicate::duplicate_by(viewer, 0, &line, (0.0, -160.0));
        settle(viewer);
        if !allowed {
            with_session(viewer, forbid_checkpoints);
        }
        choose(&fixture, SOURCE);
        press_button(viewer);
        let before = state_of(viewer);
        press_on(viewer, 0, (120.0, 444.0));
        if allowed {
            assert!(state_of(viewer).2 > before.2, "{}", viewer.last_said());
            assert!(!armed(viewer));
            assert_eq!(selected(viewer), Some((0, "Target words".into())));
            let at = with_session(viewer, |session| {
                current_selection(session).map(|(_, held)| held.runs[0].bbox.y)
            });
            assert!(at.is_some_and(|y| y < 450.0), "the copy, not the line");
        } else {
            let said = viewer.last_said().to_string();
            assert!(said.starts_with(&tr("edit-save-first")), "{said}");
            assert_eq!(state_of(viewer), before);
            assert!(armed(viewer));
        }
    }
}

#[gtk::test]
fn gtk_ui_text_being_retyped_is_not_copied_from_nor_given_to() {
    let fixture = page();
    let viewer = fixture.viewer();
    choose(&fixture, SOURCE);
    key(viewer, COPY_FORMAT);
    choose(&fixture, TARGET);
    block::retype_selected(viewer);
    update_content_edit_controls(viewer);
    key(viewer, PASTE_FORMAT);
    assert_eq!(viewer.last_said(), tr("edit-text-look-editing"));

    with_session(viewer, |session| {
        match &session.content_editor.as_ref().expect("an editor").field {
            EditorField::Line(entry) => entry.clone(),
            EditorField::Paragraph { .. } => panic!("one line opens an entry"),
        }
    })
    .set_text("Typed");
    key(viewer, COPY_FORMAT);
    assert_eq!(viewer.last_said(), tr("edit-format-editing"));
    press_button(viewer);
    assert!(!armed(viewer));
    with_session(viewer, |session| assert!(session.content_editor.is_some()));
    assert!(entries(viewer).is_empty());
    editor::cancel(viewer);
}

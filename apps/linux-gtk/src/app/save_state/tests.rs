//! The footer's save state: the pure mapping, and against a real window the
//! edits, undos and saves that move it.

use gtk::prelude::*;

use super::{shown_text, ActiveDocument, SaveState};
use crate::app::home::{show_editor, show_home};
use crate::app::i18n::{speak, tr, Language};
use crate::app::state::{DocumentSource, Viewer};
use crate::app::test_support::{wait_until, FileDocument};
use crate::app::write::save;

const FILE: ActiveDocument = ActiveDocument {
    has_file: true,
    unsaved: false,
};

#[test]
fn no_document_has_no_save_state() {
    assert_eq!(SaveState::of(None, false), None);
    assert_eq!(SaveState::of(None, true), None);
}

#[test]
fn a_document_that_matches_its_file_is_saved() {
    assert_eq!(SaveState::of(Some(FILE), false), Some(SaveState::Saved));
}

#[test]
fn a_changed_document_is_unsaved_with_or_without_a_file() {
    for has_file in [true, false] {
        let active = ActiveDocument {
            has_file,
            unsaved: true,
        };
        assert_eq!(SaveState::of(Some(active), false), Some(SaveState::Unsaved));
    }
}

#[test]
fn a_write_in_flight_outranks_every_other_state() {
    for (has_file, unsaved) in [(true, false), (true, true), (false, false)] {
        let active = ActiveDocument { has_file, unsaved };
        assert_eq!(SaveState::of(Some(active), true), Some(SaveState::Saving));
    }
}

#[test]
fn a_clean_document_with_no_file_is_not_saved_yet() {
    let active = ActiveDocument {
        has_file: false,
        unsaved: false,
    };
    assert_eq!(
        SaveState::of(Some(active), false),
        Some(SaveState::NotSavedYet)
    );
}

#[test]
fn every_state_reads_in_both_languages() {
    let states = [
        SaveState::Saved,
        SaveState::Unsaved,
        SaveState::Saving,
        SaveState::NotSavedYet,
    ];
    let english: Vec<String> = states.iter().map(|state| tr(state.key())).collect();
    assert_eq!(
        english,
        ["Saved", "Unsaved changes", "Saving…", "Not saved yet"]
    );
    let _spanish = speak(Language::Spanish);
    let spanish: Vec<String> = states.iter().map(|state| tr(state.key())).collect();
    assert_eq!(
        spanish,
        [
            "Guardado",
            "Cambios sin guardar",
            "Guardando…",
            "Sin guardar aún"
        ]
    );
    assert_eq!(
        tr("save-state-tooltip"),
        "Si el documento coincide con su archivo"
    );
}

/// Waits for the footer to say `expected`: it is redrawn on the main loop,
/// after whatever changed it.
fn footer_says(viewer: &Viewer, expected: &str) -> bool {
    wait_until(|| shown_text(viewer).as_deref() == Some(expected))
}

fn window_title(saving: &FileDocument) -> String {
    saving
        .built
        .window
        .title()
        .map(|title| title.to_string())
        .unwrap_or_default()
}

/// One real edit through the metadata panel: a `SetDocumentInfo` in the
/// shared history, recorded the way typing into the title records it.
/// Appended rather than set, so it is exactly one step: replacing the text
/// would record the deletion of what was there as a step of its own.
fn edit_the_title(viewer: &Viewer, typed: &str) {
    let entry = &viewer.metadata.title;
    let depth = undo_depth(viewer);
    let mut end = i32::try_from(entry.text().chars().count()).expect("a short title");
    entry.insert_text(typed, &mut end);
    assert_eq!(undo_depth(viewer), depth + 1, "one edit, one step");
}

fn undo_depth(viewer: &Viewer) -> usize {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.document_model.as_ref())
        .map_or(0, |document| document.pending_edits.undo_depth())
}

/// Opened, edited, undone back to the file, redone, saved: the footer, the
/// unsaved flag the tab and the close prompt read, and the window title move
/// together at every step.
#[gtk::test]
fn gtk_ui_the_footer_follows_edits_undo_back_to_the_file_and_save() {
    let saving = FileDocument::new("save-state");
    saving.open_file();
    let viewer = &saving.built.viewer;
    assert!(footer_says(viewer, "Saved"), "{:?}", shown_text(viewer));
    assert!(!window_title(&saving).starts_with('\u{2022}'));

    edit_the_title(viewer, "Quarterly");
    assert!(saving.dirty(), "an edit is unsaved");
    assert!(viewer.save_button.is_sensitive(), "Save lights with it");
    assert!(viewer.undo_action.is_enabled());
    assert!(footer_says(viewer, "Unsaved changes"));
    assert!(window_title(&saving).starts_with('\u{2022}'));

    viewer.undo_action.activate(None);
    assert!(
        !saving.dirty(),
        "undone back to the file, nothing is unsaved"
    );
    assert!(!viewer.save_button.is_sensitive(), "and Save agrees");
    assert!(footer_says(viewer, "Saved"));
    assert!(wait_until(|| !window_title(&saving).starts_with('\u{2022}')));

    viewer.redo_action.activate(None);
    assert!(saving.dirty(), "a redo is an edit again");
    assert!(footer_says(viewer, "Unsaved changes"));

    save(&saving.built.window, viewer);
    assert!(viewer.writing.get(), "the write is in flight");
    saving.wait_for_the_save();
    assert!(!viewer.writing.get(), "and over once it lands");
    assert!(!saving.dirty());
    assert!(footer_says(viewer, "Saved"));
    assert!(wait_until(|| !window_title(&saving).starts_with('\u{2022}')));
}

/// An undo that stops short of the file leaves the document unsaved: only
/// the step that empties the history clears it.
#[gtk::test]
fn gtk_ui_an_undo_short_of_the_file_stays_unsaved() {
    let saving = FileDocument::new("save-state-partial");
    saving.open_file();
    let viewer = &saving.built.viewer;
    edit_the_title(viewer, "First");
    edit_the_title(viewer, "Second");

    viewer.undo_action.activate(None);
    assert!(saving.dirty(), "one edit is still unsaved");
    assert!(footer_says(viewer, "Unsaved changes"));

    viewer.undo_action.activate(None);
    assert!(!saving.dirty());
    assert!(footer_says(viewer, "Saved"));
}

/// A crash-recovery restore was never the file, however far back it is
/// undone — as Save, which stays lit for it, already says.
#[gtk::test]
fn gtk_ui_a_restored_document_stays_unsaved_after_undoing_everything() {
    let saving = FileDocument::new("save-state-restored");
    saving.open_file();
    let viewer = &saving.built.viewer;
    if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
        session.unsaved_base = true;
    }
    edit_the_title(viewer, "Recovered");

    viewer.undo_action.activate(None);

    assert!(saving.dirty(), "the restored base is still not on disk");
    assert!(footer_says(viewer, "Unsaved changes"));
}

/// A document with no file behind it is not "Saved", and an edit to it is
/// unsaved like any other.
#[gtk::test]
fn gtk_ui_a_document_with_no_file_is_not_saved_yet() {
    let saving = FileDocument::new("save-state-sample");
    saving.open(DocumentSource::Embedded(crate::app::document::SAMPLE_PDF));
    let viewer = &saving.built.viewer;
    assert!(footer_says(viewer, "Not saved yet"));

    edit_the_title(viewer, "Draft");

    assert!(footer_says(viewer, "Unsaved changes"));
}

/// Shown on the screens that show the document, gone on Home, and a short
/// enough word that the footer still fits a narrow window.
#[gtk::test]
fn gtk_ui_the_footer_save_state_is_a_document_readout_that_fits_a_narrow_window() {
    let saving = FileDocument::new("save-state-layout");
    saving.open_file();
    let viewer = &saving.built.viewer;
    edit_the_title(viewer, "Narrow");
    assert!(footer_says(viewer, "Unsaved changes"));
    let label = &viewer.save_state;
    assert_eq!(
        label.parent().as_ref(),
        viewer.footer_zoom.parent().as_ref(),
        "the save state sits in the footer"
    );
    assert!(label.has_css_class("unsaved"));
    assert_eq!(
        label.tooltip_text().as_deref(),
        Some("Whether the document matches its file")
    );
    let footer = label.parent().expect("the footer");
    let (minimum_width, _, _, _) = footer.measure(gtk::Orientation::Horizontal, -1);
    assert!(
        minimum_width <= 700,
        "footer minimum width: {minimum_width}"
    );
    viewer.info("Something else happened");
    assert!(
        footer_says(viewer, "Unsaved changes"),
        "a status message does not replace it"
    );

    show_home(viewer);
    assert!(wait_until(|| !label.is_visible()), "nothing to say on Home");
    show_editor(viewer);
    assert!(wait_until(|| label.is_visible()));
}

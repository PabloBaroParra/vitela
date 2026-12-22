//! What is typed in the X/Y/W/H and Angle fields stays with the document it
//! was typed for (#965): a file's copy in another tab has the same object in
//! the same place, and is not that document.

use gtk::prelude::*;
use gtk::Entry;

use super::frame::Field;
use super::{refresh, selected};
use crate::app::content_edit::open_edit_pdf;
use crate::app::content_edit::test_support::Fixture;
use crate::app::content_edit::tracked::testing::{
    click, document_of, entries, page_of, settle, shown, with_session,
};
use crate::app::measure_unit::MeasureUnit;
use crate::app::state::{SelectedImage, Viewer};
use crate::app::tabs::switch_to;
use crate::app::test_support::{pump, FileDocument};

/// A picture 100 wide and 50 high at (300, 100).
const PICTURE: &[u8] = b"q 100 0 0 50 300 100 cm BI /W 1 /H 1 /CS /G /BPC 8 ID \x80 EI Q";
const INSIDE: (f64, f64) = (350.0, 125.0);

/// The fields under test, and what each reads for [`PICTURE`].
type Pick = fn(&Viewer) -> &Entry;
const FIELDS: [(Pick, &str); 2] = [
    (
        |viewer| viewer.edit_panel.inspector.field(Field::X),
        "300.0",
    ),
    (|viewer| &viewer.edit_panel.inspector.angle.entry, "0"),
];

/// How a field commits.
#[derive(Clone, Copy, Debug)]
enum Leave {
    Enter,
    FocusOut,
}

fn commit(viewer: &Viewer, field: &Entry, how: Leave) {
    match how {
        Leave::Enter => field.emit_activate(),
        Leave::FocusOut => {
            assert!(viewer.scroll.grab_focus());
            // Leaving commits from an idle.
            pump();
        }
    }
}

/// Selects the page's picture in the document in front.
fn select_picture(viewer: &Viewer) {
    open_edit_pdf(viewer);
    let item = shown(viewer).images[0].clone();
    with_session(viewer, |session| {
        session.selected_image = Some(SelectedImage {
            page_index: 0,
            item,
        });
    });
    refresh(viewer);
}

/// A file and its copy in two tabs, the picture selected in both, and the
/// copy in front.
fn file_and_copy(name: &str) -> FileDocument {
    let files = FileDocument::with_a_copy(name, &mut document_of(PICTURE));
    let viewer = &files.built.viewer;
    viewer.page_grid.set_unit(MeasureUnit::Pt);
    select_picture(viewer);
    switch_to(viewer, 0);
    select_picture(viewer);
    switch_to(viewer, 1);
    files
}

fn one_page() -> Fixture {
    let fixture = page_of(PICTURE);
    fixture.viewer().page_grid.set_unit(MeasureUnit::Pt);
    click(&fixture, INSIDE);
    refresh(fixture.viewer());
    fixture
}

#[gtk::test]
fn gtk_ui_a_value_typed_in_one_tab_is_not_done_in_another() {
    for how in [Leave::Enter, Leave::FocusOut] {
        for (pick, reads) in FIELDS {
            let files = file_and_copy("inspector-tabs");
            let viewer = &files.built.viewer;
            let field = pick(viewer);
            assert_eq!(field.text(), reads);
            assert!(field.grab_focus());
            field.set_text("45");

            switch_to(viewer, 0);
            with_session(viewer, |session| assert!(selected(session).is_some()));
            assert_eq!(field.text(), reads, "{how:?}: the other document's");
            commit(viewer, field, how);
            assert!(entries(viewer).is_empty(), "{how:?} {reads}");
            assert_eq!(field.text(), reads);

            switch_to(viewer, 1);
            assert!(entries(viewer).is_empty(), "{how:?} {reads}");
            assert_eq!(field.text(), reads);
        }
    }
}

/// The field may commit before the panel is refreshed for the document that
/// came to the front.
#[gtk::test]
fn gtk_ui_a_value_committed_before_a_refresh_is_not_done_in_another_document() {
    for how in [Leave::Enter, Leave::FocusOut] {
        for (pick, reads) in FIELDS {
            let fixture = one_page();
            let viewer = fixture.viewer();
            let field = pick(viewer);
            assert_eq!(field.text(), reads);
            assert!(field.grab_focus());
            field.set_text("45");
            viewer.state.borrow_mut().session_id += 1;
            commit(viewer, field, how);
            assert!(entries(viewer).is_empty(), "{how:?} {reads}");
            assert_eq!(field.text(), reads);
        }
    }
}

#[gtk::test]
fn gtk_ui_a_half_typed_value_survives_a_refresh_and_is_then_done() {
    for how in [Leave::Enter, Leave::FocusOut] {
        for (pick, _) in FIELDS {
            let fixture = one_page();
            let viewer = fixture.viewer();
            let field = pick(viewer);
            assert!(field.grab_focus());
            field.set_text("45");
            refresh(viewer);
            assert_eq!(field.text(), "45");
            commit(viewer, field, how);
            settle(viewer);
            assert_eq!(entries(viewer).len(), 1, "{how:?}");
        }
    }
}

//! `EditLog::names_imported_source`: when a session may let go of a PDF its
//! pages came from.

use super::*;
use crate::document::Rotation;

const SOURCE: ImportedDocumentId = ImportedDocumentId(3);

fn imported(id: u32) -> Page {
    Page::imported(
        PageId(id),
        SOURCE,
        0,
        PageSize::A4,
        Orientation::Portrait,
        Rotation::None,
    )
}

fn import(document: &mut Document, log: &mut EditLog) {
    let command = Command::ImportPages {
        index: 1,
        pages: vec![imported(1)],
    };
    assert!(log.apply(document, command));
}

fn one_page() -> Document {
    Document::with_pages(vec![Page::blank(
        PageId(0),
        PageSize::A4,
        Orientation::Portrait,
    )])
}

fn turn(page: u32) -> Command {
    Command::RotatePage {
        page: PageId(page),
        delta_degrees: 90,
    }
}

#[test]
fn an_import_names_its_source_until_neither_undo_nor_redo_can_bring_it_back() {
    let (mut document, mut log) = (one_page(), EditLog::new());
    assert!(!log.names_imported_source(SOURCE));

    import(&mut document, &mut log);
    assert!(log.names_imported_source(SOURCE));
    assert!(!log.names_imported_source(ImportedDocumentId(4)));

    assert!(log.undo(&mut document));
    assert!(log.names_imported_source(SOURCE), "a redo needs it");

    assert!(log.apply(&mut document, turn(0)));
    assert!(!log.names_imported_source(SOURCE), "the redo is gone");
}

#[test]
fn a_deleted_page_still_names_its_source() {
    let (mut document, mut log) = (one_page(), EditLog::new());
    import(&mut document, &mut log);
    for removal in [
        Command::remove_page(&document, 1).unwrap(),
        Command::remove_pages(&document, 1, 1).unwrap(),
    ] {
        let mut log = EditLog::new();
        let batch = Command::Batch(vec![removal.clone()]);
        assert!(batch.names_imported_source(SOURCE));
        assert!(removal.inverse().names_imported_source(SOURCE));
        assert!(log.apply(&mut document, removal));
        assert!(log.names_imported_source(SOURCE), "an undo needs it");
        assert!(log.undo(&mut document));
    }
}

//! `page_ids`: each page's stable identity, in page order — what a shell keys
//! a cache of per-page pictures on. Every other call on this boundary still
//! names a page by position; these pin that the ids follow the pages through
//! moves, turns, insertions, removals and history, which positions do not.

use std::collections::HashSet;

use pdf_ffi::{
    apply_edit, open_from_bytes, page_ids, redo, undo, DocumentHandle, FfiEditCommand,
    FfiOrientation, FfiPageSize,
};

fn handle(pages: u32) -> std::sync::Arc<DocumentHandle> {
    let mut doc = gen_fixtures::build_multi_page_document(pages, "page");
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).expect("save fixture document");
    open_from_bytes(bytes, None).expect("fixture opens")
}

fn edit(handle: &DocumentHandle, command: FfiEditCommand) {
    apply_edit(handle, command).expect("edit applies");
}

#[test]
fn every_page_has_its_own_id_in_page_order() {
    let handle = handle(4);
    let ids = page_ids(&handle);
    assert_eq!(ids.len(), 4);
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), 4, "{ids:?}");
}

#[test]
fn a_moved_block_keeps_its_ids() {
    let handle = handle(5);
    let before = page_ids(&handle);
    edit(
        &handle,
        FfiEditCommand::MovePages {
            from: 1,
            count: 2,
            to: 3,
        },
    );
    assert_eq!(
        page_ids(&handle),
        vec![before[0], before[3], before[4], before[1], before[2]]
    );
}

#[test]
fn a_turned_page_keeps_its_id() {
    let handle = handle(3);
    let before = page_ids(&handle);
    edit(
        &handle,
        FfiEditCommand::RotatePage {
            page: 1,
            delta_degrees: 90,
        },
    );
    assert_eq!(page_ids(&handle), before);
}

#[test]
fn an_inserted_page_gets_a_new_id_and_the_others_keep_theirs() {
    let handle = handle(2);
    let before = page_ids(&handle);
    edit(
        &handle,
        FfiEditCommand::InsertBlankPage {
            index: 1,
            size: FfiPageSize::A4,
            orientation: FfiOrientation::Portrait,
        },
    );
    let after = page_ids(&handle);
    assert_eq!((after[0], after[2]), (before[0], before[1]));
    assert!(!before.contains(&after[1]), "{after:?}");
}

#[test]
fn a_removed_page_takes_only_its_own_id() {
    let handle = handle(3);
    let before = page_ids(&handle);
    edit(&handle, FfiEditCommand::RemovePage { index: 0 });
    assert_eq!(page_ids(&handle), before[1..].to_vec());
}

#[test]
fn undo_and_redo_restore_the_ids_with_the_pages() {
    let handle = handle(4);
    let original = page_ids(&handle);
    edit(
        &handle,
        FfiEditCommand::MovePages {
            from: 0,
            count: 1,
            to: 3,
        },
    );
    edit(&handle, FfiEditCommand::RemovePages { index: 1, count: 2 });
    edit(
        &handle,
        FfiEditCommand::InsertBlankPage {
            index: 0,
            size: FfiPageSize::A4,
            orientation: FfiOrientation::Landscape,
        },
    );
    let edited = page_ids(&handle);

    assert!(undo(&handle) && undo(&handle) && undo(&handle));
    assert_eq!(page_ids(&handle), original, "undo puts every page back");

    assert!(redo(&handle) && redo(&handle) && redo(&handle));
    assert_eq!(
        page_ids(&handle),
        edited,
        "redo replays the same pages, the inserted one included"
    );
}

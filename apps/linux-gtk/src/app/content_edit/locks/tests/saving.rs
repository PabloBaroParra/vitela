//! Locks over a save and a preview refresh.

use super::*;
use crate::app::test_support::wait_until;

fn lock_items(viewer: &Viewer, index: usize, items: &[Selection]) {
    with_session(viewer, |session| {
        let page = session.document_model.as_ref().expect("a model").pages[index].id;
        for item in items {
            lock_item(session, page, item);
        }
    });
}

fn shape(all: &Selection, index: usize) -> Selection {
    Selection {
        paths: vec![all.paths[index].clone()],
        ..Selection::default()
    }
}

fn text(all: &Selection, index: usize) -> Selection {
    Selection {
        runs: vec![all.runs[index].clone()],
        ..Selection::default()
    }
}

/// The boxes of the locked shapes and how many texts are locked, on page
/// `index`.
fn locked_on(viewer: &Viewer, index: usize) -> (Vec<f64>, usize) {
    let all = items(viewer, index);
    with_session(viewer, |session| {
        let page = session.document_model.as_ref().expect("a model").pages[index].id;
        let locked = super::super::keys_on(session, page);
        let held = crate::app::content_edit::tracked::subset(&all, &locked);
        let lefts = held.paths.iter().map(|path| path.bbox.x.round());
        (lefts.collect(), held.runs.len())
    })
}

/// The locks survive the refresh an edit asks for, and the save, which
/// numbers every item anew; a copy stays loose through both.
#[gtk::test]
fn gtk_ui_a_refresh_and_a_save_keep_the_locks_and_write_nothing_of_them() {
    let file = open("locks", &mut painted());
    let viewer = &file.built.viewer;
    let all = items(viewer, 0);
    lock_items(viewer, 0, &[shape(&all, 1), text(&all, 0)]);
    crate::app::content_edit::duplicate::duplicate_by(viewer, 0, &shape(&all, 1), (90.0, -60.0));
    assert!(wait_until(|| !viewer
        .state
        .borrow()
        .preview_refresh_in_flight));
    assert_eq!(locked_on(viewer, 0), (vec![250.0], 1), "refreshed");

    save_and_wait(&file);

    assert!(entries(viewer).is_empty(), "the queue was written");
    assert_eq!(items(viewer, 0).paths.len(), 4);
    assert_eq!(locked_on(viewer, 0), (vec![250.0], 1), "saved");
    let (dirty, held) = with_session(viewer, |session| {
        let backing = session.save_backing.as_ref().expect("a backing");
        let bytes = backing.original_bytes.to_vec();
        (session.unsaved_to_disk, bytes)
    });
    assert!(!dirty);
    let text = String::from_utf8_lossy(&held).to_lowercase();
    assert!(!text.contains("lock"), "the file says nothing of it");
}

/// Twins in a file that paints the page in another order cannot be told
/// apart and lose their locks alone, and a lock stays on its own page.
#[gtk::test]
fn gtk_ui_a_save_drops_only_the_locks_it_cannot_place() {
    let mut base = gen_fixtures::build_multi_page_document(2, "Page");
    let twins: &[u8] = b"1 0 0 rg 100 300 50 50 re f\n1 0 0 rg 100 300 50 50 re f\n\
        0 0 1 rg 250 300 60 40 re f";
    for (number, content) in [(1, PAGE), (2, twins)] {
        let page = *base.get_pages().get(&number).expect("the page");
        base.change_page_content(page, content.to_vec())
            .expect("the page takes the new content");
    }
    let file = open("locks-twins", &mut base);
    let viewer = &file.built.viewer;
    let first = items(viewer, 0);
    lock_items(viewer, 0, &[shape(&first, 2)]);
    let second = items(viewer, 1);
    let to = pdf_document::Restack::ToBack;
    crate::app::content_edit::tracked::testing::restack(viewer, shape(&second, 2), to);
    lock_items(viewer, 1, &[shape(&second, 0), shape(&second, 2)]);

    save_and_wait(&file);

    assert_eq!(locked_on(viewer, 0), (vec![400.0], 0));
    assert_eq!(locked_on(viewer, 1), (vec![250.0], 0));
}

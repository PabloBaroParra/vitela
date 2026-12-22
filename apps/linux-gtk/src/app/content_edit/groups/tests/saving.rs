//! Groups over a save, which reopens the document from the file it wrote.

use super::*;
use crate::app::state::DocumentSource;
use crate::app::test_support::{pump_for, wait_until, FileDocument};
use crate::app::write::save;

/// `base`, written to a file opened in content-edit mode.
fn open(name: &str, base: &mut lopdf::Document) -> FileDocument {
    let file = FileDocument::new(name);
    let path = file.folder.join("groups.pdf");
    base.save(&path).expect("write the test file");
    file.open(DocumentSource::File(path));
    file.built.viewer.state.borrow_mut().content_edit_mode = true;
    file
}

/// Two rectangles alone.
const SHAPES: &[u8] = b"1 0 0 rg 100 300 50 50 re f\n0 0 1 rg 250 300 60 40 re f";

/// [`PAGE`], as a document.
fn painted() -> lopdf::Document {
    document_of(PAGE)
}

fn document_of(content: &[u8]) -> lopdf::Document {
    let mut base = gen_fixtures::build_multi_line_page_document(&["Hello world"]);
    let page = *base.get_pages().get(&1).expect("the fixture's page");
    base.change_page_content(page, content.to_vec())
        .expect("the page takes the new content");
    base
}

/// Every item of page `index` as it is shown.
fn items(viewer: &Viewer, index: usize) -> Selection {
    with_session(viewer, |session| {
        let page = session.document_model.as_ref().expect("a model").pages[index].id;
        let content = crate::app::content_edit::image::pending_content(session, page)
            .expect("the page reads");
        super::super::view::all_of(&content)
    })
}

/// The groups on page `index`: how many texts and shapes each holds.
fn groups_on(viewer: &Viewer, index: usize) -> Vec<(usize, usize)> {
    let all = items(viewer, index);
    with_session(viewer, |session| {
        super::super::partition(session, &all)
            .iter()
            .map(|group| (group.runs.len(), group.paths.len()))
            .collect()
    })
}

fn group_items(viewer: &Viewer, items: &Selection) {
    with_session(viewer, |session| {
        super::super::note_edits(session);
        let page = super::super::view::page_of(items).expect("a page");
        let items = super::super::view::keys(items);
        session.content_groups.group(page, &items);
    });
}

fn save_and_wait(file: &FileDocument) {
    file.mark_dirty();
    save(&file.built.window, &file.built.viewer);
    file.wait_for_the_save();
    pump_for(std::time::Duration::from_millis(50));
}

/// The moved group and the pasted one are both written, and both are groups
/// of the file's own items afterwards; undone work is let go of.
#[gtk::test]
fn gtk_ui_a_save_keeps_the_groups_on_what_it_wrote() {
    let file = open("groups", &mut painted());
    let viewer = &file.built.viewer;
    let all = items(viewer, 0);
    let first = Selection {
        runs: vec![all.runs[0].clone()],
        paths: vec![all.paths[0].clone()],
        ..Selection::default()
    };
    group_items(viewer, &first);
    crate::app::content_edit::duplicate::duplicate_by(viewer, 0, &first, (90.0, -60.0));
    assert!(wait_until(|| !viewer
        .state
        .borrow()
        .preview_refresh_in_flight));
    assert_eq!(groups_on(viewer, 0), [(1, 1), (1, 1)], "before the save");

    save_and_wait(&file);

    assert!(entries(viewer).is_empty(), "the queue was written");
    assert_eq!(groups_on(viewer, 0), [(1, 1), (1, 1)]);
    let all = items(viewer, 0);
    assert_eq!((all.runs.len(), all.paths.len()), (3, 4));
    // The two groups share nothing.
    let grouped = with_session(viewer, |session| super::super::partition(session, &all));
    assert_ne!(grouped[0].paths[0].id, grouped[1].paths[0].id);
    assert!(grouped
        .iter()
        .flat_map(|group| &group.paths)
        .all(|path| pdf_edit::pending_log_index(path.id).is_none()));
}

/// The pages were reordered before the save, and the reopened file numbers
/// them anew: the group stays with its page, not with its number.
#[gtk::test]
fn gtk_ui_a_group_travels_with_its_page_through_a_reorder_and_a_save() {
    let mut base = gen_fixtures::build_multi_page_document(2, "Page");
    let page = *base.get_pages().get(&1).expect("the first page");
    base.change_page_content(page, SHAPES.to_vec())
        .expect("the page takes the new content");
    let file = open("groups-reorder", &mut base);
    let viewer = &file.built.viewer;
    let first = items(viewer, 0);
    group_items(viewer, &first);
    let before = groups_on(viewer, 0);
    assert_eq!(before.len(), 1);

    with_session(viewer, |session| {
        let document = session.document_model.as_mut().expect("a model");
        crate::app::content_edit::command::apply_command(
            document,
            Command::MovePage { from: 0, to: 1 },
        );
    });
    assert_eq!(groups_on(viewer, 1), before, "moved with its page");
    save_and_wait(&file);

    assert_eq!(groups_on(viewer, 1), before);
    assert!(groups_on(viewer, 0).is_empty());
}

#[gtk::test]
fn gtk_ui_a_save_keeps_a_grouped_table() {
    let file = open("groups-table", &mut document_of(TABLE));
    let viewer = &file.built.viewer;
    let rules = Selection {
        paths: items(viewer, 0).paths,
        ..Selection::default()
    };
    assert_eq!(rules.paths.len(), 4);
    group_items(viewer, &rules);

    save_and_wait(&file);

    assert_eq!(groups_on(viewer, 0), [(0, 4)]);
}

/// Two groups on one page, and one on another: each comes back on its own.
#[gtk::test]
fn gtk_ui_a_save_keeps_every_group_of_every_page() {
    let mut base = gen_fixtures::build_multi_page_document(2, "Page");
    for (number, content) in [(1, PAGE), (2, SHAPES)] {
        let page = *base.get_pages().get(&number).expect("the page");
        base.change_page_content(page, content.to_vec())
            .expect("the page takes the new content");
    }
    let file = open("groups-pages", &mut base);
    let viewer = &file.built.viewer;
    let all = items(viewer, 0);
    for (run, path) in [(0, 0), (1, 1)] {
        let pair = Selection {
            runs: vec![all.runs[run].clone()],
            paths: vec![all.paths[path].clone()],
            ..Selection::default()
        };
        group_items(viewer, &pair);
    }
    group_items(viewer, &items(viewer, 1));

    save_and_wait(&file);

    assert_eq!(groups_on(viewer, 0), [(1, 1), (1, 1)]);
    assert_eq!(groups_on(viewer, 1), [(0, 2)]);
}

/// The clipboard outlives the document it was filled from, and its groups
/// with it.
#[gtk::test]
fn gtk_ui_a_group_is_pasted_into_another_document_as_a_group() {
    use crate::app::content_edit::clipboard;

    let file = open("groups-paste", &mut painted());
    let viewer = &file.built.viewer;
    let all = items(viewer, 0);
    let pair = Selection {
        runs: vec![all.runs[0].clone()],
        paths: vec![all.paths[0].clone()],
        ..Selection::default()
    };
    group_items(viewer, &pair);
    // With a loose shape, which stays loose.
    let mut copied = pair;
    copied.paths.push(all.paths[2].clone());
    with_session(viewer, |session| {
        session.content_selection = Some(crate::app::state::ContentSelection {
            page_index: 0,
            members: copied,
        });
    });
    assert!(clipboard::try_copy(viewer));

    let other = file.folder.join("other.pdf");
    document_of(SHAPES).save(&other).expect("write the other");
    file.open(DocumentSource::File(other));
    viewer.state.borrow_mut().content_edit_mode = true;
    let there = items(viewer, 0);
    assert_eq!((there.runs.len(), there.paths.len()), (0, 2), "the other");
    assert!(with_session(viewer, |session| session
        .content_groups
        .is_empty()));
    with_session(viewer, |session| {
        session.content_pointer = Some((0, (200.0, 600.0)));
    });
    assert!(clipboard::try_paste(viewer));

    let now = items(viewer, 0);
    assert_eq!((now.runs.len(), now.paths.len()), (1, 4));
    assert_eq!(groups_on(viewer, 0), [(1, 1)]);
    assert!(wait_until(|| !viewer
        .state
        .borrow()
        .preview_refresh_in_flight));
    save_and_wait(&file);
    assert_eq!(groups_on(viewer, 0), [(1, 1)], "and saved there");
}

/// A page brought in from another PDF is read from that PDF until the save
/// writes it into this one.
#[gtk::test]
fn gtk_ui_a_group_on_an_imported_page_holds_through_edits_and_a_save() {
    use pdf_document::{ImportedDocumentId, Orientation, Page, PageSize, Rotation};

    let file = open("groups-imported", &mut painted());
    let viewer = &file.built.viewer;
    let source = ImportedDocumentId(1);
    with_session(viewer, |session| {
        let document = session.document_model.as_mut().expect("a model");
        let page = Page::imported(
            PageId(7),
            source,
            0,
            PageSize::A4,
            Orientation::Portrait,
            Rotation::None,
        );
        crate::app::content_edit::command::apply_command(
            document,
            Command::ImportPages {
                index: 1,
                pages: vec![page],
            },
        );
        session
            .imported_sources
            .push(crate::app::state::ImportedSource {
                id: source,
                document: pdf_manip::LopdfDocument::from_lopdf(document_of(TABLE)),
                name: "imported.pdf".to_string(),
            });
    });
    let rules = |viewer: &Viewer| Selection {
        paths: items(viewer, 1).paths,
        ..Selection::default()
    };
    group_items(viewer, &rules(viewer));
    assert_eq!(groups_on(viewer, 1), [(0, 4)]);
    assert!(groups_on(viewer, 0).is_empty(), "the ids are per page");

    let record = |command: Command| {
        with_session(viewer, |session| {
            crate::app::content_edit::test_support::record(session, command)
                .expect("the edit records");
        });
    };
    let left = rules(viewer).paths[1].clone();
    record(Command::RemovePath(left));
    assert_eq!(groups_on(viewer, 1), [(0, 3)]);
    with_session(viewer, |session| {
        crate::app::annotations::command::step_session(session, true);
    });
    assert_eq!(groups_on(viewer, 1), [(0, 4)], "undone");

    save_and_wait(&file);

    assert_eq!(groups_on(viewer, 1), [(0, 4)]);
    assert!(groups_on(viewer, 0).is_empty());
}

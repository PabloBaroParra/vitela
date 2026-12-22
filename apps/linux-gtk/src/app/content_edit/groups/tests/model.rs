//! The bookkeeping on its own: which ids answer for a group, and when.

use std::collections::HashSet;

use pdf_document::{ContentItemId, Document, EditLog, PathItem, PathPaint, Rect};

use super::super::model::{Groups, Key, Kind, Swap};
use super::*;

const PAGE_ID: PageId = PageId(0);

fn shape(id: ContentItemId) -> PathItem {
    PathItem {
        id,
        page: PAGE_ID,
        bbox: Rect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        },
        paint: PathPaint::Fill,
    }
}

fn key(id: u64) -> Key {
    (Kind::Path, ContentItemId(id))
}

fn pending(index: usize) -> Key {
    (Kind::Path, pdf_edit::pending_item_id(index, 0))
}

struct Page {
    document: Document,
    log: EditLog,
    groups: Groups,
}

impl Page {
    fn new() -> Self {
        Self {
            document: Document::blank(),
            log: EditLog::new(),
            groups: Groups::default(),
        }
    }

    fn edit(&mut self) {
        let removal = Command::RemovePath(shape(ContentItemId(99)));
        self.log.apply(&mut self.document, removal);
        self.groups.note_edits(&self.log);
    }

    fn undo(&mut self) {
        self.groups.note_edits(&self.log);
        assert!(self.log.undo(&mut self.document));
        self.groups.note_step(&self.log);
    }

    fn redo(&mut self) {
        self.groups.note_edits(&self.log);
        assert!(self.log.redo(&mut self.document));
        self.groups.note_step(&self.log);
    }

    fn group(&mut self, items: &[Key]) {
        self.groups.group(PAGE_ID, &items.iter().copied().collect());
    }

    fn on_page(&self) -> Vec<HashSet<Key>> {
        self.groups.on_page(PAGE_ID, &self.log)
    }
}

#[test]
fn a_pending_item_answers_only_while_its_own_entry_is_queued() {
    let mut page = Page::new();
    page.edit();
    page.group(&[key(1), pending(0)]);
    assert_eq!(page.on_page(), [HashSet::from([key(1), pending(0)])]);

    page.undo();
    assert_eq!(page.on_page(), [HashSet::from([key(1)])]);
    page.redo();
    assert_eq!(page.on_page(), [HashSet::from([key(1), pending(0)])]);

    page.undo();
    page.edit();
    assert_eq!(
        page.on_page(),
        [HashSet::from([key(1)])],
        "another entry took its place"
    );
}

/// An edit made elsewhere, of which the groups were not told, may have
/// taken an undone entry's place: its id is not trusted until they are.
#[test]
fn an_id_from_an_edit_not_yet_noted_is_nobody_s() {
    let mut page = Page::new();
    page.edit();
    page.group(&[key(1), pending(0)]);
    page.undo();
    let other = Command::RemovePath(shape(ContentItemId(98)));
    page.log.apply(&mut page.document, other);
    assert_eq!(page.on_page(), [HashSet::from([key(1)])]);
    page.groups.note_edits(&page.log);
    assert_eq!(page.on_page(), [HashSet::from([key(1)])]);
}

#[test]
fn a_group_is_dissolved_when_a_member_is_not_found_and_kept_when_it_is() {
    for (found, kept) in [(None, 0), (Some(vec![ContentItemId(7)]), 1)] {
        let mut page = Page::new();
        page.group(&[key(1)]);
        let none = EditLog::new();
        page.groups
            .swap_base(Swap::Checkpoint, &none, &none, |_, items| {
                assert_eq!(*items, HashSet::from([key(1)]));
                found.clone().map(|ids| vec![(key(1), ids)])
            });
        assert_eq!(page.on_page().len(), kept);
        if kept == 1 {
            assert_eq!(page.on_page(), [HashSet::from([key(7)])]);
        }
    }
}

/// Back in a base it was seen in, a member has the name it had there, and
/// nobody is asked.
#[test]
fn a_known_base_needs_no_rebinding() {
    let mut page = Page::new();
    page.group(&[key(1), key(2)]);
    let none = EditLog::new();
    page.groups
        .swap_base(Swap::Checkpoint, &none, &none, |_, _| {
            Some(vec![
                (key(1), vec![ContentItemId(2)]),
                (key(2), vec![ContentItemId(1), ContentItemId(3)]),
            ])
        });
    assert_eq!(page.on_page(), [HashSet::from([key(1), key(2), key(3)])]);
    page.groups.swap_base(Swap::Undo, &none, &none, |_, _| {
        panic!("both names are known here")
    });
    assert_eq!(page.on_page(), [HashSet::from([key(1), key(2)])]);
    page.groups.swap_base(Swap::Redo, &none, &none, |_, _| {
        panic!("both names are known here too")
    });
    assert_eq!(page.on_page(), [HashSet::from([key(1), key(2), key(3)])]);
}

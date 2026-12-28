//! The bookkeeping on its own: which ids answer for a group or a lock, and
//! when.

use std::collections::{HashMap, HashSet};

use pdf_document::{Command, ContentItemId, Document, EditLog, PageId, PathItem, PathPaint, Rect};

use super::model::{Key, Kind, Swap, Tracked};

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
    tracked: Tracked,
}

impl Page {
    fn new() -> Self {
        Self {
            document: Document::blank(),
            log: EditLog::new(),
            tracked: Tracked::default(),
        }
    }

    fn edit(&mut self) {
        let removal = Command::RemovePath(shape(ContentItemId(99)));
        self.log.apply(&mut self.document, removal);
        self.tracked.note_edits(&self.log);
    }

    fn undo(&mut self) {
        self.tracked.note_edits(&self.log);
        assert!(self.log.undo(&mut self.document));
        self.tracked.note_step(&self.log);
    }

    fn redo(&mut self) {
        self.tracked.note_edits(&self.log);
        assert!(self.log.redo(&mut self.document));
        self.tracked.note_step(&self.log);
    }

    fn group(&mut self, items: &[Key]) {
        self.tracked
            .group(PAGE_ID, &items.iter().copied().collect());
    }

    fn lock(&mut self, items: &[&[Key]]) -> usize {
        let items: Vec<HashSet<Key>> = (items.iter())
            .map(|item| item.iter().copied().collect())
            .collect();
        self.tracked.lock(PAGE_ID, &items)
    }

    fn unlock(&mut self, items: &[Key]) -> usize {
        let items = items.iter().copied().collect();
        self.tracked.unlock(PAGE_ID, &items)
    }

    fn locks(&self) -> HashSet<Key> {
        (*self.tracked.locked_on(PAGE_ID, &self.log)).clone()
    }

    fn on_page(&self) -> Vec<HashSet<Key>> {
        self.tracked.groups_on(PAGE_ID, &self.log)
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
    page.tracked.note_edits(&page.log);
    assert_eq!(page.on_page(), [HashSet::from([key(1)])]);
}

#[test]
fn a_group_is_dissolved_when_a_member_is_not_found_and_kept_when_it_is() {
    for (found, kept) in [(vec![], 0), (vec![ContentItemId(7)], 1)] {
        let mut page = Page::new();
        page.group(&[key(1)]);
        let none = EditLog::new();
        page.tracked
            .swap_base(Swap::Checkpoint, &none, &none, |_, items| {
                assert_eq!(*items, HashSet::from([key(1)]));
                HashMap::from([(key(1), found.clone())])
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
    page.lock(&[&[key(1)]]);
    let none = EditLog::new();
    page.tracked
        .swap_base(Swap::Checkpoint, &none, &none, |_, _| {
            HashMap::from([
                (key(1), vec![ContentItemId(2)]),
                (key(2), vec![ContentItemId(1), ContentItemId(3)]),
            ])
        });
    assert_eq!(page.on_page(), [HashSet::from([key(1), key(2), key(3)])]);
    page.tracked.swap_base(Swap::Undo, &none, &none, |_, _| {
        panic!("both names are known here")
    });
    assert_eq!(page.on_page(), [HashSet::from([key(1), key(2)])]);
    page.tracked.swap_base(Swap::Redo, &none, &none, |_, _| {
        panic!("both names are known here too")
    });
    assert_eq!(page.on_page(), [HashSet::from([key(1), key(2), key(3)])]);
}

/// A lock is a set of its own: one that cannot be found again takes no other
/// with it. However many there are, a page is asked about once.
#[test]
fn a_lost_lock_leaves_the_others_and_a_page_is_asked_once() {
    let mut page = Page::new();
    assert_eq!(page.lock(&[&[key(1)], &[key(2)], &[key(3)]]), 3);
    let none = EditLog::new();
    let mut asked = 0;
    page.tracked
        .swap_base(Swap::Checkpoint, &none, &none, |_, items| {
            asked += 1;
            assert_eq!(items.len(), 3);
            HashMap::from([
                (key(1), Vec::new()),
                (key(2), vec![ContentItemId(5), ContentItemId(6)]),
                // Not on the page: it keeps its lock for when it is back.
            ])
        });
    assert_eq!(asked, 1);
    assert_eq!(page.locks(), HashSet::from([key(5), key(6)]));
    page.tracked
        .swap_base(Swap::Undo, &none, &none, |_, items| {
            assert!(items.is_empty(), "each has the name it had: {items:?}");
            HashMap::new()
        });
    assert_eq!(page.locks(), HashSet::from([key(2), key(3)]));
}

/// Pieces of one line in two groups are one line again after an undo, which
/// is in neither.
#[test]
fn groups_that_would_share_an_item_are_dissolved() {
    let mut page = Page::new();
    let none = EditLog::new();
    page.tracked
        .swap_base(Swap::Checkpoint, &none, &none, |_, _| HashMap::new());
    page.group(&[key(1), key(3)]);
    page.group(&[key(2), key(4)]);
    page.group(&[key(5), key(6)]);
    page.tracked
        .swap_base(Swap::Undo, &none, &none, |_, items| {
            let now = |item: &Key| match item.1 .0 {
                1 | 2 => ContentItemId(9),
                other => ContentItemId(other),
            };
            items.iter().map(|item| (*item, vec![now(item)])).collect()
        });
    assert_eq!(page.on_page(), [HashSet::from([key(5), key(6)])]);
}

#[test]
fn unlocking_releases_what_is_named_and_nothing_else() {
    let mut page = Page::new();
    page.lock(&[&[key(1), key(2)], &[key(3)]]);
    assert!(page.tracked.has_locks());
    assert_eq!(page.unlock(&[key(1)]), 1);
    assert_eq!(page.locks(), HashSet::from([key(2), key(3)]));
    assert_eq!(page.unlock(&[key(1)]), 0, "nothing of it is locked now");
    assert_eq!(page.unlock(&[key(2), key(3), key(4)]), 2);
    assert!(page.tracked.is_empty());
}

/// A line an undo took off the page is not left locked by itself.
#[test]
fn a_line_that_is_gone_is_unlocked_with_its_block() {
    let mut page = Page::new();
    page.edit();
    page.lock(&[&[key(1), pending(0)]]);
    page.undo();
    assert_eq!(page.locks(), HashSet::from([key(1)]));
    assert_eq!(page.unlock(&[key(1)]), 1);
    page.redo();
    assert_eq!(page.locks(), HashSet::new());
}

/// An item has one lock: asked for again, it is not made again.
#[test]
fn a_locked_item_is_not_locked_twice() {
    let mut page = Page::new();
    assert_eq!(page.lock(&[&[key(1)]]), 1);
    assert_eq!(page.lock(&[&[key(1)], &[key(2)]]), 1);
    assert_eq!(page.unlock(&[key(1)]), 1);
    assert_eq!(page.locks(), HashSet::from([key(2)]));
}

/// The answer is kept between questions, and never past a change.
#[test]
fn the_locked_items_are_remembered_until_something_changes() {
    let mut page = Page::new();
    page.lock(&[&[key(1)]]);
    let first = page.tracked.locked_on(PAGE_ID, &page.log);
    let again = page.tracked.locked_on(PAGE_ID, &page.log);
    assert!(std::sync::Arc::ptr_eq(&first, &again));

    page.group(&[key(1), key(2)]);
    assert_eq!(page.locks(), HashSet::from([key(1), key(2)]), "whole");
    page.edit();
    page.lock(&[&[pending(0)]]);
    assert_eq!(page.locks().len(), 3);
    page.undo();
    assert_eq!(page.locks(), HashSet::from([key(1), key(2)]));
    page.edit();
    assert_eq!(page.locks(), HashSet::from([key(1), key(2)]), "a new entry");
    page.tracked.ungroup(PAGE_ID, &HashSet::from([key(1)]));
    assert_eq!(page.locks(), HashSet::from([key(1)]));
    page.unlock(&[key(1)]);
    assert_eq!(page.locks(), HashSet::new());
}

/// The FFI keeps its session behind a mutex, which only what can go to
/// another thread may be in.
#[test]
fn the_sets_can_go_to_another_thread() {
    fn sent<T: Send>() {}
    sent::<Tracked>();
    sent::<super::Watch>();
}

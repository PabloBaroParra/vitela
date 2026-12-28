//! Which items a group or a lock holds, kept true while the items' ids are
//! not.
//!
//! A content item's id is only good for one base: the file as it was last
//! parsed, plus the queue of edits on top of it. Three things change under
//! a remembered id, and each is answered here without looking at the page:
//!
//! - **A checkpoint swaps the base**, and undo and redo swap it back and
//!   forth. Every base gets a [`Frame`], and a member has a [`Name`] per
//!   frame it was seen in. Stepping back to a base finds the names it had
//!   there, members a later base no longer held included.
//! - **An edit takes an item off the page, and an undo puts it back.** A
//!   member is never dropped for being absent: it stops answering while it
//!   is gone, and answers again once it is back.
//! - **A pending item's id is its place in the queue**, so once a paste is
//!   undone the next insertion gets the same id. Every queue entry has a
//!   serial, new for each fresh edit and kept through undo and redo, and a
//!   pending item's name carries it: the id alone is not a match.
//!
//! What moves a member to its name in a base it was never seen in is the
//! core's rebinding, asked for by [`super::follow`]. It is all or nothing
//! for each [`Set`]: a group with a member it cannot tell is dissolved. A
//! lock is a set of its own for every item, so one that is lost takes no
//! other with it. All the sets of a page are asked about at once.
//!
//! A group takes in the lines a retype adds to a paragraph of it. A lock
//! does not: what is locked is not retyped, so it is what was selected when
//! it was locked, and nothing that came later.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use pdf_document::{Command, ContentItemId, EditLog, PageId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Run,
    Image,
    Path,
}

/// An item of the live page: ids are numbered per kind.
pub type Key = (Kind, ContentItemId);

/// What an item is called in one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Name {
    frame: u64,
    id: ContentItemId,
    /// The serial of the queue entry a pending item comes from; `None` for
    /// an item the base itself holds.
    entry: Option<u64>,
}

#[derive(Debug)]
struct Member {
    kind: Kind,
    /// Several in one frame where the base wrote one run as several.
    names: Vec<Name>,
}

/// Items that stand or fall together: a group, or one locked item — a text
/// block's runs, an image or a shape.
#[derive(Debug)]
struct Set {
    page: PageId,
    members: Vec<Member>,
}

/// One base and the queue on top of it.
#[derive(Debug, Default)]
struct Frame {
    id: u64,
    /// One serial per queue entry, undone ones included while a redo can
    /// still bring them back. Never fewer than `entries`.
    serials: Vec<u64>,
    /// How many entries the queue had when it was last looked at.
    entries: usize,
}

impl Frame {
    fn name(&self, id: ContentItemId) -> Option<Name> {
        let entry = match pdf_edit::pending_log_index(id) {
            // An undone entry keeps its serial for a redo, but names nothing
            // while it is undone.
            Some(index) => Some(*self.serials[..self.entries].get(index)?),
            None => None,
        };
        Some(Name {
            frame: self.id,
            id,
            entry,
        })
    }

    fn knows(&self, name: &Name) -> bool {
        self.name(name.id) == Some(*name)
    }
}

/// How the live base was swapped for another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Swap {
    /// A checkpoint wrote the queue into a new base.
    Checkpoint,
    /// An undo stepped back to the base before.
    Undo,
    /// A redo stepped forward to the base an undo left.
    Redo,
}

/// What each item is in the other base: nothing for one that cannot be told
/// there. An item the page does not show is left out.
pub(super) type Rebound = HashMap<Key, Vec<ContentItemId>>;

/// The groups and the locks of one open document. Flat: an item is in one
/// group at most, and has one lock.
#[derive(Debug, Default)]
pub struct Tracked {
    groups: Vec<Set>,
    locks: Vec<Set>,
    live: Frame,
    behind: Vec<Frame>,
    ahead: Vec<Frame>,
    /// The last frame id or entry serial handed out.
    last: u64,
    /// The locked items of each page asked about since anything here last
    /// changed: every press, motion and redraw asks.
    locked: RefCell<HashMap<PageId, LockedOn>>,
}

/// A page's locked items, and how long the queue was when they were told.
type LockedOn = (usize, Arc<HashSet<Key>>);

impl Tracked {
    pub fn is_empty(&self) -> bool {
        !self.has_groups() && !self.has_locks()
    }

    pub fn has_groups(&self) -> bool {
        !self.groups.is_empty()
    }

    pub fn has_locks(&self) -> bool {
        !self.locks.is_empty()
    }

    fn fresh(&mut self) -> u64 {
        self.last += 1;
        self.last
    }

    /// Takes in the edits recorded since the queue was last looked at. Must
    /// run before a history step moves the queue, and before a group or a
    /// lock is made of anything those edits added.
    pub fn note_edits(&mut self, log: &EditLog) {
        let entries = log.entries().len();
        if entries != self.live.entries {
            self.locked.get_mut().clear();
        }
        // A fresh edit ends every undone future: those entries are gone for
        // good, and the places they had belong to whatever came next.
        if entries > self.live.entries || !log.can_redo() {
            self.live.serials.truncate(self.live.entries.min(entries));
        }
        self.pad(entries);
        self.live.entries = entries;
    }

    /// Takes in one undo or redo within the live base.
    pub(super) fn note_step(&mut self, log: &EditLog) {
        self.locked.get_mut().clear();
        let entries = log.entries().len();
        self.pad(entries);
        self.live.entries = entries;
    }

    fn pad(&mut self, entries: usize) {
        while self.live.serials.len() < entries {
            let serial = self.fresh();
            self.live.serials.push(serial);
        }
    }

    /// Follows every set to the base `swap` made live. `from` and `to` are
    /// the queues on either side at the moment both bases show the same
    /// page; `rebind`, called once for each page, answers what items of the
    /// first are in the second. The caller notes the edit or step that came
    /// with the swap.
    pub(super) fn swap_base(
        &mut self,
        swap: Swap,
        from: &EditLog,
        to: &EditLog,
        mut rebind: impl FnMut(PageId, &HashSet<Key>) -> Rebound,
    ) {
        let returning = match swap {
            Swap::Checkpoint => {
                // The queue left behind lost its redo.
                self.live.serials.truncate(self.live.entries);
                self.ahead.clear();
                None
            }
            Swap::Undo => self.behind.pop(),
            Swap::Redo => self.ahead.pop(),
        };
        let next = returning.unwrap_or_else(|| Frame {
            id: self.fresh(),
            ..Frame::default()
        });
        let left = std::mem::replace(&mut self.live, next);
        self.note_step(to);
        let live = &self.live;
        for group in &mut self.groups {
            group.take_in_added(&left, from);
        }
        let mut asked: HashMap<PageId, HashSet<Key>> = HashMap::new();
        for set in self.groups.iter().chain(&self.locks) {
            asked
                .entry(set.page)
                .or_default()
                .extend(set.unnamed(&left, live));
        }
        asked.retain(|_, items| !items.is_empty());
        let found: HashMap<PageId, Rebound> = asked
            .into_iter()
            .map(|(page, items)| (page, rebind(page, &items)))
            .collect();
        for sets in [&mut self.groups, &mut self.locks] {
            sets.retain_mut(|set| match found.get(&set.page) {
                Some(found) => set.follow(&left, live, found),
                None => true,
            });
        }
        drop_sharing(&mut self.groups, live);
        match swap {
            Swap::Checkpoint | Swap::Redo => self.behind.push(left),
            Swap::Undo => self.ahead.push(left),
        }
    }

    /// Makes one group of `items`, taking in every group it touches: groups
    /// do not nest. An item an edit added is only taken in once that edit is
    /// noted ([`Self::note_edits`]).
    pub fn group(&mut self, page: PageId, items: &HashSet<Key>) {
        let set = Set::of(&mut self.groups, &self.live, page, items);
        self.groups.push(set);
        self.locked.get_mut().clear();
    }

    /// Releases every group `items` touches.
    pub fn ungroup(&mut self, page: PageId, items: &HashSet<Key>) {
        take_touched(&mut self.groups, &self.live, page, items);
        self.locked.get_mut().clear();
    }

    /// Locks each of `items` — the keys of one text block, image or shape —
    /// that is not locked yet. Returns how many that was. An item an edit
    /// added is only locked once that edit is noted ([`Self::note_edits`]).
    pub fn lock(&mut self, page: PageId, items: &[HashSet<Key>]) -> usize {
        let live = &self.live;
        let on_page = self.locks.iter().filter(|set| set.page == page);
        let held: HashSet<Key> = on_page.flat_map(|set| set.keys(live)).collect();
        let before = self.locks.len();
        for item in items {
            let loose = item.iter().filter(|key| !held.contains(key));
            let members: Vec<Member> = loose
                .filter_map(|&(kind, id)| {
                    let names = vec![live.name(id)?];
                    Some(Member { kind, names })
                })
                .collect();
            if !members.is_empty() {
                self.locks.push(Set { page, members });
            }
        }
        self.locked.get_mut().clear();
        self.locks.len() - before
    }

    /// Unlocks `items`, and nothing beside them. Returns how many locks had
    /// one of them.
    pub fn unlock(&mut self, page: PageId, items: &HashSet<Key>) -> usize {
        let live = &self.live;
        let mut touched = 0;
        self.locks.retain_mut(|set| {
            if set.page != page || !set.keys(live).any(|key| items.contains(&key)) {
                return true;
            }
            touched += 1;
            set.members
                .retain_mut(|member| member.stays_locked(live, items));
            !set.members.is_empty()
        });
        self.locked.get_mut().clear();
        touched
    }

    /// What else the locks that have one of `items` hold, whether or not the
    /// page shows it.
    pub fn locked_with(&self, page: PageId, items: &HashSet<Key>) -> HashSet<Key> {
        let on_page = self.locks.iter().filter(|set| set.page == page);
        on_page
            .filter(|set| set.keys(&self.live).any(|key| items.contains(&key)))
            .flat_map(|set| set.keys(&self.live))
            .filter(|key| !items.contains(key))
            .collect()
    }

    /// Each group's items on `page` with `log` queued, a retype's added lines
    /// included.
    pub(super) fn groups_on(&self, page: PageId, log: &EditLog) -> Vec<HashSet<Key>> {
        let sets = self.groups.iter().filter(|set| set.page == page);
        sets.map(|set| {
            let mut items: HashSet<Key> = set.keys(&self.live).collect();
            items.extend(added_lines(log, page, &items));
            items
        })
        .collect()
    }

    /// Each locked item on `page`.
    pub(super) fn locks_on(&self, page: PageId) -> Vec<HashSet<Key>> {
        let sets = self.locks.iter().filter(|set| set.page == page);
        sets.map(|set| set.keys(&self.live).collect()).collect()
    }

    /// Everything on `page` that is locked, with `log` queued: the locked
    /// items, and the rest of every group that has one.
    pub fn locked_on(&self, page: PageId, log: &EditLog) -> Arc<HashSet<Key>> {
        let entries = log.entries().len();
        if let Some((at, locked)) = self.locked.borrow().get(&page) {
            if *at == entries {
                return locked.clone();
            }
        }
        let sets = self.locks.iter().filter(|set| set.page == page);
        let mut locked: HashSet<Key> = sets.flat_map(|set| set.keys(&self.live)).collect();
        if !locked.is_empty() {
            locked = self.with_groups(page, log, locked);
        }
        let locked = Arc::new(locked);
        self.locked
            .borrow_mut()
            .insert(page, (entries, locked.clone()));
        locked
    }

    /// `items` with the rest of every group on `page` that has one of them.
    pub fn with_groups(
        &self,
        page: PageId,
        log: &EditLog,
        mut items: HashSet<Key>,
    ) -> HashSet<Key> {
        for group in self.groups_on(page, log) {
            if !group.is_disjoint(&items) {
                items.extend(group);
            }
        }
        items
    }

    /// Every page with a group or a lock on it.
    pub(super) fn pages(&self) -> HashSet<PageId> {
        let sets = self.groups.iter().chain(&self.locks);
        sets.map(|set| set.page).collect()
    }
}

/// Dissolves the groups that would share an item: one line written as
/// several, back in the base where it is one, belongs to no two of them.
fn drop_sharing(groups: &mut Vec<Set>, live: &Frame) {
    let mut holders: HashMap<(PageId, Key), usize> = HashMap::new();
    for group in groups.iter() {
        for key in group.keys(live).collect::<HashSet<_>>() {
            *holders.entry((group.page, key)).or_default() += 1;
        }
    }
    groups.retain(|group| {
        let mut keys = group.keys(live);
        !keys.any(|key| holders[&(group.page, key)] > 1)
    });
}

/// Takes every set `items` touches out of `sets`, and answers their members.
fn take_touched(
    sets: &mut Vec<Set>,
    live: &Frame,
    page: PageId,
    items: &HashSet<Key>,
) -> Vec<Member> {
    let (touched, kept) = std::mem::take(sets)
        .into_iter()
        .partition::<Vec<_>, _>(|set| {
            set.page == page && set.keys(live).any(|key| items.contains(&key))
        });
    *sets = kept;
    touched.into_iter().flat_map(|set| set.members).collect()
}

impl Set {
    /// One set of `items` and of all it touches in `sets`, which leaves them.
    fn of(sets: &mut Vec<Set>, live: &Frame, page: PageId, items: &HashSet<Key>) -> Self {
        let mut members = take_touched(sets, live, page, items);
        for &(kind, id) in items {
            let Some(name) = live.name(id) else {
                continue;
            };
            let held = |member: &Member| member.kind == kind && member.names.contains(&name);
            if !members.iter().any(held) {
                members.push(Member {
                    kind,
                    names: vec![name],
                });
            }
        }
        Self { page, members }
    }

    /// The members under their names in `frame`, whether or not the page
    /// still shows them.
    fn keys<'a>(&'a self, frame: &'a Frame) -> impl Iterator<Item = Key> + 'a {
        self.members.iter().flat_map(|member| member.keys(frame))
    }

    /// Makes members of the lines a retype added: the base they are about
    /// to be written into no longer says what they were added after.
    fn take_in_added(&mut self, from: &Frame, log: &EditLog) {
        let mut items: HashSet<Key> = self.keys(from).collect();
        for line in added_lines(log, self.page, &items) {
            if let Some(name) = from.name(line.1).filter(|_| items.insert(line)) {
                self.members.push(Member {
                    kind: line.0,
                    names: vec![name],
                });
            }
        }
    }

    /// The members `to` has no name for yet, as `from` has them.
    fn unnamed<'a>(&'a self, from: &'a Frame, to: &'a Frame) -> impl Iterator<Item = Key> + 'a {
        let members = self.members.iter().filter(|member| !member.is_in(to));
        members.flat_map(|member| member.keys(from))
    }

    /// Names in `to` the members `found` has there. `false` when one of
    /// them cannot be told.
    fn follow(&mut self, from: &Frame, to: &Frame, found: &Rebound) -> bool {
        for member in &mut self.members {
            if member.is_in(to) {
                continue;
            }
            let mut names = Vec::new();
            for key in member.keys(from) {
                match found.get(&key).map(Vec::as_slice) {
                    None => {}
                    Some([]) => return false,
                    Some(now) => names.extend(now.iter().filter_map(|id| to.name(*id))),
                }
            }
            for name in names {
                if !member.names.contains(&name) {
                    member.names.push(name);
                }
            }
        }
        true
    }
}

impl Member {
    fn keys<'a>(&'a self, frame: &'a Frame) -> impl Iterator<Item = Key> + 'a {
        let known = self.names.iter().filter(|name| frame.knows(name));
        known.map(|name| (self.kind, name.id))
    }

    fn is_in(&self, frame: &Frame) -> bool {
        self.names.iter().any(|name| frame.knows(name))
    }

    /// Whether a lock keeps this member when `items` are unlocked. A run
    /// written as several loses the pieces named. One an undo took off the
    /// page goes with the block it would come back to.
    fn stays_locked(&mut self, live: &Frame, items: &HashSet<Key>) -> bool {
        let kind = self.kind;
        let named = |name: &Name| live.knows(name) && items.contains(&(kind, name.id));
        if !self
            .names
            .iter()
            .any(|name| live.knows(name) && !named(name))
        {
            return false;
        }
        self.names.retain(|name| !named(name));
        true
    }
}

/// The lines a paragraph's retype put on `page` after a run in `items`: the
/// paragraph they belong to is in the set, so they are too.
fn added_lines(log: &EditLog, page: PageId, items: &HashSet<Key>) -> Vec<Key> {
    let mut added = Vec::new();
    for (index, entry) in log.entries().iter().enumerate() {
        let Command::Batch(children) = entry else {
            continue;
        };
        for (part, child) in children.iter().enumerate() {
            let Command::InsertTextRunLike { item, template } = child else {
                continue;
            };
            let after = (Kind::Run, template.id);
            if item.page == page && (items.contains(&after) || added.contains(&after)) {
                added.push((Kind::Run, pdf_edit::pending_item_id(index, part)));
            }
        }
    }
    added
}

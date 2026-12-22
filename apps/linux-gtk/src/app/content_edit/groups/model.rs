//! Which items a group holds, kept true while the items' ids are not.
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
//! core's rebinding, asked for by [`super::follow`]. It is all or nothing:
//! a group with a member it cannot tell is dissolved.

use std::collections::HashSet;

use pdf_document::{Command, ContentItemId, EditLog, PageId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Run,
    Image,
    Path,
}

/// An item of the live page: ids are numbered per kind.
pub(crate) type Key = (Kind, ContentItemId);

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

#[derive(Debug)]
struct Group {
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
pub(crate) enum Swap {
    /// A checkpoint wrote the queue into a new base.
    Checkpoint,
    /// An undo stepped back to the base before.
    Undo,
    /// A redo stepped forward to the base an undo left.
    Redo,
}

/// What each present item is in the other base, or `None` when they cannot
/// all be told. An item the page does not show is left out.
pub(crate) type Rebound = Option<Vec<(Key, Vec<ContentItemId>)>>;

/// The groups of one open document. Flat: an item is in one at most.
#[derive(Debug, Default)]
pub(crate) struct Groups {
    groups: Vec<Group>,
    live: Frame,
    behind: Vec<Frame>,
    ahead: Vec<Frame>,
    /// The last frame id or entry serial handed out.
    last: u64,
}

impl Groups {
    pub(crate) fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    fn fresh(&mut self) -> u64 {
        self.last += 1;
        self.last
    }

    /// Takes in the edits recorded since the queue was last looked at. Must
    /// run before a history step moves the queue, and before a group is
    /// made of anything those edits added.
    pub(crate) fn note_edits(&mut self, log: &EditLog) {
        let entries = log.entries().len();
        // A fresh edit ends every undone future: those entries are gone for
        // good, and the places they had belong to whatever came next.
        if entries > self.live.entries || !log.can_redo() {
            self.live.serials.truncate(self.live.entries.min(entries));
        }
        self.pad(entries);
        self.live.entries = entries;
    }

    /// Takes in one undo or redo within the live base.
    pub(crate) fn note_step(&mut self, log: &EditLog) {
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

    /// Follows the groups to the base `swap` made live. `from` and `to` are
    /// the queues on either side at the moment both bases show the same
    /// page; `rebind` answers what a group's items of the first are in the
    /// second. The caller notes the edit or step that came with the swap.
    pub(crate) fn swap_base(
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
        self.groups
            .retain_mut(|group| group.follow(&left, live, from, &mut rebind));
        match swap {
            Swap::Checkpoint | Swap::Redo => self.behind.push(left),
            Swap::Undo => self.ahead.push(left),
        }
    }

    /// Makes one group of `items`, taking in every group it touches: groups
    /// do not nest.
    pub(crate) fn group(&mut self, page: PageId, items: &HashSet<Key>) {
        let mut members = self.take_touched(page, items);
        for &(kind, id) in items {
            let Some(name) = self.live.name(id) else {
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
        self.groups.push(Group { page, members });
    }

    /// Releases every group `items` touches.
    pub(crate) fn ungroup(&mut self, page: PageId, items: &HashSet<Key>) {
        self.take_touched(page, items);
    }

    fn take_touched(&mut self, page: PageId, items: &HashSet<Key>) -> Vec<Member> {
        let live = &self.live;
        let (touched, kept) = std::mem::take(&mut self.groups)
            .into_iter()
            .partition::<Vec<_>, _>(|group| {
                group.page == page && !group.items(live).is_disjoint(items)
            });
        self.groups = kept;
        touched
            .into_iter()
            .flat_map(|group| group.members)
            .collect()
    }

    /// Each group's items on `page` with `log` queued, a retype's added lines
    /// included.
    pub(super) fn on_page(&self, page: PageId, log: &EditLog) -> Vec<HashSet<Key>> {
        self.groups
            .iter()
            .filter(|group| group.page == page)
            .map(|group| {
                let mut items = group.items(&self.live);
                items.extend(added_lines(log, page, &items));
                items
            })
            .collect()
    }

    /// Every page with a group on it.
    pub(super) fn pages(&self) -> HashSet<PageId> {
        self.groups.iter().map(|group| group.page).collect()
    }
}

impl Group {
    /// The members under their names in `frame`, whether or not the page
    /// still shows them.
    fn items(&self, frame: &Frame) -> HashSet<Key> {
        self.members
            .iter()
            .flat_map(|member| {
                let known = member.names.iter().filter(|name| frame.knows(name));
                known.map(|name| (member.kind, name.id))
            })
            .collect()
    }

    /// Names the members `rebind` finds in `to`. `false` when it cannot.
    fn follow(
        &mut self,
        from: &Frame,
        to: &Frame,
        log: &EditLog,
        rebind: &mut impl FnMut(PageId, &HashSet<Key>) -> Rebound,
    ) -> bool {
        // The lines a retype added are members from here on: the base they
        // are written into no longer says what they were added after.
        let mut items = self.items(from);
        for line in added_lines(log, self.page, &items) {
            if let Some(name) = from.name(line.1).filter(|_| items.insert(line)) {
                self.members.push(Member {
                    kind: line.0,
                    names: vec![name],
                });
            }
        }
        for member in &self.members {
            if member.names.iter().any(|name| to.knows(name)) {
                for name in member.names.iter().filter(|name| from.knows(name)) {
                    items.remove(&(member.kind, name.id));
                }
            }
        }
        if items.is_empty() {
            return true;
        }
        let Some(found) = rebind(self.page, &items) else {
            return false;
        };
        for ((kind, id), now) in found {
            let was = from.name(id);
            let member = self.members.iter_mut().find(|member| {
                member.kind == kind && was.is_some_and(|was| member.names.contains(&was))
            });
            if let Some(member) = member {
                member
                    .names
                    .extend(now.into_iter().filter_map(|id| to.name(id)));
            }
        }
        true
    }
}

/// The lines a paragraph's retype put on `page` after a run in `items`: the
/// paragraph they belong to is in the group, so they are too.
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

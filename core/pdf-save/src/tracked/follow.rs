//! Keeping groups and locks on their items while the document changes under them:
//! edits, undo and redo, checkpoints and saves.
//!
//! [`watch`] before an edit or a history step and [`Watch::edited`] or
//! [`Watch::stepped`] after it are all an edit's door has to do. Within one
//! base that is bookkeeping ([`super::model`]). Across a checkpoint the two
//! bases are compared at the moment they show the same page — the old queue
//! whole, the new one empty — and the core says which item became which.

use std::collections::HashSet;
use std::sync::Arc;

use pdf_document::{Document, EditLog, PageContent, PageId};
use pdf_edit::Selection;
use pdf_manip::LopdfDocument;

use super::items::{item_count, keys, shown_of};
use super::model::{Key, Kind, Rebound, Swap, Tracked};
use crate::bridge::ImportedSources;
use crate::checkpoint::{
    follow_items, trace_items, CheckpointSession, Followed, FollowedItems, PaintOrder, Ranks,
};
use crate::origin::{has_pending_content, PendingReader};

/// A checkpointing session that keeps groups and locks beside its base.
pub trait TrackedSession: CheckpointSession {
    /// [`CheckpointSession::base`], shared: [`Watch`] holds on to it over an
    /// edit, because a base a checkpoint left is parked as bytes alone.
    fn shared_base(&self) -> Arc<LopdfDocument>;
    fn tracked_mut(&mut self) -> &mut Tracked;
}

/// The whole document on one side of a swap, its queue as it was when both
/// sides showed the same pages. Built only once a base was swapped: it
/// copies the queue, pictures waiting to be saved included.
struct Moment {
    document: Document,
    base: Arc<LopdfDocument>,
}

impl Moment {
    /// The base `swap` left, with the queue the core parked beside it. Only
    /// content edits separate the two sides, so the live document has the
    /// pages of both.
    fn left<S: TrackedSession>(
        session: &S,
        document: &Document,
        base: Arc<LopdfDocument>,
        swap: Swap,
    ) -> Option<Self> {
        let checkpoints = session.checkpoints();
        let log = match swap {
            Swap::Checkpoint | Swap::Redo => checkpoints.log_behind(),
            Swap::Undo => checkpoints.log_ahead(),
        }?;
        let mut document = document.clone();
        document.pending_edits = log.clone();
        Some(Self { document, base })
    }

    /// The base `swap` made live. The session is past the shared moment by
    /// one edit or step: nothing was queued on a base just written, and the
    /// step back into an older one also undid the last edit there.
    fn entered<S: TrackedSession>(session: &S, swap: Swap) -> Self {
        let mut document = session.document().clone();
        let mut log = std::mem::take(&mut document.pending_edits);
        if swap == Swap::Undo {
            log.redo(&mut document);
            document.pending_edits = log;
        }
        Self {
            document,
            base: session.shared_base(),
        }
    }

    fn has(&self, page: PageId) -> bool {
        self.document.pages.iter().any(|held| held.id == page)
    }

    /// Reads its pages, which may be hundreds: a repeated group is one on
    /// each. Only a session with no imported PDF ever checkpoints.
    fn reader(&self) -> PendingReader<'_, '_> {
        PendingReader::new(&self.document, &self.base, ImportedSources::none())
    }

    /// Whether its queue leaves `page` as its base has it.
    fn leaves_alone(&self, page: PageId) -> bool {
        !has_pending_content(&self.document, page)
    }

    /// What writing its queue leaves of the order `page` is painted in.
    fn order(&self, page: PageId) -> PaintOrder {
        PaintOrder::of(&self.document, page)
    }
}

/// What has to be kept from before an edit or a history step to follow the
/// sets should it swap the base: cheap, since almost none does.
///
/// One left out after an edit that did swap it leaves the sets naming
/// whatever has their old ids now.
#[must_use = "the sets lose their items unless the edit or step is told"]
pub struct Watch {
    generation: u64,
    base: Arc<LopdfDocument>,
}

/// Call before an edit is recorded or a history step taken.
pub fn watch<S: TrackedSession>(session: &mut S) -> Watch {
    note(session, Tracked::note_edits);
    Watch {
        generation: session.checkpoints().generation(),
        base: session.shared_base(),
    }
}

/// Has the sets take in the live queue through `how`. They are out of the
/// session meanwhile, which lends the queue.
fn note<S: TrackedSession>(session: &mut S, how: impl FnOnce(&mut Tracked, &EditLog)) {
    let mut tracked = std::mem::take(session.tracked_mut());
    how(&mut tracked, &session.document().pending_edits);
    *session.tracked_mut() = tracked;
}

impl Watch {
    /// The edit watched for was recorded.
    pub fn edited<S: TrackedSession>(self, session: &mut S) {
        self.settle(session, Swap::Checkpoint);
        note(session, Tracked::note_edits);
    }

    /// The history step watched for was taken, back when `undo`.
    pub fn stepped<S: TrackedSession>(self, session: &mut S, undo: bool) {
        self.settle(session, if undo { Swap::Undo } else { Swap::Redo });
        note(session, Tracked::note_step);
    }

    fn settle<S: TrackedSession>(self, session: &mut S, swap: Swap) {
        if session.checkpoints().generation() == self.generation {
            return;
        }
        let none = EditLog::new();
        let sides = (!session.tracked_mut().is_empty())
            .then(|| Moment::entered(session, swap))
            .and_then(|entered| {
                let left = Moment::left(session, &entered.document, self.base, swap)?;
                Some((left, entered))
            });
        let Some((left, entered)) = sides else {
            session
                .tracked_mut()
                .swap_base(swap, &none, &none, |_, items| lost(items));
            return;
        };
        let (mut before, mut after) = (left.reader(), entered.reader());
        session.tracked_mut().swap_base(
            swap,
            &left.document.pending_edits,
            &entered.document.pending_edits,
            |page, items| {
                // A removed page shows none of its items; undoing the removal
                // brings them back under the names they have.
                if !left.has(page) {
                    return Rebound::new();
                }
                // The same bytes on both sides, so the same names. One an
                // edit since undone gave out names nothing on either.
                if left.leaves_alone(page) && entered.leaves_alone(page) {
                    let named = |item: &&Key| pdf_edit::pending_log_index(item.1).is_none();
                    let named = items.iter().filter(named);
                    return named.map(|item| (*item, vec![item.1])).collect();
                }
                // Going back, every item of the page left is a candidate.
                let was = if swap == Swap::Undo {
                    before.read(page).ok().map(|content| (content, true))
                } else {
                    read_items(&mut before, page, items)
                };
                match was.zip(after.read(page).ok()) {
                    Some(((was, whole), now)) => {
                        let held = shown_of(&was, std::slice::from_ref(items)).remove(0);
                        let found = match swap {
                            Swap::Checkpoint | Swap::Redo => {
                                let ranks = Ranks::of(&held, &was, whole, &left.order(page));
                                follow_items(&held, &ranks, &now)
                            }
                            Swap::Undo => trace_items(&held, &now, &was, &entered.order(page)),
                        };
                        rebound(&held, found)
                    }
                    None => lost(items),
                }
            },
        );
    }
}

/// `page` with at least `items` on it, and whether that is all of it. Only
/// the queue's own are read when it added them all, as it did the copies of a
/// repeated group.
fn read_items<'i>(
    pages: &mut PendingReader<'_, '_>,
    page: PageId,
    items: impl IntoIterator<Item = &'i Key>,
) -> Option<(PageContent, bool)> {
    let added = |item: &Key| pdf_edit::pending_log_index(item.1).is_some();
    let whole = !items.into_iter().all(added);
    let content = if whole {
        pages.read(page)
    } else {
        pages.read_added(page)
    };
    Some((content.ok()?, whole))
}

/// The answer when neither page can be compared: none of `items` is told.
fn lost(items: &HashSet<Key>) -> Rebound {
    items.iter().map(|item| (*item, Vec::new())).collect()
}

/// What each of `held` was `found` to be.
fn rebound(held: &Selection, found: FollowedItems) -> Rebound {
    let FollowedItems {
        runs,
        images,
        paths,
    } = found;
    let runs = held.runs.iter().zip(runs).map(|(run, now)| {
        let now = now.into_iter().flatten().map(|run| run.id).collect();
        ((Kind::Run, run.id), now)
    });
    let images = held.images.iter().zip(images);
    let images = images.map(|(image, now)| {
        let now = now.into_iter().map(|image| image.id).collect();
        ((Kind::Image, image.id), now)
    });
    let paths = held.paths.iter().zip(paths);
    let paths = paths.map(|(path, now)| {
        let now = now.into_iter().map(|path| path.id).collect();
        ((Kind::Path, path.id), now)
    });
    runs.chain(images).chain(paths).collect()
}

/// Every item a followed selection became.
pub fn found_keys(found: Followed) -> HashSet<Key> {
    keys(&Selection {
        runs: found.runs.into_iter().flatten().collect(),
        images: found.images,
        paths: found.paths,
    })
}

/// The groups and locks of a document about to be reopened from the file a
/// save wrote, by page position: the reopened file numbers its pages anew.
#[derive(Default)]
pub struct Saved(Vec<SavedPage>);

/// Each group's and each locked item's content as it was written.
struct SavedPage {
    position: usize,
    groups: SavedSets,
    locks: SavedSets,
}

/// Sets of items, and what tells all of those from their twins.
struct SavedSets {
    sets: Vec<Selection>,
    ranks: Ranks,
}

/// Lifts the groups and locks off the document on screen, whose content is
/// what the save wrote: `document` over `base` and `sources`. History does not
/// outlive the reopen, so an item that only an undo could bring back is let go
/// of.
pub fn take_saved(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    tracked: &mut Tracked,
) -> Saved {
    let log = &document.pending_edits;
    tracked.note_edits(log);
    let tracked = &*tracked;
    let mut pages = PendingReader::new(document, base, sources);
    let save_page = |page: PageId| {
        let position = document.pages.iter().position(|held| held.id == page)?;
        let (groups, locks) = (tracked.groups_on(page, log), tracked.locks_on(page));
        let items = groups.iter().chain(&locks).flatten();
        let (content, whole) = read_items(&mut pages, page, items)?;
        let order = PaintOrder::of(document, page);
        let ranked = |sets: Vec<Selection>| SavedSets {
            ranks: Ranks::of(&joined(&sets), &content, whole, &order),
            sets,
        };
        // One item left of a group is no group.
        let mut groups = shown_of(&content, &groups);
        groups.retain(|items| item_count(items) >= 2);
        let mut locks = shown_of(&content, &locks);
        locks.retain(|items| !items.is_empty());
        Some(SavedPage {
            position,
            groups: ranked(groups),
            locks: ranked(locks),
        })
    };
    Saved(tracked.pages().into_iter().filter_map(save_page).collect())
}

/// Puts what [`take_saved`] lifted on `tracked`, the sets of the session the
/// reopen installed: `document` over `base` and `sources`.
pub fn restore_saved(
    saved: Saved,
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    tracked: &mut Tracked,
) {
    let mut pages = PendingReader::new(document, base, sources);
    for page in saved.0 {
        let Some(id) = document.pages.get(page.position).map(|page| page.id) else {
            continue;
        };
        let Ok(content) = pages.read(id) else {
            continue;
        };
        for group in follow_each(&page.groups, &content) {
            tracked.group(id, &group);
        }
        let locks = follow_each(&page.locks, &content);
        tracked.lock(id, &locks);
    }
}

/// What each set of `saved` is in `content`, without those of which an item
/// cannot be told. One pass over the page, however many there are.
fn follow_each(saved: &SavedSets, content: &PageContent) -> Vec<HashSet<Key>> {
    let SavedSets { sets, ranks } = saved;
    let found = follow_items(&joined(sets), ranks, content);
    let mut runs = found.runs.into_iter();
    let mut images = found.images.into_iter();
    let mut paths = found.paths.into_iter();
    // Every set takes its share of the answers, one it is dropped for too.
    let shares = sets.iter().map(|set| {
        let runs: Vec<_> = runs.by_ref().take(set.runs.len()).collect();
        let images: Vec<_> = images.by_ref().take(set.images.len()).collect();
        let paths: Vec<_> = paths.by_ref().take(set.paths.len()).collect();
        Some(found_keys(Followed {
            runs: runs.into_iter().collect::<Option<_>>()?,
            images: images.into_iter().collect::<Option<_>>()?,
            paths: paths.into_iter().collect::<Option<_>>()?,
        }))
    });
    shares.flatten().collect()
}

/// The items of `sets`, one set after another.
fn joined(sets: &[Selection]) -> Selection {
    Selection {
        runs: sets.iter().flat_map(|set| set.runs.clone()).collect(),
        images: sets.iter().flat_map(|set| set.images.clone()).collect(),
        paths: sets.iter().flat_map(|set| set.paths.clone()).collect(),
    }
}

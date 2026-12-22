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
use pdf_save::checkpoint::{follow_items, trace_items, Followed, FollowedItems};

use super::items::{keys, shown_of};
use super::model::{Key, Kind, Rebound, Swap};
use crate::app::content_edit::image::pending_content;
use crate::app::content_edit::multi;
use crate::app::state::{DocumentSession, Viewer};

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
    fn left(
        session: &DocumentSession,
        document: &Document,
        base: Arc<LopdfDocument>,
        swap: Swap,
    ) -> Option<Self> {
        let checkpoints = &session.content_checkpoints;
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
    fn entered(session: &DocumentSession, swap: Swap) -> Option<Self> {
        let mut document = session.document_model.clone()?;
        let mut log = std::mem::take(&mut document.pending_edits);
        if swap == Swap::Undo {
            log.redo(&mut document);
            document.pending_edits = log;
        }
        Some(Self {
            document,
            base: session.save_backing.as_ref()?.base.clone(),
        })
    }

    fn has(&self, page: PageId) -> bool {
        self.document.pages.iter().any(|held| held.id == page)
    }

    fn page(&self, page: PageId) -> Option<PageContent> {
        // Only a session with no imported PDF ever checkpoints.
        pdf_save::read_pending_page_content_of(
            &self.document,
            page,
            &self.base,
            pdf_save::ImportedSources::none(),
        )
        .ok()
    }
}

/// What has to be kept from before an edit or a history step to follow the
/// sets should it swap the base: cheap, since almost none does.
pub(crate) struct Watch {
    generation: u64,
    base: Option<Arc<LopdfDocument>>,
}

/// Call before an edit is recorded or a history step taken.
pub(crate) fn watch(session: &mut DocumentSession) -> Watch {
    note_edits(session);
    let backing = session.save_backing.as_ref();
    Watch {
        generation: session.content_checkpoints.generation(),
        base: backing.map(|backing| backing.base.clone()),
    }
}

/// Takes in the edits recorded since the queue was last looked at.
pub(crate) fn note_edits(session: &mut DocumentSession) {
    if let Some(document) = session.document_model.as_ref() {
        session.content_tracked.note_edits(&document.pending_edits);
    }
}

impl Watch {
    /// The edit watched for was recorded.
    pub(crate) fn edited(self, session: &mut DocumentSession) {
        self.settle(session, Swap::Checkpoint);
        note_edits(session);
    }

    /// The history step watched for was taken, back when `undo`.
    pub(crate) fn stepped(self, session: &mut DocumentSession, undo: bool) {
        self.settle(session, if undo { Swap::Undo } else { Swap::Redo });
        if let Some(document) = session.document_model.as_ref() {
            session.content_tracked.note_step(&document.pending_edits);
        }
    }

    fn settle(self, session: &mut DocumentSession, swap: Swap) {
        if session.content_checkpoints.generation() == self.generation {
            return;
        }
        let none = EditLog::new();
        let sides = self
            .base
            .filter(|_| !session.content_tracked.is_empty())
            .and_then(|base| {
                let entered = Moment::entered(session, swap)?;
                let left = Moment::left(session, &entered.document, base, swap)?;
                Some((left, entered))
            });
        let Some((left, entered)) = sides else {
            session
                .content_tracked
                .swap_base(swap, &none, &none, |_, items| lost(items));
            return;
        };
        session.content_tracked.swap_base(
            swap,
            &left.document.pending_edits,
            &entered.document.pending_edits,
            |page, items| {
                // A removed page shows none of its items; undoing the removal
                // brings them back under the names they have.
                if !left.has(page) {
                    return Rebound::new();
                }
                match left.page(page).zip(entered.page(page)) {
                    Some((was, now)) => rebound(&was, &now, items, swap),
                    None => lost(items),
                }
            },
        );
    }
}

/// The answer when neither page can be compared: none of `items` is told.
fn lost(items: &HashSet<Key>) -> Rebound {
    items.iter().map(|item| (*item, Vec::new())).collect()
}

/// What the `items` that `was` shows are in `now`.
fn rebound(was: &PageContent, now: &PageContent, items: &HashSet<Key>, swap: Swap) -> Rebound {
    let held = shown_of(was, std::slice::from_ref(items)).remove(0);
    let FollowedItems {
        runs,
        images,
        paths,
    } = match swap {
        Swap::Checkpoint | Swap::Redo => follow_items(&held, now),
        Swap::Undo => trace_items(&held, now, was),
    };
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
pub(crate) fn found_keys(found: Followed) -> HashSet<Key> {
    keys(&Selection {
        runs: found.runs.into_iter().flatten().collect(),
        images: found.images,
        paths: found.paths,
    })
}

/// The groups and locks of a document about to be reopened from the file a
/// save wrote, by page position: the reopened file numbers its pages anew.
#[derive(Default)]
pub(crate) struct Saved(Vec<SavedPage>);

/// Each group's and each locked item's content as it was written.
struct SavedPage {
    position: usize,
    groups: Vec<Selection>,
    locks: Vec<Selection>,
}

/// Lifts the groups and locks off the document on screen, whose content is
/// what the save wrote. History does not outlive the reopen, so an item that
/// only an undo could bring back is let go of.
pub(crate) fn take_saved(viewer: &Viewer) -> Saved {
    let mut state = viewer.state.borrow_mut();
    let Some(session) = state.session.as_mut() else {
        return Saved::default();
    };
    note_edits(session);
    let session = &*session;
    let mut saved = Saved::default();
    let Some(document) = session.document_model.as_ref() else {
        return saved;
    };
    let (tracked, log) = (&session.content_tracked, &document.pending_edits);
    for page in tracked.pages() {
        let mut pages = document.pages.iter();
        let position = pages.position(|candidate| candidate.id == page);
        let Some((position, content)) = position.zip(pending_content(session, page)) else {
            continue;
        };
        // One item left of a group is no group.
        let mut groups = shown_of(&content, &tracked.groups_on(page, log));
        groups.retain(|items| multi::item_count(items) >= 2);
        let mut locks = shown_of(&content, &tracked.locks_on(page));
        locks.retain(|items| !items.is_empty());
        saved.0.push(SavedPage {
            position,
            groups,
            locks,
        });
    }
    saved
}

/// Puts what [`take_saved`] lifted on the session the reopen installed.
pub(crate) fn restore_saved(viewer: &Viewer, saved: Saved) {
    let mut state = viewer.state.borrow_mut();
    let Some(session) = state.session.as_mut() else {
        return;
    };
    for page in saved.0 {
        let document = session.document_model.as_ref();
        let id = document.and_then(|document| Some(document.pages.get(page.position)?.id));
        let Some((id, content)) = id.and_then(|id| Some((id, pending_content(session, id)?)))
        else {
            continue;
        };
        for group in follow_each(&page.groups, &content) {
            session.content_tracked.group(id, &group);
        }
        let locks = follow_each(&page.locks, &content);
        session.content_tracked.lock(id, &locks);
    }
}

/// What each of `sets` is in `content`, without those of which an item
/// cannot be told. One pass over the page, however many there are.
fn follow_each(sets: &[Selection], content: &PageContent) -> Vec<HashSet<Key>> {
    let all = Selection {
        runs: sets.iter().flat_map(|set| set.runs.clone()).collect(),
        images: sets.iter().flat_map(|set| set.images.clone()).collect(),
        paths: sets.iter().flat_map(|set| set.paths.clone()).collect(),
    };
    let found = follow_items(&all, content);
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

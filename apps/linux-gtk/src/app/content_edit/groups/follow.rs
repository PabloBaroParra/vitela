//! Keeping the groups on their items while the document changes under them:
//! edits, undo and redo, checkpoints and saves.
//!
//! [`watch`] before an edit or a history step and [`Watch::edited`] or
//! [`Watch::stepped`] after it are all an edit's door has to do. Within one
//! base that is bookkeeping ([`super::model`]). Across a checkpoint the two
//! bases are compared at the moment they show the same page — the old queue
//! whole, the new one empty — and the core says which item became which.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use pdf_document::{Document, EditLog, PageContent, PageId};
use pdf_edit::Selection;
use pdf_manip::LopdfDocument;
use pdf_save::checkpoint::{follow_selection, trace_selection, Followed};

use super::model::{Key, Kind, Rebound, Swap};
use super::view::{all_of, keys, subset};
use crate::app::content_edit::image::pending_content;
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
/// groups should it swap the base: cheap, since almost none does.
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
        session.content_groups.note_edits(&document.pending_edits);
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
            session.content_groups.note_step(&document.pending_edits);
        }
    }

    fn settle(self, session: &mut DocumentSession, swap: Swap) {
        if session.content_checkpoints.generation() == self.generation {
            return;
        }
        let none = EditLog::new();
        let sides = self
            .base
            .filter(|_| !session.content_groups.is_empty())
            .and_then(|base| {
                let entered = Moment::entered(session, swap)?;
                let left = Moment::left(session, &entered.document, base, swap)?;
                Some((left, entered))
            });
        let Some((left, entered)) = sides else {
            session
                .content_groups
                .swap_base(swap, &none, &none, |_, _| None);
            return;
        };
        let mut pages: HashMap<PageId, Option<(PageContent, PageContent)>> = HashMap::new();
        session.content_groups.swap_base(
            swap,
            &left.document.pending_edits,
            &entered.document.pending_edits,
            |page, items| {
                // A removed page shows none of its items; undoing the removal
                // brings them back under the names they have.
                if !left.has(page) {
                    return Some(Vec::new());
                }
                let (was, now) = pages
                    .entry(page)
                    .or_insert_with(|| left.page(page).zip(entered.page(page)))
                    .as_ref()?;
                rebound(was, now, items, swap)
            },
        );
    }
}

/// What the `items` that `was` shows are in `now`.
fn rebound(was: &PageContent, now: &PageContent, items: &HashSet<Key>, swap: Swap) -> Rebound {
    let held = subset(&all_of(was), items);
    let found = match swap {
        Swap::Checkpoint | Swap::Redo => follow_selection(&held, now)?,
        Swap::Undo => trace_selection(&held, now, was)?,
    };
    let runs = held.runs.iter().zip(&found.runs).map(|(run, now)| {
        let now = now.iter().map(|run| run.id).collect();
        ((Kind::Run, run.id), now)
    });
    let images = held.images.iter().zip(&found.images);
    let images = images.map(|(image, now)| ((Kind::Image, image.id), vec![now.id]));
    let paths = held.paths.iter().zip(&found.paths);
    let paths = paths.map(|(path, now)| ((Kind::Path, path.id), vec![now.id]));
    Some(runs.chain(images).chain(paths).collect())
}

/// Every item a followed selection became.
pub(super) fn found_keys(found: Followed) -> HashSet<Key> {
    keys(&Selection {
        runs: found.runs.into_iter().flatten().collect(),
        images: found.images,
        paths: found.paths,
    })
}

/// The groups of a document about to be reopened from the file a save
/// wrote: each group's items as they were written, by page position — the
/// reopened file numbers its pages anew.
#[derive(Default)]
pub(crate) struct Saved(Vec<(usize, Selection)>);

/// Lifts the groups off the document on screen, whose content is what the
/// save wrote. History does not outlive the reopen, so an item that only an
/// undo could bring back is let go of.
pub(crate) fn take_saved(viewer: &Viewer) -> Saved {
    let mut state = viewer.state.borrow_mut();
    let Some(session) = state.session.as_mut() else {
        return Saved::default();
    };
    note_edits(session);
    let session = &*session;
    let mut saved = Vec::new();
    for page in session.content_groups.pages() {
        let position = session.document_model.as_ref().and_then(|document| {
            document
                .pages
                .iter()
                .position(|candidate| candidate.id == page)
        });
        let groups = super::view(session)
            .zip(pending_content(session, page))
            .map(|(view, content)| view.partition(&all_of(&content)));
        if let Some((position, groups)) = position.zip(groups) {
            saved.extend(groups.into_iter().map(|group| (position, group)));
        }
    }
    Saved(saved)
}

/// Puts [`take_saved`]'s groups on the session the reopen installed.
pub(crate) fn restore_saved(viewer: &Viewer, saved: Saved) {
    let mut state = viewer.state.borrow_mut();
    let Some(session) = state.session.as_mut() else {
        return;
    };
    let mut pages: HashMap<usize, Option<(PageId, PageContent)>> = HashMap::new();
    for (position, group) in saved.0 {
        let page = pages.entry(position).or_insert_with(|| {
            let page = session.document_model.as_ref()?.pages.get(position)?.id;
            Some((page, pending_content(session, page)?))
        });
        let Some((page, content)) = page else {
            continue;
        };
        if let Some(found) = follow_selection(&group, content) {
            session.content_groups.group(*page, &found_keys(found));
        }
    }
}

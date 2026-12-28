//! Lock and Unlock for the Edit PDF selection (issue #942): an item kept as
//! it is until it is unlocked.
//!
//! A locked item can still be selected, copied and duplicated, and its copy
//! is not locked. Whatever else would change it is refused, with [`LOCKED`]
//! as the reason, or [`SEVERAL_LOCKED`] for a selection of several: a
//! letterhead or a scanned page stays put under the work done on top of it.
//!
//! A lock lives in this window only, as a group does, and is followed by the
//! same machinery (`super::tracked`): it changes no byte, marks nothing
//! unsaved and is no undo step. Undo and redo are not asked, and still take
//! back what was done to an item before it was locked.
//!
//! - [`act`] is the command, its key and which of the two it is now.
//! - [`guard`] is the check at the queue. Every edit of what a page shows is
//!   recorded by `super::command`, or by `super::image` for a picture
//!   replaced for the first time, and both ask it.
//! - [`hit`] is which item a point means when some are locked.
//! - [`press`] turns a drag that starts on a locked item into a marquee.
//! - [`badge`] draws the padlock on the selection's frame.

pub(crate) mod act;
pub(crate) mod badge;
mod guard;
pub(crate) mod hit;
mod press;

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::sync::Arc;

use pdf_document::{PageId, TextRun};
use pdf_edit::Selection;

use super::groups::{self, units};
use super::tracked::{keys, placed, subset, Key};
use super::{clipboard, content_page, multi};
use crate::app::i18n::tr;
use crate::app::state::{DocumentSession, Viewer};

pub(crate) use guard::command_refusal;
pub(crate) use press::{finish, press};

/// Why a locked item is not changed.
pub(crate) const LOCKED: &str = "lock-refused";
/// The same of a selection of several, some or all of them locked.
pub(crate) const SEVERAL_LOCKED: &str = "lock-refused-several";
/// The same of text with a locked line under or through it: the line is a
/// shape of its own, and not in the selection.
pub(crate) const LINE_LOCKED: &str = "lock-refused-line";

/// The locked items on `page`. A group with one of them in it is locked
/// whole: it is picked, and changed, as one.
pub(crate) fn keys_on(session: &DocumentSession, page: PageId) -> Arc<HashSet<Key>> {
    let tracked = &session.content_tracked;
    match session.document_model.as_ref() {
        Some(document) if tracked.has_locks() => tracked.locked_on(page, &document.pending_edits),
        _ => Arc::default(),
    }
}

/// Whether anything in `selection` is locked: all of it refuses to change
/// then.
pub(crate) fn is_locked(session: &DocumentSession, selection: &Selection) -> bool {
    if !session.content_tracked.has_locks() {
        return false;
    }
    let mut on: Option<(PageId, Arc<HashSet<Key>>)> = None;
    placed(selection).any(|item| {
        let (page, locked) = on.get_or_insert_with(|| (item.page, keys_on(session, item.page)));
        if *page != item.page {
            (*page, *locked) = (item.page, keys_on(session, item.page));
        }
        locked.contains(&item.key)
    })
}

/// The locked items on the page at canvas position `page_index`.
pub(crate) fn keys_at(session: &DocumentSession, page_index: usize) -> Arc<HashSet<Key>> {
    content_page(session, page_index).map_or_else(Arc::default, |page| keys_on(session, page))
}

/// Why `selection` cannot change, when it cannot.
pub(crate) fn refusal(session: &DocumentSession, selection: &Selection) -> Option<String> {
    is_locked(session, selection).then(|| {
        tr(if multi::item_count(selection) > 1 {
            SEVERAL_LOCKED
        } else {
            LOCKED
        })
    })
}

/// [`refusal`] for text alone: a block's runs.
pub(crate) fn text_refusal(session: &DocumentSession, runs: &[TextRun]) -> Option<String> {
    if !session.content_tracked.has_locks() {
        return None;
    }
    let held = Selection {
        runs: runs.to_vec(),
        ..Selection::default()
    };
    refusal(session, &held)
}

/// Why what is selected cannot change, when it cannot.
pub(crate) fn selected_refusal(session: &DocumentSession) -> Option<String> {
    if !session.content_tracked.has_locks() {
        return None;
    }
    let (_, selection) = clipboard::current_selection(session)?;
    refusal(session, &selection)
}

/// Says so when what is selected is locked. The first thing every command on
/// the selection asks; returns whether it has to stop there.
pub(crate) fn refuse_selected(viewer: &Viewer) -> bool {
    let refusal = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(selected_refusal);
    match refusal {
        Some(reason) => {
            viewer.refuse(&reason);
            true
        }
        None => false,
    }
}

/// What a marquee takes of `selection`, on page `page_index`: the rest of
/// every group it touches, and nothing that is locked.
pub(crate) fn marquee(
    session: &DocumentSession,
    page_index: usize,
    selection: Selection,
) -> Selection {
    let mut selection = groups::expand(session, page_index, selection);
    let locked = keys_at(session, page_index);
    if locked.is_empty() {
        return selection;
    }
    let mut loose = keys(&selection);
    // By whole blocks: a line of a locked one is no item of its own.
    for unit in units(&selection, &[]) {
        if unit.items().any(|item| locked.contains(&item)) {
            unit.items().for_each(|item| {
                loose.remove(&item);
            });
        }
    }
    selection = subset(&selection, &loose);
    selection
}

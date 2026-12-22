//! Edits of a blank page the session inserted, held to the save's replay.
//!
//! Every other page's edit is checked against the bytes it was read from
//! (`content::validate_content_command`), and a refused one can be retried
//! after a checkpoint writes the queue. A blank page has neither: no bytes
//! until the save writes it, and no checkpoint ever, because its own
//! insertion is not a content edit. So the ordinary check waves every edit on
//! it through, and an edit the save cannot replay — a pasted image named by
//! the clip's resource name, which the paste writes as `/VClip{n}` — is
//! queued, and fails the whole save later.
//!
//! Here such an edit is recorded by the ordinary rules (folds, amendments,
//! refusals), and the page is then replayed exactly as the save will write it
//! ([`crate::origin::written_blank_page`]). An edit that does not replay is
//! retried once with its targets rebound to the items that written page
//! holds; if that does not replay either, it is refused and the queue is left
//! as it was.
//!
//! The retry keeps each target's id: the pending read overlays a later edit
//! onto the item that has the id it names, and a save resolves an item by
//! what it paints, not by its id.

use std::collections::BTreeSet;

use pdf_document::{Command, Document, PageId};

use super::RecordError;
use crate::content::content_page;
use crate::origin::{is_blank_page, written_blank_page};

/// Records `command` through `record`, the ordinary recording path for its
/// kind, holding it to the replay of every blank page it edits. A command on
/// no blank page is `record`ed as it is.
pub(super) fn record(
    document: &mut Document,
    command: Command,
    mut record: impl FnMut(&mut Document, Command) -> Result<(), RecordError>,
) -> Result<(), RecordError> {
    let pages = blank_pages(document, &command);
    if pages.is_empty() {
        return record(document, command);
    }
    let first = attempt(document, &pages, command.clone(), &mut record);
    if first.is_ok() {
        return first;
    }
    match rebound(document, &pages, &command) {
        Some(rebound) if rebound != command => {
            attempt(document, &pages, rebound, &mut record).or(first)
        }
        _ => first,
    }
}

/// Records `command` and replays `pages`; on any failure the queue is put
/// back as it was.
fn attempt(
    document: &mut Document,
    pages: &BTreeSet<PageId>,
    command: Command,
    record: &mut impl FnMut(&mut Document, Command) -> Result<(), RecordError>,
) -> Result<(), RecordError> {
    // Page-content commands are inert on the model: the queue is all a
    // recording changes.
    let before = document.pending_edits.clone();
    let recorded = record(document, command).and_then(|()| {
        pages
            .iter()
            .try_for_each(|&page| written_blank_page(document, page).map(drop))
            .map_err(RecordError::from)
    });
    if recorded.is_err() {
        document.pending_edits = before;
    }
    recorded
}

/// `command` with its targets rebound to the items the written page holds,
/// ids kept; `None` when it spans pages or a target is not there.
fn rebound(document: &Document, pages: &BTreeSet<PageId>, command: &Command) -> Option<Command> {
    let [page] = pages.iter().copied().collect::<Vec<_>>()[..] else {
        return None;
    };
    let (written, object) = written_blank_page(document, page).ok()?;
    crate::checkpoint::rebind_for_replay(page, written.as_lopdf(), object, command.clone())
}

/// The blank pages `command` edits.
fn blank_pages(document: &Document, command: &Command) -> BTreeSet<PageId> {
    let commands = match command {
        Command::Batch(children) => children.as_slice(),
        single => std::slice::from_ref(single),
    };
    commands
        .iter()
        .filter_map(content_page)
        .filter(|&page| is_blank_page(document, page))
        .collect()
}

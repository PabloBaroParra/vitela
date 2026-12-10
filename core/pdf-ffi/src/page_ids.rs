//! Each page's stable identity, across the UniFFI boundary.
//!
//! Every call on this boundary names a page by **position** and keeps doing
//! so: a position is what a shell renders, scrolls to and draws on, and the
//! boundary resolves it to a `PageId` itself (`DocumentState::page_id`).
//! This is the one outbound exception, and it is read-only: a shell that
//! keeps per-page pictures — the page rail's and Organize's thumbnails —
//! needs a key that follows a page through a move, an insertion before it
//! and an undo, which a position does not. Nothing here takes an id back.
//!
//! An id is unique within one open document only: the next document's ids
//! start over, so a shell clears whatever it keyed on them when the document
//! changes.

use crate::document::DocumentHandle;

/// The `PageId` of every page, in page order: `page_ids(handle)[n]` is the
/// identity of the page at position `n`. Unchanged by a turn or a content
/// edit, carried by a move, and restored by undo and redo with the page.
#[uniffi::export]
pub fn page_ids(handle: &DocumentHandle) -> Vec<u32> {
    let state = handle.lock();
    state
        .document()
        .pages
        .iter()
        .map(|page| page.id.0)
        .collect()
}

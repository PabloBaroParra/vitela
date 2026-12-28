//! Group and Ungroup for the Edit PDF selection (issue #940): items kept
//! together, so a click on one selects them all and whatever is done to the
//! selection is done to the whole.
//!
//! A group lives in this window only. It is session state, never written to
//! the PDF: making or breaking one changes no byte, marks nothing unsaved
//! and is no undo step. It lasts while the document's tab is open, through
//! every edit, undo and redo, and through a save.
//!
//! What it needs from the rest of the module is small, because a group *is*
//! a several-item selection as soon as one of its items is picked. Moving,
//! nudging, deleting, copying and restacking act on that selection and know
//! nothing of groups. Only picking has to ask ([`pick`]), Align and
//! Distribute, which count a group as one item ([`units`]), and Match size,
//! which leaves grouped items as they are.
//!
//! - `super::tracked` is which items a group holds, however their ids change
//!   across edits, undo and redo, and saves, and reads the groups off a page.
//! - [`pick`] makes a press, a Shift press, a marquee and a right click
//!   take whole groups.
//! - [`clip`] gives a copy of a group a group of its own.
//! - [`act`] is the two commands, their keys and why they are greyed.

pub(crate) mod act;
mod clip;
mod pick;
mod units;

#[cfg(test)]
mod tests;

use pdf_edit::Selection;

use super::tracked::View;
use crate::app::state::DocumentSession;

pub(crate) use clip::{group_pasted, in_clip, ClipGroups, HeldClip};
pub(crate) use pick::{expand, press, promote, select_at, selected_claim, take, Claim};
pub(crate) use units::{loose, units, Unit};

/// The groups as the live queue leaves them, to ask about a page's items.
fn view(session: &DocumentSession) -> Option<View<'_>> {
    let document = session.document_model.as_ref()?;
    Some(View::new(&session.content_tracked, &document.pending_edits))
}

/// The groups in `selection`, each as the items of it that are grouped.
pub(crate) fn partition(session: &DocumentSession, selection: &Selection) -> Vec<Selection> {
    view(session).map_or_else(Vec::new, |view| view.partition(selection))
}

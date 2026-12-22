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
//! - [`model`] is which items a group holds, however their ids change.
//! - [`view`] reads the groups off a page.
//! - [`follow`] keeps that true across edits, undo and redo, and saves.
//! - [`pick`] makes a press, a Shift press, a marquee and a right click
//!   take whole groups.
//! - [`clip`] gives a copy of a group a group of its own.
//! - [`act`] is the two commands, their keys and why they are greyed.

pub(crate) mod act;
mod clip;
mod follow;
mod model;
mod pick;
mod units;
mod view;

#[cfg(test)]
mod tests;

use pdf_edit::Selection;

use crate::app::state::DocumentSession;

pub(crate) use clip::{group_pasted, in_clip, HeldClip};
pub(crate) use follow::{note_edits, restore_saved, take_saved, watch};
pub(crate) use model::{Groups, Kind};
pub(crate) use pick::{expand, press, promote, select_at};
pub(crate) use units::{loose, units, Unit};
pub(crate) use view::add_missing;

fn view(session: &DocumentSession) -> Option<view::View<'_>> {
    Some(view::View {
        groups: &session.content_groups,
        log: &session.document_model.as_ref()?.pending_edits,
    })
}

/// The groups in `selection`, each as the items of it that are grouped.
pub(crate) fn partition(session: &DocumentSession, selection: &Selection) -> Vec<Selection> {
    view(session).map_or_else(Vec::new, |view| view.partition(selection))
}

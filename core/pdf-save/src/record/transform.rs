//! How a mirror ([`Command::TransformContent`]) joins the queue, and how the
//! other edits of an item that has one queued do (#946).
//!
//! Neither is ever folded. A move and a resize fold because each says where
//! the item ends up, so the last one stands for them all. A transform says
//! what to do to the item from where it is: folded into a queued move it
//! would lose the move's step, and a move folded into the entry before a
//! transform would take the item out from under it. So each is appended, and
//! checked against the page as the save will find it — every pending edit
//! replayed first — which is also where the reader sees the item.
//!
//! A mirror can leave the item's box as it was. Nothing here looks at that:
//! what makes an item "edited" is that a queued entry names it.

use pdf_document::{Command, Document};
use pdf_edit::EditError;
use pdf_manip::LopdfDocument;

use super::{append, children, save_first, target_id, targets, RecordError, Target};
use crate::bridge::ImportedSources;
use crate::content::validate_content_command_after_pending;
use crate::error::SaveError;

/// Records `command` when it is a transform, or an edit of an item with one
/// queued; `None` leaves it to the ordinary rules.
pub(super) fn record(
    document: &mut Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: &Command,
) -> Option<Result<(), RecordError>> {
    let wanted = targets(command);
    let concerned = matches!(command, Command::TransformContent { .. })
        || (document.pending_edits.entries().iter()).any(|entry| transforms(entry, &wanted));
    concerned.then(|| append_checked(document, base, sources, command, &wanted))
}

/// Whether `entry` takes one of `wanted` through a matrix.
pub(super) fn transforms(entry: &Command, wanted: &[Target]) -> bool {
    children(entry)
        .iter()
        .filter(|child| matches!(child, Command::TransformContent { .. }))
        .flat_map(targets)
        .any(|target| wanted.contains(&target))
}

fn append_checked(
    document: &mut Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: &Command,
    wanted: &[Target],
) -> Result<(), RecordError> {
    match validate_content_command_after_pending(document, base, sources, command) {
        Ok(()) => append(document, command.clone()),
        // The matrix is no good, or the page draws an item more than once.
        // Writing the queue changes neither, so a save would not help.
        Err(error @ SaveError::Edit(EditError::NotTransformable(_))) => Err(error.into()),
        // An item the queue changed or added may only go by another name
        // once it is written; the checkpoint can tell. One it never touched
        // is simply impossible.
        Err(_) if wanted.iter().any(|target| is_pending(document, *target)) => Err(save_first()),
        Err(error) => Err(error.into()),
    }
}

fn is_pending(document: &Document, wanted: Target) -> bool {
    pdf_edit::pending_log_index(target_id(&wanted)).is_some()
        || (document.pending_edits.entries().iter())
            .flat_map(children)
            .flat_map(targets)
            .any(|target| target == wanted)
}

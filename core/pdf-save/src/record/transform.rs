//! How a mirror or a turn ([`Command::TransformContent`]) joins the queue,
//! and how the other edits of an item that has one queued do (#946, #948).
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
use crate::origin::on_pending_page;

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
        Ok(()) if !shows_its_box(document, base, sources, command) => {
            let refusal = pdf_edit::TransformRefusal::Unmeasured;
            Err(SaveError::Edit(EditError::NotTransformable(refusal)).into())
        }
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

/// Whether the page can be shown after `command` as it will be saved.
///
/// The box of an item that is mirrored or turned a quarter follows from the
/// one it has. After any other matrix it is measured from the item's own
/// points, and where those cannot be read under the name the command gives
/// it, the reader would see it where it is not and the next edit look there.
fn shows_its_box(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: &Command,
) -> bool {
    children(command).iter().all(|child| {
        let Command::TransformContent { items, by } = child else {
            return true;
        };
        let Some(page) = items.first().map(|item| item.page()) else {
            return true;
        };
        by.keeps_boxes()
            || on_pending_page(document, page, base, sources, |mut page| {
                items.iter().all(|item| page.measures(item))
            })
            .unwrap_or(false)
    })
}

fn is_pending(document: &Document, wanted: Target) -> bool {
    pdf_edit::pending_log_index(target_id(&wanted)).is_some()
        || (document.pending_edits.entries().iter())
            .flat_map(children)
            .flat_map(targets)
            .any(|target| target == wanted)
}

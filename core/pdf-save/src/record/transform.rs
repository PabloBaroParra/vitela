//! How a mirror or a turn ([`Command::TransformContent`]) and a change of
//! text size or colour ([`Command::SetTextStyle`]) join the queue, and how the
//! other edits of an item that has one queued do (#946, #948, #958).
//!
//! Neither is ever folded. A move and a resize fold because each says where
//! the item ends up, so the last one stands for them all. A transform says
//! what to do to the item from where it is: folded into a queued move it
//! would lose the move's step, and a move folded into the entry before a
//! transform would take the item out from under it. So each is appended, and
//! checked against the page as the save will find it — every pending edit
//! replayed first — which is also where the reader sees the item.
//!
//! A size or a colour given to text ([`Command::SetTextStyle`], #958) says
//! what to do from where the text is just the same, and goes the same way. So
//! does a crop ([`Command::CropImage`], #963): what it leaves to see is
//! measured from where the picture is.
//!
//! A mirror can leave the item's box as it was. Nothing here looks at that:
//! what makes an item "edited" is that a queued entry names it.

use pdf_document::{Command, Document, TransformItem};
use pdf_edit::EditError;
use pdf_manip::LopdfDocument;

use super::{append, children, save_first, target_id, targets, RecordError, Target};
use crate::bridge::ImportedSources;
use crate::content::validate_content_command_after_pending;
use crate::error::SaveError;
use crate::measured_text::with_measured_boxes;
use crate::origin::on_pending_page;

/// Records `command` when it is a transform, a crop or a text style, or an edit of an
/// item with one queued; `None` leaves it to the ordinary rules.
pub(super) fn record(
    document: &mut Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: &Command,
) -> Option<Result<(), RecordError>> {
    let wanted = targets(command);
    let concerned = is_from_where_it_is(command)
        || (document.pending_edits.entries().iter()).any(|entry| transforms(entry, &wanted));
    concerned.then(|| append_checked(document, base, sources, command, &wanted))
}

/// Whether `command` says what to do to its items from where they are, and
/// not where they end up.
fn is_from_where_it_is(command: &Command) -> bool {
    matches!(
        command,
        Command::TransformContent { .. } | Command::SetTextStyle { .. } | Command::CropImage { .. }
    )
}

/// Whether `entry` takes one of `wanted` through a matrix, crops it, or gives
/// it a size or a colour.
pub(super) fn transforms(entry: &Command, wanted: &[Target]) -> bool {
    children(entry)
        .iter()
        .filter(|child| is_from_where_it_is(child))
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
    let checked = if let Command::SetTextStyle { .. } = command {
        with_measured_boxes(document, base, sources, command.clone())
    } else {
        validate_content_command_after_pending(document, base, sources, command)
            .map(|()| command.clone())
    };
    match checked {
        Ok(_) if !shows_its_box(document, base, sources, command) => {
            let refused = match command {
                Command::CropImage { .. } => {
                    EditError::NotCroppable(pdf_edit::CropRefusal::Unmeasured)
                }
                _ => EditError::NotTransformable(pdf_edit::TransformRefusal::Unmeasured),
            };
            Err(SaveError::Edit(refused).into())
        }
        Ok(command) => append(document, command),
        Err(error) => Err(refused(document, command, wanted, error)),
    }
}

/// What to say of `command`, an edit of `wanted` that the page as the save
/// will find it does not take for `error`.
pub(super) fn refused(
    document: &Document,
    command: &Command,
    wanted: &[Target],
    error: SaveError,
) -> RecordError {
    let is_text_style =
        (children(command).iter()).any(|child| matches!(child, Command::SetTextStyle { .. }));
    match error {
        // The matrix is no good, the page draws an item more than once, the
        // image is not one that can be cropped, or the text is of a kind that
        // takes no size. Writing the queue changes
        // none of it, so a save would not help.
        error @ SaveError::Edit(
            EditError::NotTransformable(_)
            | EditError::NotCroppable(_)
            | EditError::TextStyleRefused(_),
        ) => error.into(),
        // An item the queue changed or added may only go by another name
        // once it is written; the checkpoint can tell. One it never touched
        // is simply impossible.
        _ if wanted.iter().any(|target| is_pending(document, *target)) => save_first(),
        // Nor can a run a retype pushed along always be told from its equals.
        SaveError::Edit(EditError::ItemNotFound(_))
            if is_text_style && !document.pending_edits.entries().is_empty() =>
        {
            save_first()
        }
        error => error.into(),
    }
}

/// Whether the page can be shown after `command` as it will be saved.
///
/// The box of an item that is mirrored or turned a quarter follows from the
/// one it has. After any other matrix it is measured from the item's own
/// points, as is what a crop leaves of an image, and where those cannot be read under the name the command gives
/// it, the reader would see it where it is not and the next edit look there.
fn shows_its_box(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: &Command,
) -> bool {
    children(command).iter().all(|child| {
        let (items, keeps_boxes) = match child {
            Command::TransformContent { items, by } => (items.clone(), by.keeps_boxes()),
            Command::CropImage { item, .. } => (vec![TransformItem::Image(item.clone())], false),
            _ => return true,
        };
        let Some(page) = items.first().map(|item| item.page()) else {
            return true;
        };
        keeps_boxes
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

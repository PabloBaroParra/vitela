//! Mirroring and turning the images and shapes already on a page (#946,
//! #948): `pdf_edit::mirror_selection` and `rotate_selection`, recorded
//! through this session's checkpoints like every page-content edit.
//!
//! Both are the reader's: "horizontal" is what they see swap sides, and
//! clockwise is clockwise on screen, however the page is turned.

use pdf_document::{Command, PageId, Rotation, TransformItem};
use pdf_edit::{MirrorAxis, TransformRefusal};

use crate::content_selection::{core_selection, FfiContentSelection};
use crate::document::{DocumentHandle, DocumentState};
use crate::error::FfiError;

/// What is done to a selection, about the middle of the box it covers.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum FfiContentTransform {
    /// Left and right change places.
    MirrorHorizontally,
    /// Top and bottom change places.
    MirrorVertically,
    /// By so many degrees, clockwise.
    Turn { degrees: f64 },
}

/// Why a selection cannot be mirrored or turned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiTransformRefusal {
    /// There is text in it, which has no mirrored or turned form.
    Text,
    /// Something in it is of a form the page draws in more than one place.
    DrawnAgain,
    /// Its box has no middle that can be read.
    Collapses,
    /// Where it would be cannot be told, except by quarter turns.
    Unmeasured,
}

/// What [`transform_content_selection`] did.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum FfiTransformOutcome {
    /// Recorded as one undo step, but for a turn by whole circles, which has
    /// nothing to record. The ids are what the page calls the members now,
    /// each kind in the order given: a checkpoint names them anew.
    Done { images: Vec<u64>, paths: Vec<u64> },
    /// Nothing was recorded.
    Refused { refusal: FfiTransformRefusal },
}

/// Mirrors or turns the images and shapes of `selection` as one undo step. A
/// turn by none, or by whole ones, is done with nothing recorded.
#[uniffi::export]
pub fn transform_content_selection(
    handle: &DocumentHandle,
    selection: FfiContentSelection,
    change: FfiContentTransform,
) -> Result<FfiTransformOutcome, FfiError> {
    let mut state = handle.lock();
    pdf_save::ensure_content_editing(state.document().security.as_ref())?;
    let selection = core_selection(&state, selection)?;
    if !selection.runs.is_empty() {
        return Ok(refused(FfiTransformRefusal::Text));
    }
    let images = selection.images.iter().map(|image| image.page);
    let page = images.chain(selection.paths.iter().map(|path| path.page));
    let Some(page) = page.into_iter().next() else {
        return Err(unsupported("The selection is empty."));
    };
    let command = match change {
        FfiContentTransform::MirrorHorizontally => {
            pdf_edit::mirror_selection(&selection, file_axis(&state, page, true))
        }
        FfiContentTransform::MirrorVertically => {
            pdf_edit::mirror_selection(&selection, file_axis(&state, page, false))
        }
        FfiContentTransform::Turn { degrees } if !degrees.is_finite() => {
            return Err(unsupported("A turn is by a finite number of degrees."));
        }
        FfiContentTransform::Turn { degrees } if degrees % 360.0 == 0.0 => {
            return Ok(FfiTransformOutcome::Done {
                images: selection.images.iter().map(|image| image.id.0).collect(),
                paths: selection.paths.iter().map(|path| path.id.0).collect(),
            });
        }
        FfiContentTransform::Turn { degrees } => pdf_edit::rotate_selection(&selection, degrees),
    }
    .ok_or_else(|| unsupported("The selection is empty."))?;
    // What the core says of the change itself, also when only the try after a
    // checkpoint got that far.
    let mut why = None;
    let recorded =
        pdf_save::content_edit::record_content(&mut *state, command, |state, command| {
            state.record(|document, base, sources| {
                pdf_save::record_content_command(document, base, sources, command)
                    .inspect_err(|error| why = pdf_save::transform_refusal(error).or(why))
            })
        });
    match (recorded, why) {
        (Ok(()), _) => Ok(done(&state)),
        (Err(_), Some(refusal)) => Ok(refused(refusal.into())),
        (Err(error), None) => Err(error),
    }
}

/// How an image lies on its page.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct FfiImageTurn {
    pub id: u64,
    /// Clockwise as the reader sees it, over -180 and up to 180.
    pub degrees: f64,
    /// Whether its sides do not run along the page's: a box of other
    /// proportions would slant it.
    pub oblique: bool,
}

/// How every image `page` shows lies on it, pending edits included, in no
/// particular order. One whose angle cannot be read is left out.
#[uniffi::export]
pub fn read_page_image_turns(
    handle: &DocumentHandle,
    page: u32,
) -> Result<Vec<FfiImageTurn>, FfiError> {
    let state = handle.lock();
    state.ensure_text_extraction_allowed()?;
    let id = state.page_id(page)?;
    let turned = match page_rotation(&state, id) {
        Rotation::None => 0.0,
        Rotation::Clockwise90 => 90.0,
        Rotation::Clockwise180 => 180.0,
        Rotation::Clockwise270 => 270.0,
    };
    let turns = state.with_imported_sources(|sources| {
        pdf_save::image_turns_of(state.document(), id, state.base(), sources)
    })?;
    Ok(turns
        .into_iter()
        .map(|(id, turn)| FfiImageTurn {
            id: id.0,
            degrees: turn.clockwise(turned),
            oblique: turn.is_oblique(),
        })
        .collect())
}

fn page_rotation(state: &DocumentState, page: PageId) -> Rotation {
    let pages = &state.document().pages;
    let page = pages.iter().find(|one| one.id == page);
    page.map_or(Rotation::None, |page| page.rotation)
}

/// The file's axis that runs along the screen's on `page`.
fn file_axis(state: &DocumentState, page: PageId, horizontal: bool) -> MirrorAxis {
    let pages = &state.document().pages;
    let turned = pages
        .iter()
        .find(|one| one.id == page)
        .is_some_and(|one| matches!(one.rotation, Rotation::Clockwise90 | Rotation::Clockwise270));
    if horizontal == turned {
        MirrorAxis::Y
    } else {
        MirrorAxis::X
    }
}

/// The members by the ids the transform just recorded names them by.
fn done(state: &DocumentState) -> FfiTransformOutcome {
    let (mut images, mut paths) = (Vec::new(), Vec::new());
    let last = state.document().pending_edits.entries().last();
    if let Some(Command::TransformContent { items, .. }) = last {
        for item in items {
            match item {
                TransformItem::Image(image) => images.push(image.id.0),
                TransformItem::Path(path) => paths.push(path.id.0),
            }
        }
    }
    FfiTransformOutcome::Done { images, paths }
}

fn refused(refusal: FfiTransformRefusal) -> FfiTransformOutcome {
    FfiTransformOutcome::Refused { refusal }
}

fn unsupported(detail: &str) -> FfiError {
    FfiError::UnsupportedOperation {
        detail: detail.to_string(),
    }
}

impl From<TransformRefusal> for FfiTransformRefusal {
    fn from(refusal: TransformRefusal) -> Self {
        match refusal {
            TransformRefusal::DrawnAgain => Self::DrawnAgain,
            TransformRefusal::Collapses => Self::Collapses,
            TransformRefusal::Unmeasured => Self::Unmeasured,
        }
    }
}

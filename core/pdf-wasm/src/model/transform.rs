//! Mirroring and turning the images and shapes already on a page: whether a
//! selection can be, how an image lies, and doing it. The Linux shell's
//! `content_edit/transform` over the same core.
//!
//! Every rule is the core's:
//!
//! - **What is offered** is the `transform` of `pdf_save::selection_offer_of`,
//!   asked of the page as the reader sees it, pending edits and all. Text is
//!   refused, alone or among other items (`pdf_edit::transform_items`):
//!   turning the rest of a selection without it would take it apart.
//! - **How an image lies** is `pdf_save::image_turns_of`, read off the matrix
//!   that paints it, so a picture that came turned in the file has its angle
//!   too. A shape is only its points and has none.
//! - **The change** is one `Command::TransformContent` (`mirror_selection`,
//!   `rotate_selection`) about the middle of the box the items cover
//!   together, through this session's checkpoints: one undo step, never
//!   folded into another.
//!
//! Both are the reader's. "Horizontal" is what they see swap sides: on a page
//! turned by a quarter that is the file's other axis. Clockwise is clockwise
//! on screen, which no turn of the page changes.
//!
//! The items are told again after it by the ids the recorded command names
//! them by: a checkpoint taken for it named them anew, and their place would
//! not do for two that changed places.

use pdf_document::{Command, TransformItem};
use pdf_edit::{MirrorAxis, TransformRefusal};
use pdf_save::{ContentEditRefusal, ImportedSources, RecordError};

use super::{degrees, ContentMembers, DocumentModel};
use crate::error::{EngineError, ErrorKind};

/// Which sides of a selection change places, as the reader sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mirror {
    /// Left and right.
    Horizontal,
    /// Top and bottom.
    Vertical,
}

/// What is done to a selection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Transform {
    Mirror(Mirror),
    /// By so many degrees, clockwise as the reader sees it.
    Turn(f64),
}

/// Why a selection cannot be mirrored or turned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransformBlock {
    /// There is text in it.
    Text,
    /// What its page says of it.
    Page(TransformRefusal),
}

impl std::fmt::Display for TransformBlock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text => f.write_str("text cannot be mirrored or turned"),
            Self::Page(refusal) => refusal.fmt(f),
        }
    }
}

/// What a selection's page says of mirroring and turning it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TransformOffer {
    /// Why it cannot be; `None` too where that cannot be told without
    /// recording it: [`DocumentModel::transform_content`] decides then.
    pub refusal: Option<TransformBlock>,
    /// The angle one image alone is at, in degrees clockwise as the reader
    /// sees it, over -180 and up to 180. Nothing else has one.
    pub angle: Option<f64>,
    /// Whether that image's sides do not run along the page's: other
    /// proportions for its box would slant it.
    pub oblique: bool,
}

/// Why recording a change of an item failed.
enum Failure {
    Record(RecordError),
    Gate(ContentEditRefusal),
}

impl From<ContentEditRefusal> for Failure {
    fn from(refusal: ContentEditRefusal) -> Self {
        Self::Gate(refusal)
    }
}

impl From<Failure> for EngineError {
    fn from(failure: Failure) -> Self {
        match failure {
            // A picture replaced in place is one the queue cannot turn before
            // it is written either.
            Failure::Gate(error @ ContentEditRefusal::ReplacedInlineImage) => {
                EngineError::new(ErrorKind::SaveFirst, error.to_string())
            }
            Failure::Gate(error) => error.into(),
            Failure::Record(error @ RecordError::SaveFirst) => {
                EngineError::new(ErrorKind::SaveFirst, error.to_string())
            }
            Failure::Record(error) => error.into(),
        }
    }
}

impl DocumentModel {
    /// Whether `members` of page `page_index` can be mirrored and turned, and
    /// how one image alone lies, every pending edit included.
    ///
    /// Refused with `TextExtractionDenied`, `PageIndexOutOfBounds`, or
    /// `UnsupportedOperation` for no members or an id the page does not hold
    /// now.
    pub fn transform_offer(
        &self,
        page_index: u32,
        members: &ContentMembers,
    ) -> Result<TransformOffer, EngineError> {
        self.ensure_text_extraction_allowed()?;
        let selection = self.selection_of(page_index, members)?;
        if !selection.runs.is_empty() {
            return Ok(TransformOffer {
                refusal: Some(TransformBlock::Text),
                ..TransformOffer::default()
            });
        }
        let sources = self.imported.pairs();
        let sources = ImportedSources::new(&sources);
        let page = pdf_save::selection_offer_of(&self.document, &self.base, sources, &selection);
        let refusal = page.transform.and_then(Result::err);
        let turn = match (selection.images.as_slice(), selection.paths.as_slice()) {
            ([image], []) => {
                pdf_save::image_turns_of(&self.document, image.page, &self.base, sources)
                    .ok()
                    .and_then(|mut turns| turns.remove(&image.id))
            }
            _ => None,
        };
        let page_turn = f64::from(self.page_turn(page_index)?);
        Ok(TransformOffer {
            refusal: refusal.map(TransformBlock::Page),
            angle: turn.map(|turn| turn.clockwise(page_turn)),
            oblique: turn.is_some_and(|turn| turn.is_oblique()),
        })
    }

    /// Mirrors or turns `members` of page `page_index` about the middle of
    /// the box they cover together, as one undo step, and answers what they
    /// are called after it, each kind in the order given. A turn by none, or
    /// by whole ones, records nothing.
    ///
    /// Refused, in this order: `EditNotPermitted` (or `UnsupportedOperation`
    /// for an encryption the rewrite could not keep) when the document's
    /// content cannot be edited; `TextExtractionDenied` when it cannot be
    /// read; `PageIndexOutOfBounds`; `UnsupportedOperation` for no members, an
    /// id the page does not hold now or an angle that is not finite;
    /// `TransformRefused` as [`Self::transform_offer`] says beforehand, or for
    /// a turn by anything but quarters whose outcome cannot be measured;
    /// `SaveFirst` when only a save would tell an item with an unsaved edit
    /// from another.
    pub fn transform_content(
        &mut self,
        page_index: u32,
        members: &ContentMembers,
        change: Transform,
    ) -> Result<ContentMembers, EngineError> {
        pdf_save::ensure_content_editing(self.document.security.as_ref())?;
        self.ensure_text_extraction_allowed()?;
        let selection = self.selection_of(page_index, members)?;
        if !selection.runs.is_empty() {
            return Err(blocked(TransformBlock::Text));
        }
        let command = match change {
            Transform::Mirror(way) => {
                let axis = file_axis(way, self.page_turn(page_index)?);
                pdf_edit::mirror_selection(&selection, axis)
            }
            Transform::Turn(by) if !by.is_finite() => {
                return Err(unsupported("a turn is by a finite number of degrees"));
            }
            Transform::Turn(by) if by % 360.0 == 0.0 => return Ok(members.clone()),
            Transform::Turn(by) => pdf_edit::rotate_selection(&selection, by),
        };
        let command = command.ok_or_else(|| unsupported("The selection is empty."))?;
        self.record_checked(command, pdf_save::transform_refusal, |refusal| {
            blocked(TransformBlock::Page(refusal))
        })?;
        Ok(self.transformed().unwrap_or_else(|| members.clone()))
    }

    /// Records `command` through this session's checkpoints as one step the
    /// preview shows. Where the core refused it for a reason of its own that
    /// `reason` knows, that is the error, `worded`.
    pub(super) fn record_checked<R: Copy>(
        &mut self,
        command: Command,
        reason: impl Fn(&RecordError) -> Option<R>,
        worded: impl Fn(R) -> EngineError,
    ) -> Result<(), EngineError> {
        let shows = pdf_save::shows_in_session_preview(&command);
        let paints_in_place = command.is_content_edit();
        self.track_content_step(shows, paints_in_place, |model| {
            // What the core says of the change itself, also when only the
            // try after a checkpoint got that far.
            let mut refused = None;
            let apply = |model: &mut Self, command| {
                let sources = model.imported.pairs();
                let sources = ImportedSources::new(&sources);
                pdf_save::record_content_command(&mut model.document, &model.base, sources, command)
                    .inspect_err(|error| {
                        refused = reason(error).or(refused);
                    })
                    .map_err(Failure::Record)
            };
            let recorded = pdf_save::content_edit::record_content(model, command, apply);
            recorded.map_err(|failure| match refused {
                Some(refusal) => worded(refusal),
                None => failure.into(),
            })
        })
    }

    /// The items the transform just recorded names.
    fn transformed(&self) -> Option<ContentMembers> {
        let entry = self.document.pending_edits.entries().last()?;
        let Command::TransformContent { items, .. } = entry else {
            return None;
        };
        let mut now = ContentMembers::default();
        for item in items {
            match item {
                TransformItem::Image(image) => now.images.push(image.id.0),
                TransformItem::Path(path) => now.paths.push(path.id.0),
            }
        }
        Some(now)
    }

    /// How far page `page_index` is turned, clockwise.
    pub(super) fn page_turn(&self, page_index: u32) -> Result<u32, EngineError> {
        let page = self.document.pages.get(page_index as usize);
        page.map(|page| degrees(page.rotation))
            .ok_or_else(|| EngineError::page_out_of_bounds(page_index))
    }
}

/// The file's axis that `way` runs along on a page turned by `turn` degrees.
fn file_axis(way: Mirror, turn: u32) -> MirrorAxis {
    let upright = turn.is_multiple_of(180);
    if (way == Mirror::Horizontal) == upright {
        MirrorAxis::X
    } else {
        MirrorAxis::Y
    }
}

fn blocked(block: TransformBlock) -> EngineError {
    EngineError::new(ErrorKind::TransformRefused(block), block.to_string())
}

fn unsupported(message: &str) -> EngineError {
    EngineError::new(ErrorKind::UnsupportedOperation, message)
}

#[cfg(test)]
mod tests;

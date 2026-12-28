//! Cropping an image already on a page without taking anything out of the
//! file: whether it can be, how much of it is hidden, and doing it. The Linux
//! shell's `content_edit/crop` over the same core.
//!
//! Every rule is the core's:
//!
//! - **What is hidden** is read off `pdf_save::image_frames_of`, pending edits
//!   and all: a length for each side as the reader sees it, along the
//!   picture's own edge. On a turned page, or of a picture that is turned or
//!   mirrored, left is what is seen on the left (`pdf_edit::ImageFrame`).
//! - **The change** is one `Command::CropImage` through this session's
//!   checkpoints, one undo step. It says what is hidden of the whole picture:
//!   the last one stands, and nothing hidden is no crop at all.
//! - **The page with the whole picture**, for a shell to show what it is
//!   cropping, is this session's preview with that crop taken off in a copy of
//!   its queue. Nothing here changes for it.
//!
//! Cropping is not redaction: what is hidden can always be shown again.

use pdf_document::{Command, ImageCrop, ImageItem};
use pdf_edit::{CropRefusal, ImageFrame, SeenSide};
use pdf_save::ImportedSources;

use super::{ContentMembers, DocumentModel};
use crate::error::{EngineError, ErrorKind};

/// What a page says of cropping one of its images. Sides are in
/// [`SeenSide::ALL`]'s order: left, top, right, bottom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CropOffer {
    /// Why it cannot be cropped at all.
    pub refusal: Option<CropRefusal>,
    /// How much is hidden on each side, in points along the picture's edge.
    pub hidden: [f64; 4],
    /// Where the whole picture is, hidden parts included: its corners in page
    /// space, from the one seen at the top left on clockwise. `None` where
    /// that cannot be told.
    pub corners: Option<[(f64, f64); 4]>,
    /// The part of the picture's width, and of its height, that has to stay
    /// in sight.
    pub least: f64,
}

impl DocumentModel {
    /// Whether image `image` of page `page_index` can be cropped, and how it
    /// is now, every pending edit included.
    ///
    /// Refused with `TextExtractionDenied`, `PageIndexOutOfBounds`, or
    /// `UnsupportedOperation` for an image the page does not hold now.
    pub fn crop_offer(&self, page_index: u32, image: u64) -> Result<CropOffer, EngineError> {
        self.ensure_text_extraction_allowed()?;
        let item = self.image_of(page_index, image)?;
        let page = f64::from(self.page_turn(page_index)?);
        let frame = self.frame_of(&item);
        Ok(CropOffer {
            refusal: frame.map_or(Some(CropRefusal::Unmeasured), ImageFrame::refusal),
            hidden: frame.map_or([0.0; 4], |frame| {
                SeenSide::ALL.map(|side| frame.hidden(side, page))
            }),
            corners: frame.map(|frame| frame.corners(page)),
            least: ImageCrop::MIN_VISIBLE,
        })
    }

    /// Hides `hidden` of image `image` of page `page_index`, in the sides and
    /// lengths of [`CropOffer::hidden`], as one undo step, and answers what
    /// the image is called after it. What is hidden already records nothing.
    ///
    /// Refused, in this order: `EditNotPermitted` (or `UnsupportedOperation`
    /// for an encryption the rewrite could not keep) when the document's
    /// content cannot be edited; `TextExtractionDenied` when it cannot be
    /// read; `PageIndexOutOfBounds`; `UnsupportedOperation` for an image the
    /// page does not hold now; `CropRefused` as [`Self::crop_offer`] says
    /// beforehand, or where too little would be left to see; `SaveFirst` when
    /// only a save would tell an image with an unsaved edit from another.
    pub fn crop_image(
        &mut self,
        page_index: u32,
        image: u64,
        hidden: [f64; 4],
    ) -> Result<ContentMembers, EngineError> {
        pdf_save::ensure_content_editing(self.document.security.as_ref())?;
        self.ensure_text_extraction_allowed()?;
        let item = self.image_of(page_index, image)?;
        let page = f64::from(self.page_turn(page_index)?);
        let frame = self
            .frame_of(&item)
            .ok_or_else(|| refused(CropRefusal::Unmeasured))?;
        if let Some(refusal) = frame.refusal() {
            return Err(refused(refusal));
        }
        let crop = frame.hiding_all(page, hidden);
        if !crop.is_valid() {
            return Err(refused(CropRefusal::OutOfRange));
        }
        if !is_same(crop, frame.crop()) {
            let command = Command::CropImage { item, crop };
            self.record_checked(command, pdf_save::crop_refusal, refused)?;
            if let Some(Command::CropImage { item, .. }) =
                self.document.pending_edits.entries().last()
            {
                return Ok(alone(item.id.0));
            }
        }
        Ok(alone(image))
    }

    /// [`Self::preview_bytes`] with nothing of image `image` of page
    /// `page_index` hidden, as bytes to rasterize. The session and its preview
    /// stay as they are.
    ///
    /// Refused as [`Self::crop_offer`] is, and where the crop could only be
    /// taken off after a checkpoint or a save (`UnsupportedOperation` for
    /// both: nothing was asked to be written, so there is nothing to save).
    pub fn uncropped_preview(&self, page_index: u32, image: u64) -> Result<Vec<u8>, EngineError> {
        self.ensure_text_extraction_allowed()?;
        let item = self.image_of(page_index, image)?;
        let sources = self.imported.pairs();
        let sources = ImportedSources::new(&sources);
        let mut document = self.document.clone();
        let crop = ImageCrop::NONE;
        let whole = Command::CropImage { item, crop };
        pdf_save::record_content_command(&mut document, &self.base, sources, whole)?;
        let original = Some(self.original_bytes.as_slice());
        Ok(pdf_save::session_preview(
            &document, &self.base, original, sources,
        )?)
    }

    fn image_of(&self, page_index: u32, image: u64) -> Result<ImageItem, EngineError> {
        let mut selection = self.selection_of(page_index, &alone(image))?;
        Ok(selection.images.remove(0))
    }

    fn frame_of(&self, item: &ImageItem) -> Option<ImageFrame> {
        let sources = self.imported.pairs();
        let sources = ImportedSources::new(&sources);
        let frames = pdf_save::image_frames_of(&self.document, item.page, &self.base, sources);
        frames.ok()?.remove(&item.id)
    }
}

fn alone(image: u64) -> ContentMembers {
    ContentMembers {
        images: vec![image],
        ..ContentMembers::default()
    }
}

/// Whether two crops are one but for the last bits of a length told in points.
fn is_same(a: ImageCrop, b: ImageCrop) -> bool {
    let sides = |crop: ImageCrop| [crop.left, crop.top, crop.right, crop.bottom];
    let mut pairs = sides(a).into_iter().zip(sides(b));
    pairs.all(|(a, b)| (a - b).abs() < 1e-9)
}

fn refused(refusal: CropRefusal) -> EngineError {
    EngineError::new(ErrorKind::CropRefused(refusal), refusal.to_string())
}

#[cfg(test)]
mod tests;

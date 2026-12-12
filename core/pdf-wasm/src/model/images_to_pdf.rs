//! A new PDF made of pictures (the web's "Images to PDF" tool), over
//! `pdf_edit::images_to_pdf`.
//!
//! No document is open for it: the engine answers it as a free function,
//! like the split plan. The options cross the boundary by name, and an image
//! the core cannot read is not an error but an outcome that says which one,
//! so the UI can name the file the person picked in their own language; so
//! is a batch too large for the core's memory budget.

use pdf_edit::{ImageMargin, ImagePageSize, ImagesToPdfError, ImagesToPdfOptions};

use crate::error::{EngineError, ErrorKind};

/// What making the PDF came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImagesToPdfOutcome {
    /// The PDF, one page per image.
    Created(Vec<u8>),
    /// The image at `index` (zero-based, in the order given) is not one the
    /// core can read; nothing was made. `reason` is the core's.
    Unreadable { index: u32, reason: String },
    /// The images need more memory than the core allows one job (their
    /// size as given past `pdf_edit::images_to_pdf::INPUT_BUDGET_BYTES`, or
    /// the pixels to re-encode past `REENCODE_BUDGET_BYTES`); nothing was
    /// made. Fewer images at a time would fit.
    TooLarge,
}

/// The page size `name` names: `fit`, `a4` or `letter`.
pub fn image_page_size_from_name(name: &str) -> Result<ImagePageSize, EngineError> {
    match name {
        "fit" => Ok(ImagePageSize::FitToImage),
        "a4" => Ok(ImagePageSize::A4),
        "letter" => Ok(ImagePageSize::Letter),
        other => Err(EngineError::new(
            ErrorKind::UnsupportedOperation,
            format!("'{other}' is not a page size for images"),
        )),
    }
}

/// The margin `name` names: `none` or `small`.
pub fn image_margin_from_name(name: &str) -> Result<ImageMargin, EngineError> {
    match name {
        "none" => Ok(ImageMargin::None),
        "small" => Ok(ImageMargin::Small),
        other => Err(EngineError::new(
            ErrorKind::UnsupportedOperation,
            format!("'{other}' is not a margin for images"),
        )),
    }
}

/// One PDF page per image of `images` (PNG or JPEG bytes), in order.
/// Refused with `UnsupportedOperation` for no images or an unknown option
/// name, and `SaveFailed` when the PDF cannot be written.
pub fn images_to_pdf(
    images: &[Vec<u8>],
    page_size: &str,
    margin: &str,
) -> Result<ImagesToPdfOutcome, EngineError> {
    let options = ImagesToPdfOptions {
        page_size: image_page_size_from_name(page_size)?,
        margin: image_margin_from_name(margin)?,
    };
    let slices: Vec<&[u8]> = images.iter().map(Vec::as_slice).collect();
    match pdf_edit::images_to_pdf(&slices, options) {
        Ok(bytes) => Ok(ImagesToPdfOutcome::Created(bytes)),
        Err(ImagesToPdfError::UnreadableImage { index, reason }) => {
            Ok(ImagesToPdfOutcome::Unreadable {
                index: index as u32,
                reason,
            })
        }
        Err(ImagesToPdfError::TooLarge { .. }) => Ok(ImagesToPdfOutcome::TooLarge),
        Err(refused @ ImagesToPdfError::NoImages) => Err(EngineError::new(
            ErrorKind::UnsupportedOperation,
            refused.to_string(),
        )),
        Err(failed) => Err(EngineError::new(ErrorKind::SaveFailed, failed.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut buffer = Cursor::new(Vec::new());
        image::RgbImage::from_pixel(width, height, image::Rgb([1, 2, 3]))
            .write_to(&mut buffer, image::ImageFormat::Png)
            .unwrap();
        buffer.into_inner()
    }

    #[test]
    fn makes_a_pdf_of_one_page_per_image() {
        let outcome = images_to_pdf(&[png(4, 4), png(8, 2)], "a4", "small").unwrap();
        let ImagesToPdfOutcome::Created(bytes) = outcome else {
            panic!("{outcome:?}");
        };
        let document = lopdf::Document::load_mem(&bytes).unwrap();
        assert_eq!(document.get_pages().len(), 2);
    }

    #[test]
    fn an_unreadable_image_is_an_outcome_naming_its_position() {
        let outcome = images_to_pdf(&[png(4, 4), b"nope".to_vec()], "fit", "none").unwrap();
        assert!(
            matches!(&outcome, ImagesToPdfOutcome::Unreadable { index: 1, .. }),
            "{outcome:?}"
        );
    }

    /// A PNG header declaring a 5792 × 5792 RGB image (~96 MiB decoded),
    /// with a stub IDAT: readable as a header, never decodable.
    fn big_png_header() -> Vec<u8> {
        let mut bytes = png(1, 1);
        // IHDR's width and height sit at 16..24; its CRC at 29..33.
        bytes[16..20].copy_from_slice(&5792u32.to_be_bytes());
        bytes[20..24].copy_from_slice(&5792u32.to_be_bytes());
        let crc = crc32(&bytes[12..29]);
        bytes[29..33].copy_from_slice(&crc.to_be_bytes());
        bytes
    }

    /// PNG's CRC-32 (ISO 3309), bit by bit: test data is a few bytes.
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = !0u32;
        for byte in data {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    #[test]
    fn images_past_the_memory_budget_are_an_outcome() {
        let outcome = images_to_pdf(&vec![big_png_header(); 6], "fit", "none").unwrap();
        assert_eq!(outcome, ImagesToPdfOutcome::TooLarge);
    }

    #[test]
    fn no_images_are_refused() {
        let error = images_to_pdf(&[], "fit", "none").unwrap_err();
        assert_eq!(error.kind, ErrorKind::UnsupportedOperation);
    }

    #[test]
    fn every_option_name_is_known_and_nothing_else() {
        for name in ["fit", "a4", "letter"] {
            assert!(image_page_size_from_name(name).is_ok(), "{name}");
        }
        for name in ["none", "small"] {
            assert!(image_margin_from_name(name).is_ok(), "{name}");
        }
        let error = images_to_pdf(&[png(1, 1)], "a3", "none").unwrap_err();
        assert_eq!(error.kind, ErrorKind::UnsupportedOperation);
        let error = images_to_pdf(&[png(1, 1)], "fit", "wide").unwrap_err();
        assert_eq!(error.kind, ErrorKind::UnsupportedOperation);
    }
}

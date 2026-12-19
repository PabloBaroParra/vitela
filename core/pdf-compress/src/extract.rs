//! One image's own pixels, out of the page (issue #924).
//!
//! Export images renders whole pages, with everything drawn over and under
//! a picture. This writes the picture itself: the samples its XObject holds,
//! at their own resolution, with no page around them.
//!
//! It lives beside the compression stage because that stage already owns the
//! one decoder in the workspace that reads an image XObject back to samples
//! ([`crate::images::codec`]), with its refusals and its decompression-bomb
//! ceiling. A second decoder written for extraction would be a second set of
//! answers to "what does this dictionary mean" that could disagree with the
//! first.
//!
//! ## What comes out
//!
//! - A JPEG stored as a plain JPEG and asked for as one is its stream, byte
//!   for byte: re-encoding it could only lose quality.
//! - Everything else is decoded and encoded again: PNG keeps a `/SMask` as
//!   its alpha channel; JPEG has none, so a soft mask is flattened onto white.
//!
//! ## What is refused
//!
//! Every image [`crate::images::codec`] refuses — indexed, CMYK, 1/2/4/16-bit,
//! JPEG 2000, CCITT, JBIG2, `/Decode`, `/Mask` and the rest — and an inline
//! image, whose samples have no object of their own and are stored under
//! abbreviations the decoder does not read. So is a `/SMask` it could not
//! apply exactly: one it cannot decode, or of another size. Writing the
//! picture without its transparency would be writing a different picture.

use std::fmt;

use lopdf::{Document, Object, ObjectId, Stream};
use pdf_document::ImageItem;

use crate::images::codec::{self, Header};
use crate::images::format::{Channels, Family};

/// The file format an image is written as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
}

impl ImageFormat {
    /// The file extension, without its dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
        }
    }

    /// The format a file extension names, case-insensitively.
    pub fn of_extension(extension: &str) -> Option<Self> {
        match extension.to_ascii_lowercase().as_str() {
            "png" => Some(Self::Png),
            "jpg" | "jpeg" => Some(Self::Jpeg),
            _ => None,
        }
    }
}

/// Why an image cannot be extracted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtractRefusal {
    /// An inline image: its samples sit in the content stream.
    Inline,
    /// Stored in an encoding the decoder does not read back exactly.
    Unsupported,
    /// The page no longer paints the item, or its resources are malformed.
    NotFound(String),
}

impl fmt::Display for ExtractRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Inline => f.write_str("an inline image cannot be extracted"),
            Self::Unsupported => f.write_str("the image's encoding cannot be extracted"),
            Self::NotFound(reason) => write!(f, "the image could not be found: {reason}"),
        }
    }
}

impl std::error::Error for ExtractRefusal {}

/// The JPEG quality a re-encoded extraction is written at: high, because the
/// file is the user's copy of the picture, not a size reduction.
const JPEG_QUALITY: u8 = 92;

/// Whether `item` on `page_object` can be extracted, and the format that
/// keeps it exactly as stored: JPEG for a plain JPEG, PNG for everything
/// else.
///
/// Reads dictionaries only, never samples, so a caller can ask it before
/// offering to extract at all.
pub fn extractable(
    document: &Document,
    page_object: ObjectId,
    item: &ImageItem,
) -> Result<ImageFormat, ExtractRefusal> {
    let (stream, _) = located(document, page_object, item)?;
    probe(document, stream).map(|probed| probed.native)
}

/// `item`'s pixels on `page_object`, written as `format`.
pub fn extract_image(
    document: &Document,
    page_object: ObjectId,
    item: &ImageItem,
    format: ImageFormat,
) -> Result<Vec<u8>, ExtractRefusal> {
    let (stream, id) = located(document, page_object, item)?;
    let probed = probe(document, stream)?;
    if format == ImageFormat::Jpeg && probed.native == ImageFormat::Jpeg {
        return Ok(stream.content.clone());
    }

    let raster = codec::open(document, id).ok_or(ExtractRefusal::Unsupported)?;
    let alpha = match probed.mask {
        Some(mask) => Some(
            codec::open(document, mask)
                .map(|mask| mask.samples)
                .ok_or(ExtractRefusal::Unsupported)?,
        ),
        None => None,
    };
    let size = (raster.width, raster.height);
    match format {
        ImageFormat::Png => png(raster.samples, alpha, size, raster.channels),
        ImageFormat::Jpeg => {
            let samples = match alpha {
                Some(alpha) => on_white(&raster.samples, &alpha, raster.channels),
                None => raster.samples,
            };
            codec::as_jpeg(&samples, size, raster.channels, JPEG_QUALITY)
                .ok_or(ExtractRefusal::Unsupported)
        }
    }
}

/// The image XObject `item` paints, and its id.
fn located<'a>(
    document: &'a Document,
    page_object: ObjectId,
    item: &ImageItem,
) -> Result<(&'a Stream, ObjectId), ExtractRefusal> {
    let id = pdf_edit::image_xobject_id(document, page_object, item)
        .map_err(|error| ExtractRefusal::NotFound(error.to_string()))?
        .ok_or(ExtractRefusal::Inline)?;
    let stream = document
        .get_object(id)
        .and_then(Object::as_stream)
        .map_err(|error| ExtractRefusal::NotFound(error.to_string()))?;
    Ok((stream, id))
}

/// What the dictionaries say about an image, before any sample is read.
struct Probed {
    native: ImageFormat,
    /// The `/SMask` to read as alpha.
    mask: Option<ObjectId>,
}

fn probe(document: &Document, stream: &Stream) -> Result<Probed, ExtractRefusal> {
    let header = codec::header(document, stream).ok_or(ExtractRefusal::Unsupported)?;
    let mask = match stream.dict.get(b"SMask") {
        Err(_) => None,
        Ok(mask) => Some(soft_mask(document, mask, header)?),
    };
    let native = match (header.family, mask) {
        (Family::Jpeg, None) => ImageFormat::Jpeg,
        _ => ImageFormat::Png,
    };
    Ok(Probed { native, mask })
}

/// The `/SMask` at `entry`, when it is one alpha channel the size of its
/// image.
fn soft_mask(
    document: &Document,
    entry: &Object,
    image: Header,
) -> Result<ObjectId, ExtractRefusal> {
    let id = entry
        .as_reference()
        .map_err(|_| ExtractRefusal::Unsupported)?;
    let mask = document
        .get_object(id)
        .and_then(Object::as_stream)
        .map_err(|_| ExtractRefusal::Unsupported)?;
    // A `/Matte` mask was premultiplied against a colour; reading it as a
    // plain alpha would fringe every edge.
    if mask.dict.get(b"Matte").is_ok() {
        return Err(ExtractRefusal::Unsupported);
    }
    match codec::header(document, mask) {
        Some(header)
            if header.channels == Channels::Grey
                && (header.width, header.height) == (image.width, image.height) =>
        {
            Ok(id)
        }
        _ => Err(ExtractRefusal::Unsupported),
    }
}

/// `samples` (with `alpha` interleaved, when there is one) as a PNG file.
fn png(
    samples: Vec<u8>,
    alpha: Option<Vec<u8>>,
    size: (u32, u32),
    channels: Channels,
) -> Result<Vec<u8>, ExtractRefusal> {
    let (width, height) = size;
    let picture: image::DynamicImage =
        match (channels, alpha) {
            (Channels::Grey, None) => image::GrayImage::from_raw(width, height, samples)
                .map(image::DynamicImage::ImageLuma8),
            (Channels::Rgb, None) => image::RgbImage::from_raw(width, height, samples)
                .map(image::DynamicImage::ImageRgb8),
            (Channels::Grey, Some(alpha)) => {
                image::GrayAlphaImage::from_raw(width, height, interleaved(&samples, &alpha, 1))
                    .map(image::DynamicImage::ImageLumaA8)
            }
            (Channels::Rgb, Some(alpha)) => {
                image::RgbaImage::from_raw(width, height, interleaved(&samples, &alpha, 3))
                    .map(image::DynamicImage::ImageRgba8)
            }
        }
        .ok_or(ExtractRefusal::Unsupported)?;

    let mut bytes = Vec::new();
    picture
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .map_err(|_| ExtractRefusal::Unsupported)?;
    Ok(bytes)
}

/// Each pixel's `components` samples followed by its alpha.
fn interleaved(samples: &[u8], alpha: &[u8], components: usize) -> Vec<u8> {
    samples
        .chunks_exact(components)
        .zip(alpha)
        .flat_map(|(pixel, alpha)| pixel.iter().copied().chain([*alpha]))
        .collect()
}

/// `samples` composited over white by `alpha`.
fn on_white(samples: &[u8], alpha: &[u8], channels: Channels) -> Vec<u8> {
    samples
        .chunks_exact(channels.count())
        .zip(alpha)
        .flat_map(|(pixel, alpha)| {
            let alpha = u32::from(*alpha);
            pixel
                .iter()
                .map(move |sample| {
                    let mixed = (u32::from(*sample) * alpha + 255 * (255 - alpha) + 127) / 255;
                    mixed as u8
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

#[cfg(test)]
mod tests;

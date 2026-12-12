//! A new PDF made of pictures: one page per image, in the order given (the
//! web's "Images to PDF" tool).
//!
//! It lives here rather than in `pdf-manip`, beside `create_blank`, because
//! what it does is paint images as page content, and the image XObject
//! encoder, the decoding limits and the `image` dependency are this crate's
//! (`insert`, `decode`). `pdf-manip` sits on the viewer's path and must not
//! pull an image decoder in; `clipboard` already builds whole one-page PDFs
//! here for the same reason.
//!
//! Every image is read before anything is written, so an unreadable one
//! refuses the whole job, naming its position, instead of leaving a partial
//! PDF behind; and the job's size as given, and the memory its re-encoded
//! images need (from their headers), are refused first past
//! [`INPUT_BUDGET_BYTES`] and [`REENCODE_BUDGET_BYTES`].
//!
//! A baseline or progressive JPEG of one or three 8-bit components is
//! embedded as it is (`/DCTDecode`): re-encoding a photo as raw pixels would
//! make the PDF many times the size of the file picked. Its EXIF orientation
//! (a phone photo held sideways) is drawn by the page's `cm` instead of by
//! turning pixels, so it stays lossless too; it is cut at its end-of-image
//! marker (what a phone appends after it — secondary images, video — stays
//! out) and its metadata segments (EXIF with its GPS position, XMP, MPF,
//! Photoshop, comments) are dropped first.
//! Anything else — PNG, a CMYK JPEG, another JPEG process — is decoded,
//! turned upright and re-encoded by the shared encoder
//! ([`crate::insert::rgb_xobject`]), with a soft mask for alpha, and
//! Flate-compressed at once, so its raw pixels are gone before the next
//! image is decoded.

use std::fmt;

use image::metadata::Orientation;
use lopdf::{dictionary, Document, Object, Stream};

use crate::decode::{decode_with_orientation, decoded_size};
use crate::edit::format_number;
use crate::insert::{rgb_xobject, ImageXObject};
use crate::EditError;

/// The longest side of a "fit to image" page: A4's long side. At one pixel
/// a point a phone photo (3000 x 4000 px) would be a page over a metre tall
/// that no zoom fits on a phone screen, so a larger image is scaled down
/// whole to this, keeping its aspect ratio and every pixel (it is only
/// placed at a higher resolution). Far inside the 14 400 user units ISO
/// 32000-1, Annex C requires a reader to accept.
pub const MAX_FIT_PAGE_SIDE_PT: f64 = 842.0;

/// The smallest page side (ISO 32000-1, Annex C: 3 user units). A "fit to
/// image" page smaller than this grows to it, its image centred at its own
/// size.
pub const MIN_PAGE_SIDE_PT: f64 = 3.0;

/// The "small" margin around an image on an A4 or Letter page, in points.
pub const SMALL_MARGIN_PT: f64 = 20.0;

/// The most memory, in bytes, the decoded pixels of one job's re-encoded
/// images may add up to, as their headers declare them (channels times
/// bytes a channel: a 16-bit PNG counts twice an 8-bit one; JPEGs embedded
/// as they are do not count). 512 MiB: one image is
/// already capped at 32 Mpx ([`crate::MAX_IMAGE_PIXELS`]), and a wasm32
/// worker has 4 GiB at most for the inputs, the pixels and the output.
pub const REENCODE_BUDGET_BYTES: u64 = 512 * 1024 * 1024;

/// The most bytes one job's images may add up to, as given. A JPEG embedded
/// as it is lives three times over while the PDF is made (the input, its
/// stripped copy, the output), so 384 MiB of input stays near 1.1 GiB, which
/// with [`REENCODE_BUDGET_BYTES`] keeps a job well inside a wasm32 worker's
/// 4 GiB.
pub const INPUT_BUDGET_BYTES: u64 = 384 * 1024 * 1024;

/// What size each page is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImagePageSize {
    /// The page is the image, upright: one pixel is one point (72 dpi),
    /// scaled down whole past [`MAX_FIT_PAGE_SIDE_PT`] (A4's long side) and
    /// grown to [`MIN_PAGE_SIDE_PT`]. No margin.
    FitToImage,
    /// A4, turned to landscape for an image wider than it is tall.
    A4,
    /// US Letter, turned to landscape for an image wider than it is tall.
    Letter,
}

/// The blank border around the image on an A4 or Letter page. A "fit to
/// image" page has none, whatever is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageMargin {
    None,
    /// [`SMALL_MARGIN_PT`] on every side.
    Small,
}

/// How [`images_to_pdf`] lays its pages out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImagesToPdfOptions {
    pub page_size: ImagePageSize,
    pub margin: ImageMargin,
}

impl Default for ImagesToPdfOptions {
    fn default() -> Self {
        ImagesToPdfOptions {
            page_size: ImagePageSize::FitToImage,
            margin: ImageMargin::None,
        }
    }
}

/// Why no PDF was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImagesToPdfError {
    /// There were no images to make pages of.
    NoImages,
    /// The image at `index` (zero-based, in the order given) is not a PNG
    /// or JPEG this core can decode, or is larger than it decodes.
    UnreadableImage { index: usize, reason: String },
    /// The images need more memory than one job may use: `needed_bytes`
    /// against `budget_bytes` — their size as given against
    /// [`INPUT_BUDGET_BYTES`], or the decoded pixels of those to re-encode
    /// against [`REENCODE_BUDGET_BYTES`]. Fewer of them at a time would fit.
    TooLarge {
        needed_bytes: u64,
        budget_bytes: u64,
    },
    /// The PDF could not be written out.
    Write(String),
}

impl fmt::Display for ImagesToPdfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const MIB: u64 = 1024 * 1024;
        match self {
            ImagesToPdfError::NoImages => write!(f, "there are no images to make a PDF of"),
            ImagesToPdfError::UnreadableImage { index, reason } => {
                write!(f, "image {} cannot be read: {reason}", index + 1)
            }
            ImagesToPdfError::TooLarge {
                needed_bytes,
                budget_bytes,
            } => write!(
                f,
                "the images are too large to convert together ({} MiB against a \
                 {} MiB limit): convert fewer images at a time",
                needed_bytes.div_ceil(MIB),
                budget_bytes / MIB
            ),
            ImagesToPdfError::Write(reason) => write!(f, "the PDF could not be written: {reason}"),
        }
    }
}

impl std::error::Error for ImagesToPdfError {}

/// Builds a new PDF with one page per image of `images` (PNG or JPEG
/// bytes), in order, laid out as `options` says, and returns its bytes.
///
/// On an A4 or Letter page the image is scaled to fill the area inside the
/// margin — up or down — keeping its aspect ratio, and centred.
pub fn images_to_pdf(
    images: &[&[u8]],
    options: ImagesToPdfOptions,
) -> Result<Vec<u8>, ImagesToPdfError> {
    if images.is_empty() {
        return Err(ImagesToPdfError::NoImages);
    }
    let unreadable = |index: usize| {
        move |error: EditError| ImagesToPdfError::UnreadableImage {
            index,
            reason: error.to_string(),
        }
    };
    // The job's memory is bounded before any pixel is decoded. Its input,
    // all of it at once (a JPEG embedded as it is is also held as its
    // stripped copy and in the output)...
    let input_bytes: u64 = images.iter().map(|bytes| bytes.len() as u64).sum();
    if input_bytes > INPUT_BUDGET_BYTES {
        return Err(ImagesToPdfError::TooLarge {
            needed_bytes: input_bytes,
            budget_bytes: INPUT_BUDGET_BYTES,
        });
    }
    // ...and the decoded pixels of what it re-encodes, from the headers.
    let mut needed_bytes = 0u64;
    for (index, bytes) in images.iter().enumerate() {
        let decoded_bytes = decoded_size(bytes).map_err(unreadable(index))?;
        if jpeg_color_space(bytes).is_none() {
            needed_bytes += decoded_bytes;
        }
    }
    if needed_bytes > REENCODE_BUDGET_BYTES {
        return Err(ImagesToPdfError::TooLarge {
            needed_bytes,
            budget_bytes: REENCODE_BUDGET_BYTES,
        });
    }

    let mut document = Document::with_version("1.7");
    let pages_id = document.new_object_id();
    let mut kids = Vec::with_capacity(images.len());
    for (index, bytes) in images.iter().enumerate() {
        // Decoded in full even when the file goes in as it is: a JPEG whose
        // header reads but whose body is cut short must be refused here, not
        // left for a reader to show half of. One error refuses the job.
        let picture = picture(bytes).map_err(unreadable(index))?;
        let page = layout(picture.upright_width, picture.upright_height, options);
        let mut image = picture.xobject.image;
        if let Some(smask) = picture.xobject.smask {
            let smask_id = document.add_object(smask);
            image.dict.set("SMask", Object::Reference(smask_id));
        }
        let image_id = document.add_object(image);
        let matrix = placement(picture.orientation, page.image);
        let operators = format!("q {} cm /Im1 Do Q\n", matrix.map(format_number).join(" "));
        // Compressed alone: every image is compressed already, and a second
        // pass over its stream would gain nothing.
        let mut content = Stream::new(dictionary! {}, operators.into_bytes());
        content
            .compress()
            .map_err(|error| ImagesToPdfError::Write(error.to_string()))?;
        let content_id = document.add_object(content);
        let media_box: Vec<Object> = [0.0, 0.0, page.width, page.height]
            .into_iter()
            .map(|value| Object::Real(value as f32))
            .collect();
        kids.push(Object::Reference(document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => media_box,
            "Contents" => content_id,
            "Resources" => dictionary! {
                "XObject" => dictionary! { "Im1" => image_id },
            },
        })));
    }
    let count = kids.len() as i64;
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => count,
        }),
    );
    let catalog_id = document.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    document.trailer.set("Root", catalog_id);

    let mut bytes = Vec::new();
    document
        .save_to(&mut bytes)
        .map_err(|error| ImagesToPdfError::Write(error.to_string()))?;
    Ok(bytes)
}

/// One image, ready to paint: its XObject (compressed), its size in pixels
/// upright, and the turn or flip the page draws it with.
struct Picture {
    xobject: ImageXObject,
    upright_width: u32,
    upright_height: u32,
    /// `NoTransforms` for re-encoded pixels, which are turned already.
    orientation: Orientation,
}

fn picture(bytes: &[u8]) -> Result<Picture, EditError> {
    let (decoded, orientation) = decode_with_orientation(bytes)?;
    let (width, height) = (decoded.width(), decoded.height());
    if let Some(color_space) = jpeg_color_space(bytes) {
        drop(decoded);
        let sideways = matches!(
            orientation,
            Orientation::Rotate90
                | Orientation::Rotate270
                | Orientation::Rotate90FlipH
                | Orientation::Rotate270FlipH
        );
        let (upright_width, upright_height) = if sideways {
            (height, width)
        } else {
            (width, height)
        };
        return Ok(Picture {
            xobject: ImageXObject {
                image: Stream::new(
                    dictionary! {
                        "Type" => "XObject",
                        "Subtype" => "Image",
                        "Width" => width,
                        "Height" => height,
                        "ColorSpace" => color_space,
                        "BitsPerComponent" => 8,
                        "Filter" => "DCTDecode",
                    },
                    strip_jpeg_metadata(bytes),
                ),
                smask: None,
            },
            upright_width,
            upright_height,
            orientation,
        });
    }
    let mut decoded = decoded;
    decoded.apply_orientation(orientation);
    let (upright_width, upright_height) = (decoded.width(), decoded.height());
    let mut xobject = rgb_xobject(decoded);
    // Compressed now, so the raw pixels are freed before the next image.
    compress(&mut xobject.image)?;
    if let Some(smask) = xobject.smask.as_mut() {
        compress(smask)?;
    }
    Ok(Picture {
        xobject,
        upright_width,
        upright_height,
        orientation: Orientation::NoTransforms,
    })
}

fn compress(stream: &mut Stream) -> Result<(), EditError> {
    stream
        .compress()
        .map_err(|error| EditError::Lopdf(error.to_string()))
}

/// The `cm` that paints the unit-square image, stored as the file has it,
/// upright into `[width, height, left, bottom]` on the page: EXIF
/// orientation 1 to 8 as a turn and/or flip of the box.
fn placement(orientation: Orientation, [w, h, x, y]: [f64; 4]) -> [f64; 6] {
    match orientation {
        Orientation::NoTransforms => [w, 0.0, 0.0, h, x, y],
        Orientation::FlipHorizontal => [-w, 0.0, 0.0, h, x + w, y],
        Orientation::Rotate180 => [-w, 0.0, 0.0, -h, x + w, y + h],
        Orientation::FlipVertical => [w, 0.0, 0.0, -h, x, y + h],
        Orientation::Rotate90FlipH => [0.0, -h, -w, 0.0, x + w, y + h],
        Orientation::Rotate90 => [0.0, -h, w, 0.0, x, y + h],
        Orientation::Rotate270FlipH => [0.0, h, w, 0.0, x, y],
        Orientation::Rotate270 => [0.0, h, -w, 0.0, x + w, y],
    }
}

/// One marker segment of a JPEG: `(marker, start, end)`, with `start` at
/// its `0xFF` and `end` past its last byte. A start-of-scan segment's end
/// takes in the entropy-coded data after its header.
type Segment = (u8, usize, usize);

/// The marker segments of a JPEG's primary image, from after its
/// start-of-image marker to its end-of-image marker (the last segment), and
/// nothing after: a phone JPEG can carry more past it — MPF secondary images
/// (gain or depth maps, with their own EXIF), a motion photo's video. A
/// progressive JPEG has a scan per pass, with tables between them. `None`
/// for anything that is not a well-formed JPEG through its end.
fn jpeg_segments(bytes: &[u8]) -> Option<Vec<Segment>> {
    if bytes.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut segments = Vec::new();
    let mut at = 2;
    loop {
        if *bytes.get(at)? != 0xFF {
            return None;
        }
        // Fill bytes: any number of 0xFF before the marker.
        while *bytes.get(at + 1)? == 0xFF {
            at += 1;
        }
        let marker = *bytes.get(at + 1)?;
        match marker {
            0xD9 => {
                segments.push((marker, at, at + 2));
                return Some(segments);
            }
            0x01 | 0xD0..=0xD7 => {
                segments.push((marker, at, at + 2));
                at += 2;
                continue;
            }
            _ => {}
        }
        let length = usize::from(u16::from_be_bytes([
            *bytes.get(at + 2)?,
            *bytes.get(at + 3)?,
        ]));
        let mut end = at + 2 + length;
        if length < 2 || end > bytes.len() {
            return None;
        }
        if marker == 0xDA {
            end = entropy_coded_end(bytes, end)?;
        }
        segments.push((marker, at, end));
        at = end;
    }
}

/// Where the entropy-coded data starting at `from` ends: at the next marker.
/// A stuffed `FF 00` is a data byte and a restart marker (`FF D0` to
/// `FF D7`) sits inside the scan; neither ends it.
fn entropy_coded_end(bytes: &[u8], from: usize) -> Option<usize> {
    let mut at = from;
    loop {
        at += bytes.get(at..)?.iter().position(|byte| *byte == 0xFF)?;
        match *bytes.get(at + 1)? {
            0x00 | 0xD0..=0xD7 => at += 2,
            0xFF => at += 1,
            _ => return Some(at),
        }
    }
}

/// The colour space a JPEG can be embedded under as it is: `DeviceGray`
/// or `DeviceRGB` for a baseline (SOF0, SOF1) or progressive (SOF2) JPEG of
/// one or three 8-bit components, read through its end-of-image marker.
/// `None` for anything else — not a JPEG, a CMYK one (whose Adobe inversion
/// a plain `/DCTDecode` would not carry), another precision, or another
/// process (lossless, hierarchical, arithmetic-coded) — which then goes
/// through the decoder: re-encoded from its pixels, or refused when the
/// decoder cannot read it.
fn jpeg_color_space(bytes: &[u8]) -> Option<&'static str> {
    let segments = jpeg_segments(bytes)?;
    // The frame header: every SOFn but DHT (C4), JPG (C8) and DAC (CC).
    let &(marker, start, _) = segments.iter().find(|(marker, _, _)| {
        (0xC0..=0xCF).contains(marker) && ![0xC4, 0xC8, 0xCC].contains(marker)
    })?;
    if !(0xC0..=0xC2).contains(&marker) {
        return None;
    }
    match (*bytes.get(start + 4)?, *bytes.get(start + 9)?) {
        (8, 1) => Some("DeviceGray"),
        (8, 3) => Some("DeviceRGB"),
        _ => None,
    }
}

/// The payload an APP2 segment starts with when it carries an ICC profile
/// (ICC.1, Annex B.4); other APP2 segments (MPF) index secondary images.
const ICC_PROFILE_TAG: &[u8] = b"ICC_PROFILE\0";

/// `bytes` (a JPEG [`jpeg_color_space`] accepted) as its primary image
/// alone, cut at its end-of-image marker, without its metadata: every APPn
/// segment but APP0 (JFIF), APP2 holding an ICC profile and APP14 (Adobe,
/// which says how its colours are coded) is dropped — EXIF and XMP (APP1,
/// with a photo's GPS position and camera), MPF (APP2), Photoshop (APP13)
/// and the rest — and so are comments (COM). The orientation EXIF held is
/// the page's `cm`.
fn strip_jpeg_metadata(bytes: &[u8]) -> Vec<u8> {
    let Some(segments) = jpeg_segments(bytes) else {
        return bytes.to_vec();
    };
    let mut kept = bytes[..2].to_vec();
    for (marker, start, end) in segments {
        let keep = match marker {
            0xE0 | 0xEE => true,
            0xE2 => bytes[start + 4..end].starts_with(ICC_PROFILE_TAG),
            0xE1..=0xEF | 0xFE => false,
            _ => true,
        };
        if keep {
            kept.extend_from_slice(&bytes[start..end]);
        }
    }
    kept
}

/// Where a page puts its image.
struct PageLayout {
    width: f64,
    height: f64,
    /// The image's box on the page, upright: width, height, left, bottom.
    image: [f64; 4],
}

fn layout(pixels_wide: u32, pixels_high: u32, options: ImagesToPdfOptions) -> PageLayout {
    let (wide, high) = (f64::from(pixels_wide), f64::from(pixels_high));
    let paper = match options.page_size {
        ImagePageSize::FitToImage => {
            let scale = (MAX_FIT_PAGE_SIDE_PT / wide.max(high)).min(1.0);
            let (image_width, image_height) = (wide * scale, high * scale);
            let width = image_width.max(MIN_PAGE_SIDE_PT);
            let height = image_height.max(MIN_PAGE_SIDE_PT);
            return PageLayout {
                width,
                height,
                image: [
                    image_width,
                    image_height,
                    (width - image_width) / 2.0,
                    (height - image_height) / 2.0,
                ],
            };
        }
        ImagePageSize::A4 => pdf_document::PageSize::A4,
        ImagePageSize::Letter => pdf_document::PageSize::Letter,
    };
    let (short, long) = paper.dimensions_pt();
    let (width, height) = if wide > high {
        (long, short)
    } else {
        (short, long)
    };
    let margin = match options.margin {
        ImageMargin::None => 0.0,
        ImageMargin::Small => SMALL_MARGIN_PT,
    };
    let scale = ((width - 2.0 * margin) / wide).min((height - 2.0 * margin) / high);
    let (image_width, image_height) = (wide * scale, high * scale);
    PageLayout {
        width,
        height,
        image: [
            image_width,
            image_height,
            (width - image_width) / 2.0,
            (height - image_height) / 2.0,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::codecs::jpeg::JpegEncoder;
    use image::{DynamicImage, ImageEncoder, ImageFormat, RgbImage, RgbaImage};
    use lopdf::content::Content;
    use lopdf::ObjectId;
    use std::io::Cursor;

    fn png(width: u32, height: u32, alpha: bool) -> Vec<u8> {
        let dynamic = if alpha {
            DynamicImage::ImageRgba8(RgbaImage::from_pixel(
                width,
                height,
                image::Rgba([9, 8, 7, 6]),
            ))
        } else {
            DynamicImage::ImageRgb8(RgbImage::from_pixel(width, height, image::Rgb([9, 8, 7])))
        };
        let mut buffer = Cursor::new(Vec::new());
        dynamic.write_to(&mut buffer, ImageFormat::Png).unwrap();
        buffer.into_inner()
    }

    fn jpeg(width: u32, height: u32) -> Vec<u8> {
        let pixels = RgbImage::from_pixel(width, height, image::Rgb([200, 100, 50]));
        let mut bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut bytes, 90)
            .write_image(
                pixels.as_raw(),
                width,
                height,
                image::ExtendedColorType::Rgb8,
            )
            .unwrap();
        bytes
    }

    /// An APP1 EXIF segment holding `orientation` and, after the IFD, the
    /// bytes `extra` (a stand-in for a GPS block).
    fn exif_segment(orientation: u8, extra: &[u8]) -> Vec<u8> {
        let tiff: [u8; 26] = [
            b'M',
            b'M',
            0,
            42,
            0,
            0,
            0,
            8, // big-endian TIFF, first IFD at 8
            0,
            1, // one entry
            0x01,
            0x12,
            0,
            3,
            0,
            0,
            0,
            1,
            0,
            orientation,
            0,
            0, // Orientation, SHORT
            0,
            0,
            0,
            0, // no next IFD
        ];
        let mut payload = b"Exif\0\0".to_vec();
        payload.extend_from_slice(&tiff);
        payload.extend_from_slice(extra);
        let length = (payload.len() + 2) as u16;
        let mut segment = vec![0xFF, 0xE1];
        segment.extend_from_slice(&length.to_be_bytes());
        segment.extend_from_slice(&payload);
        segment
    }

    /// `segment` inserted right after the start-of-image marker of `plain`.
    fn with_segment(plain: &[u8], segment: &[u8]) -> Vec<u8> {
        let mut bytes = plain[..2].to_vec();
        bytes.extend_from_slice(segment);
        bytes.extend_from_slice(&plain[2..]);
        bytes
    }

    /// `jpeg` whose EXIF says how to turn or flip it to view (1 to 8).
    fn jpeg_oriented(width: u32, height: u32, orientation: u8) -> Vec<u8> {
        with_segment(&jpeg(width, height), &exif_segment(orientation, &[]))
    }

    fn gray_jpeg(width: u32, height: u32) -> Vec<u8> {
        let pixels = image::GrayImage::from_pixel(width, height, image::Luma([90]));
        let mut bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut bytes, 90)
            .write_image(pixels.as_raw(), width, height, image::ExtendedColorType::L8)
            .unwrap();
        bytes
    }

    /// A PNG whose header declares `width` × `height` RGB pixels and whose
    /// data is a stub: enough for a header read, never decodable.
    fn png_header_only(width: u32, height: u32) -> Vec<u8> {
        png_header_only_of_depth(width, height, 8)
    }

    fn png_header_only_of_depth(width: u32, height: u32, depth: u8) -> Vec<u8> {
        let mut ihdr = b"IHDR".to_vec();
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[depth, 2, 0, 0, 0]);
        let mut crc = flate2::Crc::new();
        crc.update(&ihdr);
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(&ihdr);
        bytes.extend_from_slice(&crc.sum().to_be_bytes());
        let mut idat = flate2::Crc::new();
        idat.update(b"IDAT");
        bytes.extend_from_slice(&[0, 0, 0, 0, b'I', b'D', b'A', b'T']);
        bytes.extend_from_slice(&idat.sum().to_be_bytes());
        bytes.extend_from_slice(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]);
        bytes
    }

    /// A 24 × 16 progressive JPEG (PIL, `progressive=True`,
    /// `restart_marker_blocks=2`): ten scans, restart markers and a stuffed
    /// `FF 00` in its entropy-coded data.
    fn progressive_jpeg() -> Vec<u8> {
        base64(concat!(
            "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAMCAgMCAgMDAwMEAwMEBQgFBQQEBQoHBwYIDAoMDAsKCwsN",
            "DhIQDQ4RDgsLEBYQERMUFRUVDA8XGBYUGBIUFRT/2wBDAQMEBAUEBQkFBQkUDQsNFBQUFBQUFBQUFBQU",
            "FBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBT/wgARCAAQABgDASIAAhEBAxEB/8QA",
            "GAAAAgMAAAAAAAAAAAAAAAAAAAQCAwX/xAAWAQEBAQAAAAAAAAAAAAAAAAACBAX/3QAEAAL/2gAMAwEA",
            "AhADEAAAAUHXshuZWZ13/8QAGhABAAIDAQAAAAAAAAAAAAAAAgMEABIUEf/aAAgBAQABBQL0tbZ//9CE",
            "q3Aj1v8A/9G1vJhsdkn/xAAfEQABAwMFAAAAAAAAAAAAAAABAhFRAANhITGSodH/2gAIAQMBAT8Bsah0",
            "bp69nDGrKVlSiH5NiRFf/8QAHxEAAgICAQUAAAAAAAAAAAAAAQIhMRFxBANRkeHw/9oACAECAQE/AXw5",
            "Qmo7zdR7XVc7qcgspDppxjE6H3gf/8QALBAAAgECAwQKAwAAAAAAAAAAAQIDESEAEmETIjFRBBQjMkFC",
            "UoGRoaKx8P/aAAgBAQAGPwJerQ5rHMzRA71Q9TlsVp+zphhASsxDpEqrTOC1PKeBofjlTH//0Idr2W0F",
            "aXjqKWINbd4DhpphlVo2dshLzrut96XGvjj/0ZJG6Q7GSJiio/NaMWAvbd/q0gnglTKTeSb1KwPH2/Ia",
            "4//EABsQAQEAAwEBAQAAAAAAAAAAAAERACExQVFh/9oACAEBAAE/IXYQ1pFAQZHT9DEAwkUHAeRd03rB",
            "X//QXppLoqAVSH21AGHNgPajJ4ZBRCh5c//RQ3sI9fBjmU+TJnl3wURVNUQoTomP/9oADAMBAAIAAwAA",
            "ABB3D//EABkRAQEBAQEBAAAAAAAAAAAAAAERITEAQf/aAAgBAwEBPxDTEQ5FxCw6WxBoKQ9piZ8CFHUX",
            "RXWDxL//xAAZEQEBAAMBAAAAAAAAAAAAAAABEQAhMWH/2gAIAQIBAT8QbAQAt8LQK2wpKqKuGDlFULZz",
            "0t6EhMP/xAAYEAEBAQEBAAAAAAAAAAAAAAABESEAQf/aAAgBAQABPxBjPGGtpKSSLKUHuZvkLfkUgMB3",
            "/9CIWgxWTELTHJLLZD1lUbJexOnX/9EE9fKFKaN2Gq5uPUZG2tsEyzFJH//Z",
        ))
    }

    /// A 40 × 20 CMYK JPEG (PIL) with an Adobe APP14 segment.
    fn cmyk_jpeg() -> Vec<u8> {
        base64(concat!(
            "/9j/7gAOQWRvYmUAZAAAAAAA/9sAQwADAgIDAgIDAwMDBAMDBAUIBQUEBAUKBwcGCAwKDAwLCgsLDQ4S",
            "EA0OEQ4LCxAWEBETFBUVFQwPFxgWFBgSFBUU/8AAFAgAFAAoBEMRAE0RAFkRAEsRAP/EAB8AAAEFAQEB",
            "AQEBAAAAAAAAAAABAgMEBQYHCAkKC//EALUQAAIBAwMCBAMFBQQEAAABfQECAwAEEQUSITFBBhNRYQci",
            "cRQygZGhCCNCscEVUtHwJDNicoIJChYXGBkaJSYnKCkqNDU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVm",
            "Z2hpanN0dXZ3eHl6g4SFhoeIiYqSk5SVlpeYmZqio6Slpqeoqaqys7S1tre4ubrCw8TFxsfIycrS09TV",
            "1tfY2drh4uPk5ebn6Onq8fLz9PX29/j5+v/aAA4EQwBNAFkASwAAPwD9U6+PK+PK/VOiiiiiiiiiiiii",
            "iiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiv/9k=",
        ))
    }

    fn base64(text: &str) -> Vec<u8> {
        let value = |c: u8| match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        let digits: Vec<u8> = text.bytes().filter(|c| *c != b'=').map(value).collect();
        digits
            .chunks(4)
            .flat_map(|group| {
                let n = group
                    .iter()
                    .enumerate()
                    .fold(0u32, |n, (i, d)| n | u32::from(*d) << (18 - 6 * i));
                let bytes = n.to_be_bytes();
                bytes[1..group.len()].to_vec()
            })
            .collect()
    }

    /// An APP2 segment carrying `payload`.
    fn app2(payload: &[u8]) -> Vec<u8> {
        let mut segment = vec![0xFF, 0xE2];
        segment.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
        segment.extend_from_slice(payload);
        segment
    }

    fn build(images: &[Vec<u8>], options: ImagesToPdfOptions) -> Document {
        let slices: Vec<&[u8]> = images.iter().map(Vec::as_slice).collect();
        let bytes = images_to_pdf(&slices, options).expect("a PDF");
        Document::load_mem(&bytes).expect("the PDF reopens")
    }

    fn options(page_size: ImagePageSize, margin: ImageMargin) -> ImagesToPdfOptions {
        ImagesToPdfOptions { page_size, margin }
    }

    fn pages(document: &Document) -> Vec<ObjectId> {
        document.get_pages().into_values().collect()
    }

    fn media_box(document: &Document, page: ObjectId) -> [f64; 4] {
        let values = document
            .get_dictionary(page)
            .unwrap()
            .get(b"MediaBox")
            .unwrap()
            .as_array()
            .unwrap();
        let mut out = [0.0; 4];
        for (slot, value) in out.iter_mut().zip(values) {
            *slot = value.as_float().map(f64::from).unwrap();
        }
        out
    }

    /// The `cm` the page paints its one image under: `[a b c d e f]`.
    fn placement(document: &Document, page: ObjectId) -> [f64; 6] {
        let content = Content::decode(&document.get_page_content(page)).unwrap();
        let cm = content
            .operations
            .iter()
            .find(|operation| operation.operator == "cm")
            .expect("a cm");
        let mut out = [0.0; 6];
        for (slot, value) in out.iter_mut().zip(&cm.operands) {
            *slot = value.as_float().map(f64::from).unwrap();
        }
        assert!(content
            .operations
            .iter()
            .any(|operation| operation.operator == "Do"));
        out
    }

    /// The one image XObject the page's resources hold.
    fn image_of(document: &Document, page: ObjectId) -> Stream {
        let resources = document.get_page_resources(page).unwrap();
        let resources = resources.0.expect("inline resources").clone();
        let xobjects = resources.get(b"XObject").unwrap().as_dict().unwrap();
        let (_, reference) = xobjects.iter().next().expect("one image");
        document
            .get_object(reference.as_reference().unwrap())
            .unwrap()
            .as_stream()
            .unwrap()
            .clone()
    }

    fn close(actual: [f64; 6], expected: [f64; 6]) {
        for (a, e) in actual.iter().zip(expected) {
            assert!((a - e).abs() < 0.01, "{actual:?} != {expected:?}");
        }
    }

    #[test]
    fn no_images_make_no_pdf() {
        assert_eq!(
            images_to_pdf(&[], ImagesToPdfOptions::default()),
            Err(ImagesToPdfError::NoImages)
        );
    }

    #[test]
    fn each_image_becomes_a_page_of_its_own_size_in_the_order_given() {
        let document = build(
            &[png(40, 20, false), jpeg(16, 32), png(10, 10, true)],
            ImagesToPdfOptions::default(),
        );
        let pages = pages(&document);
        assert_eq!(pages.len(), 3);
        assert_eq!(media_box(&document, pages[0]), [0.0, 0.0, 40.0, 20.0]);
        assert_eq!(media_box(&document, pages[1]), [0.0, 0.0, 16.0, 32.0]);
        assert_eq!(media_box(&document, pages[2]), [0.0, 0.0, 10.0, 10.0]);
        close(
            placement(&document, pages[0]),
            [40.0, 0.0, 0.0, 20.0, 0.0, 0.0],
        );
        close(
            placement(&document, pages[1]),
            [16.0, 0.0, 0.0, 32.0, 0.0, 0.0],
        );
    }

    #[test]
    fn a_fit_to_image_page_ignores_the_margin() {
        let document = build(
            &[png(40, 20, false)],
            options(ImagePageSize::FitToImage, ImageMargin::Small),
        );
        let page = pages(&document)[0];
        assert_eq!(media_box(&document, page), [0.0, 0.0, 40.0, 20.0]);
        close(placement(&document, page), [40.0, 0.0, 0.0, 20.0, 0.0, 0.0]);
    }

    #[test]
    fn a_fit_to_image_page_is_no_longer_than_an_a4_page() {
        // A phone photo at one pixel a point would be over a metre tall.
        let photo = layout(3000, 4000, ImagesToPdfOptions::default());
        assert!((photo.height - 842.0).abs() < 0.01, "{}", photo.height);
        assert!((photo.width - 631.5).abs() < 0.01, "{}", photo.width);
        assert_eq!(photo.image, [photo.width, photo.height, 0.0, 0.0]);
        let wide = layout(4000, 3000, ImagesToPdfOptions::default());
        assert!((wide.width - 842.0).abs() < 0.01, "{}", wide.width);
        assert!((wide.height - 631.5).abs() < 0.01, "{}", wide.height);
    }

    #[test]
    fn the_fit_to_image_cap_is_the_a4_long_side() {
        let (_, long) = pdf_document::PageSize::A4.dimensions_pt();
        assert_eq!(MAX_FIT_PAGE_SIDE_PT, long);
    }

    #[test]
    fn a_large_image_keeps_every_pixel_on_its_capped_page() {
        let document = build(&[png(1000, 500, false)], ImagesToPdfOptions::default());
        let page = pages(&document)[0];
        assert_eq!(media_box(&document, page), [0.0, 0.0, 842.0, 421.0]);
        close(
            placement(&document, page),
            [842.0, 0.0, 0.0, 421.0, 0.0, 0.0],
        );
        let image = image_of(&document, page);
        assert_eq!(image.dict.get(b"Width").unwrap().as_i64().unwrap(), 1000);
        assert_eq!(image.dict.get(b"Height").unwrap().as_i64().unwrap(), 500);
    }

    #[test]
    fn an_image_no_longer_than_a4_keeps_one_pixel_a_point() {
        let page = layout(842, 100, ImagesToPdfOptions::default());
        assert_eq!((page.width, page.height), (842.0, 100.0));
    }

    #[test]
    fn a_thin_capped_page_still_grows_to_the_smallest_page() {
        let document = build(&[png(16_000, 2, false)], ImagesToPdfOptions::default());
        let page = pages(&document)[0];
        let [_, _, width, height] = media_box(&document, page);
        assert!((width - MAX_FIT_PAGE_SIDE_PT).abs() < 0.01, "{width}");
        // 0.1 pt of image, on a page no shorter than the smallest allowed.
        assert!((height - MIN_PAGE_SIDE_PT).abs() < 0.01, "{height}");
        let image_height = 2.0 * MAX_FIT_PAGE_SIDE_PT / 16_000.0;
        close(
            placement(&document, page),
            [
                MAX_FIT_PAGE_SIDE_PT,
                0.0,
                0.0,
                image_height,
                0.0,
                (MIN_PAGE_SIDE_PT - image_height) / 2.0,
            ],
        );
    }

    #[test]
    fn a_tiny_image_is_centred_on_the_smallest_page() {
        let document = build(&[png(1, 1, false)], ImagesToPdfOptions::default());
        let page = pages(&document)[0];
        assert_eq!(media_box(&document, page), [0.0, 0.0, 3.0, 3.0]);
        close(placement(&document, page), [1.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
    }

    #[test]
    fn a_tall_image_on_a4_fills_a_portrait_page_centred() {
        let document = build(
            &[png(100, 200, false)],
            options(ImagePageSize::A4, ImageMargin::None),
        );
        let page = pages(&document)[0];
        assert_eq!(media_box(&document, page), [0.0, 0.0, 595.0, 842.0]);
        // Height-bound: 842 tall, 421 wide, centred across 595.
        close(
            placement(&document, page),
            [421.0, 0.0, 0.0, 842.0, (595.0 - 421.0) / 2.0, 0.0],
        );
    }

    #[test]
    fn a_wide_image_on_letter_turns_the_page_to_landscape() {
        let document = build(
            &[png(300, 100, false)],
            options(ImagePageSize::Letter, ImageMargin::None),
        );
        let page = pages(&document)[0];
        assert_eq!(media_box(&document, page), [0.0, 0.0, 792.0, 612.0]);
        // Width-bound: 792 wide, 264 tall, centred down 612.
        close(
            placement(&document, page),
            [792.0, 0.0, 0.0, 264.0, 0.0, (612.0 - 264.0) / 2.0],
        );
    }

    #[test]
    fn a_small_image_is_scaled_up_inside_the_small_margin() {
        let document = build(
            &[png(10, 10, false)],
            options(ImagePageSize::A4, ImageMargin::Small),
        );
        let page = pages(&document)[0];
        assert_eq!(media_box(&document, page), [0.0, 0.0, 595.0, 842.0]);
        let side = 595.0 - 2.0 * SMALL_MARGIN_PT;
        close(
            placement(&document, page),
            [side, 0.0, 0.0, side, SMALL_MARGIN_PT, (842.0 - side) / 2.0],
        );
    }

    #[test]
    fn a_jpeg_is_embedded_as_it_is() {
        let original = jpeg(16, 32);
        let document = build(
            std::slice::from_ref(&original),
            ImagesToPdfOptions::default(),
        );
        let image = image_of(&document, pages(&document)[0]);
        assert_eq!(
            image.dict.get(b"Filter").unwrap().as_name().unwrap(),
            b"DCTDecode"
        );
        assert_eq!(
            image.dict.get(b"ColorSpace").unwrap().as_name().unwrap(),
            b"DeviceRGB"
        );
        assert_eq!(image.content, original);
    }

    #[test]
    fn a_jpeg_of_every_orientation_stays_as_it_is_and_is_turned_by_the_page() {
        // A 40 × 20 JPEG: its upright size swaps for orientations 5 to 8.
        let expected: [(u8, [f64; 2], [f64; 6]); 8] = [
            (1, [40.0, 20.0], [40.0, 0.0, 0.0, 20.0, 0.0, 0.0]),
            (2, [40.0, 20.0], [-40.0, 0.0, 0.0, 20.0, 40.0, 0.0]),
            (3, [40.0, 20.0], [-40.0, 0.0, 0.0, -20.0, 40.0, 20.0]),
            (4, [40.0, 20.0], [40.0, 0.0, 0.0, -20.0, 0.0, 20.0]),
            (5, [20.0, 40.0], [0.0, -40.0, -20.0, 0.0, 20.0, 40.0]),
            (6, [20.0, 40.0], [0.0, -40.0, 20.0, 0.0, 0.0, 40.0]),
            (7, [20.0, 40.0], [0.0, 40.0, 20.0, 0.0, 0.0, 0.0]),
            (8, [20.0, 40.0], [0.0, 40.0, -20.0, 0.0, 20.0, 0.0]),
        ];
        for (orientation, [width, height], matrix) in expected {
            let document = build(
                &[jpeg_oriented(40, 20, orientation)],
                ImagesToPdfOptions::default(),
            );
            let page = pages(&document)[0];
            assert_eq!(
                media_box(&document, page),
                [0.0, 0.0, width, height],
                "orientation {orientation}"
            );
            close(placement(&document, page), matrix);
            let image = image_of(&document, page);
            assert_eq!(
                image.dict.get(b"Filter").unwrap().as_name().unwrap(),
                b"DCTDecode",
                "orientation {orientation}"
            );
            assert_eq!(image.dict.get(b"Width").unwrap().as_i64().unwrap(), 40);
            assert_eq!(image.dict.get(b"Height").unwrap().as_i64().unwrap(), 20);
        }
    }

    #[test]
    fn a_turned_jpeg_on_a4_is_fitted_by_its_upright_size() {
        // Turned upright it is 20 × 40: a portrait page, height-bound.
        let document = build(
            &[jpeg_oriented(40, 20, 6)],
            options(ImagePageSize::A4, ImageMargin::None),
        );
        let page = pages(&document)[0];
        assert_eq!(media_box(&document, page), [0.0, 0.0, 595.0, 842.0]);
        let (w, h) = (421.0, 842.0);
        let x = (595.0 - w) / 2.0;
        close(placement(&document, page), [0.0, -h, w, 0.0, x, h]);
    }

    #[test]
    fn a_jpeg_loses_its_exif_and_comments_and_keeps_jfif() {
        let plain = jpeg(16, 16);
        let mut comment = vec![0xFF, 0xFE, 0, 9];
        comment.extend_from_slice(b"secret!");
        let tagged = with_segment(
            &with_segment(&plain, &exif_segment(1, b"GPSLatitude 40.4168N")),
            &comment,
        );
        let document = build(&[tagged], ImagesToPdfOptions::default());
        let image = image_of(&document, pages(&document)[0]);
        let haystack = String::from_utf8_lossy(&image.content).into_owned();
        assert!(!haystack.contains("GPSLatitude"));
        assert!(!haystack.contains("Exif"));
        assert!(!haystack.contains("secret!"));
        assert!(haystack.contains("JFIF"));
        assert_eq!(image.content, plain);
        crate::decode::decode_image(&image.content).expect("still a JPEG");
    }

    #[test]
    fn data_after_the_end_of_a_jpeg_is_not_embedded() {
        // A phone JPEG can carry more after its end-of-image marker: MPF
        // secondary images (gain or depth maps, with their own EXIF and GPS)
        // or a motion photo's video.
        let plain = jpeg(16, 16);
        let mut tailed = plain.clone();
        tailed.extend_from_slice(&[0xFF, 0xD8]);
        tailed.extend_from_slice(&exif_segment(1, b"GPSLatitude 40.4168N"));
        tailed.extend_from_slice(b"ftypmp42 motion photo video");
        let document = build(&[tailed], ImagesToPdfOptions::default());
        let image = image_of(&document, pages(&document)[0]);
        assert_eq!(image.content, plain);
        crate::decode::decode_image(&image.content).expect("still a JPEG");
    }

    #[test]
    fn a_progressive_jpeg_with_restarts_goes_in_whole() {
        let original = progressive_jpeg();
        let tailed = [original.as_slice(), b"trailing junk"].concat();
        let document = build(&[tailed], ImagesToPdfOptions::default());
        let image = image_of(&document, pages(&document)[0]);
        assert_eq!(
            image.dict.get(b"Filter").unwrap().as_name().unwrap(),
            b"DCTDecode"
        );
        assert_eq!(image.content, original);
        crate::decode::decode_image(&image.content).expect("still a JPEG");
    }

    #[test]
    fn an_icc_profile_is_kept_and_a_multi_picture_index_dropped() {
        let plain = jpeg(16, 16);
        let icc = app2(b"ICC_PROFILE\0\x01\x01not a real profile");
        let mpf = app2(b"MPF\0MM\0\x2a\0\0\0\x08");
        let tagged = with_segment(&with_segment(&plain, &mpf), &icc);
        let document = build(&[tagged], ImagesToPdfOptions::default());
        let image = image_of(&document, pages(&document)[0]);
        assert_eq!(image.content, with_segment(&plain, &icc));
    }

    #[test]
    fn a_turned_jpeg_that_is_re_encoded_is_turned_in_its_pixels_not_its_matrix() {
        // CMYK cannot go in as it is: decoded, turned upright, re-encoded.
        let turned = with_segment(&cmyk_jpeg(), &exif_segment(6, &[]));
        let document = build(&[turned], ImagesToPdfOptions::default());
        let page = pages(&document)[0];
        assert_eq!(media_box(&document, page), [0.0, 0.0, 20.0, 40.0]);
        close(placement(&document, page), [20.0, 0.0, 0.0, 40.0, 0.0, 0.0]);
        let image = image_of(&document, page);
        assert_eq!(image.dict.get(b"Width").unwrap().as_i64().unwrap(), 20);
        assert_eq!(image.dict.get(b"Height").unwrap().as_i64().unwrap(), 40);
        assert_eq!(
            image.dict.get(b"Filter").unwrap().as_name().unwrap(),
            b"FlateDecode"
        );
    }

    #[test]
    fn more_input_than_the_input_budget_is_refused_before_decoding() {
        // One 1 MiB JPEG (padding after its end) lent out many times.
        let mut padded = jpeg(8, 8);
        padded.resize(1024 * 1024, 0);
        let at_budget: Vec<&[u8]> = vec![&padded; 384];
        assert!(images_to_pdf(&at_budget, ImagesToPdfOptions::default()).is_ok());
        let past: Vec<&[u8]> = vec![&padded; 385];
        assert_eq!(
            images_to_pdf(&past, ImagesToPdfOptions::default()),
            Err(ImagesToPdfError::TooLarge {
                needed_bytes: 385 * 1024 * 1024,
                budget_bytes: INPUT_BUDGET_BYTES,
            })
        );
    }

    #[test]
    fn a_sixteen_bit_png_counts_two_bytes_a_channel() {
        // 4096 × 4096 16-bit RGB is 96 MiB decoded: five fit, six do not.
        let deep = png_header_only_of_depth(4096, 4096, 16);
        let six: Vec<&[u8]> = vec![&deep; 6];
        assert_eq!(
            images_to_pdf(&six, ImagesToPdfOptions::default()),
            Err(ImagesToPdfError::TooLarge {
                needed_bytes: 6 * 4096 * 4096 * 6,
                budget_bytes: REENCODE_BUDGET_BYTES,
            })
        );
    }

    #[test]
    fn a_grayscale_jpeg_is_embedded_as_gray() {
        let document = build(&[gray_jpeg(8, 8)], ImagesToPdfOptions::default());
        let image = image_of(&document, pages(&document)[0]);
        assert_eq!(
            image.dict.get(b"ColorSpace").unwrap().as_name().unwrap(),
            b"DeviceGray"
        );
    }

    #[test]
    fn only_baseline_and_progressive_jpegs_go_in_as_they_are() {
        let baseline = jpeg(8, 8);
        assert_eq!(jpeg_color_space(&baseline), Some("DeviceRGB"));
        let at = baseline
            .windows(2)
            .position(|pair| pair == [0xFF, 0xC0])
            .expect("a SOF0");
        for (marker, passes) in [
            (0xC1, true),
            (0xC2, true),
            (0xC3, false),
            (0xC5, false),
            (0xC9, false),
        ] {
            let mut other = baseline.clone();
            other[at + 1] = marker;
            assert_eq!(
                jpeg_color_space(&other).is_some(),
                passes,
                "SOF {marker:#x}"
            );
        }
    }

    #[test]
    fn images_needing_more_memory_than_the_budget_are_refused_before_decoding() {
        // 5792 × 5792 RGB is ~96 MiB decoded: five fit in 512 MiB, six do not.
        let big = png_header_only(5792, 5792);
        let five: Vec<&[u8]> = vec![&big; 5];
        let refusal = images_to_pdf(&five, ImagesToPdfOptions::default()).unwrap_err();
        assert!(
            matches!(refusal, ImagesToPdfError::UnreadableImage { index: 0, .. }),
            "{refusal:?}"
        );
        let six: Vec<&[u8]> = vec![&big; 6];
        let refusal = images_to_pdf(&six, ImagesToPdfOptions::default()).unwrap_err();
        assert!(
            matches!(
                refusal,
                ImagesToPdfError::TooLarge { needed_bytes, budget_bytes }
                    if needed_bytes == 6 * 5792 * 5792 * 3 && budget_bytes == REENCODE_BUDGET_BYTES
            ),
            "{refusal:?}"
        );
        assert!(refusal.to_string().contains("fewer images"));
    }

    #[test]
    fn a_png_is_compressed_and_keeps_its_alpha_as_a_soft_mask() {
        let document = build(&[png(10, 10, true)], ImagesToPdfOptions::default());
        let image = image_of(&document, pages(&document)[0]);
        assert_eq!(
            image.dict.get(b"Filter").unwrap().as_name().unwrap(),
            b"FlateDecode"
        );
        assert!(image.dict.get(b"SMask").unwrap().as_reference().is_ok());
    }

    #[test]
    fn an_unreadable_image_refuses_the_whole_pdf_naming_its_position() {
        let images: [&[u8]; 3] = [&png(4, 4, false), b"not an image", &png(4, 4, false)];
        let refusal = images_to_pdf(&images, ImagesToPdfOptions::default()).unwrap_err();
        assert!(
            matches!(&refusal, ImagesToPdfError::UnreadableImage { index: 1, .. }),
            "{refusal:?}"
        );
        assert!(refusal.to_string().starts_with("image 2 cannot be read"));
    }

    #[test]
    fn a_truncated_jpeg_is_refused_rather_than_embedded() {
        let whole = jpeg(64, 64);
        let truncated = &whole[..whole.len() / 2];
        let refusal = images_to_pdf(&[truncated], ImagesToPdfOptions::default()).unwrap_err();
        assert!(
            matches!(refusal, ImagesToPdfError::UnreadableImage { index: 0, .. }),
            "{refusal:?}"
        );
    }
}

//! Cropping an image without taking anything out of the file (#963).
//!
//! What is hidden is clipped away, in marked content of this crate's own:
//!
//! ```text
//! /VCrop BMC q x y w h re W n /Im0 Do Q EMC
//! ```
//!
//! It stands where the `Do` stood and the rectangle is in the unit square an
//! image is painted into, so whatever matrix is around it, now or after an
//! edit, takes the crop along with the picture. The samples are not touched:
//! another crop, or none, shows them again. Cropping is not redaction.
//!
//! ## Found again by its tag and its shape
//!
//! Only these eight operators, with that tag, are read as a crop of ours
//! ([`unit_around`]). A clip another program put around an image is part of
//! the page like any other operator: it is never changed, and a crop of ours
//! goes inside it. So is one that has the tag and not the shape, which
//! somebody edited since.
//!
//! The operators are then the image's as much as its `Do` is
//! (`LocatedImage::operation_span`), and its box is what is left to see. That
//! is what makes every other edit carry the crop.

use lopdf::{Document, ObjectId};
use pdf_document::{ImageCrop, ImageItem, ImageSource, Rect};

use crate::edit::{
    format_decimals, own_scope, resolve_image, scope_stream, splice, CORRECTION_DECIMALS,
};
use crate::error::EditError;
use crate::image_turn::ImageTurn;
use crate::parse::matrix::Matrix;
use crate::parse::{read_located_content, LocatedImage, Operand, SpannedOperation};

#[cfg(test)]
#[path = "image_crop_tests.rs"]
mod tests;

const TAG: &str = "VCrop";

/// The operators of a crop before what paints the image, and after it.
const BEFORE: [&str; 5] = ["BMC", "q", "re", "W", "n"];
const AFTER: [&str; 2] = ["Q", "EMC"];

/// Why an image cannot be cropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CropRefusal {
    /// It is written in the page's own operators and not as an object.
    Inline,
    /// It is painted inside a form xobject, whose stream other places of the
    /// document may paint too.
    InForm,
    /// A side hides less than nothing, or too little would be left to see
    /// ([`ImageCrop::is_valid`]).
    OutOfRange,
    /// The matrix it is painted with flattens it.
    Collapses,
    /// Its place on the page cannot be told, so neither can what is left.
    Unmeasured,
}

impl std::fmt::Display for CropRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Inline => "it is stored inline in the page's content",
            Self::InForm => "it is painted inside a form xobject",
            Self::OutOfRange => "at least one hundredth of it has to stay in sight",
            Self::Collapses => "it is painted with a matrix that flattens it",
            Self::Unmeasured => "the place it takes on the page cannot be told",
        })
    }
}

/// A crop found around what paints an image.
pub(crate) struct Unit {
    /// Its first and last operation.
    pub(crate) first: usize,
    pub(crate) last: usize,
    pub(crate) crop: ImageCrop,
}

/// The crop this crate wrote around `operations[paint]`, if there is one.
///
/// Only around a `Do`: what is written in the page is never cropped.
pub(crate) fn unit_around(operations: &[SpannedOperation], paint: usize) -> Option<Unit> {
    let paints = operations.get(paint)?.operator == "Do";
    paints.then(|| shape_around(operations, paint)).flatten()
}

/// What paints the object `name` where the page paints `inline`, a picture
/// written in it. Inside a clip that has the tag and the operators of a crop
/// of ours, a `Do` in its place would make it one, and what somebody else
/// hides would be shown by a reset: there it goes in a `q … Q` of its own.
pub(crate) fn in_place_of_inline(
    stream: &[u8],
    inline: &std::ops::Range<usize>,
    name: &str,
) -> Result<String, EditError> {
    let operations = crate::parse::tokenize(stream)?;
    let at = operations.iter().position(|one| one.span == *inline);
    let is_ours_to_be = at.is_some_and(|at| shape_around(&operations, at).is_some());
    Ok(if is_ours_to_be {
        format!("q /{name} Do Q")
    } else {
        format!("/{name} Do")
    })
}

fn shape_around(operations: &[SpannedOperation], paint: usize) -> Option<Unit> {
    let first = paint.checked_sub(BEFORE.len())?;
    let last = paint + AFTER.len();
    let (before, after) = (
        operations.get(first..paint)?,
        operations.get(paint + 1..=last)?,
    );
    let is = |operation: &SpannedOperation, operator: &&str| operation.operator == *operator;
    let ours = before.iter().zip(&BEFORE).all(|(op, name)| is(op, name))
        && after.iter().zip(&AFTER).all(|(op, name)| is(op, name))
        && before[0].operands == [Operand::Name(TAG.to_string())];
    if !ours {
        return None;
    }
    let numbers: Vec<f64> = (before[2].operands.iter())
        .map(Operand::as_f64)
        .collect::<Option<_>>()?;
    let [x, y, width, height] = numbers[..] else {
        return None;
    };
    let crop = to_written(ImageCrop {
        left: x,
        top: 1.0 - y - height,
        right: 1.0 - x - width,
        bottom: y,
    });
    let sides = [crop.left, crop.top, crop.right, crop.bottom];
    let inside = sides.iter().all(|side| *side >= 0.0) && width > 0.0 && height > 0.0;
    inside.then_some(Unit { first, last, crop })
}

/// `crop` to the decimals it is written with. What a sum such as `1 - x - w`
/// leaves of a side that hides nothing is then nothing.
pub(crate) fn to_written(crop: ImageCrop) -> ImageCrop {
    let scale = 10f64.powi(CORRECTION_DECIMALS as i32);
    // Adding it leaves no minus on a zero.
    let to = |side: f64| (side * scale).round() / scale + 0.0;
    ImageCrop {
        left: to(crop.left),
        top: to(crop.top),
        right: to(crop.right),
        bottom: to(crop.bottom),
    }
}

/// `paint`, the operator that paints an image, with what `crop`, as it is
/// [`to_written`], says hidden.
fn cropped(paint: &[u8], crop: ImageCrop) -> Vec<u8> {
    let Rect {
        x,
        y,
        width,
        height,
    } = crop.visible();
    let numbers = [x, y, width, height].map(|value| format_decimals(value, CORRECTION_DECIMALS));
    let mut out = format!("/{TAG} BMC q {} re W n ", numbers.join(" ")).into_bytes();
    out.extend_from_slice(paint);
    out.extend_from_slice(b" Q EMC");
    out
}

/// The box an image painted under `placed` is seen in.
pub(crate) fn shown_box(placed: Matrix, crop: ImageCrop) -> Rect {
    let Rect {
        x,
        y,
        width,
        height,
    } = crop.visible();
    placed.bounding_box(x, y, width, height)
}

/// Why `image` cannot be cropped at all, however little.
pub(crate) fn refusal(image: &LocatedImage) -> Option<CropRefusal> {
    if !image.form_path.is_empty() {
        Some(CropRefusal::InForm)
    } else if image.item.source == ImageSource::Inline {
        Some(CropRefusal::Inline)
    } else if image.ctm_at_paint.invert().is_none() {
        Some(CropRefusal::Collapses)
    } else {
        None
    }
}

/// Hides what `crop` says of `item`, a crop of the whole picture: one put on
/// it before is gone. [`ImageCrop::NONE`] leaves the image without any.
pub fn crop_image(
    document: &mut Document,
    page_object: ObjectId,
    item: &ImageItem,
    crop: ImageCrop,
) -> Result<(), EditError> {
    let located = read_located_content(document, page_object)?;
    let target = resolve_image(&located, item)?;
    let refused = refusal(target).or((!crop.is_valid()).then_some(CropRefusal::OutOfRange));
    if let Some(refused) = refused {
        return Err(EditError::NotCroppable(refused));
    }
    let (index, forms) = (target.stream_index, &target.form_path);
    let stream = scope_stream(document, &located, forms, index)?;
    // As the file wrote it, so the name needs no writing again.
    let paint = &stream.bytes[target.paint_span.clone()];
    let crop = to_written(crop);
    let written = if crop.is_none() {
        paint.to_vec()
    } else {
        cropped(paint, crop)
    };
    let scope = own_scope(document, page_object, forms, index, &stream)?;
    let span = target.operation_span.clone();
    splice(document, scope.stream_object, &stream, span, &written)
}

/// A side of an image as the reader sees it on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeenSide {
    Left,
    Top,
    Right,
    Bottom,
}

impl SeenSide {
    pub const ALL: [Self; 4] = [Self::Left, Self::Top, Self::Right, Self::Bottom];
}

/// How the whole of an image lies on its page, and how much of it is hidden.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageFrame {
    placed: Matrix,
    crop: ImageCrop,
    refusal: Option<CropRefusal>,
}

impl ImageFrame {
    pub(crate) fn new(placed: Matrix, crop: ImageCrop, refusal: Option<CropRefusal>) -> Self {
        Self {
            placed,
            crop,
            refusal,
        }
    }

    /// What of the picture is hidden.
    pub fn crop(self) -> ImageCrop {
        self.crop
    }

    /// Why it cannot be cropped, if it cannot.
    pub fn refusal(self) -> Option<CropRefusal> {
        self.refusal
    }

    /// The way the whole picture is painted.
    pub fn turn(self) -> ImageTurn {
        ImageTurn::of(self.placed)
    }

    /// How much is hidden on `side`, in points along the picture's own edge,
    /// on a page turned clockwise by `page` degrees.
    pub fn hidden(self, side: SeenSide, page: f64) -> f64 {
        let own = self.own_side(side, page);
        own.of(self.crop) * self.length(own)
    }

    /// The crop that hides `points` on `side` and on the others what is
    /// hidden there now. It may be one an image cannot have
    /// ([`ImageCrop::is_valid`]).
    pub fn hiding(self, side: SeenSide, page: f64, points: f64) -> ImageCrop {
        let own = self.own_side(side, page);
        let mut crop = self.crop;
        *own.of_mut(&mut crop) = points / self.length(own);
        crop
    }

    /// [`Self::hiding`] for the four sides at once, in [`SeenSide::ALL`]'s
    /// order: nothing is left of what was hidden.
    pub fn hiding_all(self, page: f64, points: [f64; 4]) -> ImageCrop {
        let sides = SeenSide::ALL.into_iter().zip(points);
        let hide = |frame: Self, (side, points)| Self {
            crop: frame.hiding(side, page, points),
            ..frame
        };
        sides.fold(self, hide).crop
    }

    /// The corners of the whole picture, what is hidden of it included, in
    /// the page's own space: the one seen at the top left, on a page turned
    /// clockwise by `page` degrees, and from it on clockwise. A crop's
    /// lengths run between them.
    pub fn corners(self, page: f64) -> [(f64, f64); 4] {
        use SeenSide::{Bottom, Left, Right, Top};
        let corner = |across, down| {
            // One of the two says where on the rows, the other on which.
            let (mut x, mut y) = (0.0, 0.0);
            for side in [across, down] {
                match self.own_side(side, page) {
                    OwnSide::Left => x = 0.0,
                    OwnSide::Right => x = 1.0,
                    OwnSide::Bottom => y = 0.0,
                    OwnSide::Top => y = 1.0,
                }
            }
            self.placed.apply(x, y)
        };
        [
            corner(Left, Top),
            corner(Right, Top),
            corner(Right, Bottom),
            corner(Left, Bottom),
        ]
    }

    /// The length of the picture's edge that `side` hides a part of.
    fn length(self, side: OwnSide) -> f64 {
        let Matrix { a, b, c, d, .. } = self.placed;
        match side {
            OwnSide::Left | OwnSide::Right => a.hypot(b),
            OwnSide::Top | OwnSide::Bottom => c.hypot(d),
        }
    }

    /// The side of the picture that is seen on `side`: the nearest there is,
    /// at an angle where none is quite there. Four different ones for the
    /// four, whatever the picture is slanted by.
    fn own_side(self, side: SeenSide, page: f64) -> OwnSide {
        let Matrix { a, b, c, d, .. } = self.placed;
        // The way its rows and its columns run, right and down as seen.
        let (sin, cos) = page.to_radians().sin_cos();
        let seen = |x: f64, y: f64| (x * cos + y * sin, x * sin - y * cos);
        let (rows, columns) = (seen(a, b), seen(c, d));
        // Rows run across, or columns do: whichever leaves less leaning. The
        // same for a picture exactly between the two, whatever its last bit.
        let as_drawn = (rows.0 * columns.1).abs();
        let on_its_side = (rows.1 * columns.0).abs();
        let across = matches!(side, SeenSide::Left | SeenSide::Right);
        let (ends, along) = if (on_its_side <= as_drawn * (1.0 + 1e-9)) == across {
            ([OwnSide::Left, OwnSide::Right], rows)
        } else {
            ([OwnSide::Bottom, OwnSide::Top], columns)
        };
        let forwards = if across { along.0 > 0.0 } else { along.1 > 0.0 };
        let far = matches!(side, SeenSide::Right | SeenSide::Bottom);
        ends[usize::from(far == forwards)]
    }
}

/// A side of an image as its samples have it.
#[derive(Clone, Copy)]
enum OwnSide {
    Left,
    Top,
    Right,
    Bottom,
}

impl OwnSide {
    fn of(self, crop: ImageCrop) -> f64 {
        match self {
            Self::Left => crop.left,
            Self::Top => crop.top,
            Self::Right => crop.right,
            Self::Bottom => crop.bottom,
        }
    }

    fn of_mut(self, crop: &mut ImageCrop) -> &mut f64 {
        match self {
            Self::Left => &mut crop.left,
            Self::Top => &mut crop.top,
            Self::Right => &mut crop.right,
            Self::Bottom => &mut crop.bottom,
        }
    }
}

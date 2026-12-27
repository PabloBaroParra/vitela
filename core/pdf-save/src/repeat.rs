//! The same content on many pages at once (#951): which box each page's copy
//! goes to, which pages cannot take one, and the one undo step that writes
//! them all.
//!
//! A copy stands as far from the lower-left corner of its page as the content
//! it was copied from does from its own page's: the corner at the lower left
//! of the page as it is seen, turned and cropped, since pages of one file need
//! not share an origin. Nothing is
//! scaled to fit, so a page where the copy would be cut off is refused, and
//! one refused page refuses them all, before anything is recorded.

use std::collections::HashMap;

use lopdf::ObjectId;
use pdf_document::{Command, ContentClip, Document, PageId, Rect, Rotation};
use pdf_manip::LopdfDocument;

use crate::bridge::{rotation_degrees, ImportedSources};
use crate::error::SaveError;
use crate::origin::{PageBacking, PageBackings};
use crate::record::{append, RecordError};

/// How much further out of its page a copy may reach than the original does
/// out of its own, in points: sizes in files are rounded.
const OVERHANG_TOLERANCE: f64 = 0.5;

/// Why content is not repeated. Each names the first page that cannot take
/// it, in the order the pages were given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatRefusal {
    /// No page is left to repeat on, once the content's own is taken out.
    NoPages,
    /// The copy would reach outside what the page shows.
    OutsidePage(PageId),
    /// The page is shown turned another way than the content's own page.
    Turned(PageId),
    /// A blank page added since the file was written.
    NotSavedYet(PageId),
    /// What the page holds cannot be read, so nothing can be put on it.
    Unreadable(PageId),
}

impl std::fmt::Display for RepeatRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // For a log: a shell words these itself, with the page as it numbers it.
        match self {
            Self::NoPages => f.write_str("there is no page to repeat the content on"),
            Self::OutsidePage(page) => write!(f, "the copy would not fit on page {page:?}"),
            Self::Turned(page) => write!(f, "page {page:?} is turned another way"),
            Self::NotSavedYet(page) => write!(f, "page {page:?} is not saved yet"),
            Self::Unreadable(page) => write!(f, "page {page:?} cannot be read"),
        }
    }
}

/// Why a repeat was not recorded.
#[derive(Debug)]
pub enum RepeatError {
    Refused(RepeatRefusal),
    Record(RecordError),
}

impl From<RepeatRefusal> for RepeatError {
    fn from(refusal: RepeatRefusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<RecordError> for RepeatError {
    fn from(error: RecordError) -> Self {
        Self::Record(error)
    }
}

impl From<SaveError> for RepeatError {
    fn from(error: SaveError) -> Self {
        Self::Record(error.into())
    }
}

impl std::fmt::Display for RepeatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(refusal) => refusal.fmt(f),
            Self::Record(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for RepeatError {}

/// Records `clip`, copied off page `from`, on every page of `pages` as one
/// undo step, and answers how many pages get a copy. `from` itself is left
/// out: it holds the original.
///
/// Records nothing unless every page can take its copy.
pub fn record_repeat(
    document: &mut Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    from: PageId,
    clip: ContentClip,
    pages: &[PageId],
) -> Result<usize, RepeatError> {
    let places = places(document, base, sources, from, &clip, pages)?;
    let count = places.len();
    append(document, Command::RepeatContent { clip, places })?;
    Ok(count)
}

/// The box each of `pages` gets its copy at, or the first that cannot take
/// one.
fn places(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    from: PageId,
    clip: &ContentClip,
    pages: &[PageId],
) -> Result<Vec<(PageId, Rect)>, RepeatError> {
    if pages.iter().all(|page| *page == from) {
        return Err(RepeatRefusal::NoPages.into());
    }
    pdf_edit::check_clip(clip).map_err(SaveError::from)?;
    let mut backings = PageBackings::new(document, base, sources);
    let rotations: HashMap<PageId, Rotation> = document
        .pages
        .iter()
        .map(|page| (page.id, page.rotation))
        .collect();
    let mut frame = |page: PageId| -> Result<Frame<'_>, RepeatError> {
        let PageBacking::Object { document, object } = backings.of(page)? else {
            return Err(RepeatRefusal::NotSavedYet(page).into());
        };
        let turned = rotations.get(&page).copied().unwrap_or(Rotation::None);
        Ok(Frame {
            visible: pdf_edit::visible_page_box(document.as_lopdf(), object),
            degrees: saved_rotation(document, object, turned, !std::ptr::eq(document, base)),
            document,
            object,
        })
    };

    let source = frame(from)?;
    let from_corner = source.corner();
    let overhang = overhang(clip.bbox, source.visible);
    let mut places = Vec::with_capacity(pages.len());
    for &page in pages.iter().filter(|page| **page != from) {
        let target = frame(page)?;
        if target.degrees != source.degrees {
            return Err(RepeatRefusal::Turned(page).into());
        }
        let corner = target.corner();
        let to = Rect {
            x: clip.bbox.x - from_corner.0 + corner.0,
            y: clip.bbox.y - from_corner.1 + corner.1,
            ..clip.bbox
        };
        let out = self::overhang(to, target.visible);
        if (out.iter().zip(overhang)).any(|(out, own)| *out > own + OVERHANG_TOLERANCE) {
            return Err(RepeatRefusal::OutsidePage(page).into());
        }
        pdf_edit::check_page_takes_content(target.document.as_lopdf(), target.object)
            .map_err(|_| RepeatRefusal::Unreadable(page))?;
        places.push((page, to));
    }
    Ok(places)
}

/// A page as the reader sees it, and where its bytes are.
struct Frame<'a> {
    document: &'a LopdfDocument,
    object: ObjectId,
    visible: Rect,
    /// How the page is turned for display, clockwise.
    degrees: i64,
}

impl Frame<'_> {
    /// The corner at the lower left of the page as the reader sees it, where
    /// the page as it is written has it: turning it clockwise brings each
    /// next corner there.
    fn corner(&self) -> (f64, f64) {
        let Rect {
            x,
            y,
            width,
            height,
        } = self.visible;
        match self.degrees {
            90 => (x + width, y),
            180 => (x + width, y + height),
            270 => (x, y + height),
            _ => (x, y),
        }
    }
}

/// How far `bbox` reaches past the left, the bottom, the right and the top
/// of `visible`. All four, since a turned page has its corner anywhere: at
/// the two sides that meet in it a copy stands as the original does.
fn overhang(bbox: Rect, visible: Rect) -> [f64; 4] {
    let right = |rect: Rect| rect.x + rect.width;
    let top = |rect: Rect| rect.y + rect.height;
    [
        visible.x - bbox.x,
        visible.y - bbox.y,
        right(bbox) - right(visible),
        top(bbox) - top(visible),
    ]
    .map(|past| past.max(0.0))
}

/// The `/Rotate` the save leaves on a page the model has `turned`.
///
/// The model reads only what the page itself says, not what it takes from the
/// tree above, and the save writes the model's turn over a page only where
/// the two differ (`crate::bridge::replay_page_ops`). So a page the reader
/// never turned keeps what it inherits. An imported page is the exception:
/// the graft writes what it inherited onto the page itself, which the model's
/// turn then replaces.
pub fn saved_rotation(
    document: &LopdfDocument,
    object: ObjectId,
    turned: Rotation,
    imported: bool,
) -> i64 {
    let raw = document.as_lopdf();
    let own = raw
        .get_dictionary(object)
        .and_then(|page| page.get(b"Rotate"))
        .and_then(|value| value.as_i64())
        .unwrap_or(0) as i32;
    if !imported && Rotation::None.rotated_by(own) == turned {
        pdf_edit::page_rotation(raw, object)
    } else {
        i64::from(rotation_degrees(turned))
    }
}

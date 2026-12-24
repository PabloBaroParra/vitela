//! What box an image or shape covers after going through a matrix (#946).
//!
//! Every other edit says where its item ends up. A transform says only what
//! it does to the page, and the box that comes out cannot be had from the box
//! that went in: a slanted line turned upright covers less than its old box
//! turned the same way. It has to be the box the saved page is parsed with,
//! too, since that is how the next edit finds the item. So it is measured as
//! the parser measures it, from the item's own points, under everything the
//! queue has done to it so far.

use crate::image_crop::{refusal, shown_box, to_written, CropRefusal, ImageFrame};
use crate::parse::matrix::Matrix;
use crate::parse::path::{bounding_box, page_mapping, PathSegment};
use crate::parse::{page_streams, read_located_content, LocatedContent};
use crate::restyle::decoration;
use lopdf::{Document, ObjectId};
use pdf_document::{Command, ContentItemId, EditLog, ImageCrop, PageId, Rect};
use std::collections::{HashMap, HashSet};

use super::run_lines::RunLines;
use super::{pending_log_index, PENDING_ITEM_ID_BASE, PENDING_PART_SHIFT};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    Image,
    Path,
}

/// What an item is drawn from, before the queue moved it.
enum Shape {
    /// An image: the unit square under its matrix, less what is hidden of it.
    Square(Square),
    Path(Vec<PathSegment>, Matrix),
}

struct Square {
    ctm: Matrix,
    crop: ImageCrop,
    /// Why it cannot be cropped, if it cannot.
    refusal: Option<CropRefusal>,
}

impl Shape {
    fn covers(&self, moved: Matrix) -> Rect {
        match self {
            Shape::Square(square) => shown_box(square.ctm.then(moved), square.crop),
            Shape::Path(segments, ctm) => bounding_box(segments, ctm.then(moved)),
        }
    }
}

/// The page's items as they are drawn, and what the queue did to each.
pub(super) struct Geometry<'a> {
    pending: &'a EditLog,
    page_id: PageId,
    document: &'a Document,
    page_object: ObjectId,
    /// What page space went through for each item touched so far.
    moved: HashMap<(Kind, ContentItemId), Matrix>,
    /// What the queue last hid of each image it cropped.
    crops: HashMap<ContentItemId, ImageCrop>,
    /// Images the queue gives another source, which makes an object of one
    /// that was written inline.
    replaced: HashSet<ContentItemId>,
    /// The page as the file draws it. Read when a transform, or an edit
    /// of a run on a page with underlines, first asks: most queues hold none.
    page: Option<Option<LocatedContent>>,
    /// The underlines and strikes of its runs, read when an edit of a run
    /// first asks.
    run_lines: Option<RunLines>,
    /// What each paste in the queue draws, by its place in it, with the shift
    /// that puts it on the page.
    pastes: HashMap<usize, Option<(LocatedContent, Matrix)>>,
}

impl<'a> Geometry<'a> {
    pub(super) fn new(
        pending: &'a EditLog,
        page_id: PageId,
        document: &'a Document,
        page_object: ObjectId,
    ) -> Self {
        Self {
            pending,
            page_id,
            document,
            page_object,
            moved: HashMap::new(),
            crops: HashMap::new(),
            replaced: HashSet::new(),
            page: None,
            run_lines: None,
            pastes: HashMap::new(),
        }
    }

    /// An edit took the item from the box `from` to the box `to`.
    pub(super) fn reboxed(&mut self, kind: Kind, id: ContentItemId, from: Rect, to: Rect) {
        self.then(kind, id, page_mapping(from, to));
    }

    /// The box the image is seen in once `crop` is what is hidden of it;
    /// `None` where that cannot be told, which is refused before it is queued.
    pub(super) fn cropped(&mut self, id: ContentItemId, crop: ImageCrop) -> Option<Rect> {
        // As the save writes it: less than that is none.
        self.crops.insert(id, to_written(crop));
        let moved = self.moved.get(&(Kind::Image, id)).copied();
        let shape = self.shape(Kind::Image, id)?;
        Some(shape.covers(moved.unwrap_or(Matrix::IDENTITY)))
    }

    /// The image paints another picture from here on.
    pub(super) fn replaced(&mut self, id: ContentItemId) {
        self.replaced.insert(id);
    }

    /// The box the item at `now` covers once it went through `by`.
    pub(super) fn transformed(
        &mut self,
        kind: Kind,
        id: ContentItemId,
        now: Rect,
        by: Matrix,
    ) -> Rect {
        let moved = self.then(kind, id, by);
        match self.shape(kind, id) {
            Some(shape) => shape.covers(moved),
            // Not to be read. Exact all the same for a mirror or a quarter
            // turn; any other is refused before it is queued, by
            // `measures`, rather than shown a box it does not cover.
            None => by.bounding_box(now.x, now.y, now.width, now.height),
        }
    }

    /// Whether the box the item covers after any matrix can be told.
    pub(super) fn measures(&mut self, kind: Kind, id: ContentItemId) -> bool {
        self.shape(kind, id).is_some()
    }

    /// How the image is painted, with everything the queue did to it.
    pub(super) fn image_frame(&mut self, id: ContentItemId) -> Option<ImageFrame> {
        let Shape::Square(square) = self.shape(Kind::Image, id)? else {
            return None;
        };
        let moved = self.moved.get(&(Kind::Image, id));
        let placed = square.ctm.then(moved.copied().unwrap_or(Matrix::IDENTITY));
        Some(ImageFrame::new(placed, square.crop, square.refusal))
    }

    fn then(&mut self, kind: Kind, id: ContentItemId, by: Matrix) -> Matrix {
        let moved = self.moved.entry((kind, id)).or_insert(Matrix::IDENTITY);
        *moved = moved.then(by);
        *moved
    }

    fn shape(&mut self, kind: Kind, id: ContentItemId) -> Option<Shape> {
        let mut shape = self.drawn(kind, id)?;
        if let Shape::Square(square) = &mut shape {
            if let Some(crop) = self.crops.get(&id) {
                square.crop = *crop;
            }
            if square.refusal == Some(CropRefusal::Inline) && self.replaced.contains(&id) {
                square.refusal = None;
            }
        }
        Some(shape)
    }

    fn page(&mut self) -> Option<&LocatedContent> {
        let (document, page_object) = (self.document, self.page_object);
        let read = || read_located_content(document, page_object).ok();
        self.page.get_or_insert_with(read).as_ref()
    }

    /// The underlines and strikes of the page's runs; `None` where the page
    /// cannot be read.
    pub(super) fn run_lines(&mut self) -> Option<&mut RunLines> {
        if self.run_lines.is_none() {
            // Most pages have none, which is told without reading one.
            let page = self.document.get_dictionary(self.page_object).ok()?;
            let streams = page_streams(self.document, page).ok()?;
            let lines = if decoration::may_be_in(&streams) {
                RunLines::read(self.page()?)
            } else {
                RunLines::default()
            };
            self.run_lines = Some(lines);
        }
        self.run_lines.as_mut()
    }

    /// The item before the queue did anything to it.
    fn drawn(&mut self, kind: Kind, id: ContentItemId) -> Option<Shape> {
        let Some(index) = pending_log_index(id) else {
            return shape_in(self.page()?, kind, Matrix::IDENTITY, |at, _| at == id);
        };
        let part = ((id.0 - PENDING_ITEM_ID_BASE) >> PENDING_PART_SHIFT) as usize;
        let command = match self.pending.entries().get(index)? {
            Command::Batch(children) => children.get(part)?,
            command => command,
        };
        match command {
            Command::InsertImage { item, .. } => Some(Shape::Square(Square {
                ctm: Matrix::placing_unit_square(item.bbox),
                crop: ImageCrop::NONE,
                refusal: None,
            })),
            Command::PasteContent { .. } | Command::RepeatContent { .. } => {
                let (clip, to) = command.pasted_on(self.page_id)?;
                let paste = self
                    .pastes
                    .entry(index)
                    .or_insert_with(|| crate::clipboard::pasted_shapes(clip, to).ok());
                let (content, shift) = paste.as_ref()?;
                // A paste's items are numbered runs first, then images, then
                // paths (`super::pending_item_id`).
                let before = match kind {
                    Kind::Image => content.text_runs.len(),
                    Kind::Path => content.text_runs.len() + content.images.len(),
                };
                let nth = part.checked_sub(before)?;
                shape_in(content, kind, *shift, |_, at| at == nth)
            }
            _ => None,
        }
    }
}

/// The item of `content` that `is` picks by its id and place, drawn under
/// `shift`.
fn shape_in(
    content: &LocatedContent,
    kind: Kind,
    shift: Matrix,
    is: impl Fn(ContentItemId, usize) -> bool,
) -> Option<Shape> {
    match kind {
        Kind::Image => {
            let mut images = content.images.iter().enumerate();
            let (_, image) = images.find(|(at, image)| is(image.item.id, *at))?;
            Some(Shape::Square(Square {
                ctm: image.ctm_at_paint.then(shift),
                crop: image.crop,
                refusal: refusal(image),
            }))
        }
        Kind::Path => {
            let mut paths = content.paths.iter().enumerate();
            let (_, path) = paths.find(|(at, path)| is(path.item.id, *at))?;
            Some(Shape::Path(path.segments.clone(), path.ctm.then(shift)))
        }
    }
}

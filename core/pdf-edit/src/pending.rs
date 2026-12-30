//! A page's content as the reader sees it: what the file holds, with every
//! page-content edit still pending in the `EditLog` layered on top.
//!
//! [`crate::read_page_object_content`] parses bytes, and until a save the
//! bytes do not contain the pending edits — yet the refreshed preview already
//! paints them. A shell that hit-tests the parse alone answers clicks against
//! a page nobody can see any more: a retyped run keeps its old text and its
//! old, shorter box, so the words just typed are not clickable, and an
//! inserted run is not there at all.
//!
//! This was first written inside the GTK shell (T-163). It lives here so every
//! shell gets the same answer: Windows re-reads a page through the FFI after
//! Organize or an undo wipes its own caches, and before this it got the file.

mod geometry;
mod run_lines;

use crate::clipboard::PastedClips;
use crate::image_crop::ImageFrame;
use crate::image_turn::ImageTurn;
use crate::measure::{QueuedSpacing, RunMeasures};
use crate::restyle::decoration::Line;
use geometry::{Geometry, Kind};
use lopdf::{Document, ObjectId};
use pdf_document::{
    Command, ContentItemId, EditLog, PageContent, PageId, Rect, TextRun, TextRunLook, TransformItem,
};
pub use run_lines::PageLines;

/// The base [`overlay_pending_content`] adds a command's own position in the
/// `EditLog` to when it hands an id to an item that exists only because of
/// that command — never one [`crate::read_page_object_content`] assigns
/// itself, since a page's real ids stay in the tens or hundreds even for an
/// unrealistic number of runs/images. Real and synthetic ids can therefore
/// never collide by construction, which is what lets a caller recognise a
/// synthetic id at a glance — by comparing against this constant — without
/// needing the `PageContent` that minted it.
///
/// Carrying the log index rather than a running counter is what makes a
/// synthetic id *reversible*: [`pending_log_index`] reads the exact entry the
/// item came from back out of it, so a further edit of a pending insertion
/// can amend that entry instead of queueing a second command against an item
/// no save could resolve twice. One command yields at most one item, so
/// indices stay unique across text and images alike.
pub const PENDING_ITEM_ID_BASE: u64 = 1 << 40;

/// Where the item's position inside its command starts in a synthetic id.
///
/// A paste (B25 T-209) is the one command that yields more than one item, so
/// its `k`-th item gets `PENDING_ITEM_ID_BASE + index + (k << 24)`: the low
/// bits still name the log entry, and every other command's items, with
/// `k = 0`, keep exactly the id they always had. 2^24 log entries and 2^16
/// items per paste are both far past anything a session holds.
const PENDING_PART_SHIFT: u32 = 24;

/// The `EditLog` position a synthetic id points back at, or `None` for a real
/// id parsed off the page — the inverse of the id arithmetic in
/// [`overlay_pending_content`].
pub fn pending_log_index(id: ContentItemId) -> Option<usize> {
    id.0.checked_sub(PENDING_ITEM_ID_BASE)
        .map(|offset| (offset & ((1 << PENDING_PART_SHIFT) - 1)) as usize)
}

/// The synthetic id of the `part`-th item the pending command at `index`
/// adds: a paste's items in the order [`crate::pasted_content`] lists them —
/// runs, images, then paths — and a batch's insertions by the position of the
/// child that makes them. [`pending_log_index`] reads `index` back.
pub fn pending_item_id(index: usize, part: usize) -> ContentItemId {
    ContentItemId(PENDING_ITEM_ID_BASE + index as u64 + ((part as u64) << PENDING_PART_SHIFT))
}

/// Layers the page-content effect of every command still pending in
/// `pending` onto `content`, in log order, so an item added, moved, retyped
/// or removed since the last save is part of the same hit-test data as what
/// came from the file.
///
/// `document` and `page_object` are the bytes `content` was parsed from; they
/// are only read, to measure text (see below).
///
/// An inserted run or image is appended with a synthetic id built from
/// [`PENDING_ITEM_ID_BASE`] and the command's own log position, rather than
/// the placeholder `ContentItemId(0)` its command carries — that placeholder
/// is shared by every pending insertion, so keeping it would make two
/// insertions on one page indistinguishable to hit-testing. Every writer in
/// this crate resolves a command by resource name and geometry, never by this
/// id, so handing out a fresh one changes nothing about how the edit saves.
///
/// A pending run's **box is re-measured for the text it now shows**, not
/// carried over from the command's snapshot. Without that, retyping "Hi" as
/// "Hello there, everyone" would leave the hit-test rect sized to the two
/// characters the file still holds: the page paints the new text, the shell
/// answers clicks against the old one, and the tail of what was just typed is
/// not clickable at all.
pub fn overlay_pending_content(
    content: &mut PageContent,
    pending: &EditLog,
    page: PageId,
    document: &Document,
    page_object: ObjectId,
) {
    let clips = &mut PastedClips::default();
    layer(content, pending, page, document, page_object, clips);
}

/// A page as the reader sees it, with what [`overlay_pending_content`] worked
/// out about its images and shapes on the way.
pub struct PendingPage<'a> {
    pub content: PageContent,
    geometry: Geometry<'a>,
}

impl<'a> PendingPage<'a> {
    /// [`overlay_pending_content`] on `content`, for the same arguments.
    /// `clips` are those of `pending`, to be handed to every page read of it.
    pub fn read(
        mut content: PageContent,
        pending: &'a EditLog,
        page: PageId,
        document: &'a Document,
        page_object: ObjectId,
        clips: &mut PastedClips,
    ) -> Self {
        let geometry = layer(&mut content, pending, page, document, page_object, clips);
        Self { content, geometry }
    }

    /// How the image `id` lies on the page, or `None` when the page has no
    /// such image or it cannot be read.
    pub fn image_turn(&mut self, id: ContentItemId) -> Option<ImageTurn> {
        Some(self.image_frame(id)?.turn())
    }

    /// [`Self::image_turn`], and what of the picture is hidden.
    pub fn image_frame(&mut self, id: ContentItemId) -> Option<ImageFrame> {
        self.content.image(id)?;
        self.geometry.image_frame(id)
    }

    /// The underlines and strikes of the page, under a run or not.
    pub fn lines(&mut self) -> PageLines {
        let lines = self.geometry.run_lines();
        lines.map_or_else(PageLines::default, |lines| lines.on(&self.content))
    }

    /// `look` with the underline and strike `run` has on this page: a line of
    /// its own that the queue moved away or took off is not under it any more.
    /// `None` when the page has no such run or it cannot be read.
    pub fn look_with_lines(&mut self, run: &TextRun, look: TextRunLook) -> Option<TextRunLook> {
        self.content.text_run(run.id)?;
        let lines = self.geometry.run_lines()?;
        Some(TextRunLook {
            underline: lines.has(&self.content, run, Line::Underline),
            strike: lines.has(&self.content, run, Line::Strike),
            ..look
        })
    }

    /// Whether the box `item` covers after any matrix can be told. Where it
    /// cannot, only one that keeps boxes ([`pdf_document::Affine::keeps_boxes`])
    /// may be queued on it.
    pub fn measures(&mut self, item: &TransformItem) -> bool {
        match item {
            TransformItem::Image(item) => {
                self.content.image(item.id).is_some()
                    && self.geometry.measures(Kind::Image, item.id)
            }
            TransformItem::Path(item) => {
                self.content.path(item.id).is_some() && self.geometry.measures(Kind::Path, item.id)
            }
        }
    }
}

fn layer<'a>(
    content: &mut PageContent,
    pending: &'a EditLog,
    page: PageId,
    document: &'a Document,
    page_object: ObjectId,
    clips: &mut PastedClips,
) -> Geometry<'a> {
    let mut geometry = Geometry::new(pending, page, document, page_object);
    let measures = RunMeasures::new(document, page_object);
    for (index, command) in pending.entries().iter().enumerate() {
        let synthetic_id = ContentItemId(PENDING_ITEM_ID_BASE + index as u64);
        let before = &pending.entries()[..index];
        match command {
            // One undo step, but each child is an ordinary edit of its own
            // item (B25 T-207). A retyped paragraph's batch inserts lines,
            // so each child gets an id part of its own, as a paste's items
            // do; every part still leads back to this entry.
            Command::Batch(children) => {
                for (part, child) in children.iter().enumerate() {
                    let id = pending_item_id(index, part);
                    overlay_command(content, child, id, page, (&measures, before), &mut geometry);
                }
            }
            // Every item the clip paints, where the paste puts it, each
            // with an id of its own that still leads back to this entry.
            Command::PasteContent { .. } | Command::RepeatContent { .. } => {
                let Some((clip, to)) = command.pasted_on(page) else {
                    continue;
                };
                let pasted = clips.at(index, clip, to, page);
                let mut parts = 0..;
                let mut next = || pending_item_id(index, parts.next().unwrap_or_default());
                for mut run in pasted.text_runs {
                    run.id = next();
                    content.text_runs.push(run);
                }
                for mut image in pasted.images {
                    image.id = next();
                    content.images.push(image);
                }
                for mut path in pasted.paths {
                    path.id = next();
                    content.paths.push(path);
                }
            }
            command => overlay_command(
                content,
                command,
                synthetic_id,
                page,
                (&measures, before),
                &mut geometry,
            ),
        }
    }
    geometry
}

/// Layers one command's effect on `page` onto `content`, after those `before`
/// it in the queue.
fn overlay_command(
    content: &mut PageContent,
    command: &Command,
    synthetic_id: ContentItemId,
    page: PageId,
    (measures, before): (&RunMeasures, &[Command]),
    geometry: &mut Geometry,
) {
    let (document, page_object) = measures.page();
    match command {
        // Its box was measured in the template's font when the command was
        // built (`crate::retype_paragraph`), so it is kept as it is.
        Command::InsertTextRunLike { item, .. } if item.page == page => {
            content.text_runs.push(TextRun {
                id: synthetic_id,
                ..item.clone()
            });
        }
        // Likewise measured when it was recorded.
        Command::InsertPaintedText { item, .. } if item.page == page => {
            content.text_runs.push(TextRun {
                id: synthetic_id,
                ..item.clone()
            });
        }
        Command::InsertTextRun(run) if run.page == page => {
            let mut run = run.clone();
            // Measured outright: an insertion has no parsed box to scale.
            run.bbox = crate::insert::inserted_text_run_bbox(document, page_object, &run)
                .unwrap_or(run.bbox);
            run.id = synthetic_id;
            content.text_runs.push(run);
        }
        Command::RemoveTextRun(run) if run.page == page => {
            let lines = lines_of(content, run, geometry);
            content.paths.retain(|path| !lines.contains(&path.id));
            content.text_runs.retain(|existing| existing.id != run.id);
        }
        Command::ReplaceTextRunContent { item, after } if item.page == page => {
            if let Some(existing) = content
                .text_runs
                .iter_mut()
                .find(|existing| existing.id == item.id)
            {
                // Measured from `item`, the run as it was parsed, never
                // from `existing` — the two agree today, and keying off
                // the command's own snapshot keeps them agreeing if a
                // later command ever touches the same run first.
                //
                // Where it cannot be measured the box stays as recorded:
                // that is a better box being unavailable, never a wrong
                // edit, which its commit has refused by then.
                let queued = QueuedSpacing::in_queue(before, item);
                existing.bbox = measures.bbox(item, after, queued).unwrap_or(item.bbox);
                existing.text = after.clone();
            }
        }
        Command::ReplaceTextRunWithInsertedFont { item, after } if item.page == page => {
            if let Some(existing) = content
                .text_runs
                .iter_mut()
                .find(|existing| existing.id == item.id)
            {
                // The page now draws this run in the inserted standard
                // font, not the composite one it was parsed with, so
                // that is the font it is measured in.
                let queued = QueuedSpacing::in_queue(before, item);
                let bbox = measures.inserted_font_bbox(item, after, queued);
                existing.bbox = bbox.unwrap_or(item.bbox);
                existing.text = after.clone();
            }
        }
        // A line it takes off goes, until a later one gives it back. A new one
        // is not listed until it is written.
        Command::RestyleTextRun { item, to, .. } if item.page == page => {
            let wants = |line| match line {
                Line::Underline => to.underline,
                Line::Strike => to.strike,
            };
            if let Some(lines) = geometry.run_lines() {
                lines.restyled(content, item, wants);
            }
        }
        Command::MoveTextRun { item, to } if item.page == page => {
            let lines = lines_of(content, item, geometry);
            if let Some(existing) = content
                .text_runs
                .iter_mut()
                .find(|existing| existing.id == item.id)
            {
                // Origin only, and the width the run already had is kept
                // rather than re-measured: a move changes nothing about
                // what the run says, so the box it occupies is the same
                // box somewhere else.
                let was = existing.bbox;
                existing.bbox = Rect {
                    x: to.x,
                    y: to.y,
                    ..was
                };
                for path in content.paths.iter_mut() {
                    if lines.contains(&path.id) {
                        let now = Rect {
                            x: path.bbox.x + to.x - was.x,
                            y: path.bbox.y + to.y - was.y,
                            ..path.bbox
                        };
                        geometry.reboxed(Kind::Path, path.id, path.bbox, now);
                        path.bbox = now;
                    }
                }
            }
        }
        Command::InsertImage { item, .. } if item.page == page => {
            let mut item = item.clone();
            item.id = synthetic_id;
            content.images.push(item);
        }
        Command::RemoveImage { item, .. } if item.page == page => {
            content.images.retain(|existing| existing.id != item.id);
        }
        Command::MoveImage { item, to } | Command::ResizeImage { item, to }
            if item.page == page =>
        {
            if let Some(existing) = content
                .images
                .iter_mut()
                .find(|existing| existing.id == item.id)
            {
                geometry.reboxed(Kind::Image, item.id, existing.bbox, *to);
                existing.bbox = *to;
            }
        }
        // Its box is what is left to see, measured from the whole picture as
        // it lies now.
        Command::CropImage { item, crop } if item.page == page => {
            let mut images = content.images.iter_mut();
            if let Some(existing) = images.find(|existing| existing.id == item.id) {
                if let Some(bbox) = geometry.cropped(item.id, *crop) {
                    existing.bbox = bbox;
                }
            }
        }
        Command::ReplaceImageSource { item, .. } if item.page == page => {
            geometry.replaced(item.id);
        }
        // Not one box to another: each item's is measured from its own
        // points (`geometry`). It can be the box it had, and the picture in
        // it is still the other way round.
        Command::TransformContent { items, by } => {
            for item in items.iter().filter(|item| item.page() == page) {
                let (kind, id, bbox) = match item {
                    TransformItem::Image(item) => (
                        Kind::Image,
                        item.id,
                        (content.images.iter_mut())
                            .find(|existing| existing.id == item.id)
                            .map(|existing| &mut existing.bbox),
                    ),
                    TransformItem::Path(item) => (
                        Kind::Path,
                        item.id,
                        (content.paths.iter_mut())
                            .find(|existing| existing.id == item.id)
                            .map(|existing| &mut existing.bbox),
                    ),
                };
                if let Some(bbox) = bbox {
                    *bbox = geometry.transformed(kind, id, *bbox, (*by).into());
                }
            }
        }
        // Measured when it was recorded: what the font makes of the size is
        // only in the page.
        Command::SetTextStyle {
            texts,
            boxes,
            lines,
            size,
            ..
        } => {
            // By where it is: a line the queue drew is not listed here, and
            // can have the name of another shape on the page it was read on.
            // All of them before any moves: one can go where another was.
            let of_page = lines.iter().filter(|(line, _)| line.page == page);
            let found: Vec<(usize, Rect)> = of_page
                .filter_map(|(line, bbox)| {
                    let same = |path: &pdf_document::PathItem| {
                        crate::edit::same_rect(path.bbox, line.bbox)
                    };
                    Some((content.paths.iter().position(same)?, *bbox))
                })
                .collect();
            let runs = texts.iter().flat_map(|text| text.runs());
            let mut own = Vec::new();
            for run in runs.filter(|run| !found.is_empty() && run.page == page) {
                let lines = lines_of(content, run, geometry).into_iter();
                own.extend(lines.map(|line| (run.id, line)));
            }
            let mut redrawn = Vec::new();
            for (place, bbox) in found {
                let existing = &mut content.paths[place];
                geometry.reboxed(Kind::Path, existing.id, existing.bbox, bbox);
                existing.bbox = bbox;
                redrawn.push(existing.id);
            }
            let runs = texts.iter().flat_map(|text| text.runs());
            for (run, bbox) in runs.zip(boxes).filter(|(run, _)| run.page == page) {
                let mut shown = content.text_runs.iter_mut();
                if let Some(existing) = shown.find(|existing| existing.id == run.id) {
                    if let Some(lines) = size.and_then(|_| geometry.run_lines()) {
                        lines.resized(run.id, existing.bbox, *bbox);
                    }
                    existing.bbox = *bbox;
                }
            }
            if !redrawn.is_empty() {
                if let Some(lines) = geometry.run_lines() {
                    own.retain(|(_, line)| redrawn.contains(line));
                    lines.redrawn(content, &own);
                }
            }
        }
        Command::RemovePath(item) if item.page == page => {
            content.paths.retain(|existing| existing.id != item.id);
        }
        Command::MovePath { item, to } if item.page == page => {
            if let Some(existing) = content
                .paths
                .iter_mut()
                .find(|existing| existing.id == item.id)
            {
                let to = Rect {
                    x: to.x,
                    y: to.y,
                    ..existing.bbox
                };
                geometry.reboxed(Kind::Path, item.id, existing.bbox, to);
                existing.bbox = to;
            }
        }
        // Goes through `path::page_mapping`: an axis the path is flat along is
        // moved, never stretched, so its box keeps a zero extent there.
        Command::ResizePath { item, to } if item.page == page => {
            if let Some(existing) = content
                .paths
                .iter_mut()
                .find(|existing| existing.id == item.id)
            {
                geometry.reboxed(Kind::Path, item.id, existing.bbox, *to);
                existing.bbox = crate::parse::path::reshaped_bbox(existing.bbox, *to);
            }
        }
        _ => {}
    }
}

/// The underline and strike of `run` among the shapes of `content`.
fn lines_of(content: &PageContent, run: &TextRun, geometry: &mut Geometry) -> Vec<ContentItemId> {
    if content.paths.is_empty() {
        return Vec::new();
    }
    let lines = geometry.run_lines();
    lines.map_or_else(Vec::new, |lines| lines.of(content, run, |_| true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_synthetic_id_leads_back_to_its_log_position() {
        assert_eq!(
            pending_log_index(ContentItemId(PENDING_ITEM_ID_BASE)),
            Some(0)
        );
        assert_eq!(
            pending_log_index(ContentItemId(PENDING_ITEM_ID_BASE + 7)),
            Some(7)
        );
    }

    #[test]
    fn every_item_of_a_paste_leads_back_to_the_same_entry() {
        assert_eq!(
            pending_item_id(3, 0),
            ContentItemId(PENDING_ITEM_ID_BASE + 3)
        );
        assert_eq!(pending_log_index(pending_item_id(3, 5)), Some(3));
        assert_ne!(pending_item_id(3, 1), pending_item_id(4, 0));
    }

    /// The line under one text can go right where the line under another was:
    /// each is found where it was before either of them moves.
    #[test]
    fn a_line_that_lands_where_another_was_is_not_taken_for_it() {
        let (document, page) = crate::fixture::document_with_content(
            b"BT /F1 10 Tf 14 TL 100 700 Td (one) Tj T* (two) Tj ET \
              100 698 20 1 re f 100 684 20 1 re f",
            crate::fixture::helvetica_resources(),
        );
        let mut content = crate::read_page_object_content(&document, page, PageId(0)).unwrap();
        let (runs, paths) = (content.text_runs.clone(), content.paths.clone());
        let down = |bbox: Rect| Rect {
            y: bbox.y - 14.0,
            ..bbox
        };
        let command = Command::SetTextStyle {
            texts: vec![pdf_document::StyledText {
                lines: runs.iter().map(|run| vec![run.clone()]).collect(),
                anchor: Default::default(),
            }],
            family: None,
            size: Some(10.0),
            fill: None,
            letter_spacing: None,
            arrange: None,
            boxes: runs.iter().map(|run| down(run.bbox)).collect(),
            word_spacings: Vec::new(),
            lines: (paths.iter())
                .map(|path| (path.clone(), down(path.bbox)))
                .collect(),
        };
        let mut log = EditLog::new();
        assert!(log.apply(&mut pdf_document::Document::blank(), command));

        overlay_pending_content(&mut content, &log, PageId(0), &document, page);

        for (now, was) in content.paths.iter().zip(&paths) {
            assert_eq!((now.id, now.bbox), (was.id, down(was.bbox)));
        }
    }

    /// A grown paragraph (one batch) adds several lines; each is clickable
    /// on its own and leads back to the batch, at the box it was given.
    #[test]
    fn every_line_a_paragraph_retype_inserts_is_an_item_of_its_own() {
        let (document, page) = crate::fixture::document_with_content(
            b"BT /F1 10 Tf 14 TL 100 700 Td (one) Tj T* (two) Tj ET",
            crate::fixture::helvetica_resources(),
        );
        let mut content = crate::read_page_object_content(&document, page, PageId(0)).unwrap();
        let runs = content.text_runs.clone();
        let retype = crate::retype_paragraph(&document, page, &runs, "a\nb\nc\nd", false)
            .unwrap()
            .unwrap();
        let mut model = pdf_document::Document::blank();
        let mut log = EditLog::new();
        // Something queued first, so the batch's own index is not zero.
        let elsewhere = TextRun {
            page: PageId(9),
            ..runs[0].clone()
        };
        assert!(log.apply(&mut model, Command::RemoveTextRun(elsewhere)));
        assert!(log.apply(&mut model, retype));

        overlay_pending_content(&mut content, &log, PageId(0), &document, page);

        let texts: Vec<&str> = content
            .text_runs
            .iter()
            .map(|run| run.text.as_str())
            .collect();
        assert_eq!(texts, ["a", "b", "c", "d"]);
        let added = &content.text_runs[2..];
        assert_ne!(added[0].id, added[1].id);
        assert!(added.iter().all(|run| pending_log_index(run.id) == Some(1)));
        assert!((added[1].bbox.y - (runs[0].bbox.y - 42.0)).abs() < 1e-9);
    }

    /// `content` with `commands` queued on it, as the overlay reads it.
    fn queued(content: &[u8], commands: impl Fn(&PageContent) -> Vec<Command>) -> PageContent {
        let resources = crate::fixture::image_resources();
        let (document, page) = crate::fixture::document_with_content(content, resources);
        let mut read = crate::read_page_object_content(&document, page, PageId(0)).unwrap();
        let mut model = pdf_document::Document::blank();
        let mut log = EditLog::new();
        for command in commands(&read) {
            assert!(log.apply(&mut model, command));
        }
        overlay_pending_content(&mut read, &log, PageId(0), &document, page);
        read
    }

    fn close(actual: Rect, [x, y, width, height]: [f64; 4]) -> bool {
        (actual.x - x).abs() < 1e-9
            && (actual.y - y).abs() < 1e-9
            && (actual.width - width).abs() < 1e-9
            && (actual.height - height).abs() < 1e-9
    }

    /// A diagonal covers a square; turned by 45 degrees it lies flat. The
    /// square turned with it would cover twice the width and all of the
    /// height, and no save would find the line by that box.
    #[test]
    fn a_transformed_item_covers_what_its_points_do_and_not_its_turned_box() {
        let half = std::f64::consts::FRAC_1_SQRT_2;
        let by = pdf_document::Affine {
            a: half,
            b: -half,
            c: half,
            d: half,
            e: 0.0,
            f: 0.0,
        };
        let content = b"0 0 m 10 10 l S q 10 10 -10 10 0 0 cm /Im1 Do Q";
        let read = queued(content, |page| {
            let line = page.paths[0].clone();
            let mut stretched = line.clone();
            stretched.bbox.width = 20.0;
            stretched.bbox.height = 20.0;
            // After a queued resize: the points are the stretched ones.
            vec![
                Command::ResizePath {
                    item: line.clone(),
                    to: stretched.bbox,
                },
                Command::TransformContent {
                    items: vec![
                        TransformItem::Path(line),
                        TransformItem::Image(page.images[0].clone()),
                    ],
                    by,
                },
            ]
        });
        let line = read.paths[0].bbox;
        assert!(close(line, [0.0, 0.0, 800f64.sqrt(), 0.0]), "{line:?}");
        let image = read.images[0].bbox;
        let side = 200f64.sqrt();
        assert!(close(image, [0.0, 0.0, side, side]), "{image:?}");
    }

    /// How an image lies follows the queue, an inserted one's too, and an
    /// item the page does not have by that name cannot be measured.
    #[test]
    fn how_an_image_lies_is_read_through_the_queue() {
        let (document, page) = crate::fixture::document_with_content(
            b"q 80 60 -30 40 30 20 cm /Im1 Do Q q 10 0 0 10 0 0 cm /Im1 Do Q",
            crate::fixture::image_resources(),
        );
        let content = crate::read_page_object_content(&document, page, PageId(0)).unwrap();
        let [leaning, upright] = [0, 1].map(|nth: usize| content.images[nth].clone());
        let mut model = pdf_document::Document::blank();
        let mut log = EditLog::new();
        let mut read = PendingPage::read(
            content.clone(),
            &log,
            PageId(0),
            &document,
            page,
            &mut PastedClips::default(),
        );
        let before = read.image_turn(leaning.id).expect("a turn");
        assert!((before.clockwise(0.0) + 36.86989764584402).abs() < 1e-9);
        assert!(before.is_oblique());
        assert!(!read.image_turn(upright.id).unwrap().is_oblique());

        let center = |rect: Rect| (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        for command in [
            Command::TransformContent {
                items: vec![TransformItem::Image(upright.clone())],
                by: pdf_document::Affine::rotation(-20.0, center(upright.bbox)),
            },
            Command::InsertImage {
                item: upright.clone(),
                source: None,
            },
        ] {
            assert!(log.apply(&mut model, command));
        }
        let mut now = PendingPage::read(
            content,
            &log,
            PageId(0),
            &document,
            page,
            &mut PastedClips::default(),
        );
        let turned = now.image_turn(upright.id).unwrap();
        assert!((turned.clockwise(0.0) - 20.0).abs() < 1e-9 && turned.is_oblique());
        let named = |id| pdf_document::ImageItem {
            id,
            ..upright.clone()
        };
        let inserted = named(pending_item_id(1, 0));
        assert_eq!(now.image_turn(inserted.id).unwrap().clockwise(90.0), 90.0);
        assert!(now.measures(&TransformItem::Image(inserted)));
        let stranger = named(ContentItemId(77));
        assert!(!now.measures(&TransformItem::Image(stranger.clone())));
        assert_eq!(now.image_turn(stranger.id), None);
    }

    /// An image inserted this session is measured from where it was put.
    #[test]
    fn a_pending_insertion_is_transformed_from_where_it_was_put() {
        let read = queued(b"q 1 0 0 1 0 0 cm /Im1 Do Q", |page| {
            let mut item = page.images[0].clone();
            item.bbox = Rect {
                x: 10.0,
                y: 20.0,
                width: 30.0,
                height: 40.0,
            };
            let mut shown = item.clone();
            shown.id = pending_item_id(0, 0);
            vec![
                Command::InsertImage { item, source: None },
                Command::TransformContent {
                    items: vec![TransformItem::Image(shown)],
                    by: pdf_document::Affine::mirror_x(50.0),
                },
            ]
        });
        let image = read.images[1].bbox;
        assert!(close(image, [60.0, 20.0, 30.0, 40.0]), "{image:?}");
    }

    #[test]
    fn a_real_parsed_id_has_no_log_entry_behind_it() {
        assert_eq!(pending_log_index(ContentItemId(0)), None);
        assert_eq!(pending_log_index(ContentItemId(42)), None);
    }
}

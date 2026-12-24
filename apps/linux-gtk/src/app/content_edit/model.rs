//! Lazy `PageContent` loading and the point-in-run hit-test behind a
//! content-edit-mode click.
//!
//! Reading a page's content is pure computation over a document already held
//! in memory (no pdfium round trip, unlike `PageCharacters`), so it is
//! loaded synchronously the first time a page needs it and cached from then
//! on — no async/`_requested` bookkeeping to mirror. Pure functions over
//! `pdf-document`/`pdf-edit` values only, no GTK — same posture as
//! `annotations::geometry`.

use pdf_document::{
    Command, ContentItemId, EditLog, ImageItem, PageContent, PageId, Rect, TextRun,
};
use pdf_edit::EditError;

use super::PageProbe;

/// The synthetic-id scheme pending items are handed — see
/// `pdf_edit::pending`, where the overlay that mints them now lives so every
/// shell hit-tests the same page.
pub(super) use pdf_edit::{pending_log_index, PENDING_ITEM_ID_BASE};

/// Returns the content cached in `cache`, parsing the page out of `probe` on
/// first use and layering `pending`'s effect on top (see
/// `pdf_edit::overlay_pending_content`). Re-reports the same error on every call for
/// a page whose content stream this build cannot handle — errors are never
/// cached as "no content", so a transient failure does not haunt every later
/// call.
pub(crate) fn ensure_page_content<'a>(
    cache: &'a mut Option<PageContent>,
    probe: PageProbe<'_>,
    page: PageId,
    pending: Option<&EditLog>,
) -> Result<&'a PageContent, EditError> {
    if cache.is_none() {
        // Resolved by origin rather than by position (`super::page_probe`):
        // an imported page's bytes are in the PDF it came from, and its
        // `PageId` was never an index into anything.
        let mut content = pdf_edit::read_page_object_content(probe.document, probe.object, page)?;
        if let Some(pending) = pending {
            pdf_edit::overlay_pending_content(
                &mut content,
                pending,
                page,
                probe.document,
                probe.object,
            );
        }
        *cache = Some(content);
    }
    Ok(cache.as_ref().expect("just populated above"))
}

/// The runs of the text block `run` reads as part of (B25 T-207), left to
/// right, when that block has more than one; empty when `run` stands alone.
///
/// `pdf_edit::group_text_runs` joins runs on one line, in one font, a word
/// gap apart — a phrase a generator painted as several operators.
pub(crate) fn block_runs(content: &PageContent, run: &TextRun) -> Vec<TextRun> {
    pdf_edit::group_text_runs(&content.text_runs)
        .into_iter()
        .find(|block| block.runs.contains(&run.id))
        .filter(|block| block.runs.len() > 1)
        .map(|block| {
            block
                .runs
                .iter()
                .filter_map(|id| content.text_run(*id).cloned())
                .collect()
        })
        .unwrap_or_default()
}

/// The single run that stands in for a block on screen: the first run's
/// font and identity, the block's whole box and text. `run` itself when
/// `block` is empty.
pub(crate) fn block_stand_in(run: TextRun, block: &[TextRun]) -> TextRun {
    let (Some(first), Some(grouped)) = (
        block.first(),
        pdf_edit::group_text_runs(block).into_iter().next(),
    ) else {
        return run;
    };
    TextRun {
        bbox: grouped.bbox,
        text: grouped.text,
        ..first.clone()
    }
}

/// `runs`, at least one of them, as a block is held: their stand-in, and all
/// of them unless there is only the one.
pub(crate) fn as_block(runs: Vec<TextRun>) -> (TextRun, Vec<TextRun>) {
    let block = if runs.len() > 1 {
        runs.clone()
    } else {
        Vec::new()
    };
    let first = runs.into_iter().next().expect("a block has a run");
    (block_stand_in(first, &block), block)
}

/// The text run whose bounding box contains `point` (in PDF page space), of
/// those `among` lets in, or `None` if it lands outside every one.
///
/// Ties broken by smallest bounding-box area: content-edit mode is about
/// picking out one run to retype, and the smaller of two overlapping runs is
/// the more specific — and therefore more likely intended — target.
fn text_run_among(
    content: &PageContent,
    point: (f32, f32),
    among: impl Fn(ContentItemId) -> bool,
) -> Option<&TextRun> {
    content
        .text_runs
        .iter()
        .filter(|run| rect_contains(&run.bbox, point) && among(run.id))
        .min_by(|a, b| bbox_area(&a.bbox).partial_cmp(&bbox_area(&b.bbox)).unwrap())
}

/// The run a press at `point` (PDF page space) lands on for text: the run
/// under it, or else the first run of the paragraph whose box holds it.
///
/// A paragraph's box spans the gaps between its lines, and that box is what
/// the page outlines, so a press between two lines is a press on the
/// paragraph rather than a miss. Only blocks of several lines answer: a
/// one-line block's box is its runs' boxes and the gaps between them.
pub(crate) fn text_hit_at(content: &PageContent, point: (f32, f32)) -> Option<&TextRun> {
    text_hit_among(content, point, |_| true)
}

/// [`text_hit_at`] with only the runs `among` lets in: a paragraph counts
/// when all of its runs do.
pub(crate) fn text_hit_among(
    content: &PageContent,
    point: (f32, f32),
    among: impl Fn(ContentItemId) -> bool,
) -> Option<&TextRun> {
    if let Some(run) = text_run_among(content, point, &among) {
        return Some(run);
    }
    pdf_edit::group_text_runs(&content.text_runs)
        .into_iter()
        .filter(|block| block.lines.len() > 1 && rect_contains(&block.bbox, point))
        .filter(|block| block.runs.iter().all(|run| among(*run)))
        .min_by(|a, b| bbox_area(&a.bbox).total_cmp(&bbox_area(&b.bbox)))
        .and_then(|block| block.runs.first().copied())
        .and_then(|id| content.text_run(id))
}

/// Whether `block`'s runs make a paragraph — one block of several lines —
/// which the inline editor retypes in a multi-line field.
pub(crate) fn is_paragraph(block: &[TextRun]) -> bool {
    matches!(
        pdf_edit::group_text_runs(block).as_slice(),
        [only] if only.lines.len() > 1
    )
}

/// The image whose bounding box contains `point` (in PDF page space), or
/// `None` if it lands outside every image on the page. Sibling of
/// [`text_run_among`], same smallest-bbox tie-break: content-edit mode is about
/// picking out one item to act on, and the smaller of two overlapping items
/// is the more specific — and therefore more likely intended — target.
pub(crate) fn image_at(content: &PageContent, point: (f32, f32)) -> Option<&ImageItem> {
    image_among(content, point, |_| true)
}

/// [`image_at`] with only the images `among` lets in.
pub(crate) fn image_among(
    content: &PageContent,
    point: (f32, f32),
    among: impl Fn(ContentItemId) -> bool,
) -> Option<&ImageItem> {
    content
        .images
        .iter()
        .filter(|image| rect_contains(&image.bbox, point) && among(image.id))
        .min_by(|a, b| bbox_area(&a.bbox).partial_cmp(&bbox_area(&b.bbox)).unwrap())
}

/// Picks a font resource name not already used by any text run currently
/// parsed on the page (T-163's "insert text" sub-mode).
///
/// This matters more than a cosmetic naming choice:
/// `pdf_edit::insert::ensure_font_resource` *reuses* whatever resource
/// dictionary already answers to a given name rather than creating a new
/// one — that is exactly what lets replaying an insertion twice, or two
/// insertions sharing one font, avoid piling up duplicate font objects. But
/// it also means a name that happens to already name some *other* font would
/// silently register the new run against the wrong glyph set instead of
/// failing loudly, so the caller has to pick a genuinely unused name up
/// front rather than lean on `pdf-edit` to notice a collision — it cannot.
///
/// Only checks the runs `PageContent` actually exposes, not the page's full
/// `/Resources /Font` dictionary: `PageContent` is a snapshot of what the
/// content stream *paints*, and does not carry a resource entry no run
/// references. A font registered but never painted by any run is a rare,
/// pre-existing oddity outside this model's visibility; the `FIns` prefix —
/// distinct from the `F1`, `F2`, … a producer typically assigns — further
/// narrows the (already narrow) chance of landing on exactly such an entry.
///
/// `reserved` closes the gap `PageContent` alone cannot: it is parsed from
/// the *base* document, which never carries edits still sitting in the
/// `EditLog`, so a second insertion made before a save would otherwise pick
/// the name the first one already claimed. Pass
/// [`reserved_font_resource_names`]'s result.
pub(crate) fn unused_font_resource_name(content: &PageContent, reserved: &[String]) -> String {
    let mut candidate_number = 1u32;
    loop {
        let candidate = format!("FIns{candidate_number}");
        let taken = content
            .text_runs
            .iter()
            .any(|run| run.resource_font_name == candidate)
            || reserved.contains(&candidate);
        if !taken {
            return candidate;
        }
        candidate_number += 1;
    }
}

/// The image twin of [`unused_font_resource_name`] — same reasoning, same
/// caveat about only seeing resources `PageContent` actually paints, applied
/// to `/Resources /XObject` instead of `/Resources /Font` (T-163's "insert
/// image" sub-mode).
///
/// `reserved` matters more here than it does for fonts. A duplicate font
/// name degrades quietly (`ensure_font_resource` reuses the entry, and two
/// Standard-14 runs sharing one resource render correctly); a duplicate
/// XObject name is refused outright by `pdf_edit::insert_image`
/// (`EditError::ResourceNameInUse`), and since that refusal happens during
/// `replay_content_edits` it takes the entire save down with it.
pub(crate) fn unused_xobject_resource_name(content: &PageContent, reserved: &[String]) -> String {
    let mut candidate_number = 1u32;
    loop {
        let candidate = format!("XIns{candidate_number}");
        let taken = content
            .images
            .iter()
            .any(|image| image.resource_xobject_name() == Some(candidate.as_str()))
            || reserved.contains(&candidate);
        if !taken {
            return candidate;
        }
        candidate_number += 1;
    }
}

/// The font resource names already claimed by insertions queued in `pending`
/// but not yet folded into any base document.
///
/// Deliberately not filtered by page: a `/Resources` dictionary can be
/// inherited from the page tree or shared outright between pages, which is
/// the same reason `pdf_edit::insert_image`'s own doc warns that registering
/// a name affects "every other page sharing the dictionary". Treating a name
/// claimed on one page as unavailable everywhere over-reserves in the
/// unshared case — which costs nothing but a higher suffix.
pub(crate) fn reserved_font_resource_names(pending: &EditLog) -> Vec<String> {
    pending
        .entries()
        .iter()
        .filter_map(|command| match command {
            Command::InsertTextRun(run) | Command::InsertPaintedText { item: run, .. } => {
                Some(run.resource_font_name.clone())
            }
            _ => None,
        })
        .collect()
}

/// The XObject twin of [`reserved_font_resource_names`].
///
/// Covers `RemoveImage` as well as `InsertImage`: removing an image takes
/// the paint operation off the page but deliberately leaves its XObject
/// registered (so undo can put the picture back without carrying the bytes),
/// which means the name stays occupied even though nothing paints it any
/// more — exactly the case `PageContent` cannot see.
pub(crate) fn reserved_xobject_resource_names(pending: &EditLog) -> Vec<String> {
    pending
        .entries()
        .iter()
        .filter_map(|command| match command {
            Command::InsertImage { item, .. } | Command::RemoveImage { item, .. } => {
                item.resource_xobject_name().map(str::to_string)
            }
            _ => None,
        })
        .collect()
}

fn rect_contains(rect: &Rect, (x, y): (f32, f32)) -> bool {
    let x = f64::from(x);
    let y = f64::from(y);
    x >= rect.x && x <= rect.x + rect.width && y >= rect.y && y <= rect.y + rect.height
}

fn bbox_area(rect: &Rect) -> f64 {
    rect.width * rect.height
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_run_at(content: &PageContent, point: (f32, f32)) -> Option<&TextRun> {
        text_run_among(content, point, |_| true)
    }

    /// The probe these tests run against: every fixture here is a plain
    /// single-origin document, so page 0 resolves positionally — which is
    /// exactly what `super::page_probe` would hand back for a base page.
    fn probe_of(base: &lopdf::Document) -> PageProbe<'_> {
        PageProbe {
            document: base,
            object: pdf_edit::page_object_id(base, PageId(0)).expect("page 0 exists"),
        }
    }
    use pdf_document::{annotation::Rect, FontKind, ImageSource};

    fn image(id: u64, x: f64, y: f64, width: f64, height: f64) -> ImageItem {
        ImageItem {
            id: ContentItemId(id),
            page: PageId(0),
            bbox: Rect {
                x,
                y,
                width,
                height,
            },
            source: ImageSource::Resource("Im1".to_string()),
        }
    }

    fn run(id: u64, x: f64, y: f64, width: f64, height: f64) -> TextRun {
        TextRun {
            id: ContentItemId(id),
            page: PageId(0),
            bbox: Rect {
                x,
                y,
                width,
                height,
            },
            resource_font_name: "F1".to_string(),
            font_kind: FontKind::Standard14,
            text: "Hello".to_string(),
        }
    }

    #[test]
    fn a_click_inside_a_runs_bbox_finds_it() {
        let content = PageContent {
            text_runs: vec![run(1, 100.0, 700.0, 50.0, 12.0)],
            images: Vec::new(),
            paths: Vec::new(),
        };

        let found = text_run_at(&content, (110.0, 705.0)).expect("point is inside the bbox");
        assert_eq!(found.id, ContentItemId(1));
    }

    #[test]
    fn a_click_outside_every_bbox_finds_nothing() {
        let content = PageContent {
            text_runs: vec![run(1, 100.0, 700.0, 50.0, 12.0)],
            images: Vec::new(),
            paths: Vec::new(),
        };

        assert!(text_run_at(&content, (0.0, 0.0)).is_none());
    }

    /// Two runs overlap (a rare but legal layout — e.g. text painted twice
    /// for a highlight effect). The smaller one is the more specific target.
    #[test]
    fn overlapping_runs_the_smaller_bbox_wins() {
        let content = PageContent {
            text_runs: vec![
                run(1, 0.0, 0.0, 200.0, 200.0),
                run(2, 50.0, 50.0, 20.0, 20.0),
            ],
            images: Vec::new(),
            paths: Vec::new(),
        };

        let found = text_run_at(&content, (55.0, 55.0)).expect("point is inside both bboxes");
        assert_eq!(found.id, ContentItemId(2));
    }

    /// A paragraph's lines leave a gap between them that is inside the
    /// paragraph's box — the box the page outlines and the reader aims at —
    /// but under no run. A press there is a press on the paragraph.
    #[test]
    fn a_click_between_a_paragraphs_lines_finds_the_paragraph() {
        let base = gen_fixtures::build_multi_line_page_document(&["First line", "Second line"]);
        let content = pdf_edit::read_page_content(&base, PageId(0)).expect("page 0 parses");
        let [first, second] = content.text_runs.as_slice() else {
            panic!("two runs, got {:?}", content.text_runs);
        };
        let between = (
            (first.bbox.x + 10.0) as f32,
            ((first.bbox.y + second.bbox.y + second.bbox.height) / 2.0) as f32,
        );
        assert!(text_run_at(&content, between).is_none(), "no run under it");

        let found = text_hit_at(&content, between).expect("the paragraph is hit");
        assert_eq!(found.id, first.id, "the paragraph's first run stands in");
        assert_eq!(block_runs(&content, found).len(), 2);
    }

    /// Lines a paragraph break apart are separate blocks, and the gap
    /// between them is nobody's.
    #[test]
    fn a_click_between_separate_lines_finds_nothing() {
        let base =
            gen_fixtures::build_spaced_line_page_document(&["First line", "Second line"], 100);
        let content = pdf_edit::read_page_content(&base, PageId(0)).expect("page 0 parses");
        let [first, second] = content.text_runs.as_slice() else {
            panic!("two runs, got {:?}", content.text_runs);
        };
        assert!(
            block_runs(&content, first).is_empty(),
            "two blocks of one run"
        );
        let between = (
            (first.bbox.x + 10.0) as f32,
            ((first.bbox.y + second.bbox.y + second.bbox.height) / 2.0) as f32,
        );

        assert!(text_hit_at(&content, between).is_none());
    }

    #[test]
    fn a_click_on_a_run_finds_that_run() {
        let content = PageContent {
            text_runs: vec![run(1, 100.0, 700.0, 50.0, 12.0)],
            images: Vec::new(),
            paths: Vec::new(),
        };

        let found = text_hit_at(&content, (110.0, 705.0)).expect("point is inside the bbox");
        assert_eq!(found.id, ContentItemId(1));
    }

    /// A paragraph opens the multi-line editor; a line of several runs and
    /// a single run do not.
    #[test]
    fn only_a_block_of_several_lines_is_a_paragraph() {
        let paragraph =
            gen_fixtures::build_multi_line_page_document(&["First line", "Second line"]);
        let runs = pdf_edit::read_page_content(&paragraph, PageId(0))
            .expect("page 0 parses")
            .text_runs;
        assert!(is_paragraph(&runs));
        assert!(!is_paragraph(&runs[..1]));
        assert!(!is_paragraph(&[]));
        let line = [
            run(1, 100.0, 700.0, 30.0, 12.0),
            run(2, 133.0, 700.0, 30.0, 12.0),
        ];
        assert!(!is_paragraph(&line));
    }

    #[test]
    fn a_click_inside_an_images_bbox_finds_it() {
        let content = PageContent {
            text_runs: Vec::new(),
            images: vec![image(1, 100.0, 600.0, 80.0, 40.0)],
            paths: Vec::new(),
        };

        let found = image_at(&content, (140.0, 620.0)).expect("point is inside the bbox");
        assert_eq!(found.id, ContentItemId(1));
    }

    #[test]
    fn a_click_outside_every_images_bbox_finds_nothing() {
        let content = PageContent {
            text_runs: Vec::new(),
            images: vec![image(1, 100.0, 600.0, 80.0, 40.0)],
            paths: Vec::new(),
        };

        assert!(image_at(&content, (0.0, 0.0)).is_none());
    }

    /// Two images overlap (e.g. a placeholder painted under a real photo).
    /// The smaller one is the more specific target.
    #[test]
    fn overlapping_images_the_smaller_bbox_wins() {
        let content = PageContent {
            text_runs: Vec::new(),
            images: vec![
                image(1, 0.0, 0.0, 200.0, 200.0),
                image(2, 50.0, 50.0, 20.0, 20.0),
            ],
            paths: Vec::new(),
        };

        let found = image_at(&content, (55.0, 55.0)).expect("point is inside both bboxes");
        assert_eq!(found.id, ContentItemId(2));
    }

    #[test]
    fn image_at_reads_a_real_fixture_document_and_finds_the_right_image() {
        let base = gen_fixtures::content_edit::build_roundtrip_image_page_document();
        let content = pdf_edit::read_page_content(&base, PageId(0)).expect("page 0 parses");

        let found = image_at(&content, (110.0, 610.0)).expect("point is inside the target image");
        assert_eq!(
            found.resource_xobject_name(),
            Some(gen_fixtures::content_edit::TARGET_IMAGE_RESOURCE_NAME)
        );

        // The control image, painted elsewhere on the page, must not be hit
        // by a click aimed at the target.
        assert_ne!(
            found.resource_xobject_name(),
            Some(gen_fixtures::content_edit::CONTROL_IMAGE_RESOURCE_NAME)
        );
    }

    /// Hit-testing is the door every image gesture in this shell goes
    /// through — select, drag, resize, delete, replace all start with a
    /// click landing on an item. The inline fixture paints one of each kind
    /// on one page, so this asserts the door opens for both (T-204).
    #[test]
    fn image_at_finds_an_inline_image_the_same_way_it_finds_an_xobject() {
        let base = gen_fixtures::content_edit::build_inline_image_page_document();
        let content = pdf_edit::read_page_content(&base, PageId(0)).expect("page 0 parses");

        // The inline image: 100x100 at (100, 600), with no resource name to
        // identify it by — which is the whole distinction, and precisely
        // what hit-testing must not depend on.
        let inline = image_at(&content, (150.0, 650.0)).expect("inside the inline image");
        assert_eq!(inline.source, pdf_document::ImageSource::Inline);

        // The control XObject beside it: 50x30 at (300, 500).
        let control = image_at(&content, (310.0, 510.0)).expect("inside the control image");
        assert_eq!(
            control.resource_xobject_name(),
            Some(gen_fixtures::content_edit::CONTROL_IMAGE_RESOURCE_NAME)
        );
    }

    /// An inline image claims no name, so it can never make one unavailable
    /// — the first candidate is still free on a page that paints one.
    #[test]
    fn an_inline_image_does_not_take_an_xobject_resource_name() {
        let base = gen_fixtures::content_edit::build_inline_image_page_document();
        let content = pdf_edit::read_page_content(&base, PageId(0)).expect("page 0 parses");

        assert_eq!(unused_xobject_resource_name(&content, &[]), "XIns1");
    }

    #[test]
    fn ensure_page_content_reads_a_real_document_once_and_caches_it() {
        let base = gen_fixtures::build_multi_line_page_document(&["Hello world"]);
        let mut cache = None;

        let first = ensure_page_content(&mut cache, probe_of(&base), PageId(0), None)
            .expect("page 0 exists");
        assert_eq!(first.text_runs.len(), 1);
        assert_eq!(first.text_runs[0].text, "Hello world");
        assert!(cache.is_some());

        // A second call must not re-parse. We cannot observe "did not
        // re-parse" directly, but it must at least keep returning the same
        // snapshot from the now-populated cache.
        let second = ensure_page_content(&mut cache, probe_of(&base), PageId(0), None)
            .expect("still page 0");
        assert_eq!(second.text_runs[0].text, "Hello world");
    }

    // --- overlay_pending_content / ensure_page_content with pending edits --
    // (T-163 follow-up: content added since the last disk save is rendered
    // but was not clickable — see this module's own doc.)

    fn log_with(commands: Vec<Command>) -> EditLog {
        let mut document = pdf_document::Document::blank();
        let mut log = EditLog::new();
        for command in commands {
            log.apply(&mut document, command);
        }
        log
    }

    #[test]
    fn a_pending_insertion_becomes_clickable_with_a_synthetic_id() {
        let base = gen_fixtures::build_multi_line_page_document(&["Hello world"]);
        let mut cache = None;
        let inserted = run(0, 200.0, 200.0, 50.0, 12.0);
        let pending = log_with(vec![Command::InsertTextRun(inserted.clone())]);

        let content = ensure_page_content(&mut cache, probe_of(&base), PageId(0), Some(&pending))
            .expect("page 0 exists");

        let found = text_run_at(content, (210.0, 205.0)).expect("the inserted run is hit-tested");
        assert!(
            found.id.0 >= PENDING_ITEM_ID_BASE,
            "an inserted run must not keep the placeholder id its command carries"
        );
        assert_eq!(found.text, inserted.text);
    }

    #[test]
    fn two_pending_insertions_on_the_same_page_get_distinct_synthetic_ids() {
        let base = gen_fixtures::build_multi_line_page_document(&["Hello world"]);
        let mut cache = None;
        let pending = log_with(vec![
            Command::InsertTextRun(run(0, 200.0, 200.0, 50.0, 12.0)),
            Command::InsertTextRun(run(0, 200.0, 300.0, 50.0, 12.0)),
        ]);

        let content = ensure_page_content(&mut cache, probe_of(&base), PageId(0), Some(&pending))
            .expect("page 0 exists");

        let first = text_run_at(content, (210.0, 205.0)).expect("first insertion is hit-tested");
        let second = text_run_at(content, (210.0, 305.0)).expect("second insertion is hit-tested");
        assert_ne!(
            first.id, second.id,
            "two pending insertions must not collide on the placeholder id"
        );
    }

    /// A dragged run is rendered at its new spot the moment the refresh
    /// lands, so it has to be *clickable* there too — otherwise the text the
    /// user just moved answers clicks from where it used to be.
    #[test]
    fn a_pending_move_updates_an_existing_runs_bbox_for_hit_testing() {
        let base = gen_fixtures::build_multi_line_page_document(&["Hello world"]);
        let mut cache = None;
        let content = ensure_page_content(&mut cache, probe_of(&base), PageId(0), None)
            .expect("page 0 exists");
        let target = content.text_runs.first().expect("the line parses").clone();
        let inside_original = (
            target.bbox.x as f32 + 2.0,
            target.bbox.y as f32 + target.bbox.height as f32 / 2.0,
        );
        cache = None;
        let moved_to = Rect {
            x: target.bbox.x + 150.0,
            y: target.bbox.y - 200.0,
            ..target.bbox
        };
        let pending = log_with(vec![Command::MoveTextRun {
            item: target.clone(),
            to: moved_to,
        }]);

        let content = ensure_page_content(&mut cache, probe_of(&base), PageId(0), Some(&pending))
            .expect("page 0 exists");

        assert!(
            text_run_at(content, inside_original).is_none(),
            "the run must no longer hit-test where it used to be"
        );
        let found = text_run_at(
            content,
            (
                moved_to.x as f32 + 2.0,
                moved_to.y as f32 + moved_to.height as f32 / 2.0,
            ),
        )
        .expect("the run hit-tests at its pending position");
        assert_eq!(found.id, target.id);
        assert_eq!(found.text, target.text, "a move changes nothing it says");
        assert!(
            (found.bbox.width - target.bbox.width).abs() < 1e-6,
            "and nothing about how wide it is"
        );
    }

    #[test]
    fn a_pending_move_updates_an_existing_images_bbox_for_hit_testing() {
        let base = gen_fixtures::content_edit::build_roundtrip_image_page_document();
        let mut cache = None;
        let content = ensure_page_content(&mut cache, probe_of(&base), PageId(0), None)
            .expect("page 0 exists");
        let target = image_at(content, (110.0, 610.0))
            .expect("the fixture's target image parses")
            .clone();
        cache = None;
        let moved_to = Rect {
            x: 300.0,
            y: 100.0,
            ..target.bbox
        };
        let pending = log_with(vec![Command::MoveImage {
            item: target.clone(),
            to: moved_to,
        }]);

        let content = ensure_page_content(&mut cache, probe_of(&base), PageId(0), Some(&pending))
            .expect("page 0 exists");

        assert!(
            image_at(content, (110.0, 610.0)).is_none(),
            "the image must no longer hit-test at its pre-move position"
        );
        let found = image_at(content, (moved_to.x as f32 + 5.0, moved_to.y as f32 + 5.0))
            .expect("the image hit-tests at its pending position");
        assert_eq!(found.id, target.id);
    }

    #[test]
    fn a_pending_removal_hides_an_existing_image_from_hit_testing() {
        let base = gen_fixtures::content_edit::build_roundtrip_image_page_document();
        let mut cache = None;
        let content = ensure_page_content(&mut cache, probe_of(&base), PageId(0), None)
            .expect("page 0 exists");
        let target = image_at(content, (110.0, 610.0))
            .expect("the fixture's target image parses")
            .clone();
        cache = None;
        let pending = log_with(vec![Command::RemoveImage {
            item: target,
            source: None,
        }]);

        let content = ensure_page_content(&mut cache, probe_of(&base), PageId(0), Some(&pending))
            .expect("page 0 exists");

        assert!(
            image_at(content, (110.0, 610.0)).is_none(),
            "a pending removal must not still be a valid hit-test target"
        );
    }

    #[test]
    fn a_pending_replacement_updates_the_runs_text_for_hit_testing() {
        let base = gen_fixtures::build_multi_line_page_document(&["Hello world"]);
        let mut cache = None;
        let content = ensure_page_content(&mut cache, probe_of(&base), PageId(0), None)
            .expect("page 0 exists");
        let target = content
            .text_runs
            .first()
            .expect("the fixture has one run")
            .clone();
        cache = None;
        let pending = log_with(vec![Command::ReplaceTextRunContent {
            item: target.clone(),
            after: "Goodbye world".to_string(),
        }]);

        let content = ensure_page_content(&mut cache, probe_of(&base), PageId(0), Some(&pending))
            .expect("page 0 exists");

        let found = content
            .text_run(target.id)
            .expect("the replaced run is still on the page");
        assert_eq!(found.text, "Goodbye world");
    }

    /// The user-visible half of the same fix: a replacement long enough to
    /// outgrow the box the file still holds must be clickable — and outlined
    /// — over the text it actually shows, not over the run it replaced.
    #[test]
    fn a_pending_replacement_grows_the_box_the_click_lands_in() {
        let base = gen_fixtures::build_multi_line_page_document(&["Hi"]);
        let mut cache = None;
        let content = ensure_page_content(&mut cache, probe_of(&base), PageId(0), None)
            .expect("page 0 exists");
        let target = content
            .text_runs
            .first()
            .expect("the fixture has one run")
            .clone();
        // Comfortably past the right edge of the two-character original, and
        // comfortably inside the replacement.
        let past_the_original = (
            (target.bbox.x + target.bbox.width) as f32 + 5.0,
            (target.bbox.y + target.bbox.height / 2.0) as f32,
        );
        assert!(
            text_run_at(content, past_the_original).is_none(),
            "the point has to start outside the original box for this to prove anything"
        );
        cache = None;

        let pending = log_with(vec![Command::ReplaceTextRunContent {
            item: target.clone(),
            after: "Hello there, everyone".to_string(),
        }]);
        let content = ensure_page_content(&mut cache, probe_of(&base), PageId(0), Some(&pending))
            .expect("page 0 exists");

        let found = text_run_at(content, past_the_original)
            .expect("the replacement's own text is hit-tested");
        assert_eq!(found.id, target.id);
        assert!(found.bbox.width > target.bbox.width);
    }

    /// The insertion twin: the fixed 150pt box `open_insert_editor` places is
    /// a starting size, not what the typed text turns out to occupy.
    #[test]
    fn a_pending_insertion_is_measured_for_the_text_it_carries() {
        let base = gen_fixtures::build_multi_line_page_document(&["Hello world"]);
        let mut cache = None;
        let mut inserted = run(0, 200.0, 200.0, 150.0, 14.0);
        inserted.resource_font_name = "FIns1".to_string();
        inserted.text = "Hi".to_string();
        let pending = log_with(vec![Command::InsertTextRun(inserted)]);

        let content = ensure_page_content(&mut cache, probe_of(&base), PageId(0), Some(&pending))
            .expect("page 0 exists");

        let found = text_run_at(content, (205.0, 205.0)).expect("the insertion is hit-tested");
        assert!(
            found.bbox.width < 150.0,
            "\"Hi\" at 14pt is nowhere near the default box, got {}",
            found.bbox.width
        );
    }

    // --- pending_log_index ------------------------------------------------

    /// The round trip the amend path depends on: the id handed to a pending
    /// item leads back to the exact log entry that produced it.
    #[test]
    fn a_synthetic_id_leads_back_to_the_command_that_minted_it() {
        let base = gen_fixtures::build_multi_line_page_document(&["Hello world"]);
        let mut cache = None;
        let pending = log_with(vec![
            Command::InsertTextRun(run(0, 200.0, 200.0, 50.0, 12.0)),
            Command::InsertTextRun(run(0, 200.0, 300.0, 50.0, 12.0)),
        ]);

        let content = ensure_page_content(&mut cache, probe_of(&base), PageId(0), Some(&pending))
            .expect("page 0 exists");

        let first = text_run_at(content, (210.0, 205.0)).expect("first insertion is hit-tested");
        let second = text_run_at(content, (210.0, 305.0)).expect("second insertion is hit-tested");
        assert_eq!(pending_log_index(first.id), Some(0));
        assert_eq!(pending_log_index(second.id), Some(1));
    }

    #[test]
    fn pending_commands_targeting_a_different_page_are_ignored() {
        let base = gen_fixtures::build_multi_line_page_document(&["Hello world"]);
        let mut cache = None;
        let mut inserted = run(0, 200.0, 200.0, 50.0, 12.0);
        inserted.page = PageId(7);
        let pending = log_with(vec![Command::InsertTextRun(inserted)]);

        let content = ensure_page_content(&mut cache, probe_of(&base), PageId(0), Some(&pending))
            .expect("page 0 exists");

        assert!(text_run_at(content, (210.0, 205.0)).is_none());
    }

    // --- unused_font_resource_name / unused_xobject_resource_name (T-163) -

    fn empty_page() -> PageContent {
        PageContent {
            text_runs: Vec::new(),
            images: Vec::new(),
            paths: Vec::new(),
        }
    }

    #[test]
    fn an_empty_page_gets_the_first_candidate_name() {
        let content = empty_page();

        assert_eq!(unused_font_resource_name(&content, &[]), "FIns1");
        assert_eq!(unused_xobject_resource_name(&content, &[]), "XIns1");
    }

    #[test]
    fn a_taken_font_name_is_skipped_for_the_next_candidate() {
        let mut taken = run(1, 0.0, 0.0, 10.0, 10.0);
        taken.resource_font_name = "FIns1".to_string();
        let content = PageContent {
            text_runs: vec![taken],
            images: Vec::new(),
            paths: Vec::new(),
        };

        assert_eq!(unused_font_resource_name(&content, &[]), "FIns2");
    }

    #[test]
    fn a_taken_xobject_name_is_skipped_for_the_next_candidate() {
        let mut taken = image(1, 0.0, 0.0, 10.0, 10.0);
        taken.source = ImageSource::Resource("XIns1".to_string());
        let content = PageContent {
            text_runs: Vec::new(),
            images: vec![taken],
            paths: Vec::new(),
        };

        assert_eq!(unused_xobject_resource_name(&content, &[]), "XIns2");
    }

    /// Font names and XObject names are independent namespaces in
    /// `/Resources`, so a name taken in one must not influence the other.
    #[test]
    fn font_and_xobject_naming_do_not_interfere_with_each_other() {
        let mut taken_font = run(1, 0.0, 0.0, 10.0, 10.0);
        taken_font.resource_font_name = "FIns1".to_string();
        let content = PageContent {
            text_runs: vec![taken_font],
            images: Vec::new(),
            paths: Vec::new(),
        };

        assert_eq!(unused_xobject_resource_name(&content, &[]), "XIns1");
    }

    // --- reserved_*_resource_names (queued-but-unsaved insertions) --------

    /// The case the base document cannot answer on its own: a second
    /// insertion made before any save must not reuse the name the first one
    /// already claimed, even though `PageContent` — parsed from bytes that
    /// predate both — still shows the page as empty.
    #[test]
    fn a_name_claimed_by_a_queued_insertion_is_skipped() {
        let content = empty_page();
        let reserved = vec!["XIns1".to_string()];

        assert_eq!(unused_xobject_resource_name(&content, &reserved), "XIns2");
    }

    #[test]
    fn a_font_name_claimed_by_a_queued_insertion_is_skipped() {
        let content = empty_page();
        let reserved = vec!["FIns1".to_string()];

        assert_eq!(unused_font_resource_name(&content, &reserved), "FIns2");
    }

    /// Both sources of "taken" have to compose: the page already paints
    /// `FIns1`, the log already claims `FIns2`, so the next free name is
    /// `FIns3`.
    #[test]
    fn page_content_and_queued_insertions_are_both_honoured() {
        let mut painted = run(1, 0.0, 0.0, 10.0, 10.0);
        painted.resource_font_name = "FIns1".to_string();
        let content = PageContent {
            text_runs: vec![painted],
            images: Vec::new(),
            paths: Vec::new(),
        };
        let reserved = vec!["FIns2".to_string()];

        assert_eq!(unused_font_resource_name(&content, &reserved), "FIns3");
    }

    #[test]
    fn queued_text_and_image_insertions_report_the_names_they_claim() {
        let mut inserted_run = run(1, 0.0, 0.0, 10.0, 10.0);
        inserted_run.resource_font_name = "FIns1".to_string();
        let mut inserted_image = image(1, 0.0, 0.0, 10.0, 10.0);
        inserted_image.source = ImageSource::Resource("XIns1".to_string());

        let mut document = pdf_document::Document::blank();
        let mut log = EditLog::new();
        log.apply(&mut document, Command::InsertTextRun(inserted_run));
        log.apply(
            &mut document,
            Command::InsertImage {
                item: inserted_image,
                source: None,
            },
        );

        assert_eq!(reserved_font_resource_names(&log), vec!["FIns1"]);
        assert_eq!(reserved_xobject_resource_names(&log), vec!["XIns1"]);
    }

    /// Removing an image leaves its XObject registered so undo can repaint
    /// it, so the name stays occupied even though nothing paints it any more
    /// — and `PageContent`, which only reports what is painted, cannot see
    /// that.
    #[test]
    fn a_queued_removal_still_reserves_its_xobject_name() {
        let mut removed = image(1, 0.0, 0.0, 10.0, 10.0);
        removed.source = ImageSource::Resource("XIns1".to_string());

        let mut document = pdf_document::Document::blank();
        let mut log = EditLog::new();
        log.apply(
            &mut document,
            Command::RemoveImage {
                item: removed,
                source: None,
            },
        );

        assert_eq!(reserved_xobject_resource_names(&log), vec!["XIns1"]);
        assert_eq!(
            unused_xobject_resource_name(&empty_page(), &reserved_xobject_resource_names(&log)),
            "XIns2"
        );
    }

    /// Annotation commands share the log with content commands, and claim no
    /// page resource at all — reserving a name for one would push every
    /// insertion onto a higher suffix for no reason.
    #[test]
    fn commands_that_claim_no_resource_reserve_nothing() {
        let mut document = pdf_document::Document::blank();
        let mut log = EditLog::new();
        log.apply(
            &mut document,
            Command::RotatePage {
                page: PageId(0),
                delta_degrees: 90,
            },
        );

        assert!(reserved_font_resource_names(&log).is_empty());
        assert!(reserved_xobject_resource_names(&log).is_empty());
    }

    /// A page whose object cannot be read must not leave "no content"
    /// behind in the cache: the next call has to try again rather than
    /// report an empty page forever.
    ///
    /// The unreachable *page id* case this used to cover moved out of this
    /// function entirely — `super::page_probe` refuses a page the model or
    /// the source registry cannot account for, so a probe never reaches here
    /// naming one. What is left is the failure a probe cannot rule out: an
    /// object the parse itself rejects.
    #[test]
    fn ensure_page_content_reports_an_unreadable_page_without_caching_the_failure() {
        let base = gen_fixtures::build_multi_line_page_document(&["Hello world"]);
        let probe = PageProbe {
            document: &base,
            object: (9999, 0),
        };
        let mut cache = None;

        ensure_page_content(&mut cache, probe, PageId(0), None)
            .expect_err("object 9999 is not in the document");
        assert!(cache.is_none());
    }
}

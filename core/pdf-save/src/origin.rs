//! Which document, and which object inside it, hold a model page's bytes.
//!
//! Everything that reads or probes a page's *content* used to answer this
//! question the same way: walk the base document's pages and take the
//! `PageId`-th one. That works for exactly as long as a `PageId` is a
//! position in the base document — which stops being true the moment a page
//! is imported. An imported page's bytes are in the PDF it came from, and its
//! id was allocated past every base page's; a positional walk either fails or,
//! worse, finds an unrelated base page.
//!
//! So the resolution moves here, where the model's own `PageOrigin` answers
//! it, and the parsing crates (`pdf-edit`) take an object id from a caller
//! that knows rather than deriving one from a position they cannot check.
//!
//! Batch PDF assembly §6.

use std::collections::{BTreeMap, HashMap};

use lopdf::ObjectId;
use pdf_document::{Command, ContentItemId, Document, PageContent, PageId, PageOrigin};
use pdf_edit::{ImageFrame, ImageTurn, PastedClips, PendingPage};
use pdf_manip::LopdfDocument;

use crate::as_written::{AsWritten, Traced};
use crate::bridge::ImportedSources;
use crate::content::writes_on;
use crate::error::SaveError;

/// Where a model page's content lives.
#[derive(Debug, Clone, Copy)]
pub enum PageBacking<'a> {
    /// The page's bytes are `object` in `document` — the base document for a
    /// page that came from the opened file, the source PDF for an imported
    /// one.
    Object {
        document: &'a LopdfDocument,
        object: ObjectId,
    },
    /// A blank page the model inserted. It has no backing bytes at all: it
    /// only becomes an object when a save materializes it.
    Empty,
}

/// Resolves `page` to the document and object that hold its content.
///
/// Fails rather than guesses in every case where the answer is unknown: a
/// `PageId` the model does not carry, an imported page whose source the
/// caller did not supply, or a page index past the end of the document that
/// was supposed to contain it. A content read that silently landed on the
/// wrong page would record an edit against bytes the user never saw.
pub fn page_backing<'a>(
    document: &Document,
    page: PageId,
    base: &'a LopdfDocument,
    sources: ImportedSources<'_, 'a>,
) -> Result<PageBacking<'a>, SaveError> {
    let origin = document
        .pages
        .iter()
        .find(|candidate| candidate.id == page)
        .map(|candidate| candidate.origin)
        .ok_or(SaveError::InvalidSaveRequest(
            "page id is not present in the document",
        ))?;
    origin_backing(origin, base, sources, object_at)
}

/// [`page_backing`] for a caller asking about many pages. Finding a page
/// walks its document's page tree, so each document is walked once and its
/// pages kept.
pub(crate) struct PageBackings<'s, 'a> {
    base: &'a LopdfDocument,
    sources: ImportedSources<'s, 'a>,
    origins: HashMap<PageId, PageOrigin>,
    /// The pages of each document asked about, by its address.
    trees: HashMap<*const LopdfDocument, BTreeMap<u32, ObjectId>>,
}

impl<'s, 'a> PageBackings<'s, 'a> {
    pub(crate) fn new(
        document: &Document,
        base: &'a LopdfDocument,
        sources: ImportedSources<'s, 'a>,
    ) -> Self {
        Self {
            base,
            sources,
            origins: document
                .pages
                .iter()
                .map(|page| (page.id, page.origin))
                .collect(),
            trees: HashMap::new(),
        }
    }

    pub(crate) fn of(&mut self, page: PageId) -> Result<PageBacking<'a>, SaveError> {
        let origin = *self
            .origins
            .get(&page)
            .ok_or(SaveError::InvalidSaveRequest(
                "page id is not present in the document",
            ))?;
        let trees = &mut self.trees;
        origin_backing(origin, self.base, self.sources, |document, index| {
            trees
                .entry(std::ptr::from_ref(document))
                .or_insert_with(|| document.as_lopdf().get_pages())
                .get(&(index + 1))
                .copied()
        })
    }
}

/// The document and object `origin` names, the object looked up by `find`.
fn origin_backing<'a>(
    origin: PageOrigin,
    base: &'a LopdfDocument,
    sources: ImportedSources<'_, 'a>,
    mut find: impl FnMut(&LopdfDocument, u32) -> Option<ObjectId>,
) -> Result<PageBacking<'a>, SaveError> {
    match origin {
        PageOrigin::Blank => Ok(PageBacking::Empty),
        PageOrigin::Base { page_index } => Ok(PageBacking::Object {
            document: base,
            object: find(base, page_index).ok_or(SaveError::InvalidSaveRequest(
                "base page index is past the end of the opened document",
            ))?,
        }),
        PageOrigin::Imported { source, page_index } => {
            let imported = sources.get(source).ok_or(SaveError::InvalidSaveRequest(
                "imported page names a source this save was not given",
            ))?;
            Ok(PageBacking::Object {
                document: imported,
                object: find(imported, page_index).ok_or(SaveError::InvalidSaveRequest(
                    "imported page index is past the end of its source document",
                ))?,
            })
        }
    }
}

/// The page object at a zero-based index, or `None` past the end. lopdf keys
/// its page map by 1-based page *number*, which is the only place that
/// off-by-one belongs.
fn object_at(document: &LopdfDocument, page_index: u32) -> Option<ObjectId> {
    document
        .as_lopdf()
        .get_pages()
        .get(&(page_index + 1))
        .copied()
}

/// Reads a page's text runs and images through its origin — the read every
/// shell should be making, and the one that reaches an imported page.
///
/// The returned items are stamped with `page`, the id the *model* uses, not
/// with the position the bytes occupy in whichever document supplied them.
/// That is what lets an edit recorded here be replayed at save time against
/// the page the graft produces (`content::replay_content_edits`).
///
/// A blank page reads as empty rather than as an error: it genuinely paints
/// nothing, and a shell asking what is on it deserves that answer instead of
/// a failure it has to special-case.
///
/// Like [`crate::read_page_content`], the ids are positions in a parse of the
/// bytes as they stand now. Re-read after a save before acting on them again.
pub fn read_page_content_of(
    document: &Document,
    page: PageId,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
) -> Result<PageContent, SaveError> {
    match page_backing(document, page, base, sources)? {
        PageBacking::Empty => Ok(PageContent::default()),
        PageBacking::Object {
            document: backing,
            object,
        } => {
            pdf_edit::read_page_object_content(backing.as_lopdf(), object, page).map_err(Into::into)
        }
    }
}

/// [`read_page_content_of`] as the reader sees the page: the parse, with every
/// page-content edit still pending in `document`'s `EditLog` layered on top
/// (`pdf_edit::overlay_pending_content`).
///
/// This is the read to hit-test with. The preview a shell draws already
/// paints pending edits, so the parse alone describes a page nobody can see
/// any more: a retyped run with its old text and its old box. Items that
/// exist only because of a pending insertion carry a synthetic id
/// (`pdf_edit::PENDING_ITEM_ID_BASE`); a retyped run keeps its real one.
///
/// A blank page the model inserted has no bytes to parse, but what was queued
/// on it — text inserted, an image placed, a clip pasted — is still pending
/// content the preview paints, so it is overlaid all the same, measured
/// against a stand-in for the page the save will write
/// ([`blank_page_stand_in`]).
pub fn read_pending_page_content_of(
    document: &Document,
    page: PageId,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
) -> Result<PageContent, SaveError> {
    PendingReader::new(document, base, sources).read(page)
}

/// [`read_pending_page_content_of`] for a caller reading many pages: each
/// document's page tree is walked once, and each clip in the queue opened
/// once however many pages it was repeated on.
pub struct PendingReader<'s, 'a> {
    document: &'s Document,
    backings: PageBackings<'s, 'a>,
    clips: PastedClips,
}

impl<'s, 'a> PendingReader<'s, 'a> {
    pub fn new(
        document: &'s Document,
        base: &'a LopdfDocument,
        sources: ImportedSources<'s, 'a>,
    ) -> Self {
        Self {
            document,
            backings: PageBackings::new(document, base, sources),
            clips: PastedClips::default(),
        }
    }

    pub fn read(&mut self, page: PageId) -> Result<PageContent, SaveError> {
        let backing = self.backings.of(page)?;
        on_backing(self.document, page, backing, &mut self.clips, |page| {
            page.content
        })
    }

    /// What of [`Self::read`] the queue adds to the page — the items with a
    /// synthetic id (`pdf_edit::PENDING_ITEM_ID_BASE`) — without parsing
    /// what the page holds in the file, which is most of the work.
    pub fn read_added(&mut self, page: PageId) -> Result<PageContent, SaveError> {
        let PageBacking::Object { document, object } = self.backings.of(page)? else {
            return self.read(page);
        };
        let (none, pending) = (PageContent::default(), &self.document.pending_edits);
        let (document, clips) = (document.as_lopdf(), &mut self.clips);
        Ok(PendingPage::read(none, pending, page, document, object, clips).content)
    }
}

/// Whether an edit in `document`'s queue may change what `page` paints. Where
/// none does, the page is the same before and after the queue is written, and
/// its items keep their ids.
pub fn has_pending_content(document: &Document, page: PageId) -> bool {
    let entries = document.pending_edits.entries().iter();
    let mut entries = entries.flat_map(|entry| match entry {
        Command::Batch(children) => children.as_slice(),
        single => std::slice::from_ref(single),
    });
    entries.any(|entry| match entry {
        Command::AddWatermark(watermark) | Command::RemoveWatermark(watermark) => {
            watermark.pages.contains(&page)
        }
        entry => writes_on(entry, page),
    })
}

/// [`image_frames_of`], for how each image is turned alone.
pub fn image_turns_of(
    document: &Document,
    page: PageId,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
) -> Result<HashMap<ContentItemId, ImageTurn>, SaveError> {
    let frames = image_frames_of(document, page, base, sources)?;
    Ok(frames
        .into_iter()
        .map(|(id, frame)| (id, frame.turn()))
        .collect())
}

/// How the whole of each image of `page` lies on it as the reader sees it and
/// what of it is hidden, by the ids [`read_pending_page_content_of`] gives
/// them. Read from the matrix that paints the image with every pending edit
/// taken in, so it is the same before a save, after it, and for a picture
/// that came turned in the file. An image whose matrix cannot be read is left
/// out.
pub fn image_frames_of(
    document: &Document,
    page: PageId,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
) -> Result<HashMap<ContentItemId, ImageFrame>, SaveError> {
    on_pending_page(document, page, base, sources, |mut page| {
        let ids: Vec<_> = page.content.images.iter().map(|image| image.id).collect();
        ids.into_iter()
            .filter_map(|id| Some((id, page.image_frame(id)?)))
            .collect()
    })
}

/// `ask`s about `page` as the reader sees it: see
/// [`read_pending_page_content_of`].
pub(crate) fn on_pending_page<T>(
    document: &Document,
    page: PageId,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    ask: impl FnOnce(PendingPage<'_>) -> T,
) -> Result<T, SaveError> {
    let backing = page_backing(document, page, base, sources)?;
    on_backing(document, page, backing, &mut PastedClips::default(), ask)
}

/// [`on_pending_page`] of a page whose bytes are at `backing`.
fn on_backing<T>(
    document: &Document,
    page: PageId,
    backing: PageBacking<'_>,
    clips: &mut PastedClips,
    ask: impl FnOnce(PendingPage<'_>) -> T,
) -> Result<T, SaveError> {
    let pending = &document.pending_edits;
    match backing {
        PageBacking::Empty => {
            let (stand_in, object) = blank_page_stand_in(document, page)?;
            let (content, stand_in) = (PageContent::default(), stand_in.as_lopdf());
            Ok(ask(PendingPage::read(
                content, pending, page, stand_in, object, clips,
            )))
        }
        PageBacking::Object {
            document: backing,
            object,
        } => {
            let backing = backing.as_lopdf();
            let content = pdf_edit::read_page_object_content(backing, object, page)?;
            Ok(ask(PendingPage::read(
                content, pending, page, backing, object, clips,
            )))
        }
    }
}

/// A one-page document holding the empty page a save writes for the blank
/// model page `page` (`pdf_manip::insert_blank_page`, as the save's page-ops
/// step calls it), and that page's object.
///
/// Pending content on a blank page is measured against it: it has no
/// resources, so an inserted run is measured in the inserted font — exactly
/// what the save will write it in.
pub(crate) fn blank_page_stand_in(
    document: &Document,
    page: PageId,
) -> Result<(LopdfDocument, ObjectId), SaveError> {
    let model_page = document
        .pages
        .iter()
        .find(|candidate| candidate.id == page)
        .ok_or(SaveError::InvalidSaveRequest(
            "page id is not present in the document",
        ))?;
    let (size, orientation) = (model_page.size, model_page.orientation);
    let stand_in = pdf_manip::insert_blank_page(
        &pdf_manip::create_blank_document(size, orientation),
        0,
        size,
        orientation,
    )?;
    let object = object_at(&stand_in, 0).ok_or(SaveError::InvalidSaveRequest(
        "a blank page stand-in has no page",
    ))?;
    Ok((stand_in, object))
}

/// Whether `page` is a blank page the model inserted, with no bytes behind
/// it until a save writes it. `false` for a page the model does not carry.
pub(crate) fn is_blank_page(document: &Document, page: PageId) -> bool {
    document
        .pages
        .iter()
        .any(|candidate| candidate.id == page && candidate.origin == PageOrigin::Blank)
}

/// The page a save writes for the blank model page `page`, and its object:
/// [`blank_page_stand_in`] with every page-content edit pending on `page`
/// written into it, in log order, by the save's own replay
/// (`content::replay_content_edits`).
///
/// What [`read_pending_page_content_of`] overlays as pending items with
/// synthetic ids are real items here, with the names the save gives them —
/// a pasted resource under its `/VClip{n}` name — so an operation that needs
/// bytes (a copy, an image-replacement probe) reads them from this page.
/// The checkpoint other pages use to get the same bytes is never available
/// on a blank page: the page's own insertion is not a content edit.
pub(crate) fn written_blank_page(
    document: &Document,
    page: PageId,
) -> Result<(LopdfDocument, ObjectId), SaveError> {
    let (mut written, object) = blank_page_stand_in(document, page)?;
    crate::content::replay_page_content_edits(written.as_lopdf_mut(), document, page, object)?;
    Ok((written, object))
}

/// The batch that retypes the text block `runs` make up to `text`: a one-line
/// block as [`pdf_edit::retype_block`] builds it, a paragraph wrapped to its
/// width by [`pdf_edit::retype_paragraph`], measured in the fonts of the
/// page's origin.
///
/// `runs` are the block's runs as the reader sees them
/// ([`read_pending_page_content_of`]), all on one page; `None` when there are
/// none.
pub fn retype_text_block_of(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    runs: &[pdf_document::TextRun],
    text: &str,
    with_inserted_font: bool,
) -> Result<Option<pdf_document::Command>, SaveError> {
    let Some(first) = runs.first() else {
        return Ok(None);
    };
    if let Some((page, object, runs)) = resized_page(document, base, sources, runs)? {
        return pdf_edit::retype_paragraph(&page, object, &runs, text, with_inserted_font)
            .map_err(Into::into);
    }
    match page_backing(document, first.page, base, sources)? {
        PageBacking::Empty => Ok(pdf_edit::retype_block(runs, text, with_inserted_font)),
        PageBacking::Object {
            document: backing,
            object,
        } => pdf_edit::retype_paragraph(backing.as_lopdf(), object, runs, text, with_inserted_font)
            .map_err(Into::into),
    }
}

/// The `/BaseFont` name of every font a page's resources declare, resolved
/// through the page's origin — the [`crate::page_font_families`] an overlay
/// should use once a session can hold imported pages.
pub fn page_font_families_of(
    document: &Document,
    page: PageId,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
) -> Result<std::collections::BTreeMap<String, String>, SaveError> {
    match page_backing(document, page, base, sources)? {
        PageBacking::Empty => Ok(std::collections::BTreeMap::new()),
        PageBacking::Object {
            document: backing,
            object,
        } => pdf_edit::page_object_font_families(backing.as_lopdf(), object).map_err(Into::into),
    }
}

/// Whether `run` is a text the queue adds in a look of its own.
fn is_painted(document: &Document, run: &pdf_document::TextRun) -> bool {
    pdf_edit::pending_log_index(run.id)
        .and_then(|index| document.pending_edits.entries().get(index))
        .is_some_and(|entry| matches!(entry, pdf_document::Command::InsertPaintedText { .. }))
}

/// Whether an edit in the queue writes `run` in a font of another family, so
/// that the file no longer says what it is in.
pub(crate) fn is_given_a_family(document: &Document, run: &pdf_document::TextRun) -> bool {
    use pdf_document::Command;
    let gives = |command: &Command| match command {
        Command::SetTextStyle {
            texts,
            family: Some(_),
            ..
        } => (texts.iter().flat_map(|text| text.runs()))
            .any(|held| held.id == run.id && held.page == run.page),
        _ => false,
    };
    (document.pending_edits.entries().iter()).any(|entry| match entry {
        Command::Batch(children) => children.iter().any(gives),
        single => gives(single),
    })
}

/// The page of `runs` with the queue written, and the runs as it names them,
/// when an edit in the queue gave one of them a font, a size or a colour: the file
/// has the ones it had before. So too when one is a new text with a look of its
/// own ([`is_painted`]), which no file has. `None` when neither is so, or the
/// page is blank and holds no such text.
///
/// It takes a copy of the document, so it is for when text is opened or
/// recorded, and not for every refresh.
#[allow(clippy::type_complexity)]
fn resized_page(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    runs: &[pdf_document::TextRun],
) -> Result<Option<(lopdf::Document, ObjectId, Vec<pdf_document::TextRun>)>, SaveError> {
    use pdf_document::Command;
    let is_one = |held: &pdf_document::TextRun| {
        (runs.iter()).any(|run| run.id == held.id && run.page == held.page)
    };
    let gives_style = |command: &Command| match command {
        Command::SetTextStyle { texts, .. } => {
            texts.iter().flat_map(|text| text.runs()).any(is_one)
        }
        _ => false,
    };
    let resized = (document.pending_edits.entries().iter()).any(|entry| match entry {
        Command::Batch(children) => children.iter().any(gives_style),
        single => gives_style(single),
    });
    let is_painted = runs.iter().any(|run| is_painted(document, run));
    let Some(first) = runs.first().filter(|_| resized || is_painted) else {
        return Ok(None);
    };
    let (page, object) =
        match crate::content::page_after_pending(document, base, sources, first.page)? {
            Some(written) => written,
            None if is_painted => {
                let (written, object) = written_blank_page(document, first.page)?;
                (written.as_lopdf().clone(), object)
            }
            None => return Ok(None),
        };
    let written = pdf_edit::read_page_object_content(&page, object, first.page)?;
    let backing = (&page, object);
    let as_written = AsWritten::new(
        document,
        base,
        sources,
        first.page,
        backing,
        written.text_runs,
    );
    // One made bold or italic can be written in another font. One that is not
    // to be told is looked for as it is held, and not found.
    let runs = (runs.iter())
        .map(|run| match (as_written.find(run), as_written.trace(run)) {
            (Some(found), _) => found,
            (None, Traced::At(found)) => pdf_document::TextRun {
                id: run.id,
                ..found
            },
            (None, _) => run.clone(),
        })
        .collect();
    Ok(Some((page, object, runs)))
}

/// How `run` looks on its page, read through the page's origin — what a
/// shell's editor needs to draw typed text in the run's own font, size and
/// colour ([`pdf_edit::text_run_style`]), with a size or colour still in the
/// queue. `None` for a page with no content.
pub fn text_run_style_of(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    run: &pdf_document::TextRun,
) -> Result<Option<pdf_edit::TextRunStyle>, SaveError> {
    let runs = std::slice::from_ref(run);
    if let Some((page, object, runs)) = resized_page(document, base, sources, runs)? {
        return pdf_edit::text_run_style(&page, object, &runs[0])
            .map(Some)
            .map_err(Into::into);
    }
    match page_backing(document, run.page, base, sources)? {
        PageBacking::Empty => Ok(None),
        PageBacking::Object {
            document: backing,
            object,
        } => pdf_edit::text_run_style(backing.as_lopdf(), object, run)
            .map(Some)
            .map_err(Into::into),
    }
}

/// How `run` looks — bold, italic — and which of those can be taken off it,
/// read through the page's origin ([`pdf_edit::text_run_look`]). What a
/// shell's bold / italic toggles show before the reader presses one. `None`
/// for a page with no content.
pub fn text_run_look_of(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    run: &pdf_document::TextRun,
) -> Result<Option<pdf_edit::RunLook>, SaveError> {
    if is_painted(document, run) || is_given_a_family(document, run) {
        let runs = std::slice::from_ref(run);
        if let Some((page, object, runs)) = resized_page(document, base, sources, runs)? {
            match pdf_edit::text_run_look(&page, object, &runs[0]) {
                // That page does not always tell which run it is.
                Err(pdf_edit::EditError::ItemNotFound(_)) if !is_painted(document, run) => {}
                look => return Ok(Some(look?)),
            }
        }
    }
    match page_backing(document, run.page, base, sources)? {
        PageBacking::Empty => Ok(None),
        PageBacking::Object {
            document: backing,
            object,
        } => pdf_edit::text_run_look(backing.as_lopdf(), object, run)
            .map(Some)
            .map_err(Into::into),
    }
}

/// The runs of `page` as the file has it with the lines that go with them
/// ([`pdf_edit::run_lines`]), read through the page's origin.
pub(crate) fn run_lines_of(
    document: &Document,
    page: PageId,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
) -> Result<Vec<(pdf_document::ContentItemId, pdf_document::ContentItemId)>, SaveError> {
    match page_backing(document, page, base, sources)? {
        PageBacking::Empty => Ok(Vec::new()),
        PageBacking::Object {
            document: backing,
            object,
        } => Ok(pdf_edit::run_lines(backing.as_lopdf(), object)?),
    }
}

/// The font program embedded for `run`'s font, read through the page's
/// origin ([`pdf_edit::text_run_font_program`]). `None` for a font that
/// embeds none, and for a page with no content.
pub fn text_run_font_program_of(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    run: &pdf_document::TextRun,
) -> Result<Option<pdf_edit::FontProgram>, SaveError> {
    if is_painted(document, run) || is_given_a_family(document, run) {
        let runs = std::slice::from_ref(run);
        if let Some((page, object, runs)) = resized_page(document, base, sources, runs)? {
            match pdf_edit::text_run_font_program(&page, object, &runs[0]) {
                // That page does not always tell which run it is.
                Err(pdf_edit::EditError::ItemNotFound(_)) if !is_painted(document, run) => {}
                program => return Ok(program?),
            }
        }
    }
    match page_backing(document, run.page, base, sources)? {
        PageBacking::Empty => Ok(None),
        PageBacking::Object {
            document: backing,
            object,
        } => pdf_edit::text_run_font_program(backing.as_lopdf(), object, run).map_err(Into::into),
    }
}

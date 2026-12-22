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

use std::collections::HashMap;

use lopdf::ObjectId;
use pdf_document::{ContentItemId, Document, PageContent, PageId, PageOrigin};
use pdf_edit::{ImageTurn, PendingPage};
use pdf_manip::LopdfDocument;

use crate::bridge::ImportedSources;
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

    match origin {
        PageOrigin::Blank => Ok(PageBacking::Empty),
        PageOrigin::Base { page_index } => Ok(PageBacking::Object {
            document: base,
            object: object_at(base, page_index).ok_or(SaveError::InvalidSaveRequest(
                "base page index is past the end of the opened document",
            ))?,
        }),
        PageOrigin::Imported { source, page_index } => {
            let imported = sources.get(source).ok_or(SaveError::InvalidSaveRequest(
                "imported page names a source this save was not given",
            ))?;
            Ok(PageBacking::Object {
                document: imported,
                object: object_at(imported, page_index).ok_or(SaveError::InvalidSaveRequest(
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
    if document.pending_edits.entries().is_empty() {
        return read_page_content_of(document, page, base, sources);
    }
    on_pending_page(document, page, base, sources, |page| page.content)
}

/// How each image of `page` lies on it as the reader sees it, by the ids
/// [`read_pending_page_content_of`] gives them. Read from the matrix that
/// paints the image with every pending edit taken in, so it is the same
/// before a save, after it, and for a picture that came turned in the file.
/// An image whose matrix cannot be read is left out.
pub fn image_turns_of(
    document: &Document,
    page: PageId,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
) -> Result<HashMap<ContentItemId, ImageTurn>, SaveError> {
    on_pending_page(document, page, base, sources, |mut page| {
        let ids: Vec<_> = page.content.images.iter().map(|image| image.id).collect();
        ids.into_iter()
            .filter_map(|id| Some((id, page.image_turn(id)?)))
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
    let pending = &document.pending_edits;
    match page_backing(document, page, base, sources)? {
        PageBacking::Empty => {
            let (stand_in, object) = blank_page_stand_in(document, page)?;
            let (content, stand_in) = (PageContent::default(), stand_in.as_lopdf());
            Ok(ask(PendingPage::read(
                content, pending, page, stand_in, object,
            )))
        }
        PageBacking::Object {
            document: backing,
            object,
        } => {
            let backing = backing.as_lopdf();
            let content = pdf_edit::read_page_object_content(backing, object, page)?;
            Ok(ask(PendingPage::read(
                content, pending, page, backing, object,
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
fn blank_page_stand_in(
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

/// How `run` looks on its page, read through the page's origin — what a
/// shell's editor needs to draw typed text in the run's own font, size and
/// colour ([`pdf_edit::text_run_style`]). `None` for a page with no content.
pub fn text_run_style_of(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    run: &pdf_document::TextRun,
) -> Result<Option<pdf_edit::TextRunStyle>, SaveError> {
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

/// The font program embedded for `run`'s font, read through the page's
/// origin ([`pdf_edit::text_run_font_program`]). `None` for a font that
/// embeds none, and for a page with no content.
pub fn text_run_font_program_of(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    run: &pdf_document::TextRun,
) -> Result<Option<pdf_edit::FontProgram>, SaveError> {
    match page_backing(document, run.page, base, sources)? {
        PageBacking::Empty => Ok(None),
        PageBacking::Object {
            document: backing,
            object,
        } => pdf_edit::text_run_font_program(backing.as_lopdf(), object, run).map_err(Into::into),
    }
}

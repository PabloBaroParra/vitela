//! The pdfium work itself, as plain synchronous functions over
//! `&mut PdfiumState`.
//!
//! Every function here runs to completion on the calling thread and knows
//! nothing about how it was scheduled. Native builds call them from inside
//! the pdfium actor's jobs (`renderer.rs`); wasm32 builds, which have no
//! threads, call them directly (`sync_renderer.rs`), where the Web Worker
//! hosting the module is the actor. Keeping the work out of the closures is
//! what lets both front ends share one implementation.

mod raster;
mod text;

use std::ops::Range;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

use pdfium_render::prelude::{
    PdfDocument, PdfPage, PdfPageRenderRotation, PdfiumError, PdfiumInternalError,
};

use crate::error::RenderError;
use crate::selection::{PageGeometry, PageRotation};
use crate::state::{DocHandle, PdfiumState};

pub use raster::full_page_raster_fits;
#[cfg(target_arch = "wasm32")]
pub(crate) use raster::{render_page_bitmap, render_page_tiles_bitmaps};
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use raster::{render_page_job, render_page_tiles_job};
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use text::search_pages_job;
pub(crate) use text::{search_job, text_runs_job};

pub(crate) fn map_pdfium_error(err: PdfiumError) -> RenderError {
    if let PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) = &err {
        RenderError::InvalidPassword
    } else {
        RenderError::OpenDocument(err.to_string())
    }
}

/// Opens a document from a filesystem path. Native only: the web has no
/// paths, and pdfium-render has no `load_pdf_from_file` on wasm32.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn open_from_path_job(
    state: &mut PdfiumState,
    path: &Path,
    password: Option<&str>,
) -> Result<DocHandle, RenderError> {
    let document = state
        .pdfium
        .load_pdf_from_file(path, password)
        .map_err(map_pdfium_error)?;
    Ok(state.insert_document(document))
}

/// Opens a document from an in-memory buffer. Ownership of `bytes` goes to
/// pdfium (`load_pdf_from_byte_vec`), which keeps it alive for the
/// document's lifetime.
pub(crate) fn open_from_bytes_job(
    state: &mut PdfiumState,
    bytes: Vec<u8>,
    password: Option<&str>,
) -> Result<DocHandle, RenderError> {
    let document = state
        .pdfium
        .load_pdf_from_byte_vec(bytes, password)
        .map_err(map_pdfium_error)?;
    Ok(state.insert_document(document))
}

/// Looks up an open document, or reports the handle as unknown.
pub(crate) fn document(
    state: &PdfiumState,
    doc: DocHandle,
) -> Result<&PdfDocument<'static>, RenderError> {
    state
        .documents
        .get(&doc.0)
        .ok_or(RenderError::DocumentNotFound)
}

/// Loads one page (`FPDF_LoadPage`, which parses its content stream).
pub(crate) fn page<'a>(
    document: &'a PdfDocument<'static>,
    page_index: u32,
) -> Result<PdfPage<'a>, RenderError> {
    document
        .pages()
        .get(page_index as i32)
        .map_err(|_| RenderError::PageIndexOutOfBounds(page_index))
}

pub(crate) fn page_size_job(
    state: &mut PdfiumState,
    doc: DocHandle,
    page_index: u32,
) -> Result<(f32, f32), RenderError> {
    let document = document(state, doc)?;
    let page = page(document, page_index)?;
    Ok((page.width().value, page.height().value))
}

pub(crate) fn page_count_job(state: &mut PdfiumState, doc: DocHandle) -> Result<u32, RenderError> {
    Ok(document(state, doc)?.pages().len() as u32)
}

/// Every page's size in points, already turned by its `/Rotate`, without
/// loading a single page.
///
/// `FPDF_GetPageSizeByIndexF` reads the page dictionary's boxes and turn and
/// stops there; [`page_geometry_job`] loads each page, which parses its
/// content stream — about 11 ms against 184 ms on a 1600-page document. The
/// price is the turn itself, which pdfium only reports for a loaded page.
pub(crate) fn page_sizes_job(
    state: &mut PdfiumState,
    doc: DocHandle,
) -> Result<Vec<(f32, f32)>, RenderError> {
    let sizes = document(state, doc)?
        .pages()
        .page_sizes()
        .map_err(|error| RenderError::OpenDocument(error.to_string()))?;
    Ok(sizes
        .iter()
        .map(|size| (size.width().value, size.height().value))
        .collect())
}

pub(crate) fn page_geometry_job(
    state: &mut PdfiumState,
    doc: DocHandle,
) -> Result<Vec<PageGeometry>, RenderError> {
    page_geometry_pages_job(state, doc, 0..u32::MAX)?
        .into_iter()
        .collect()
}

/// [`page_geometry_job`] for the pages in `pages` only, clamped to the
/// document — so a caller can read a long document's turns a chunk per
/// actor job, letting renders run in between.
///
/// Each page answers for itself: a page pdfium cannot load is an `Err` in
/// its own place and the pages around it are still read. Only a document
/// that is not open fails the whole call.
pub(crate) fn page_geometry_pages_job(
    state: &mut PdfiumState,
    doc: DocHandle,
    pages: Range<u32>,
) -> Result<Vec<Result<PageGeometry, RenderError>>, RenderError> {
    let document = document(state, doc)?;
    let count = document.pages().len() as u32;
    let pages = pages.start.min(count)..pages.end.min(count);
    Ok(pages
        .map(|page_index| {
            let page = page(document, page_index)?;
            // pdfium's page box: the `/CropBox` as far as it lies on the
            // `/MediaBox`, both inherited — exactly what it rasterizes. The
            // separate media and crop reads do not follow inheritance.
            let origin = page.boundaries().bounding().map_or((0.0, 0.0), |page_box| {
                (page_box.bounds.left().value, page_box.bounds.bottom().value)
            });
            Ok(PageGeometry {
                // Already turned: pdfium swaps a page's width and height for
                // a quarter turn, which is why `rotation` below is extra
                // information and not a second way of saying the same thing.
                width_pt: page.width().value,
                height_pt: page.height().value,
                // A page whose `/Rotate` pdfium cannot read is drawn upright,
                // so treating the failure as "no turn" keeps the overlay
                // transform agreeing with the raster rather than guessing
                // against it.
                rotation: page.rotation().map_or(PageRotation::None, page_rotation),
                origin_x_pt: origin.0,
                origin_y_pt: origin.1,
            })
        })
        .collect())
}

fn page_rotation(rotation: PdfPageRenderRotation) -> PageRotation {
    match rotation {
        PdfPageRenderRotation::None => PageRotation::None,
        PdfPageRenderRotation::Degrees90 => PageRotation::Clockwise90,
        PdfPageRenderRotation::Degrees180 => PageRotation::Clockwise180,
        PdfPageRenderRotation::Degrees270 => PageRotation::Clockwise270,
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::options::Priority;
    use crate::renderer::global_actor;

    fn fixture_bytes(pages: u32) -> Vec<u8> {
        let mut doc = gen_fixtures::build_multi_page_document(pages, "pdf-render-jobs");
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).expect("serialize fixture");
        bytes
    }

    #[test]
    fn open_from_bytes_job_registers_a_countable_document() {
        let bytes = fixture_bytes(3);
        let count = global_actor()
            .expect("bind pdfium")
            .submit(Priority::Visible, move |state| {
                let doc = open_from_bytes_job(state, bytes, None)?;
                let count = page_count_job(state, doc);
                state.close_document(doc);
                count
            })
            .wait();
        assert_eq!(count.unwrap(), 3);
    }

    /// Four Letter pages, every one turned differently: the page tree's root
    /// carries `/Rotate 270`, which page 3 inherits, and pages 0–2 override
    /// it with an explicit 0, 90 and 180.
    fn turned_fixture_bytes() -> Vec<u8> {
        let mut doc = gen_fixtures::build_multi_page_document(4, "pdf-render-turned");
        let pages: Vec<_> = doc.get_pages().into_values().collect();
        let root = doc
            .get_dictionary(pages[0])
            .and_then(|page| page.get(b"Parent"))
            .and_then(|parent| parent.as_reference())
            .expect("page tree root");
        doc.get_dictionary_mut(root)
            .expect("page tree root")
            .set("Rotate", 270);
        for (page, degrees) in pages.iter().zip([0, 90, 180]) {
            doc.get_dictionary_mut(*page)
                .expect("page")
                .set("Rotate", degrees);
        }
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).expect("serialize fixture");
        bytes
    }

    /// Runs `job` on the actor over a fresh copy of `bytes`, closing the
    /// document after.
    fn on_document<T: Send + 'static>(
        bytes: Vec<u8>,
        job: impl FnOnce(&mut PdfiumState, DocHandle) -> Result<T, RenderError> + Send + 'static,
    ) -> T {
        global_actor()
            .expect("bind pdfium")
            .submit(Priority::Visible, move |state| {
                let doc = open_from_bytes_job(state, bytes, None)?;
                let result = job(state, doc);
                state.close_document(doc);
                result
            })
            .wait()
            .expect("job over the fixture")
    }

    #[test]
    fn the_turned_fixture_is_turned_the_way_it_says() {
        // Guards the fixture itself: the tests below compare sizes, which
        // would agree vacuously on a document pdfium reads as upright.
        let geometry = on_document(turned_fixture_bytes(), page_geometry_job);

        let turns: Vec<_> = geometry.iter().map(|page| page.rotation).collect();
        assert_eq!(
            turns,
            [
                PageRotation::None,
                PageRotation::Clockwise90,
                PageRotation::Clockwise180,
                PageRotation::Clockwise270,
            ]
        );
        assert_eq!(
            (geometry[1].width_pt, geometry[1].height_pt),
            (792.0, 612.0)
        );
    }

    #[test]
    fn page_sizes_job_reads_the_sizes_page_geometry_reads_already_turned() {
        let (sizes, geometry) = on_document(turned_fixture_bytes(), |state, doc| {
            Ok((page_sizes_job(state, doc)?, page_geometry_job(state, doc)?))
        });

        let expected: Vec<_> = geometry
            .iter()
            .map(|page| (page.width_pt, page.height_pt))
            .collect();
        assert_eq!(sizes, expected);
    }

    #[test]
    fn page_sizes_job_reports_an_unknown_document() {
        let result = global_actor()
            .expect("bind pdfium")
            .submit(Priority::Visible, |state| {
                page_sizes_job(state, DocHandle(u64::MAX))
            })
            .wait();
        assert!(matches!(result, Err(RenderError::DocumentNotFound)));
    }

    /// Each page's outcome, with the failures as their messages so two
    /// reads can be compared.
    fn outcomes(
        pages: Vec<Result<PageGeometry, RenderError>>,
    ) -> Vec<Result<PageGeometry, String>> {
        pages
            .into_iter()
            .map(|page| page.map_err(|error| error.to_string()))
            .collect()
    }

    #[test]
    fn page_geometry_pages_job_reads_a_slice_of_what_page_geometry_reads() {
        let (whole, middle, tail, past_the_end) =
            on_document(turned_fixture_bytes(), |state, doc| {
                Ok((
                    page_geometry_job(state, doc)?,
                    page_geometry_pages_job(state, doc, 1..3)?,
                    // Clamped to the document, like `search_pages`.
                    page_geometry_pages_job(state, doc, 2..99)?,
                    page_geometry_pages_job(state, doc, 7..9)?,
                ))
            });

        let read = |pages: &[PageGeometry]| -> Vec<Result<PageGeometry, String>> {
            pages.iter().copied().map(Ok).collect()
        };
        assert_eq!(outcomes(middle), read(&whole[1..3]));
        assert_eq!(outcomes(tail), read(&whole[2..]));
        assert!(past_the_end.is_empty());
    }

    #[test]
    fn page_geometry_pages_job_reports_an_unknown_document() {
        let result = global_actor()
            .expect("bind pdfium")
            .submit(Priority::Visible, |state| {
                page_geometry_pages_job(state, DocHandle(u64::MAX), 0..1)
            })
            .wait();
        assert!(matches!(result, Err(RenderError::DocumentNotFound)));
    }

    /// Three pages whose middle `/Kids` entry is no page at all: pdfium
    /// counts it (the tree's `/Count` says 3) and cannot load it.
    fn broken_middle_page_bytes() -> Vec<u8> {
        let mut doc = gen_fixtures::build_multi_page_document(3, "pdf-render-broken");
        let pages: Vec<_> = doc.get_pages().into_values().collect();
        doc.objects.insert(pages[1], 7.into());
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).expect("serialize fixture");
        bytes
    }

    #[test]
    fn a_page_pdfium_cannot_load_fails_alone() {
        let (count, pages) = on_document(broken_middle_page_bytes(), |state, doc| {
            Ok((
                page_count_job(state, doc)?,
                page_geometry_pages_job(state, doc, 0..3)?,
            ))
        });

        assert_eq!(count, 3, "the fixture must keep the broken page counted");
        assert!(pages[0].is_ok());
        assert!(matches!(
            pages[1],
            Err(RenderError::PageIndexOutOfBounds(1))
        ));
        assert!(pages[2].is_ok(), "the page after it is still read");
    }

    #[test]
    fn open_from_bytes_job_rejects_bytes_that_are_not_a_pdf() {
        let result = global_actor()
            .expect("bind pdfium")
            .submit(Priority::Visible, |state| {
                open_from_bytes_job(state, b"not a pdf".to_vec(), None)
            })
            .wait();
        assert!(matches!(result, Err(RenderError::OpenDocument(_))));
    }
}

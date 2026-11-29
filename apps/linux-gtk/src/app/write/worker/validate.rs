//! Checking the bytes a write produced against the model they were written
//! from, before anything installs or keeps them.

use pdf_document::Document;
use pdf_render::{PdfiumRenderer, Priority};

/// Opens the bytes a save has just produced with the same renderer that will
/// display them, and checks the page count against the model they came from.
///
/// Shared by [`save`](super::super::save) and [`protect`](super::super::protect), which
/// differ only in the password they present here: an ordinary save reuses the
/// session's, while a protecting save must use the **new** one, because the
/// old credential is exactly what those bytes no longer answer to.
pub(in super::super) fn validate_written_bytes(
    bytes: &[u8],
    password: Option<&str>,
    document: &Document,
) -> Result<(), String> {
    let renderer = PdfiumRenderer::new();
    let handle = renderer
        .open_document_from_bytes(bytes.to_vec(), password)
        .map_err(|error| error.to_string())?;
    let page_count = renderer
        .page_count(handle, Priority::Visible)
        .wait()
        .map_err(|error| error.to_string());
    let _ = renderer.close_document(handle);
    reopened_matches_model(document, page_count? as usize)
}

/// Checks the pdfium handle a save just produced against the model it was
/// written from — before [`preview`](super::super::preview) installs it as the
/// preview, and before [`save`](super::super::save) replaces a file on disk with the
/// bytes behind it.
///
/// pdfium *opening* the bytes is already most of the validation — a file it
/// cannot parse fails `document::open_document` outright, and the
/// `page_sizes` sweep there touches every page — but "opened" is not
/// "matches". What the preview installs afterwards is `backend_pages` taken
/// from the **preserved** model (see `preview::edits::restore_edit_state`), so
/// every canvas index is resolved through the model's page order on the
/// assumption that the reopened handle holds exactly those pages. Let a
/// handle with a different page count through and that assumption fails
/// silently: pages draw, hit-test and accept annotations under another
/// page's identity. Refusing leaves the previous preview up with an
/// explanation instead — the same trade `preview::refresh_preview`'s error arm
/// already makes for a failed save.
///
/// A document with no editable model has no pages to name and expects nothing,
/// which is also why this takes the model rather than the session.
pub(in super::super) fn reopened_matches_model(
    document: &Document,
    reopened_pages: usize,
) -> Result<(), String> {
    if reopened_pages == document.pages.len() {
        return Ok(());
    }
    Err(format!(
        "the saved file opened with {reopened_pages} pages, not the {} the model has",
        document.pages.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::reopened_matches_model;
    use pdf_document::{Document, Orientation, Page, PageId, PageSize};

    fn a_document_of(pages: usize) -> Document {
        Document::with_pages(
            (0..pages)
                .map(|index| Page::blank(PageId(index as u32), PageSize::A4, Orientation::Portrait))
                .collect(),
        )
    }

    #[test]
    fn a_reopened_handle_with_the_model_s_pages_can_be_installed() {
        assert_eq!(reopened_matches_model(&a_document_of(3), 3), Ok(()));
    }

    #[test]
    fn a_reopened_handle_missing_a_page_is_refused_with_both_counts() {
        assert_eq!(
            reopened_matches_model(&a_document_of(3), 2),
            Err("the saved file opened with 2 pages, not the 3 the model has".to_owned())
        );
    }

    #[test]
    fn a_reopened_handle_with_an_extra_page_is_refused_too() {
        assert!(reopened_matches_model(&a_document_of(1), 2).is_err());
    }

    #[test]
    fn a_document_without_an_editable_model_expects_nothing_of_the_handle() {
        assert_eq!(reopened_matches_model(&Document::blank(), 0), Ok(()));
    }
}

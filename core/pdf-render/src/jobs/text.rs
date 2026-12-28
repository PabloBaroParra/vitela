//! Text queries: one page's text runs, and a search of the whole document
//! or of a range of its pages.

use std::ops::Range;

use super::{document, page};
use crate::error::RenderError;
use crate::state::{DocHandle, PdfiumState};
use crate::text::{
    collect_text_runs, find_matches, find_page_matches, MatchCase, TextMatch, TextRun,
};

pub(crate) fn text_runs_job(
    state: &mut PdfiumState,
    doc: DocHandle,
    page_index: u32,
) -> Result<Vec<TextRun>, RenderError> {
    let document = document(state, doc)?;
    let page = page(document, page_index)?;
    let text = page
        .text()
        .map_err(|e| RenderError::RenderFailed(e.to_string()))?;
    Ok(collect_text_runs(&text))
}

pub(crate) fn search_job(
    state: &mut PdfiumState,
    doc: DocHandle,
    query: &str,
    case: MatchCase,
) -> Result<Vec<TextMatch>, RenderError> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let document = document(state, doc)?;
    let count = document.pages().len() as u32;
    let mut matches = Vec::new();
    for page_index in 0..count {
        let page = page(document, page_index)?;
        let text = page
            .text()
            .map_err(|e| RenderError::RenderFailed(e.to_string()))?;
        matches.extend(find_matches(
            &collect_text_runs(&text),
            query,
            page_index,
            case,
        ));
    }
    Ok(matches)
}

/// The matches on the pages in `pages`, in page order — what [`search_job`]
/// finds there, read more cheaply ([`find_page_matches`]). A range reaching
/// past the last page is clamped to it, so a caller can plan fixed-size
/// chunks without knowing whether the document lost pages since.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn search_pages_job(
    state: &mut PdfiumState,
    doc: DocHandle,
    query: &str,
    pages: Range<u32>,
    case: MatchCase,
) -> Result<Vec<TextMatch>, RenderError> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let document = document(state, doc)?;
    let count = document.pages().len() as u32;
    let mut matches = Vec::new();
    for page_index in pages.start.min(count)..pages.end.min(count) {
        let page = page(document, page_index)?;
        let text = page
            .text()
            .map_err(|e| RenderError::RenderFailed(e.to_string()))?;
        matches.extend(find_page_matches(&text, query, page_index, case));
    }
    Ok(matches)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::Priority;
    use crate::renderer::{global_actor, PdfiumRenderer};

    /// `search_pages_job` asks pdfium for far less than the run-based
    /// whole-document search does; this pins that it finds the very same
    /// matches, rects included, on every page.
    #[test]
    fn a_page_range_search_matches_the_run_based_search_page_for_page() {
        let path = std::env::temp_dir().join(format!(
            "pdf-render-search-equivalence-{}.pdf",
            std::process::id()
        ));
        gen_fixtures::perf_reference::generate_reference_pdf(&path, 4)
            .expect("write the reference fixture");
        let doc = PdfiumRenderer::new()
            .open_document(&path, None)
            .expect("open fixture");

        let compared = global_actor()
            .expect("pdfium")
            .submit(Priority::Visible, move |state: &mut PdfiumState| {
                let mut compared = 0;
                let queries = ["Reference", "vellum", "e", " ", "page 3 of 4", "REFERENCE"];
                for (query, case) in queries.into_iter().flat_map(|query| {
                    [MatchCase::Sensitive, MatchCase::Insensitive].map(|case| (query, case))
                }) {
                    let mut in_all = Vec::new();
                    for page_index in 0..4 {
                        let expected = {
                            let document = document(state, doc)?;
                            let page = page(document, page_index)?;
                            let text = page.text().expect("page text");
                            find_matches(&collect_text_runs(&text), query, page_index, case)
                        };
                        let found =
                            search_pages_job(state, doc, query, page_index..page_index + 1, case)?;
                        assert_eq!(found, expected, "{query:?} {case:?} on page {page_index}");
                        compared += found.len();
                        in_all.extend(found);
                    }
                    assert_eq!(
                        search_job(state, doc, query, case)?,
                        in_all,
                        "{query:?} {case:?} in the whole document"
                    );
                }
                Ok(compared)
            })
            .wait()
            .expect("compare");

        assert!(
            compared > 100,
            "the comparison saw real matches: {compared}"
        );
        let _ = std::fs::remove_file(path);
    }
}

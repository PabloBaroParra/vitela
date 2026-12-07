//! `PdfiumRenderer::search_pages` against real pdfium: a search split into
//! page ranges — so a shell can run it a chunk at a time, behind the pages
//! on screen — finds exactly what one whole-document `search` finds.

use pdf_render::{MatchCase, PdfiumRenderer, Priority, RenderError};

const PAGE_COUNT: u32 = 7;

fn reference_path(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!(
        "pdf-render-search-pages-{name}-{}.pdf",
        std::process::id()
    ));
    gen_fixtures::perf_reference::generate_reference_pdf(&path, PAGE_COUNT)
        .expect("write the reference fixture");
    path
}

#[test]
fn consecutive_ranges_find_what_the_whole_document_search_finds() {
    let path = reference_path("ranges");
    let renderer = PdfiumRenderer::new();
    let doc = renderer.open_document(&path, None).expect("open fixture");

    for query in ["Reference", "vellum", "e", "of 7"] {
        let whole = renderer
            .search(doc, query.to_string(), Priority::Visible)
            .wait()
            .expect("whole-document search");
        assert!(!whole.is_empty(), "the fixture holds {query:?}");

        let mut chunked = Vec::new();
        for start in (0..PAGE_COUNT).step_by(3) {
            chunked.extend(
                renderer
                    .search_pages(
                        doc,
                        query.to_string(),
                        MatchCase::Sensitive,
                        start..start + 3,
                        Priority::Thumbnail,
                    )
                    .wait()
                    .expect("chunk search"),
            );
        }

        assert_eq!(chunked, whole, "query {query:?}");
    }
    let _ = std::fs::remove_file(path);
}

#[test]
fn a_range_holds_only_its_own_pages_matches() {
    let path = reference_path("own-pages");
    let renderer = PdfiumRenderer::new();
    let doc = renderer.open_document(&path, None).expect("open fixture");

    let matches = renderer
        .search_pages(
            doc,
            "Reference".to_string(),
            MatchCase::Sensitive,
            2..4,
            Priority::Thumbnail,
        )
        .wait()
        .expect("range search");

    let pages: Vec<u32> = matches.iter().map(|found| found.page_index).collect();
    assert_eq!(pages, vec![2, 3], "one heading per page");
    let _ = std::fs::remove_file(path);
}

/// The last chunk of a shell's plan may run past the end, and a document
/// can lose pages between planning and running; neither is an error.
#[test]
fn a_range_past_the_last_page_is_clamped() {
    let path = reference_path("clamped");
    let renderer = PdfiumRenderer::new();
    let doc = renderer.open_document(&path, None).expect("open fixture");

    let tail = renderer
        .search_pages(
            doc,
            "Reference".to_string(),
            MatchCase::Sensitive,
            5..50,
            Priority::Thumbnail,
        )
        .wait()
        .expect("tail search");
    let beyond = renderer
        .search_pages(
            doc,
            "Reference".to_string(),
            MatchCase::Sensitive,
            40..50,
            Priority::Thumbnail,
        )
        .wait()
        .expect("search beyond the end");

    assert_eq!(
        tail.iter()
            .map(|found| found.page_index)
            .collect::<Vec<_>>(),
        vec![5, 6]
    );
    assert!(beyond.is_empty());
    let _ = std::fs::remove_file(path);
}

#[test]
fn an_empty_query_matches_nothing_and_an_unknown_document_is_an_error() {
    let path = reference_path("edges");
    let renderer = PdfiumRenderer::new();
    let doc = renderer.open_document(&path, None).expect("open fixture");

    let empty = renderer
        .search_pages(
            doc,
            String::new(),
            MatchCase::Sensitive,
            0..PAGE_COUNT,
            Priority::Thumbnail,
        )
        .wait()
        .expect("empty query");
    assert!(empty.is_empty());

    renderer.close_document(doc).expect("close fixture");
    let closed = renderer
        .search_pages(
            doc,
            "Reference".to_string(),
            MatchCase::Sensitive,
            0..PAGE_COUNT,
            Priority::Thumbnail,
        )
        .wait();
    assert!(
        matches!(closed, Err(RenderError::DocumentNotFound)),
        "got {closed:?}"
    );
    let _ = std::fs::remove_file(path);
}

/// Ignoring case finds the headings whatever case the query is typed in,
/// with the same rects an exact search gives them; an exact search for the
/// wrong case finds nothing.
#[test]
fn an_insensitive_range_search_ignores_case_and_keeps_the_rects() {
    let path = reference_path("insensitive");
    let renderer = PdfiumRenderer::new();
    let doc = renderer.open_document(&path, None).expect("open fixture");
    let search = |query: &str, case| {
        renderer
            .search_pages(
                doc,
                query.to_string(),
                case,
                0..PAGE_COUNT,
                Priority::Thumbnail,
            )
            .wait()
            .expect("range search")
    };

    let exact = search("Reference", MatchCase::Sensitive);
    let shouted = search("REFERENCE", MatchCase::Insensitive);
    let wrong_case = search("REFERENCE", MatchCase::Sensitive);

    assert_eq!(exact.len(), PAGE_COUNT as usize);
    assert_eq!(
        shouted
            .iter()
            .map(|found| (found.page_index, found.character_bounds.clone()))
            .collect::<Vec<_>>(),
        exact
            .iter()
            .map(|found| (found.page_index, found.character_bounds.clone()))
            .collect::<Vec<_>>()
    );
    assert!(wrong_case.is_empty());
    let _ = std::fs::remove_file(path);
}

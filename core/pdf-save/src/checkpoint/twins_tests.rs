//! What it costs to tell twins apart.

use std::cell::Cell;

use super::*;

thread_local! {
    /// How often a page was read for the lines of its words.
    pub(super) static READS: Cell<usize> = const { Cell::new(0) };
}

/// Many words gone and many doubled shapes moved are one question about one
/// page, which is read once for it and not once for each pair.
#[test]
fn a_page_is_read_once_for_the_lines_of_all_its_words() {
    let mut file = gen_fixtures::build_multi_line_page_document(&["Hello world"]);
    let page = file.get_pages()[&1];
    let words = (0..6).map(|at| format!("BT /F1 12 Tf 50 {} Td (w{at}) Tj ET ", 700 - 20 * at));
    let shapes = (0..2).flat_map(|_| (0..5).map(|at| format!("{} 300 9 9 re f ", 50 + 20 * at)));
    let content: String = words.chain(shapes).collect();
    file.change_page_content(page, content.into_bytes())
        .unwrap();
    let mut bytes = Vec::new();
    file.save_to(&mut bytes).unwrap();
    let (base, security) = pdf_manip::open_document_from_bytes(&bytes, None).unwrap();
    let mut document = crate::document_from_lopdf(&base, security).unwrap();
    let sources = ImportedSources::none();
    let page = document.pages[0].id;
    let shown = read_page_content_of(&document, page, &base, sources).unwrap();
    assert_eq!((shown.text_runs.len(), shown.paths.len()), (6, 10));
    for run in shown.text_runs {
        let mut log = std::mem::take(&mut document.pending_edits);
        assert!(log.apply(&mut document, Command::RemoveTextRun(run)));
        document.pending_edits = log;
    }
    let moved = shown.paths.into_iter().skip(5);
    let moved = moved.map(|item| Command::MovePath {
        to: item.bbox,
        item,
    });
    let command = Command::Batch(moved.collect());

    READS.with(|reads| reads.set(0));
    assert!(!names_a_twin(&document, &base, sources, &command));
    assert_eq!(READS.with(Cell::get), 1);
}

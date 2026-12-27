//! The `Engine`'s order-of-content surface against the real pdfium, in a
//! headless browser. Run like `tests/engine.rs`.
#![cfg(target_arch = "wasm32")]

use pdf_wasm::Engine;
use wasm_bindgen_test::*;

#[path = "support/browser.rs"]
mod browser;
#[path = "support/pdfs.rs"]
mod pdfs;

use browser::{engine, error_name};

wasm_bindgen_test_configure!(run_in_dedicated_worker);

const SQUARES: &[u8] = b"1 0 0 rg 100 300 100 100 re f 0 0 1 rg 150 350 100 100 re f";

/// The page's shapes in the order it lists them: their ids, and left edges.
fn shapes(engine: &Engine, doc: u32) -> (Vec<f64>, Vec<f64>) {
    let mut content = engine.read_page_content(doc, 0).unwrap();
    let paths = content.take_paths();
    paths.iter().map(|path| (path.id(), path.bbox()[0])).unzip()
}

#[wasm_bindgen_test]
async fn a_shape_brought_forward_is_one_step_a_save_paints_in() {
    let mut engine = engine().await;
    let doc = engine
        .open(pdfs::content_document_with(SQUARES), None)
        .unwrap();
    let red = vec![shapes(&engine, doc).0[0]];
    let offer = engine
        .restack_offer(doc, 0, vec![], vec![], red.clone())
        .unwrap()
        .unwrap();
    assert_eq!((offer.forward(), offer.to_front()), (None, None));
    assert_eq!(offer.backward().as_deref(), Some("RestackNothingBelow"));
    assert_eq!(offer.to_back().as_deref(), Some("RestackAlreadyBack"));

    let now = engine
        .restack_content(doc, 0, vec![], vec![], red, "forward")
        .unwrap();
    assert!(engine.preview_stale(doc).unwrap());
    engine.refresh_preview(doc).unwrap();
    let saved = engine.save_to_bytes(doc, false).unwrap();
    let reopened = engine.open(saved, None).unwrap();
    assert_eq!(shapes(&engine, reopened).1, [150.0, 100.0]);

    let refused = engine.restack_content(doc, 0, vec![], vec![], now.path_ids(), "forward");
    assert_eq!(error_name(refused.err().unwrap()), "RestackNothingAbove");
    assert!(engine.undo(doc).unwrap());
    assert!(!engine.can_undo(doc).unwrap());
}

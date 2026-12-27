//! The `Engine`'s text-style surface against the real pdfium, in a headless
//! browser. Run like `tests/engine.rs`.
#![cfg(target_arch = "wasm32")]

use pdf_wasm::{Engine, TextStyleRequest};
use wasm_bindgen_test::*;

#[path = "support/browser.rs"]
mod browser;
#[path = "support/pdfs.rs"]
mod pdfs;

use browser::{engine, error_name};

wasm_bindgen_test_configure!(run_in_dedicated_worker);

fn id(engine: &Engine, doc: u32, text: &str) -> f64 {
    let mut content = engine.read_page_content(doc, 0).unwrap();
    let runs = content.take_runs();
    runs.iter().find(|run| run.text() == text).unwrap().id()
}

fn look(engine: &Engine, doc: u32, text: &str) -> (f64, Vec<f64>) {
    let ids = vec![id(engine, doc, text)];
    let mut offer = engine.text_offer(doc, 0, ids).unwrap().unwrap();
    let run = offer.take_runs().remove(0);
    assert!(run.size_refusal().is_none() && run.fill_refusal().is_none());
    (run.font_size(), run.fill_rgb().unwrap())
}

#[wasm_bindgen_test]
async fn a_size_and_a_colour_are_one_step_a_save_writes() {
    let mut engine = engine().await;
    let doc = engine.open(pdfs::content_document(), None).unwrap();
    let mut request = TextStyleRequest::new();
    request.set_size(18.0);
    request.set_fill(255, 0, 0);
    let hello = vec![id(&engine, doc, "Hello")];
    let now = engine
        .set_text_style(doc, 0, hello, vec![], vec![], &request)
        .unwrap()
        .unwrap();
    assert_eq!(now.run_ids(), [id(&engine, doc, "Hello")]);
    assert!(engine.preview_stale(doc).unwrap());
    engine.refresh_preview(doc).unwrap();

    let saved = engine.save_to_bytes(doc, false).unwrap();
    let reopened = engine.open(saved, None).unwrap();
    let (size, fill) = look(&engine, reopened, "Hello");
    assert!((size - 18.0).abs() < 1e-6);
    assert_eq!(fill, [1.0, 0.0, 0.0]);

    assert!(engine.undo(doc).unwrap());
    assert!(!engine.can_undo(doc).unwrap());
    assert!((look(&engine, doc, "Hello").0 - 12.0).abs() < 1e-6);
}

#[wasm_bindgen_test]
async fn text_that_cannot_change_says_why() {
    let mut engine = engine().await;
    let bytes = pdfs::content_document_with(b"BT /F1 12 Tf 3 Tr 72 700 Td (Hidden) Tj ET");
    let doc = engine.open(bytes, None).unwrap();
    let hidden = vec![id(&engine, doc, "Hidden")];
    let mut offer = engine.text_offer(doc, 0, hidden.clone()).unwrap().unwrap();
    let run = offer.take_runs().remove(0);
    assert_eq!(run.size_refusal().as_deref(), Some("invisible"));
    assert_eq!(run.fill_refusal().as_deref(), Some("invisible"));
    let mut request = TextStyleRequest::new();
    request.set_size(18.0);
    let refused = engine.set_text_style(doc, 0, hidden, vec![], vec![], &request);
    assert_eq!(error_name(refused.err().unwrap()), "UnsupportedOperation");
    assert!(!engine.can_undo(doc).unwrap());
}

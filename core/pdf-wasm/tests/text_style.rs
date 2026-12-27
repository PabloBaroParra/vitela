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
async fn a_letter_spacing_is_one_step_a_save_writes_and_a_refusal_has_its_reason() {
    let mut engine = engine().await;
    let doc = engine.open(pdfs::content_document(), None).unwrap();
    let spacing = |engine: &Engine, doc: u32| {
        let ids = vec![id(engine, doc, "Hello")];
        let mut offer = engine.text_offer(doc, 0, ids).unwrap().unwrap();
        offer.take_runs().remove(0).letter_spacing()
    };
    assert_eq!(spacing(&engine, doc), 0.0);
    let mut request = TextStyleRequest::new();
    request.set_letter_spacing(-0.5);
    let hello = vec![id(&engine, doc, "Hello")];
    let now = engine.set_text_style(doc, 0, hello, vec![], vec![], &request);
    assert_eq!(now.unwrap().unwrap().run_ids(), [id(&engine, doc, "Hello")]);
    let saved = engine.save_to_bytes(doc, false).unwrap();
    let reopened = engine.open(saved, None).unwrap();
    assert!((spacing(&engine, reopened) + 0.5).abs() < 1e-6);

    request.set_letter_spacing(12.5);
    let hello = vec![id(&engine, doc, "Hello")];
    let refused = engine.set_text_style(doc, 0, hello, vec![], vec![], &request);
    let refused = refused.err().unwrap();
    let reason = js_sys::Reflect::get(&refused, &"reason".into()).unwrap();
    let reason = reason.as_string();
    assert_eq!(reason.as_deref(), Some("letterSpacingOutOfRange"));
    assert!(engine.undo(doc).unwrap());
    assert!(!engine.can_undo(doc).unwrap());
    assert_eq!(spacing(&engine, doc), 0.0);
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

#[wasm_bindgen_test]
async fn a_paragraph_is_aligned_and_spaced_and_a_refusal_has_its_reason() {
    let mut engine = engine().await;
    let doc = engine.open(pdfs::content_document(), None).unwrap();
    let lines = |engine: &Engine, doc: u32| {
        vec![
            id(engine, doc, "First line"),
            id(engine, doc, "Second line"),
        ]
    };
    let read = |engine: &Engine, doc: u32| {
        let ids = lines(engine, doc);
        let mut offer = engine.text_offer(doc, 0, ids).unwrap().unwrap();
        offer.take_paragraph().unwrap()
    };
    let offer = read(&engine, doc);
    assert_eq!(offer.aligned_as(), ["left"]);
    assert!((offer.leading() - 14.0).abs() < 1e-6 && offer.evenly_spaced());
    assert!(offer.refusal().is_none() && offer.spacing_refusal().is_none());

    let mut request = TextStyleRequest::new();
    assert!(request.set_alignment("middle").is_err());
    request.set_alignment("center").unwrap();
    request.set_leading(20.0);
    let ids = lines(&engine, doc);
    let now = engine.set_text_style(doc, 0, ids, vec![], vec![], &request);
    let now = now.unwrap().unwrap();
    assert_eq!(now.run_ids(), lines(&engine, doc));
    let saved = engine.save_to_bytes(doc, false).unwrap();
    let reopened = engine.open(saved, None).unwrap();
    let offer = read(&engine, reopened);
    assert_eq!(offer.aligned_as(), ["center"]);
    assert!((offer.leading() - 20.0).abs() < 1e-6);

    let mut request = TextStyleRequest::new();
    request.set_leading(200.0);
    let ids = lines(&engine, doc);
    let refused = engine.set_text_style(doc, 0, ids, vec![], vec![], &request);
    let refused = refused.err().unwrap();
    let reason = js_sys::Reflect::get(&refused, &"reason".into()).unwrap();
    assert_eq!(reason.as_string().as_deref(), Some("spacingOutOfRange"));
    assert_eq!(error_name(refused), "UnsupportedOperation");
}

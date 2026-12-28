//! The `Engine`'s mirror and turn of page content against the real pdfium, in
//! a headless browser. Run like `tests/engine.rs`.
#![cfg(target_arch = "wasm32")]

use pdf_wasm::Engine;
use wasm_bindgen_test::*;

#[path = "support/browser.rs"]
mod browser;
#[path = "support/pdfs.rs"]
mod pdfs;

use browser::{engine, error_name};

wasm_bindgen_test_configure!(run_in_dedicated_worker);

const CONTENT: &[u8] =
    b"BT /F1 24 Tf 80 700 Td (Line) Tj ET q 100 0 0 50 300 100 cm /Im1 Do Q 100 300 60 40 re f";

/// The first image's id and box.
fn image(engine: &Engine, doc: u32) -> (Vec<f64>, Vec<f64>) {
    let mut content = engine.read_page_content(doc, 0).unwrap();
    let image = content.take_images().remove(0);
    (vec![image.id()], image.bbox())
}

#[wasm_bindgen_test]
async fn a_picture_mirrored_and_turned_is_two_steps_a_save_has() {
    let mut engine = engine().await;
    let doc = engine
        .open(pdfs::content_document_with(CONTENT), None)
        .unwrap();
    let (picture, _) = image(&engine, doc);
    let offer = |engine: &Engine, doc, picture: &[f64]| {
        let offer = engine.transform_offer(doc, 0, vec![], picture.to_vec(), vec![]);
        offer.unwrap()
    };
    let upright = offer(&engine, doc, &picture);
    assert_eq!((upright.refusal(), upright.angle()), (None, Some(0.0)));
    assert!(!upright.oblique());

    let now = engine
        .mirror_content(doc, 0, vec![], picture, vec![], true)
        .unwrap();
    assert!(engine.preview_stale(doc).unwrap());
    engine.refresh_preview(doc).unwrap();
    let now = engine
        .turn_content(doc, 0, vec![], now.image_ids(), vec![], 90.0)
        .unwrap();
    assert_eq!(offer(&engine, doc, &now.image_ids()).angle(), Some(90.0));

    let saved = engine.save_to_bytes(doc, false).unwrap();
    let reopened = engine.open(saved, None).unwrap();
    let (picture, bbox) = image(&engine, reopened);
    assert_eq!(bbox, [325.0, 75.0, 50.0, 100.0]);
    assert_eq!(offer(&engine, reopened, &picture).angle(), Some(90.0));
    assert!(engine.undo(doc).unwrap() && engine.undo(doc).unwrap());
    assert!(!engine.can_undo(doc).unwrap());
}

#[wasm_bindgen_test]
async fn text_is_refused_by_name() {
    let mut engine = engine().await;
    let doc = engine
        .open(pdfs::content_document_with(CONTENT), None)
        .unwrap();
    let mut content = engine.read_page_content(doc, 0).unwrap();
    let line = vec![content.take_runs()[0].id()];
    let offer = engine
        .transform_offer(doc, 0, line.clone(), vec![], vec![])
        .unwrap();
    assert_eq!(offer.refusal().as_deref(), Some("TransformText"));
    let refused = engine.turn_content(doc, 0, line, vec![], vec![], 90.0);
    assert_eq!(error_name(refused.err().unwrap()), "TransformText");
}

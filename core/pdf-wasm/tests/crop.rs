//! The `Engine`'s crop of an image against the real pdfium, in a headless
//! browser. Run like `tests/engine.rs`.
#![cfg(target_arch = "wasm32")]

use pdf_wasm::Engine;
use wasm_bindgen_test::*;

#[path = "support/browser.rs"]
mod browser;
#[path = "support/pdfs.rs"]
mod pdfs;

use browser::{engine, error_name};

wasm_bindgen_test_configure!(run_in_dedicated_worker);

/// A red picture 100 by 50 at (300, 100).
const CONTENT: &[u8] = b"q 100 0 0 50 300 100 cm /Im1 Do Q";

fn image(engine: &Engine, doc: u32) -> (f64, Vec<f64>) {
    let mut content = engine.read_page_content(doc, 0).unwrap();
    let image = content.take_images().remove(0);
    (image.id(), image.bbox())
}

/// Whether `page`, at one pixel per point, is red at `x`, `y` from its top.
fn is_red(mut page: pdf_wasm::RenderedPage, x: u32, y: u32) -> bool {
    let at = ((y * page.width() + x) * 4) as usize;
    page.take_rgba()[at..at + 3] == [255, 0, 0]
}

#[wasm_bindgen_test]
async fn a_crop_hides_pixels_that_are_shown_whole_without_an_edit() {
    let mut engine = engine().await;
    let doc = engine
        .open(pdfs::content_document_with(CONTENT), None)
        .unwrap();
    let (picture, _) = image(&engine, doc);
    let now = engine
        .crop_image(doc, 0, picture, 60.0, 0.0, 0.0, 0.0)
        .unwrap();
    engine.refresh_preview(doc).unwrap();
    let (picture, bbox) = image(&engine, doc);
    assert_eq!(now.image_ids(), [picture]);
    assert_eq!(bbox, [360.0, 100.0, 40.0, 50.0]);
    let (hidden, shown, down) = (320, 380, 792 - 125);
    let page = |engine: &mut Engine| engine.render_page(doc, 0, 72, false, None).unwrap();
    assert!(!is_red(page(&mut engine), hidden, down));
    assert!(is_red(page(&mut engine), shown, down));

    let whole = engine.render_uncropped(doc, 0, picture, 72, None).unwrap();
    assert!(is_red(whole, hidden, down));
    assert!(!engine.preview_stale(doc).unwrap());
    assert!(!is_red(page(&mut engine), hidden, down));

    let offer = engine.crop_offer(doc, 0, picture).unwrap();
    assert_eq!(
        (offer.refusal(), offer.hidden()),
        (None, vec![60.0, 0.0, 0.0, 0.0])
    );
    let saved = engine.save_to_bytes(doc, false).unwrap();
    let reopened = engine.open(saved, None).unwrap();
    assert_eq!(image(&engine, reopened).1, [360.0, 100.0, 40.0, 50.0]);
    assert!(engine.undo(doc).unwrap());
    assert!(!engine.can_undo(doc).unwrap());
}

#[wasm_bindgen_test]
async fn hiding_it_all_is_refused_by_name() {
    let mut engine = engine().await;
    let doc = engine
        .open(pdfs::content_document_with(CONTENT), None)
        .unwrap();
    let (picture, _) = image(&engine, doc);
    let refused = engine.crop_image(doc, 0, picture, 100.0, 0.0, 0.0, 0.0);
    assert_eq!(error_name(refused.err().unwrap()), "CropOutOfRange");
}

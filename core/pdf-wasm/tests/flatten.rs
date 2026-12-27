//! The `Engine`'s flatten surface against the real pdfium, in a headless
//! browser (#916). Run like `tests/engine.rs`.
#![cfg(target_arch = "wasm32")]

use pdf_wasm::EditCommand;
use wasm_bindgen_test::*;

#[path = "support/browser.rs"]
mod browser;
#[path = "support/pdfs.rs"]
mod pdfs;

use browser::{engine, error_name};

wasm_bindgen_test_configure!(run_in_dedicated_worker);

#[wasm_bindgen_test]
async fn the_copy_has_the_marks_in_its_pages_and_the_session_is_untouched() {
    let mut engine = engine().await;
    let doc = engine.open(pdfs::linked_document(), None).unwrap();
    engine
        .apply_edit(
            doc,
            &EditCommand::add_highlight(0, 72.0, 500.0, 120.0, 30.0, 0xff0000),
        )
        .unwrap();
    assert!(engine.flatten_refusal(doc).unwrap().is_none());

    let mut copy = engine.flatten_to_bytes(doc).unwrap();
    assert_eq!(copy.flattened(), 2);
    assert_eq!(copy.kept_without_appearance(), 0);
    assert_eq!(copy.kept_hidden(), 0);
    assert!(!copy.signed());
    let bytes = copy.take_bytes();
    assert!(copy.take_bytes().is_empty());
    // The middle of the session's highlight, at 72 DPI: red page content.
    let flat = engine.open(bytes, None).unwrap();
    let mut page = engine.render_page(flat, 0, 72, false, Some(true)).unwrap();
    let rgba = page.take_rgba();
    let at = ((792 - 515) * 612 + 132) * 4;
    assert!(
        rgba[at] > 200 && rgba[at + 1] < 160,
        "{:?}",
        &rgba[at..at + 4]
    );

    assert_eq!(engine.annotations(doc).unwrap().len(), 1);
    assert!(engine.can_undo(doc).unwrap());
    assert!(!engine.can_redo(doc).unwrap());
}

#[wasm_bindgen_test]
async fn a_document_withholding_modification_is_refused_ahead() {
    let mut engine = engine().await;
    let password = Some(pdfs::USER_PASSWORD.into());
    let doc = engine.open(pdfs::restricted_document(), password).unwrap();
    assert_eq!(
        engine.flatten_refusal(doc).unwrap().as_deref(),
        Some("this document does not permit changing its pages or annotations")
    );
    let err = engine.flatten_to_bytes(doc).err().unwrap();
    assert_eq!(error_name(err), "EditNotPermitted");
}

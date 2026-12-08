//! The `Engine`'s signatures surface against the real pdfium, in a headless
//! browser (B26 T-279). Run like `tests/engine.rs`. Also proves the reader
//! never touches the wall clock, which panics on wasm32.
#![cfg(target_arch = "wasm32")]

use pdf_wasm::describe_certificate;
use wasm_bindgen_test::*;

#[path = "support/browser.rs"]
mod browser;
#[path = "support/pdfs.rs"]
mod pdfs;

use browser::engine;

wasm_bindgen_test_configure!(run_in_dedicated_worker);

const SIGNED: &[u8] = include_bytes!("../../../tests/fixtures/signed/rsa2048_sha256.pdf");

#[wasm_bindgen_test]
async fn a_signature_is_read_then_trusted() {
    let mut engine = engine().await;
    let doc = engine.open(SIGNED.to_vec(), None).unwrap();

    let read = engine.read_signatures(doc, Vec::new(), Vec::new()).unwrap();
    assert!(!read.pending_edits());
    let signatures = read.signatures();
    assert_eq!(signatures.len(), 1);
    assert_eq!(signatures[0].status(), "valid");
    assert_eq!(signatures[0].identity(), "notTrusted");
    let certificate = signatures[0].signer_certificate().expect("a signer");
    let described = describe_certificate(certificate.clone()).expect("a certificate");
    assert_eq!(described.der(), certificate);

    let length = certificate.len() as u32;
    let read = engine
        .read_signatures(doc, certificate, vec![length])
        .unwrap();
    assert_eq!(read.signatures()[0].identity(), "trusted");
}

#[wasm_bindgen_test]
async fn an_unsigned_document_has_none() {
    let mut engine = engine().await;
    let doc = engine.open(pdfs::text_document(&["plain"]), None).unwrap();

    let read = engine.read_signatures(doc, Vec::new(), Vec::new()).unwrap();

    assert!(read.signatures().is_empty());
}

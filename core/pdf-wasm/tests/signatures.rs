//! The `Engine`'s signatures surface against the real pdfium, in a headless
//! browser (B26 T-279). Run like `tests/engine.rs`. Also proves the reader
//! takes "now" from `Date.now()`: `SystemTime::now()` panics on wasm32.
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
    // The fixture claims no signing time: the signer was checked now.
    assert_eq!(read.signatures()[0].signed_at_source(), None);
    assert_eq!(read.signatures()[0].identity_problem(), None);
}

#[wasm_bindgen_test]
async fn an_unsigned_document_has_none() {
    let mut engine = engine().await;
    let doc = engine.open(pdfs::text_document(&["plain"]), None).unwrap();

    let read = engine.read_signatures(doc, Vec::new(), Vec::new()).unwrap();

    assert!(read.signatures().is_empty());
}

#[wasm_bindgen_test]
async fn an_altered_signature_crosses_its_code_and_no_unsupported_reason() {
    let mut engine = engine().await;
    let mut altered = SIGNED.to_vec();
    // "%PDF-1.x": the version digit is signed and changing it keeps the file loadable.
    altered[7] = if altered[7] == b'4' { b'5' } else { b'4' };
    let doc = engine.open(altered, None).unwrap();

    let signature = engine
        .read_signatures(doc, Vec::new(), Vec::new())
        .unwrap()
        .signatures()[0]
        .clone();

    assert_eq!(signature.status(), "invalid");
    assert_eq!(signature.problem().as_deref(), Some("digestMismatch"));
    assert_eq!(signature.unsupported_reason(), None);
}

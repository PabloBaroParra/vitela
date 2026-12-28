//! The `Engine`'s text-format surface against the real pdfium, in a headless
//! browser. Run like `tests/engine.rs`.
#![cfg(target_arch = "wasm32")]

use pdf_wasm::{Engine, TextFormatEntry, TextStyleRequest};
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

fn copied(engine: &Engine, doc: u32, text: &str) -> TextFormatEntry {
    let ids = vec![id(engine, doc, text)];
    engine.copy_text_format(doc, 0, ids).unwrap()
}

#[wasm_bindgen_test]
async fn a_format_goes_to_another_text_as_one_step_a_save_writes() {
    let mut engine = engine().await;
    let doc = engine.open(pdfs::content_document(), None).unwrap();
    let mut request = TextStyleRequest::new();
    request.set_size(18.0);
    request.set_fill(255, 0, 0);
    request.set_letter_spacing(1.5);
    let hello = vec![id(&engine, doc, "Hello")];
    engine
        .set_text_style(doc, 0, hello, vec![], vec![], &request)
        .unwrap();
    engine.refresh_preview(doc).unwrap();

    let read = copied(&engine, doc, "Hello");
    // As a worker that got it as a plain value does.
    let mut format = TextFormatEntry::new();
    format.set_size(read.size());
    format.set_letter_spacing(read.letter_spacing());
    let fill = read.fill().unwrap();
    format.set_fill(fill[0], fill[1], fill[2]);
    format.set_bold(Some(true));
    format.set_italic(read.italic());
    format.set_underline(read.underline());

    let line = vec![id(&engine, doc, "First line")];
    let mut given = engine
        .give_text_format(doc, 0, line, vec![], vec![], &format)
        .unwrap();
    assert!(given.changed() && engine.preview_stale(doc).unwrap());
    let now = given.take_members().unwrap().run_ids();
    assert_eq!(now, [id(&engine, doc, "First line")]);
    engine.refresh_preview(doc).unwrap();

    let saved = engine.save_to_bytes(doc, false).unwrap();
    let reopened = engine.open(saved, None).unwrap();
    let line = copied(&engine, reopened, "First line");
    assert_eq!(
        (line.size(), line.letter_spacing()),
        (Some(18.0), Some(1.5))
    );
    assert_eq!(line.fill().unwrap(), [255, 0, 0]);
    assert_eq!((line.bold(), line.italic()), (Some(true), Some(false)));

    let again = vec![id(&engine, doc, "First line")];
    let again = engine
        .give_text_format(doc, 0, again, vec![], vec![], &format)
        .unwrap();
    assert!(!again.changed());
    assert!(engine.undo(doc).unwrap() && engine.undo(doc).unwrap());
    assert!(!engine.can_undo(doc).unwrap());
}

#[wasm_bindgen_test]
async fn a_format_that_cannot_be_given_says_why() {
    let mut engine = engine().await;
    let bytes = pdfs::content_document_with(
        b"BT /F1 12 Tf 72 700 Td (Shown) Tj ET BT /F1 14 Tf 3 Tr 72 600 Td (Hidden) Tj ET",
    );
    let doc = engine.open(bytes, None).unwrap();
    let format = copied(&engine, doc, "Shown");
    let hidden = vec![id(&engine, doc, "Hidden")];
    let refused = engine.give_text_format(doc, 0, hidden, vec![], vec![], &format);
    let refused = refused.err().unwrap();
    let reason = js_sys::Reflect::get(&refused, &"reason".into()).unwrap();
    assert_eq!(reason.as_string().as_deref(), Some("invisible"));
    assert_eq!(error_name(refused), "UnsupportedOperation");
    let none = engine.copy_text_format(doc, 0, vec![]);
    assert_eq!(error_name(none.err().unwrap()), "UnsupportedOperation");
    assert!(!engine.can_undo(doc).unwrap());
}

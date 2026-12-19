//! Flattened copies (#916), checked where flattening is visible: in pdfium's
//! raster with annotation rendering turned off, and in a protected file
//! that has to come back out protected.

use pdf_document::{
    Annotation, AnnotationId, AnnotationKind, Color, Command, Orientation, PageId, PageSize, Rect,
};
use pdf_save::{flattened_copy, save_document, ImportedSources, SaveInput, SaveIntent, SaveSource};

const PAGE_HEIGHT_PT: f64 = 842.0;

const HIGHLIGHT: Rect = Rect {
    x: 100.0,
    y: 400.0,
    width: 200.0,
    height: 100.0,
};

fn apply_command(document: &mut pdf_document::Document, command: Command) {
    let mut log = std::mem::take(&mut document.pending_edits);
    log.apply(document, command);
    document.pending_edits = log;
}

fn highlight(page: PageId) -> Annotation {
    Annotation {
        id: AnnotationId(1),
        page,
        kind: AnnotationKind::Highlight {
            comment: None,
            opacity: pdf_document::annotation::Opacity::OPAQUE,
            rect: HIGHLIGHT,
            color: Color { r: 255, g: 0, b: 0 },
        },
    }
}

/// One blank A4 page with one unsaved red Highlight in the model.
fn document_with_one_highlight() -> (pdf_document::Document, pdf_manip::LopdfDocument) {
    let base = pdf_manip::create_blank_document(PageSize::A4, Orientation::Portrait);
    let mut document = pdf_save::document_from_lopdf(&base, None).unwrap();
    let insert = Command::insert_blank_page(&mut document, 0, PageSize::A4, Orientation::Portrait)
        .expect("a zero-page document has ids to spare");
    apply_command(&mut document, insert);
    let page = document.pages[0].id;
    apply_command(&mut document, Command::AddAnnotation(highlight(page)));
    (document, base)
}

/// The pixel at the middle of [`HIGHLIGHT`] on page one, rendered at 72 DPI
/// with pdfium's annotation layer off — so whatever colour is there is
/// page content.
fn content_pixel_under_the_highlight(bytes: Vec<u8>) -> (u8, u8, u8) {
    let renderer = pdf_render::PdfiumRenderer::new();
    let doc = renderer
        .open_document_from_bytes(bytes, None)
        .expect("the copy reopens in pdfium");
    let options = pdf_render::RenderOptions::new().with_hide_annotations(true);
    let bitmap = renderer
        .render_page(doc, 0, 72, None, options, pdf_render::Priority::Visible)
        .wait()
        .expect("page one renders");
    let width = bitmap.width().unwrap() as usize;
    let pixels = bitmap.get_pixels().unwrap();
    let x = (HIGHLIGHT.x + HIGHLIGHT.width / 2.0) as usize;
    let y = (PAGE_HEIGHT_PT - (HIGHLIGHT.y + HIGHLIGHT.height / 2.0)) as usize;
    let offset = (y * width + x) * 4;
    (pixels[offset], pixels[offset + 1], pixels[offset + 2])
}

fn source<'a>(
    document: &'a pdf_document::Document,
    base: &'a pdf_manip::LopdfDocument,
    original_bytes: Option<&'a [u8]>,
) -> SaveSource<'a> {
    SaveSource {
        document,
        base,
        original_bytes,
        imported_sources: ImportedSources::none(),
    }
}

/// The premise: an ordinary save keeps the highlight an annotation, so with
/// annotations hidden the page underneath is white.
#[test]
fn a_saved_highlight_is_not_page_content() {
    let (document, base) = document_with_one_highlight();
    let bytes = save_document(SaveInput {
        document: &document,
        base: &base,
        original_bytes: None,
        intent: SaveIntent::Default,
        signatures: pdf_save::SignatureAcknowledgement::Unacknowledged,
        imported_sources: ImportedSources::none(),
    })
    .expect("save");

    assert_eq!(content_pixel_under_the_highlight(bytes), (255, 255, 255));
}

/// The feature: the flattened copy paints the highlight with annotations
/// hidden, because it is no longer an annotation.
#[test]
fn a_flattened_highlight_is_painted_as_page_content() {
    let (document, base) = document_with_one_highlight();

    let copy = flattened_copy(source(&document, &base, None)).expect("flatten");

    assert_eq!(copy.report.flattened, 1);
    let (red, green, blue) = content_pixel_under_the_highlight(copy.bytes);
    assert!(
        red > 200 && green < 120 && blue < 120,
        "the flattened highlight must be red page content, got ({red}, {green}, {blue})"
    );
}

/// A protected document's flattened copy is protected the same way, and
/// opens with each of its passwords with no annotation left.
#[test]
fn a_protected_documents_copy_keeps_its_passwords() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/encrypted/aes_128_user_and_owner.pdf");
    let original_bytes = std::fs::read(&path).unwrap();
    let (base, security) =
        pdf_manip::open_document_with_passwords(&path, "user-aes-pass", "owner-aes-pass").unwrap();
    let mut document = pdf_save::document_from_lopdf(&base, security).unwrap();
    let page = document.pages[0].id;
    apply_command(&mut document, Command::AddAnnotation(highlight(page)));

    let copy = flattened_copy(source(&document, &base, Some(&original_bytes))).expect("flatten");

    assert_eq!(copy.report.flattened, 1);
    assert!(
        lopdf::Document::load_mem(&copy.bytes)
            .map(|doc| doc.get_pages().is_empty())
            .unwrap_or(true),
        "the copy must not open without a password"
    );
    for password in ["user-aes-pass", "owner-aes-pass"] {
        let reloaded = lopdf::Document::load_mem_with_options(
            &copy.bytes,
            lopdf::LoadOptions::with_password(password),
        )
        .expect("the copy accepts each original password");
        let page_id = *reloaded.get_pages().get(&1).unwrap();
        let page = reloaded.get_dictionary(page_id).unwrap();
        assert!(page.get(b"Annots").is_err(), "no annotation is left");
    }
}

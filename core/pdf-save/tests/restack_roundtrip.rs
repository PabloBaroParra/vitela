//! Restacking (Bring forward / Send backward / to front / to back), checked
//! where it shows: pdfium's raster of the saved file, and the order the saved
//! file paints in once reopened.

use lopdf::{dictionary, Object, Stream};
use pdf_document::{Color, Command, Document, PageId, Rect, Restack};
use pdf_edit::Selection;
use pdf_save::{save_document, SaveInput, SaveIntent, SignatureAcknowledgement};

/// A 300×300 pt page: a red square under a blue one, overlapping on
/// (100..150, 100..150).
const SQUARES: &[u8] = b"1 0 0 rg 50 50 100 100 re f 0 0 1 rg 100 100 100 100 re f";
const PAGE_PT: f64 = 300.0;
/// A point inside both squares, in PDF space.
const OVERLAP: (f64, f64) = (125.0, 125.0);

fn base_bytes(content: &[u8]) -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.to_vec()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), Object::Real(PAGE_PT as f32), Object::Real(PAGE_PT as f32)],
        "Contents" => content_id,
        "Resources" => dictionary! {},
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

struct Session {
    document: Document,
    base: pdf_manip::LopdfDocument,
    bytes: Vec<u8>,
}

fn open(bytes: Vec<u8>) -> Session {
    let (base, security) = pdf_manip::open_document_from_bytes(&bytes, None).unwrap();
    let document = pdf_save::document_from_lopdf(&base, security).unwrap();
    Session {
        document,
        base,
        bytes,
    }
}

fn save(session: &Session) -> Vec<u8> {
    save_document(SaveInput {
        document: &session.document,
        base: &session.base,
        original_bytes: Some(&session.bytes),
        intent: SaveIntent::Default,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    })
    .expect("save")
}

/// The pixel at `point` (PDF space) of page one at 72 DPI, as `(r, g, b)`.
fn pixel(bytes: Vec<u8>, (x, y): (f64, f64)) -> (u8, u8, u8) {
    let renderer = pdf_render::PdfiumRenderer::new();
    let doc = renderer.open_document_from_bytes(bytes, None).unwrap();
    let bitmap = renderer
        .render_page(
            doc,
            0,
            72,
            None,
            pdf_render::RenderOptions::default(),
            pdf_render::Priority::Visible,
        )
        .wait()
        .unwrap();
    let width = bitmap.width().unwrap() as usize;
    let pixels = bitmap.get_pixels().unwrap();
    let offset = ((PAGE_PT - y) as usize * width + x as usize) * 4;
    (pixels[offset], pixels[offset + 1], pixels[offset + 2])
}

fn is_red((r, g, b): (u8, u8, u8)) -> bool {
    r > 200 && g < 60 && b < 60
}

fn is_blue((r, g, b): (u8, u8, u8)) -> bool {
    b > 200 && r < 60 && g < 60
}

fn page_content(session: &Session) -> pdf_document::PageContent {
    pdf_save::read_pending_page_content_of(
        &session.document,
        PageId(0),
        &session.base,
        pdf_save::ImportedSources::none(),
    )
    .unwrap()
}

fn square_at(session: &Session, x: f64) -> Selection {
    Selection {
        paths: page_content(session)
            .paths
            .into_iter()
            .filter(|path| (path.bbox.x - x).abs() < 1e-6)
            .collect(),
        ..Selection::default()
    }
}

fn restack(selection: &Selection, to: Restack) -> Command {
    Command::RestackContent {
        runs: selection.runs.clone(),
        images: selection.images.clone(),
        paths: selection.paths.clone(),
        to,
    }
}

fn record(session: &mut Session, command: Command) -> Result<(), pdf_save::RecordError> {
    pdf_save::record_restack(
        &mut session.document,
        &session.base,
        pdf_save::ImportedSources::none(),
        command,
    )
}

/// The pixel test: blue covers red; red brought forward covers blue, in the
/// saved file pdfium renders; and undoing it saves the page as it was.
#[test]
fn bringing_the_red_square_forward_paints_it_over_the_blue_one() {
    let mut session = open(base_bytes(SQUARES));
    assert!(is_blue(pixel(session.bytes.clone(), OVERLAP)));
    let red = square_at(&session, 50.0);
    assert_eq!(
        pdf_save::restack_offer_of(
            &session.document,
            &session.base,
            pdf_save::ImportedSources::none(),
            &red,
        ),
        Some([
            Ok(()),
            Err(pdf_edit::RestackRefusal::NothingBelow),
            Ok(()),
            Err(pdf_edit::RestackRefusal::AlreadyBack),
        ])
    );

    record(&mut session, restack(&red, Restack::Forward)).unwrap();
    assert_eq!(session.document.pending_edits.entries().len(), 1);
    let saved = save(&session);
    assert!(is_red(pixel(saved.clone(), OVERLAP)));
    // Both squares are still whole: only the overlap changed colour.
    assert!(is_red(pixel(saved.clone(), (75.0, 75.0))));
    assert!(is_blue(pixel(saved.clone(), (175.0, 175.0))));

    // Reopened, the saved file paints red last, and red is the front now.
    let reopened = open(saved);
    let paths = page_content(&reopened).paths;
    assert_eq!(paths.len(), 2);
    assert!((paths[1].bbox.x - 50.0).abs() < 1e-6, "{paths:?}");
    let red_again = square_at(&reopened, 50.0);
    let offer = pdf_save::restack_offer_of(
        &reopened.document,
        &reopened.base,
        pdf_save::ImportedSources::none(),
        &red_again,
    )
    .unwrap();
    assert_eq!(offer[2], Err(pdf_edit::RestackRefusal::AlreadyFront));

    // Undo pops it out of the queue: the save paints blue over red again.
    let mut log = std::mem::take(&mut session.document.pending_edits);
    assert!(log.undo(&mut session.document));
    session.document.pending_edits = log;
    assert!(is_blue(pixel(save(&session), OVERLAP)));
}

#[test]
fn sending_the_blue_square_to_the_back_paints_red_over_it() {
    let mut session = open(base_bytes(SQUARES));
    let blue = square_at(&session, 100.0);
    record(&mut session, restack(&blue, Restack::ToBack)).unwrap();
    assert!(is_red(pixel(save(&session), OVERLAP)));
}

/// A restack that would change nothing is refused with its reason, and
/// nothing is queued.
#[test]
fn a_restack_that_changes_nothing_is_refused() {
    let mut session = open(base_bytes(SQUARES));
    let blue = square_at(&session, 100.0);
    let error = record(&mut session, restack(&blue, Restack::ToFront)).unwrap_err();
    assert_eq!(
        pdf_save::restack_refusal(&error),
        Some(pdf_edit::RestackRefusal::AlreadyFront)
    );
    assert!(session.document.pending_edits.entries().is_empty());
}

/// A square moved and not saved yet is restacked where the move put it: the
/// restack is checked against the page with the move replayed, and both
/// reach the file.
#[test]
fn a_moved_square_restacks_before_a_save() {
    let mut session = open(base_bytes(SQUARES));
    let red = square_at(&session, 50.0);
    let moved_to = Rect {
        x: 60.0,
        y: 60.0,
        width: 100.0,
        height: 100.0,
    };
    pdf_save::record_content_command(
        &mut session.document,
        &session.base,
        pdf_save::ImportedSources::none(),
        Command::MovePath {
            item: red.paths[0].clone(),
            to: moved_to,
        },
    )
    .unwrap();
    // The offer reads the page with the move written: still under blue.
    let held = square_at(&session, 60.0);
    assert_eq!(held.paths.len(), 1);
    assert_eq!(
        pdf_save::restack_offer_of(
            &session.document,
            &session.base,
            pdf_save::ImportedSources::none(),
            &held,
        ),
        Some([
            Ok(()),
            Err(pdf_edit::RestackRefusal::NothingBelow),
            Ok(()),
            Err(pdf_edit::RestackRefusal::AlreadyBack),
        ])
    );
    record(&mut session, restack(&held, Restack::ToFront)).unwrap();
    // Written with the restack too, it is the front now.
    assert_eq!(
        pdf_save::restack_offer_of(
            &session.document,
            &session.base,
            pdf_save::ImportedSources::none(),
            &held,
        )
        .map(|offer| offer[2]),
        Some(Err(pdf_edit::RestackRefusal::AlreadyFront))
    );
    let saved = save(&session);
    assert!(is_red(pixel(saved.clone(), OVERLAP)));
    assert!(is_red(pixel(saved, (65.0, 65.0))), "the move is kept");
}

/// Two annotations the session drew, restacked: the saved `/Annots` lists
/// them in the new order.
#[test]
fn a_restacked_annotation_is_saved_in_its_new_place() {
    let mut session = open(base_bytes(b""));
    let shape = |id: u64, x: f64| {
        pdf_annotate::shape(
            pdf_document::AnnotationId(id),
            PageId(0),
            Rect {
                x,
                y: 50.0,
                width: 100.0,
                height: 100.0,
            },
            Color { r: 255, g: 0, b: 0 },
        )
    };
    let mut log = std::mem::take(&mut session.document.pending_edits);
    assert!(log.apply(
        &mut session.document,
        Command::AddAnnotation(shape(1, 50.0))
    ));
    assert!(log.apply(
        &mut session.document,
        Command::AddAnnotation(shape(2, 100.0))
    ));
    session.document.pending_edits = log;

    let command = pdf_annotate::restack_annotation(
        &session.document,
        pdf_document::AnnotationId(1),
        Restack::ToFront,
    )
    .unwrap();
    let mut log = std::mem::take(&mut session.document.pending_edits);
    assert!(log.apply(&mut session.document, command));
    session.document.pending_edits = log;

    let saved = lopdf::Document::load_mem(&save(&session)).unwrap();
    let page = *saved.get_pages().get(&1).unwrap();
    let annots = saved
        .get_dictionary(page)
        .unwrap()
        .get(b"Annots")
        .unwrap()
        .as_array()
        .unwrap()
        .clone();
    let lefts: Vec<f32> = annots
        .iter()
        .map(|entry| {
            let dict = saved.get_dictionary(entry.as_reference().unwrap()).unwrap();
            dict.get(b"Rect").unwrap().as_array().unwrap()[0]
                .as_float()
                .unwrap()
        })
        .collect();
    assert_eq!(lefts.len(), 2);
    assert!(
        lefts[0] > lefts[1],
        "the square at 50 is listed last: {lefts:?}"
    );
}

/// Moved, restacked, then edited again: the edit is refused before it can
/// leave a queue no save can replay (a checkpoint then takes over).
#[test]
fn an_edit_after_a_restack_never_strands_the_queue() {
    let mut session = open(base_bytes(SQUARES));
    let shift = |session: &Session, x: f64, to: f64| {
        let item = square_at(session, x).paths[0].clone();
        let to = Rect { x: to, ..item.bbox };
        Command::MovePath { item, to }
    };
    let record_edit = |session: &mut Session, command: Command| {
        let sources = pdf_save::ImportedSources::none();
        pdf_save::record_content_command(&mut session.document, &session.base, sources, command)
    };
    let first = shift(&session, 50.0, 60.0);
    record_edit(&mut session, first).unwrap();
    let held = square_at(&session, 60.0);
    record(&mut session, restack(&held, Restack::ToFront)).unwrap();
    let again = shift(&session, 60.0, 70.0);
    for edit in [again, Command::RemovePath(held.paths[0].clone())] {
        let refused = record_edit(&mut session, edit);
        assert!(matches!(refused, Err(pdf_save::RecordError::Refused(_))));
    }
    assert_eq!(session.document.pending_edits.entries().len(), 2);
    assert!(is_red(pixel(save(&session), OVERLAP)));
}

/// An edit on a page deleted since does not stop the others: the save skips
/// that page, and so does the check made while a restack is pending.
#[test]
fn a_deleted_page_does_not_block_edits_after_a_restack() {
    let mut source = lopdf::Document::load_mem(&base_bytes(SQUARES)).unwrap();
    let pages = source.catalog().unwrap().get(b"Pages").unwrap();
    let pages = pages.as_reference().unwrap();
    let first = source.get_pages()[&1];
    let copy = source.get_dictionary(first).unwrap().clone();
    let second = source.add_object(copy);
    let tree = source.get_dictionary_mut(pages).unwrap();
    tree.set("Kids", vec![first.into(), second.into()]);
    tree.set("Count", 2);
    let mut bytes = Vec::new();
    source.save_to(&mut bytes).unwrap();
    let mut session = open(bytes);
    let sources = pdf_save::ImportedSources::none();
    let item = square_at(&session, 50.0).paths[0].clone();
    let elsewhere = pdf_document::PathItem {
        page: PageId(1),
        ..item.clone()
    };
    let removal = Command::RemovePath(elsewhere);
    pdf_save::record_content_command(&mut session.document, &session.base, sources, removal)
        .unwrap();
    let command = Command::remove_page(&session.document, 1).unwrap();
    let mut log = std::mem::take(&mut session.document.pending_edits);
    assert!(log.apply(&mut session.document, command));
    session.document.pending_edits = log;
    let red = square_at(&session, 50.0);
    record(&mut session, restack(&red, Restack::ToFront)).unwrap();
    let to = Rect {
        x: 70.0,
        ..item.bbox
    };
    let blue = square_at(&session, 100.0).paths[0].clone();
    let moved = Command::MovePath { item: blue, to };
    pdf_save::record_content_command(&mut session.document, &session.base, sources, moved).unwrap();
    save(&session);
}

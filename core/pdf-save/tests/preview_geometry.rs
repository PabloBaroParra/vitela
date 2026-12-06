//! `preview_page_geometry` against the pdfium read it replaces.
//!
//! A preview reopen used to load every page of the bytes it had just written
//! only to learn each page's `/Rotate` — most of a refresh on a long
//! document. The model those bytes were written from already says how each
//! page is turned, so the reopen now reads the sizes alone and takes the
//! turns from the model wherever the model settles them. These pin that the
//! result is exactly what loading every page returns, on the shapes where
//! the model and pdfium could disagree: an inherited `/Rotate`, values that
//! are not a plain quarter turn, an indirect one, and pages turned, inserted
//! or imported in the session.

use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document as RawDocument, Object, Stream};
use pdf_document::{Command, Document, ImportedDocumentId, Orientation, PageId, PageSize};
use pdf_manip::LopdfDocument;
use pdf_render::{PageGeometry, PageRotation, PdfiumRenderer, Priority};
use pdf_save::{
    bridge, preview_page_geometry, preview_page_turns, save_preview, ImportedSources, SaveInput,
    SaveIntent, SignatureAcknowledgement,
};

/// One Letter page per entry of `turns`, each carrying that `/Rotate` value
/// on its own dictionary when it is `Some`, under a single page-tree root
/// that carries `root_rotate` when that is `Some`.
fn pdf_with_turns(turns: &[Option<Object>], root_rotate: Option<i64>) -> Vec<u8> {
    let mut doc = RawDocument::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::new();
    for (index, turn) in turns.iter().enumerate() {
        let content = Content {
            operations: vec![Operation::new(
                "Tj",
                vec![Object::string_literal(format!("page {index}"))],
            )],
        };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let mut page = dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        };
        if let Some(turn) = turn {
            page.set("Rotate", turn.clone());
        }
        kids.push(Object::Reference(doc.add_object(page)));
    }
    let mut root = dictionary! {
        "Type" => "Pages",
        "Count" => kids.len() as i64,
        "Kids" => kids,
    };
    if let Some(degrees) = root_rotate {
        root.set("Rotate", degrees);
    }
    doc.objects.insert(pages_id, Object::Dictionary(root));
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).expect("serialize fixture");
    bytes
}

fn integers(degrees: &[i64]) -> Vec<Option<Object>> {
    degrees
        .iter()
        .map(|&degrees| Some(degrees.into()))
        .collect()
}

/// A session over `bytes`: the parsed base and the model a document open
/// builds from it.
struct Session {
    bytes: Vec<u8>,
    base: LopdfDocument,
    document: Document,
}

impl Session {
    fn open(bytes: Vec<u8>) -> Self {
        let base =
            LopdfDocument::from_lopdf(RawDocument::load_mem(&bytes).expect("fixture parses"));
        let document = bridge::document_from_lopdf(&base, None).expect("model from base");
        Self {
            bytes,
            base,
            document,
        }
    }

    fn apply(&mut self, command: Command) {
        let mut log = std::mem::take(&mut self.document.pending_edits);
        log.apply(&mut self.document, command);
        self.document.pending_edits = log;
    }

    fn turn_pages(&mut self, pages: &[u32], delta_degrees: i32) {
        self.apply(Command::RotatePages {
            pages: pages.iter().map(|&page| PageId(page)).collect(),
            delta_degrees,
        });
    }

    fn preview(&self, sources: ImportedSources<'_, '_>) -> Vec<u8> {
        save_preview(SaveInput {
            document: &self.document,
            base: &self.base,
            original_bytes: Some(&self.bytes),
            intent: SaveIntent::Default,
            signatures: SignatureAcknowledgement::ProceedAndInvalidate,
            imported_sources: sources,
        })
        .expect("the preview saves")
    }

    /// The preview's geometry both ways — loading every page, and the sizes
    /// plus the model's turns — with the turns the model could vouch for.
    fn geometry_both_ways(
        &self,
        sources: ImportedSources<'_, '_>,
    ) -> (
        Vec<PageGeometry>,
        Vec<PageGeometry>,
        Vec<Option<PageRotation>>,
    ) {
        let renderer = PdfiumRenderer::new();
        let handle = renderer
            .open_document_from_bytes(self.preview(sources), None)
            .expect("the preview reopens");
        let full = renderer.page_geometry(handle, Priority::Visible).wait();
        let composed = preview_page_geometry(
            &renderer,
            handle,
            &self.document,
            &self.base,
            sources,
            Priority::Visible,
        );
        let _ = renderer.close_document(handle);
        (
            full.expect("every page loads"),
            composed.expect("the composed geometry reads"),
            preview_page_turns(&self.document, &self.base, sources),
        )
    }
}

const NONE: PageRotation = PageRotation::None;
const CW90: PageRotation = PageRotation::Clockwise90;
const CW180: PageRotation = PageRotation::Clockwise180;
const CW270: PageRotation = PageRotation::Clockwise270;

fn rotations(geometry: &[PageGeometry]) -> Vec<PageRotation> {
    geometry.iter().map(|page| page.rotation).collect()
}

#[test]
fn quarter_turns_on_the_page_itself_come_from_the_model() {
    let session = Session::open(pdf_with_turns(
        &integers(&[0, 90, 180, 270, -90, 450]),
        None,
    ));

    let (full, composed, turns) = session.geometry_both_ways(ImportedSources::none());

    assert_eq!(composed, full);
    assert_eq!(rotations(&full), [NONE, CW90, CW180, CW270, CW270, CW90]);
    assert_eq!(
        turns,
        [NONE, CW90, CW180, CW270, CW270, CW90].map(Some),
        "every turn is the model's: no page had to be loaded"
    );
}

#[test]
fn a_page_without_rotate_anywhere_is_upright_from_the_model() {
    let session = Session::open(pdf_with_turns(&[None, None], None));

    let (full, composed, turns) = session.geometry_both_ways(ImportedSources::none());

    assert_eq!(composed, full);
    assert_eq!(turns, [Some(NONE), Some(NONE)]);
}

/// The model reads a page's own `/Rotate` only; pdfium inherits one from the
/// page tree. Any `/Rotate` above the pages could reach a page the model
/// thinks is upright — inserted and imported ones too — so none is trusted.
#[test]
fn an_inherited_rotate_is_read_from_pdfium() {
    let session = Session::open(pdf_with_turns(
        &[Some(0.into()), Some(90.into()), None],
        Some(270),
    ));

    let (full, composed, turns) = session.geometry_both_ways(ImportedSources::none());

    assert_eq!(composed, full);
    assert_eq!(rotations(&full), [NONE, CW90, CW270]);
    assert_eq!(turns, [None, None, None]);
}

/// pdfium truncates `/Rotate` to quarter turns (`135` is a quarter turn,
/// `-135` three), resolves an indirect one and reads a real number; the
/// model does none of that. Those pages are read from pdfium, the plain one
/// beside them is not.
#[test]
fn a_rotate_the_model_does_not_read_as_pdfium_does_is_read_from_pdfium() {
    let mut raw_turns = integers(&[135, -135, -45, 90]);
    raw_turns.push(Some(Object::Real(90.5)));
    let session = Session::open(pdf_with_turns(&raw_turns, None));

    let (full, composed, turns) = session.geometry_both_ways(ImportedSources::none());

    assert_eq!(composed, full);
    assert_eq!(turns, [None, None, None, Some(CW90), None]);
}

#[test]
fn an_indirect_rotate_is_read_from_pdfium() {
    let mut doc = RawDocument::load_mem(&pdf_with_turns(&[None, None], None)).unwrap();
    let turn = doc.add_object(Object::Integer(90));
    let first = doc.get_pages()[&1];
    doc.get_dictionary_mut(first)
        .unwrap()
        .set("Rotate", Object::Reference(turn));
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    let session = Session::open(bytes);

    let (full, composed, turns) = session.geometry_both_ways(ImportedSources::none());

    assert_eq!(composed, full);
    assert_eq!(rotations(&full)[0], CW90);
    assert_eq!(turns, [None, Some(NONE)]);
}

#[test]
fn pages_turned_in_the_session_come_from_the_model() {
    let mut session = Session::open(pdf_with_turns(&integers(&[0, -90, 180, 90]), None));
    session.turn_pages(&[0, 1], 90);
    session.turn_pages(&[2], -90);

    let (full, composed, turns) = session.geometry_both_ways(ImportedSources::none());

    assert_eq!(composed, full);
    assert_eq!(rotations(&full), [CW90, NONE, CW90, CW90]);
    assert!(turns.iter().all(Option::is_some));
}

#[test]
fn an_odd_rotate_turned_in_the_session_is_still_read_from_pdfium() {
    let mut session = Session::open(pdf_with_turns(&integers(&[135, 0]), None));
    session.turn_pages(&[0, 1], 90);

    let (full, composed, turns) = session.geometry_both_ways(ImportedSources::none());

    assert_eq!(composed, full);
    assert_eq!(turns, [None, Some(CW90)]);
}

#[test]
fn a_page_turned_under_an_inherited_rotate_is_read_from_pdfium() {
    let mut session = Session::open(pdf_with_turns(&[None, Some(0.into())], Some(90)));
    session.turn_pages(&[0], 90);

    let (full, composed, _) = session.geometry_both_ways(ImportedSources::none());

    assert_eq!(composed, full);
}

#[test]
fn inserted_and_imported_pages_match_pdfium() {
    // The source's second page inherits its turn from the source's root, the
    // first overrides it with its own.
    let source_bytes = pdf_with_turns(&[Some(180.into()), None], Some(90));
    let source = LopdfDocument::from_lopdf(RawDocument::load_mem(&source_bytes).unwrap());
    let plain_bytes = pdf_with_turns(&integers(&[270]), None);
    let plain = LopdfDocument::from_lopdf(RawDocument::load_mem(&plain_bytes).unwrap());

    let mut session = Session::open(pdf_with_turns(&integers(&[0, 90]), None));
    let blank = Command::insert_blank_page(
        &mut session.document,
        1,
        PageSize::A4,
        Orientation::Portrait,
    )
    .expect("an id to spare");
    session.apply(blank);
    let first = session.document.next_page_id().expect("an id to spare");
    let inherited = bridge::imported_pages_from_lopdf(&source, ImportedDocumentId(1), first)
        .expect("source pages");
    session.apply(Command::ImportPages {
        index: 0,
        pages: inherited,
    });
    let next = session.document.next_page_id().expect("an id to spare");
    let own = bridge::imported_pages_from_lopdf(&plain, ImportedDocumentId(2), next)
        .expect("source pages");
    session.apply(Command::ImportPages {
        index: 5,
        pages: own,
    });
    let sources = [
        (ImportedDocumentId(1), &source),
        (ImportedDocumentId(2), &plain),
    ];

    let (full, composed, turns) = session.geometry_both_ways(ImportedSources::new(&sources));

    assert_eq!(composed, full);
    assert_eq!(full.len(), 6);
    // Both pages of the source with a turned root are pdfium's to answer;
    // the base pages, the blank and the plain import are the model's.
    assert_eq!(turns[0], None);
    assert_eq!(turns[1], None);
    assert!(turns[2..].iter().all(Option::is_some), "{turns:?}");
}

#[test]
fn a_blank_page_inserted_under_an_inherited_rotate_matches_pdfium() {
    let mut session = Session::open(pdf_with_turns(&[None], Some(180)));
    let blank = Command::insert_blank_page(
        &mut session.document,
        1,
        PageSize::A4,
        Orientation::Portrait,
    )
    .expect("an id to spare");
    session.apply(blank);

    let (full, composed, turns) = session.geometry_both_ways(ImportedSources::none());

    assert_eq!(composed, full);
    assert_eq!(turns, [None, None]);
}

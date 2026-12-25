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

fn numbers(edges: [f32; 4]) -> Object {
    Object::Array(edges.map(Object::Real).to_vec())
}

/// [`pdf_with_turns`]' pages with each one's `/MediaBox` and `/CropBox` as
/// given, and `root_crop` on the page tree's root.
fn pdf_with_boxes(boxes: &[(Object, Option<Object>)], root_crop: Option<Object>) -> Vec<u8> {
    let turns: Vec<_> = (0..boxes.len())
        .map(|index| Some((index as i64 * 90).into()))
        .collect();
    let mut doc = RawDocument::load_mem(&pdf_with_turns(&turns, None)).unwrap();
    let pages: Vec<_> = doc.get_pages().into_values().collect();
    let root = doc.get_dictionary(pages[0]).unwrap();
    let root = root.get(b"Parent").unwrap().as_reference().unwrap();
    for (&page, (media, crop)) in pages.iter().zip(boxes) {
        let page = doc.get_dictionary_mut(page).unwrap();
        page.set("MediaBox", media.clone());
        if let Some(crop) = crop {
            page.set("CropBox", crop.clone());
        }
    }
    if let Some(crop) = root_crop {
        doc.get_dictionary_mut(root).unwrap().set("CropBox", crop);
    }
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

fn origins(geometry: &[PageGeometry]) -> Vec<(f32, f32)> {
    geometry
        .iter()
        .map(|page| (page.origin_x_pt, page.origin_y_pt))
        .collect()
}

/// Every reader of a page's box — pdfium, this crate, `pdf-manip` and
/// `pdf-edit` — against the same pages, each of them turned differently.
#[test]
fn every_reader_agrees_on_where_a_page_starts() {
    let session = Session::open(pdf_with_boxes(
        &[
            (numbers([0.0, 7.83, 595.5, 850.08]), None),
            (
                numbers([-20.0, -30.5, 380.0, 569.5]),
                Some(numbers([500.0, 500.0, 10.0, -100.0])),
            ),
            (numbers([400.0, 600.0, 100.0, 50.25]), None),
            (
                numbers([0.0, 0.0, 400.0, 600.0]),
                Some(numbers([50.0, 60.0, 250.0, 360.0])),
            ),
        ],
        None,
    ));

    let (full, composed, turns) = session.geometry_both_ways(ImportedSources::none());

    assert_eq!(composed, full);
    assert!(turns.iter().all(Option::is_some));
    assert_eq!(
        origins(&full),
        [(0.0, 7.83), (10.0, -30.5), (100.0, 50.25), (50.0, 60.0)]
    );

    let opened = pdf_manip::OpenedRotations::capture(&session.document);
    let manip =
        pdf_manip::current_page_dimensions(&session.document, &session.base, &opened, |_| None);
    let base = session.base.as_lopdf();
    for ((pdfium, manip), page) in full.iter().zip(manip).zip(base.get_pages().into_values()) {
        let close = |a: f64, b: f32| (a - f64::from(b)).abs() < 1e-3;
        assert!(
            close(manip.width_pt, pdfium.width_pt),
            "{manip:?} {pdfium:?}"
        );
        assert!(
            close(manip.height_pt, pdfium.height_pt),
            "{manip:?} {pdfium:?}"
        );
        assert!(
            close(manip.origin_x_pt, pdfium.origin_x_pt),
            "{manip:?} {pdfium:?}"
        );
        assert!(
            close(manip.origin_y_pt, pdfium.origin_y_pt),
            "{manip:?} {pdfium:?}"
        );
        let edit = pdf_edit::visible_page_box(base, page);
        assert!(close(edit.x, pdfium.origin_x_pt) && close(edit.y, pdfium.origin_y_pt));
    }
}

/// A box on the page tree reaches the pages under it, and would reach a page
/// a save adds there: pdfium is the one asked about those.
#[test]
fn an_inherited_crop_box_moves_the_pages_under_it() {
    let media = numbers([0.0, 0.0, 600.0, 800.0]);
    let mut session = Session::open(pdf_with_boxes(
        &[(media.clone(), None), (media, None)],
        Some(numbers([30.0, 40.0, 500.0, 700.0])),
    ));
    let blank = Command::insert_blank_page(
        &mut session.document,
        1,
        PageSize::A4,
        Orientation::Portrait,
    )
    .expect("an id to spare");
    session.apply(blank);

    let (full, composed, _) = session.geometry_both_ways(ImportedSources::none());

    assert_eq!(composed, full);
    assert_eq!(origins(&full)[0], (30.0, 40.0));
    assert_eq!(origins(&full)[2], (30.0, 40.0));
}

/// What pdfium makes of a box no reader should have to guess at.
#[test]
fn boxes_the_file_does_not_say_plainly_are_read_from_pdfium() {
    let media = numbers([5.0, 6.0, 605.0, 806.0]);
    let bytes = pdf_with_boxes(
        &[
            // Off the page altogether, empty, and short of a corner.
            (media.clone(), Some(numbers([900.0, 900.0, 950.0, 950.0]))),
            (media.clone(), Some(numbers([10.0, 10.0, 10.0, 10.0]))),
            (media, Some(Object::Array(vec![1.into(), 2.into()]))),
        ],
        None,
    );
    let session = Session::open(bytes);

    let (full, composed, _) = session.geometry_both_ways(ImportedSources::none());

    assert_eq!(composed, full);
}

#[test]
fn an_imported_page_keeps_where_it_starts() {
    let source_bytes = pdf_with_boxes(&[(numbers([0.0, 8.0, 400.0, 608.0]), None)], None);
    let source = LopdfDocument::from_lopdf(RawDocument::load_mem(&source_bytes).unwrap());
    let mut session = Session::open(pdf_with_turns(&integers(&[0]), None));
    let first = session.document.next_page_id().expect("an id to spare");
    let pages = bridge::imported_pages_from_lopdf(&source, ImportedDocumentId(1), first)
        .expect("source pages");
    session.apply(Command::ImportPages { index: 0, pages });
    let sources = [(ImportedDocumentId(1), &source)];

    let (full, composed, _) = session.geometry_both_ways(ImportedSources::new(&sources));

    assert_eq!(composed, full);
    assert_eq!(origins(&full), [(0.0, 8.0), (0.0, 0.0)]);
}

/// The point of all of it: a run's box, placed, is over the run's ink. The
/// ink is a black block drawn as text would be — found in the raster, not
/// computed — on pages that start above, below and inside 0,0, at every turn.
#[test]
fn a_placed_box_covers_the_ink_it_was_read_from() {
    let mut doc = RawDocument::load_mem(&pdf_with_boxes(
        &[
            (numbers([0.0, 37.83, 400.0, 637.83]), None),
            (numbers([-60.0, -45.0, 340.0, 555.0]), None),
            (
                numbers([0.0, 0.0, 500.0, 700.0]),
                Some(numbers([80.0, 90.0, 480.0, 690.0])),
            ),
            (numbers([33.0, 0.0, 433.0, 600.0]), None),
        ],
        None,
    ))
    .unwrap();
    let block = pdf_render::TextRect {
        x_pt: 120.0,
        y_pt: 200.0,
        width_pt: 90.0,
        height_pt: 30.0,
    };
    for page in doc.get_pages().into_values().collect::<Vec<_>>() {
        let content = doc.add_object(Stream::new(
            dictionary! {},
            b"0 0 0 rg 120 200 90 30 re f".to_vec(),
        ));
        let page = doc.get_dictionary_mut(page).unwrap();
        page.set("Contents", content);
    }
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();

    let renderer = PdfiumRenderer::new();
    let handle = renderer.open_document_from_bytes(bytes, None).unwrap();
    let geometry = renderer
        .page_geometry(handle, Priority::Visible)
        .wait()
        .unwrap();
    for (index, page) in geometry.into_iter().enumerate() {
        let bitmap = renderer
            .render_page(
                handle,
                index as u32,
                144,
                None,
                pdf_render::RenderOptions::default(),
                Priority::Visible,
            )
            .wait()
            .unwrap();
        let (width, pixels) = (bitmap.width().unwrap(), bitmap.get_pixels().unwrap());
        let mut ink = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for (at, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
            if pixel[0] < 64 {
                let (x, y) = (at as u32 % width, at as u32 / width);
                ink[0] = ink[0].min(f64::from(x));
                ink[1] = ink[1].min(f64::from(y));
                ink[2] = ink[2].max(f64::from(x + 1));
                ink[3] = ink[3].max(f64::from(y + 1));
            }
        }
        let placed = pdf_render::place_rect(block, page.placement(2.0));
        let edges = [
            placed.left,
            placed.top,
            placed.left + placed.width,
            placed.top + placed.height,
        ];
        for (ink, edge) in ink.iter().zip(edges) {
            assert!(
                (ink - edge).abs() <= 1.5,
                "page {index}: {ink} against {edge}"
            );
        }
    }
    let _ = renderer.close_document(handle);
}

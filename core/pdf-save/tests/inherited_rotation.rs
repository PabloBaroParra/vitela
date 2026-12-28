//! A page is turned by its own `/Rotate` or, without one, by the nearest one
//! above it in the page tree. The model holds the turn the page is shown at
//! either way, so a turn made in the session starts from what the reader
//! sees; checked against what pdfium reports for the bytes written.

use lopdf::{dictionary, Document as RawDocument, Object, Stream};
use pdf_document::{
    Command, Document, ImportedDocumentId, Orientation, PageId, PageSize, Rotation,
};
use pdf_manip::{current_page_dimensions, LopdfDocument, OpenedRotations};
use pdf_render::{PageRotation, PdfiumRenderer, Priority};
use pdf_save::{
    bridge, save_document, save_preview, ImportedSources, SaveInput, SaveIntent,
    SignatureAcknowledgement,
};

/// Portrait pages under a branch of the page tree turned by `branch`, itself
/// under a root turned by 270 that no page may take: the branch is nearer.
fn pdf(own: &[Option<i64>], branch: impl Into<Object>) -> Vec<u8> {
    let mut doc = RawDocument::with_version("1.5");
    let root_id = doc.new_object_id();
    let branch_id = doc.new_object_id();
    let mut kids: Vec<Object> = Vec::new();
    for turn in own {
        let content = doc.add_object(Stream::new(dictionary! {}, b"0 0 9 9 re f".to_vec()));
        let mut page = dictionary! {
            "Type" => "Page",
            "Parent" => branch_id,
            "Contents" => content,
            "MediaBox" => vec![0.into(), 0.into(), 300.into(), 500.into()],
        };
        if let Some(turn) = turn {
            page.set("Rotate", *turn);
        }
        kids.push(doc.add_object(page).into());
    }
    let count = kids.len() as i64;
    let branch = dictionary! {
        "Type" => "Pages", "Parent" => root_id, "Count" => count, "Kids" => kids,
        "Rotate" => branch.into(),
    };
    doc.objects.insert(branch_id, branch.into());
    let root = dictionary! {
        "Type" => "Pages", "Count" => count, "Kids" => vec![branch_id.into()], "Rotate" => 270,
    };
    doc.objects.insert(root_id, root.into());
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => root_id });
    doc.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).expect("serialize fixture");
    bytes
}

/// Inherited, own, and own over the inherited one that says upright.
fn mixed() -> Vec<u8> {
    pdf(&[None, Some(180), Some(0)], 90)
}

const MIXED: [i32; 3] = [90, 180, 0];

struct Session {
    bytes: Vec<u8>,
    base: LopdfDocument,
    opened: OpenedRotations,
    document: Document,
}

impl Session {
    fn open(bytes: Vec<u8>) -> Self {
        let base = LopdfDocument::from_lopdf(RawDocument::load_mem(&bytes).expect("parses"));
        let document = bridge::document_from_lopdf(&base, None).expect("model from base");
        Self {
            opened: OpenedRotations::capture(&document),
            bytes,
            base,
            document,
        }
    }

    fn apply(&mut self, command: Command) {
        let mut log = std::mem::take(&mut self.document.pending_edits);
        assert!(log.apply(&mut self.document, command));
        self.document.pending_edits = log;
    }

    fn undo(&mut self) {
        let mut log = std::mem::take(&mut self.document.pending_edits);
        assert!(log.undo(&mut self.document));
        self.document.pending_edits = log;
    }

    fn turn_all(&mut self, delta_degrees: i32) {
        self.apply(Command::RotatePages {
            pages: self.document.pages.iter().map(|page| page.id).collect(),
            delta_degrees,
        });
    }

    fn input<'a>(&'a self, imported_sources: ImportedSources<'a, 'a>) -> SaveInput<'a> {
        SaveInput {
            document: &self.document,
            base: &self.base,
            original_bytes: Some(&self.bytes),
            intent: SaveIntent::Default,
            signatures: SignatureAcknowledgement::Unacknowledged,
            imported_sources,
        }
    }

    /// The preview, the save and the save opened again all show `degrees`,
    /// and the pages are laid out for it.
    fn assert_shown(&self, degrees: &[i32], sources: ImportedSources<'_, '_>) {
        assert_eq!(turns(&self.document), degrees, "model");
        let preview = save_preview(self.input(sources)).expect("previews");
        let saved = save_document(self.input(sources)).expect("saves");
        let reopened = Session::open(saved.clone());
        assert_eq!(turns(&reopened.document), degrees, "reopened");

        let laid_out = current_page_dimensions(&self.document, &self.base, &self.opened, |id| {
            sources.get(id)
        });
        for (bytes, which) in [(preview, "preview"), (saved, "save")] {
            let renderer = PdfiumRenderer::new();
            let handle = renderer
                .open_document_from_bytes(bytes, None)
                .expect("reopens");
            let drawn = renderer.page_geometry(handle, Priority::Visible).wait();
            let _ = renderer.close_document(handle);
            let drawn = drawn.expect("every page loads");
            let seen: Vec<_> = drawn
                .iter()
                .map(|page| drawn_degrees(page.rotation))
                .collect();
            assert_eq!(seen, degrees, "{which}");
            for (drawn, laid_out) in drawn.iter().zip(&laid_out) {
                let size = (laid_out.width_pt.round(), laid_out.height_pt.round());
                let drawn = (drawn.width_pt.round(), drawn.height_pt.round());
                assert_eq!((f64::from(drawn.0), f64::from(drawn.1)), size, "{which}");
            }
        }
    }
}

fn turns(document: &Document) -> Vec<i32> {
    let degrees = |rotation| match rotation {
        Rotation::None => 0,
        Rotation::Clockwise90 => 90,
        Rotation::Clockwise180 => 180,
        Rotation::Clockwise270 => 270,
    };
    let pages = document.pages.iter();
    pages.map(|page| degrees(page.rotation)).collect()
}

fn drawn_degrees(rotation: PageRotation) -> i32 {
    match rotation {
        PageRotation::None => 0,
        PageRotation::Clockwise90 => 90,
        PageRotation::Clockwise180 => 180,
        PageRotation::Clockwise270 => 270,
    }
}

/// Each page's own `/Rotate`, as written.
fn own_turns(bytes: &[u8]) -> Vec<Option<i64>> {
    let doc = RawDocument::load_mem(bytes).expect("parses");
    let own = |page| {
        let page = doc.get_dictionary(page).expect("a page");
        page.get(b"Rotate").and_then(Object::as_i64).ok()
    };
    doc.get_pages().into_values().map(own).collect()
}

#[test]
fn every_kind_of_turn_is_shown_turned_and_undone() {
    let mut session = Session::open(mixed());
    session.assert_shown(&MIXED, ImportedSources::none());
    for delta in [90, 180, 270, -90] {
        session.turn_all(delta);
        let turned = MIXED.map(|degrees| (degrees + delta).rem_euclid(360));
        session.assert_shown(&turned, ImportedSources::none());
        session.undo();
        session.assert_shown(&MIXED, ImportedSources::none());
    }
}

#[test]
fn every_inherited_turn_takes_a_quarter_turn() {
    for inherited in [0_i32, 90, 180, 270, -90, 450] {
        let mut session = Session::open(pdf(&[None], inherited));
        let start = inherited.rem_euclid(360);
        session.assert_shown(&[start], ImportedSources::none());
        session.turn_all(90);
        session.assert_shown(&[(start + 90) % 360], ImportedSources::none());
    }
}

#[test]
fn an_indirect_turn_is_read_and_turned() {
    let mut doc = RawDocument::load_mem(&pdf(&[None], 0)).unwrap();
    let turn = doc.add_object(90);
    let page = doc.get_pages()[&1];
    doc.get_dictionary_mut(page).unwrap().set("Rotate", turn);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();

    let mut session = Session::open(bytes);
    session.assert_shown(&[90], ImportedSources::none());
    session.turn_all(90);
    session.assert_shown(&[180], ImportedSources::none());
}

/// A turn that is no quarter turn is none to the model, inherited or not. A
/// page turned from there is written as the model has it by either way of
/// saving, and left alone it keeps what it says.
#[test]
fn an_odd_turn_is_replaced_by_the_one_made() {
    let odd = || Session::open(pdf(&[None, Some(-45), Some(0)], 135));
    assert_eq!(turns(&odd().document), [0, 0, 0]);
    let mut session = odd();
    session.turn_all(90);
    session.assert_shown(&[90, 90, 90], ImportedSources::none());
    session.apply(Command::MovePage { from: 2, to: 0 });
    session.assert_shown(&[90, 90, 90], ImportedSources::none());

    let mut session = odd();
    session.apply(Command::MovePage { from: 2, to: 0 });
    let saved = save_document(session.input(ImportedSources::none())).expect("saves");
    assert_eq!(own_turns(&saved), [Some(0), None, Some(-45)]);
}

/// Neither an untouched file nor one turned and turned back has a page to
/// write, by either way of saving.
#[test]
fn an_unturned_page_is_not_written() {
    let mut session = Session::open(mixed());
    let own = own_turns(&session.bytes);
    session.turn_all(90);
    session.undo();
    let appended = |session: &Session| {
        let saved = save_document(session.input(ImportedSources::none())).expect("saves");
        assert!(saved.starts_with(&session.bytes));
        saved[session.bytes.len()..].to_vec()
    };
    let writes_a_page = |session: &Session| {
        let page = b"/MediaBox";
        appended(session).windows(page.len()).any(|at| at == page)
    };
    assert!(!writes_a_page(&session));
    assert!(!writes_a_page(&Session::open(mixed())));
    let mut turned = Session::open(mixed());
    turned.turn_all(90);
    assert!(writes_a_page(&turned));

    // A page list edit rewrites the file, and still says nothing new of a
    // page that was only moved.
    session.apply(Command::MovePage { from: 2, to: 0 });
    let saved = save_document(session.input(ImportedSources::none())).expect("saves");
    assert_eq!(own_turns(&saved), [own[2], own[0], own[1]]);
}

/// The way a save is written when the page list changed too.
#[test]
fn turns_survive_moves_and_deletions() {
    let mut session = Session::open(mixed());
    session.turn_all(90);
    session.apply(Command::MovePage { from: 0, to: 2 });
    session.assert_shown(&[270, 90, 180], ImportedSources::none());
    let remove = Command::remove_page(&session.document, 0).expect("a page to delete");
    session.apply(remove);
    session.assert_shown(&[90, 180], ImportedSources::none());
}

/// A new page goes in the page tree beside the others, where it would take
/// their turn: it is written as the model has it.
#[test]
fn pages_added_under_a_turned_tree_keep_their_own_turn() {
    let mut session = Session::open(mixed());
    let blank = Command::insert_blank_page(
        &mut session.document,
        1,
        PageSize::A4,
        Orientation::Portrait,
    );
    session.apply(blank.expect("an id to spare"));
    session.assert_shown(&[90, 0, 180, 0], ImportedSources::none());

    // An upright file, and this one's own pages: a duplicate page.
    let plain = pdf(&[None], 0);
    let plain = LopdfDocument::from_lopdf(RawDocument::load_mem(&plain).unwrap());
    let own = LopdfDocument::from_lopdf(RawDocument::load_mem(&session.bytes).unwrap());
    let sources = [
        (ImportedDocumentId(1), &plain),
        (ImportedDocumentId(2), &own),
    ];
    for (id, source) in sources {
        let first: PageId = session.document.next_page_id().expect("an id to spare");
        let pages = bridge::imported_pages_from_lopdf(source, id, first).expect("source pages");
        session.apply(Command::ImportPages { index: 1, pages });
    }
    let sources = ImportedSources::new(&sources);
    session.assert_shown(&[90, 90, 180, 0, 0, 0, 180, 0], sources);
    session.turn_all(90);
    session.assert_shown(&[180, 180, 270, 90, 90, 90, 270, 90], sources);
}

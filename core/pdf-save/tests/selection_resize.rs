//! Matching sizes in a selection (#894): a batch that resizes some members
//! and moves others records, folds into a queued selection batch — after an
//! align, or a match before it — and saves the boxes the reader saw.

use lopdf::{dictionary, Object, Stream};
use pdf_document::{Command, Document, PageId, PathItem, Rect};
use pdf_manip::LopdfDocument;
use pdf_save::{
    record_content_batch, save_document, ImportedSources, SaveInput, SaveIntent,
    SignatureAcknowledgement,
};

/// Two filled rectangles of different sizes.
const SHAPES: &[u8] = b"0 0 1 rg 100 500 30 60 re f\n1 0 0 rg 250 300 80 40 re f";

fn pdf_bytes(content: &[u8]) -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let stream = doc.add_object(Stream::new(dictionary! {}, content.to_vec()));
    let page = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Contents" => stream,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()],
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
    base: LopdfDocument,
    bytes: Vec<u8>,
}

impl Session {
    fn open(bytes: Vec<u8>) -> Self {
        let (base, security) = pdf_manip::open_document_from_bytes(&bytes, None).unwrap();
        let document = pdf_save::document_from_lopdf(&base, security).unwrap();
        Session {
            document,
            base,
            bytes,
        }
    }

    /// The paths of page 0 as a shell reads them now: pending edits laid on.
    fn paths(&self) -> Vec<PathItem> {
        pdf_save::read_pending_page_content_of(
            &self.document,
            PageId(0),
            &self.base,
            ImportedSources::none(),
        )
        .unwrap()
        .paths
    }

    fn selection(&self) -> pdf_edit::Selection {
        pdf_edit::Selection {
            paths: self.paths(),
            ..pdf_edit::Selection::default()
        }
    }

    fn record(&mut self, batch: Command) -> Result<(), pdf_save::RecordError> {
        record_content_batch(
            &mut self.document,
            &self.base,
            ImportedSources::none(),
            batch,
        )
    }

    /// `placed` from what the page shows now, as one batch.
    fn place(&mut self, edit: impl FnOnce(&mut [PathItem])) {
        let selection = self.selection();
        let mut placed = selection.clone();
        edit(&mut placed.paths);
        let batch = pdf_edit::place_selection(&selection, &placed).expect("a batch");
        self.record(batch).expect("the batch records");
    }

    fn saved(&self) -> Session {
        let bytes = save_document(SaveInput {
            document: &self.document,
            base: &self.base,
            original_bytes: Some(&self.bytes),
            intent: SaveIntent::Default,
            signatures: SignatureAcknowledgement::Unacknowledged,
            imported_sources: ImportedSources::none(),
        })
        .expect("the save is written");
        Session::open(bytes)
    }
}

fn boxes(paths: &[PathItem]) -> Vec<Rect> {
    paths.iter().map(|path| path.bbox).collect()
}

fn close(a: &[Rect], b: &[Rect]) {
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(b) {
        let pairs = [
            (a.x, b.x),
            (a.y, b.y),
            (a.width, b.width),
            (a.height, b.height),
        ];
        assert!(
            pairs.iter().all(|(a, b)| (a - b).abs() < 0.01),
            "{a:?} vs {b:?}"
        );
    }
}

#[test]
fn a_selection_resized_in_one_batch_saves_its_new_sizes() {
    let mut session = Session::open(pdf_bytes(SHAPES));
    session.place(|paths| paths[0].bbox.width = 80.0);
    let expected = boxes(&session.paths());
    assert_eq!(expected[0].width, 80.0);
    assert_eq!(session.document.pending_edits.entries().len(), 1);

    close(&boxes(&session.saved().paths()), &expected);
}

/// Align, then match: the resize folds into the queued move of the same
/// members, one entry carrying both, and saves where the reader saw it.
#[test]
fn a_resize_after_a_queued_move_folds_into_it() {
    let mut session = Session::open(pdf_bytes(SHAPES));
    session.place(|paths| paths[1].bbox.x = 100.0);
    session.place(|paths| paths[0].bbox.height = 40.0);

    let entries = session.document.pending_edits.entries();
    assert_eq!(entries.len(), 1, "{entries:?}");
    let Command::Batch(children) = &entries[0] else {
        panic!("a batch");
    };
    assert!(
        matches!(children[0], Command::ResizePath { .. }),
        "{children:?}"
    );
    let expected = boxes(&session.paths());
    assert_eq!((expected[0].height, expected[1].x), (40.0, 100.0));
    close(&boxes(&session.saved().paths()), &expected);
}

/// Matched twice — the width, then a move or another size — each step
/// folds; the resize stays a resize.
#[test]
fn a_queued_resize_folds_a_second_resize_or_a_move() {
    let mut session = Session::open(pdf_bytes(SHAPES));
    session.place(|paths| paths[0].bbox.width = 80.0);
    session.place(|paths| paths[0].bbox.width = 50.0);
    session.place(|paths| paths[0].bbox.x = 20.0);

    let entries = session.document.pending_edits.entries();
    assert_eq!(entries.len(), 1, "{entries:?}");
    let expected = boxes(&session.paths());
    assert_eq!((expected[0].x, expected[0].width), (20.0, 50.0));
    close(&boxes(&session.saved().paths()), &expected);
}

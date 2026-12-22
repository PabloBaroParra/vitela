//! A replay writes its edits one by one, and each writes the page's stream
//! into a copy of its own: what it leaves behind must not pile up. Moving a
//! drawing of 500 shapes on a page of 5 MB would hold 2.5 GB of dead streams
//! until the save swept them.

use std::collections::HashMap;

use lopdf::{dictionary, Document as LopdfDoc, Object, ObjectId, Stream};
use pdf_document::{Command, Document, EditLog, PageContent, PageId, Rect};

const EDITS: usize = 12;

/// Two pages, each painting [`EDITS`] squares from the streams `share` gives
/// it: one stream for both, or a stream each.
fn pages(share: bool) -> (LopdfDoc, [ObjectId; 2]) {
    let mut doc = LopdfDoc::with_version("1.7");
    let pages_id = doc.new_object_id();
    let squares: String = (0..EDITS)
        .map(|at| format!("{} 100 10 10 re f\n", at * 20))
        .collect();
    let first = doc.add_object(Stream::new(dictionary! {}, squares.clone().into_bytes()));
    let second = if share {
        first
    } else {
        doc.add_object(Stream::new(dictionary! {}, squares.into_bytes()))
    };
    let pages = [first, second].map(|contents| {
        doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 600.into(), 600.into()],
            "Contents" => contents,
        })
    });
    let kids: Vec<Object> = pages.iter().map(|page| (*page).into()).collect();
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => 2 }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    (doc, pages)
}

fn read(doc: &LopdfDoc, page: ObjectId) -> PageContent {
    pdf_edit::read_page_object_content(doc, page, PageId(0)).expect("the page reads")
}

/// A move of every square of the page by 200 up.
fn moves(doc: &LopdfDoc, page: ObjectId) -> Vec<Command> {
    let paths = read(doc, page).paths;
    assert_eq!(paths.len(), EDITS);
    paths
        .into_iter()
        .map(|item| {
            let to = Rect {
                y: item.bbox.y + 200.0,
                ..item.bbox
            };
            Command::MovePath { item, to }
        })
        .collect()
}

/// `commands` queued, as one step or as one each, and replayed into `doc`.
fn replay(doc: &mut LopdfDoc, page: ObjectId, commands: Vec<Command>, as_one: bool) {
    let mut document = Document::blank();
    let mut log = EditLog::new();
    let steps = if as_one {
        vec![Command::Batch(commands)]
    } else {
        commands
    };
    for step in steps {
        assert!(log.apply(&mut document, step));
    }
    document.pending_edits = log;
    let pages = HashMap::from([(PageId(0), page)]);
    pdf_save::content::replay_content_edits(doc, &document, &pages).expect("replays");
}

#[test]
fn edits_of_one_page_leave_one_copy_however_many_they_are() {
    for share in [false, true] {
        for as_one in [true, false] {
            let (mut doc, [first, second]) = pages(share);
            let (before, other) = (doc.objects.len(), read(&doc, second));
            let commands = moves(&doc, first);

            replay(&mut doc, first, commands, as_one);

            let after = read(&doc, first).paths;
            assert_eq!(after.len(), EDITS);
            assert!(after.iter().all(|path| (path.bbox.y - 300.0).abs() < 1e-6));
            assert_eq!(read(&doc, second), other, "shared: {share}");
            // The file's own stream is never dropped, whoever uses it.
            let grown = doc.objects.len() - before;
            assert_eq!(grown, 1, "shared: {share}, one step: {as_one}");
        }
    }
}

/// A page listing one stream twice gets a copy for the painting edited, and
/// each painting edited keeps its own.
#[test]
fn a_stream_painted_twice_by_a_page_keeps_a_copy_for_each_edited_painting() {
    let (mut doc, [page, _]) = pages(true);
    let dict = doc.get_dictionary_mut(page).unwrap();
    let stream = dict.get(b"Contents").unwrap().clone();
    let shift = Stream::new(dictionary! {}, b"1 0 0 1 0 50 cm\n".to_vec());
    let shift = doc.add_object(shift);
    let dict = doc.get_dictionary_mut(page).unwrap();
    dict.set("Contents", vec![stream.clone(), shift.into(), stream]);
    let before = doc.objects.len();
    let paths = read(&doc, page).paths;
    let picked = [0, 1, EDITS, EDITS + 1].map(|nth: usize| paths[nth].clone());
    let commands = picked
        .into_iter()
        .map(|item| {
            let to = Rect {
                y: item.bbox.y + 200.0,
                ..item.bbox
            };
            Command::MovePath { item, to }
        })
        .collect();

    replay(&mut doc, page, commands, true);

    assert_eq!(doc.objects.len() - before, 2);
    for (nth, path) in read(&doc, page).paths.iter().enumerate() {
        let moved = if nth % EDITS < 2 { 200.0 } else { 0.0 };
        assert!((path.bbox.y - paths[nth].bbox.y - moved).abs() < 1e-6);
    }
}

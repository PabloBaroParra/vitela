//! Repeating page content on other pages (#951), from the recorded step to
//! the saved file and back.

mod editing_session;

use editing_session::*;
use lopdf::{dictionary, Dictionary, Object, Stream};
use pdf_document::{
    Affine, Command, ContentClip, Orientation, Page, PageContent, PageId, PageSize, Rect, Restack,
    Rotation,
};
use pdf_edit::Selection;
use pdf_save::{record_repeat, ImportedSources, RepeatError, RepeatRefusal};

/// One page of a test file: its boxes, its `/Rotate` and what it paints.
#[derive(Clone)]
struct Sheet {
    media: [i64; 4],
    crop: Option<[i64; 4]>,
    rotate: Option<i64>,
    content: Vec<u8>,
}

/// A word, a picture and a frame.
const STAMP: &[u8] = b"BT /F1 12 Tf 30 60 Td (Approved) Tj ET \
    q 60 0 0 40 100 50 cm /Im1 Do Q \
    q 2 w 1 0 0 RG 20 30 200 80 re S Q";

/// What a page that gets a copy has of its own.
const OWN: &[u8] = b"0 0 1 rg 40 40 90 60 re f";

fn sheet(content: &[u8]) -> Sheet {
    let side = PAGE_PT as i64;
    Sheet {
        media: [0, 0, side, side],
        crop: None,
        rotate: None,
        content: content.to_vec(),
    }
}

/// A file of `sheets`, every one of them drawing on the same font and
/// picture. `tree` is set on the page tree above them.
fn file(sheets: &[Sheet], tree: Dictionary) -> Vec<u8> {
    let array = |b: [i64; 4]| Object::Array(b.into_iter().map(Object::Integer).collect());
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let image = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Image", "Width" => 20, "Height" => 20,
            "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8,
        },
        quarters(),
    ));
    let kids: Vec<Object> = sheets
        .iter()
        .map(|sheet| {
            let content = doc.add_object(Stream::new(dictionary! {}, sheet.content.clone()));
            let mut page = dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => array(sheet.media),
                "Contents" => content,
                "Resources" => dictionary! {
                    "Font" => dictionary! { "F1" => font },
                    "XObject" => dictionary! { "Im1" => image },
                },
            };
            if let Some(crop) = sheet.crop {
                page.set("CropBox", array(crop));
            }
            if let Some(rotate) = sheet.rotate {
                page.set("Rotate", rotate);
            }
            doc.add_object(page).into()
        })
        .collect();
    let mut pages = dictionary! {
        "Type" => "Pages", "Count" => sheets.len() as i64, "Kids" => kids,
    };
    pages.extend(&tree);
    doc.objects.insert(pages_id, Object::Dictionary(pages));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

/// The stamp on the first of `count` plain pages.
fn stamped(count: usize) -> Session {
    let mut sheets = vec![sheet(OWN); count];
    sheets[0] = sheet(STAMP);
    Session::open(file(&sheets, Dictionary::new()))
}

fn everything(content: PageContent) -> Selection {
    Selection {
        runs: content.text_runs,
        images: content.images,
        paths: content.paths,
    }
}

fn copied(session: &mut Session) -> ContentClip {
    let selection = everything(session.read());
    pdf_save::checkpoint::copy_selection(session, ImportedSources::none(), &selection)
        .expect("copies")
}

fn repeat(session: &mut Session, pages: &[u32]) -> Result<usize, RepeatError> {
    let clip = copied(session);
    let pages: Vec<PageId> = pages.iter().copied().map(PageId).collect();
    record_repeat(
        &mut session.document,
        &session.base,
        ImportedSources::none(),
        FIRST,
        clip,
        &pages,
    )
}

/// What `error` refuses, when it is a refusal.
fn refusal(error: RepeatError) -> RepeatRefusal {
    match error {
        RepeatError::Refused(refusal) => refusal,
        RepeatError::Record(error) => panic!("{error}"),
    }
}

fn boxes(content: &PageContent) -> Vec<Rect> {
    let runs = content.text_runs.iter().map(|run| run.bbox);
    let images = content.images.iter().map(|image| image.bbox);
    let paths = content.paths.iter().map(|path| path.bbox);
    runs.chain(images).chain(paths).collect()
}

fn assert_same_boxes(a: &PageContent, b: &PageContent) {
    let (a, b) = (boxes(a), boxes(b));
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(&b) {
        assert!(close(*a, *b), "{a:?} against {b:?}");
    }
}

/// Every page shows what the save writes there; answers the saved file.
fn assert_saved_as_shown(session: &Session) -> Session {
    let saved = Session::open(session.save());
    assert_eq!(saved.document.pages.len(), session.document.pages.len());
    for (at, page) in session.document.pages.iter().enumerate() {
        let written = saved.read_page(PageId(at as u32));
        assert_same_boxes(&written, &session.read_page(page.id));
    }
    saved
}

fn count(bytes: &[u8], key: &[u8], value: &[u8]) -> usize {
    let doc = lopdf::Document::load_mem(bytes).unwrap();
    doc.objects
        .values()
        .filter_map(|object| match object {
            Object::Dictionary(dict) => Some(dict),
            Object::Stream(stream) => Some(&stream.dict),
            _ => None,
        })
        .filter(|dict| dict.get(key).and_then(Object::as_name).ok() == Some(value))
        .count()
}

#[test]
fn text_pictures_and_shapes_go_on_every_page_named_as_one_step() {
    let mut session = stamped(5);
    let original = session.read();
    assert_eq!(repeat(&mut session, &[0, 1, 2, 4]).expect("repeats"), 3);
    assert_eq!(session.document.pending_edits.entries().len(), 1);

    let saved = assert_saved_as_shown(&session);
    // The original gets no second copy, and the page left out none at all.
    assert_same_boxes(&saved.read(), &original);
    assert_eq!(saved.read_page(PageId(3)).text_runs.len(), 0);
    for page in [1, 2, 4] {
        let content = saved.read_page(PageId(page));
        assert_eq!(content.text_runs[0].text, "Approved");
        assert!(close(content.text_runs[0].bbox, original.text_runs[0].bbox));
        assert!(close(content.images[0].bbox, original.images[0].bbox));
        assert!(close(content.paths[1].bbox, original.paths[0].bbox));
        let bbox = content.images[0].bbox;
        assert_eq!(quarters_at(saved.bytes.clone(), page, bbox), UPRIGHT);
    }
    // One more font and one more picture, for three more pages.
    assert_eq!(count(&saved.bytes, b"Subtype", b"Image"), 2);
    assert_eq!(count(&saved.bytes, b"BaseFont", b"Helvetica"), 2);

    assert!(pdf_save::checkpoint::undo(&mut session));
    assert_same_boxes(
        &session.read_page(PageId(4)),
        &stamped(5).read_page(PageId(4)),
    );
    assert!(!pdf_save::checkpoint::can_undo(&session));
    assert!(pdf_save::checkpoint::redo(&mut session));
    assert_eq!(session.read_page(PageId(4)).images.len(), 1);
}

#[test]
fn a_picture_written_in_the_page_itself_repeats_too() {
    let mut inline = b"q 60 0 0 40 100 50 cm BI /W 20 /H 20 /CS /RGB /BPC 8 ID ".to_vec();
    inline.extend_from_slice(&quarters());
    inline.extend_from_slice(b" EI Q");
    let mut session = Session::open(file(&[sheet(&inline), sheet(OWN)], Dictionary::new()));
    repeat(&mut session, &[1]).expect("repeats");

    let saved = assert_saved_as_shown(&session);
    let bbox = saved.read_page(PageId(1)).images[0].bbox;
    assert!(close(bbox, rect(100.0, 50.0, 60.0, 40.0)));
    assert_eq!(quarters_at(saved.bytes.clone(), 1, bbox), UPRIGHT);
}

/// The corner a copy is measured from is the one the reader sees, whether the
/// page says so itself or the tree above it does.
#[test]
fn a_copy_keeps_its_distance_from_the_corner_the_reader_sees() {
    let mut first = sheet(STAMP);
    first.crop = Some([10, 20, 290, 290]);
    let mut shifted = sheet(OWN);
    shifted.media = [1000, 2000, 1400, 2500];
    shifted.crop = Some([1050, 2075, 1390, 2490]);
    // Partly outside the page: only what is on it is shown.
    let mut past_the_edge = sheet(OWN);
    past_the_edge.crop = Some([-50, -60, 280, 280]);
    let inherits = sheet(OWN);
    let tree = dictionary! {
        "CropBox" => vec![5.into(), 6.into(), 295.into(), 296.into()],
    };
    let sheets = [first, shifted, past_the_edge, inherits];
    let mut session = Session::open(file(&sheets, tree));
    let original = session.read().images[0].bbox;
    repeat(&mut session, &[1, 2, 3]).expect("repeats");

    let saved = assert_saved_as_shown(&session);
    for (page, (left, bottom)) in [(1, (1050.0, 2075.0)), (2, (0.0, 0.0)), (3, (5.0, 6.0))] {
        let expected = Rect {
            x: original.x - 10.0 + left,
            y: original.y - 20.0 + bottom,
            ..original
        };
        let copy = saved.read_page(PageId(page)).images[0].bbox;
        assert!(close(copy, expected), "page {page}: {copy:?}");
    }
}

#[test]
fn a_page_that_cannot_take_a_copy_refuses_them_all_and_is_named() {
    let mut narrow = sheet(OWN);
    narrow.media = [0, 0, 150, 300];
    let mut low = sheet(OWN);
    low.media = [0, 0, 300, 90];
    let mut turned = sheet(OWN);
    turned.rotate = Some(90);
    let mut broken = sheet(OWN);
    broken.content = b"0 0 0 0 0 0 cm".to_vec();
    let sheets = [sheet(STAMP), sheet(OWN), narrow, low, turned, broken];
    let mut session = Session::open(file(&sheets, Dictionary::new()));
    let blank = PageId(40);
    let insert = Command::InsertPage {
        index: 6,
        page: Page::blank(blank, PageSize::Letter, Orientation::Portrait),
        annotations: Vec::new(),
        form_fields: Vec::new(),
    };
    let mut log = std::mem::take(&mut session.document.pending_edits);
    assert!(log.apply(&mut session.document, insert));
    session.document.pending_edits = log;

    let cases: [(&[u32], RepeatRefusal); 8] = [
        (&[], RepeatRefusal::NoPages),
        (&[0], RepeatRefusal::NoPages),
        (&[1, 2], RepeatRefusal::OutsidePage(PageId(2))),
        (&[1, 3], RepeatRefusal::OutsidePage(PageId(3))),
        (&[1, 4], RepeatRefusal::Turned(PageId(4))),
        (&[1, 5], RepeatRefusal::Unreadable(PageId(5))),
        (&[1, 40], RepeatRefusal::NotSavedYet(blank)),
        // The first of several is the one named.
        (&[1, 5, 4, 2], RepeatRefusal::Unreadable(PageId(5))),
    ];
    let before = session.document.clone();
    for (pages, expected) in cases {
        let error = repeat(&mut session, pages).expect_err("refused");
        assert_eq!(refusal(error), expected, "{pages:?}");
        assert_eq!(session.document, before);
    }
    assert_eq!(repeat(&mut session, &[1]).expect("repeats"), 1);
}

/// A full-page picture often runs a little over the edge. It may do so on
/// the other pages as well, but no further.
#[test]
fn content_that_already_leaves_its_page_may_leave_the_others_as_far() {
    let bleed = b"q 304 0 0 303 -2 -2 cm /Im1 Do Q";
    let mut smaller = sheet(OWN);
    smaller.media = [0, 0, 300, 298];
    let sheets = [sheet(bleed), sheet(OWN), smaller];
    let mut session = Session::open(file(&sheets, Dictionary::new()));
    let error = repeat(&mut session, &[1, 2]).expect_err("refused");
    assert_eq!(refusal(error), RepeatRefusal::OutsidePage(PageId(2)));
    assert_eq!(repeat(&mut session, &[1]).expect("repeats"), 1);
}

/// The corner a copy is measured from is the lower left one of the page as it
/// is seen, whichever that is of the page as it is written.
#[test]
fn a_copy_is_measured_from_the_lower_left_corner_as_seen() {
    // Between pages 100 wider and 60 higher than the first.
    for (degrees, moved) in [
        (0, (0.0, 0.0)),
        (90, (100.0, 0.0)),
        (180, (100.0, 60.0)),
        (270, (0.0, 60.0)),
        (-90, (0.0, 60.0)),
    ] {
        let mut first = sheet(STAMP);
        first.rotate = Some(degrees);
        let mut larger = sheet(OWN);
        larger.rotate = Some(degrees);
        larger.media = [0, 0, 400, 360];
        let mut session = Session::open(file(&[first, larger], Dictionary::new()));
        let original = session.read().images[0].bbox;
        repeat(&mut session, &[1]).expect("repeats");
        let saved = assert_saved_as_shown(&session);
        let copy = saved.read_page(PageId(1)).images[0].bbox;
        let expected = Rect {
            x: original.x + moved.0,
            y: original.y + moved.1,
            ..original
        };
        assert!(close(copy, expected), "{degrees}: {copy:?}");
    }
}

/// The far sides are the ones a smaller page can cut a copy at, and which
/// those are goes with the turn too.
#[test]
fn a_turned_page_too_small_for_the_copy_is_refused() {
    for degrees in [0, 90, 180, 270] {
        // What is copied covers 20 to 220 across and 30 to 110 up.
        let side_kept = |size: [i64; 2]| {
            let mut first = sheet(STAMP);
            first.rotate = Some(degrees);
            let mut smaller = sheet(OWN);
            smaller.rotate = Some(degrees);
            smaller.media = [0, 0, size[0], size[1]];
            let mut session = Session::open(file(&[first, smaller], Dictionary::new()));
            repeat(&mut session, &[1]).map_err(refusal)
        };
        // From the left or from the bottom, and from the right or the top.
        let (across, up) = match degrees {
            0 => (220, 110),
            90 => (280, 110),
            180 => (280, 270),
            _ => (220, 270),
        };
        let outside = Err(RepeatRefusal::OutsidePage(PageId(1)));
        assert_eq!(side_kept([across, up]), Ok(1), "{degrees}");
        assert_eq!(side_kept([across - 2, up]), outside, "{degrees}");
        assert_eq!(side_kept([across, up - 2]), outside, "{degrees}");
    }
}

/// A page is turned by its own `/Rotate`, by the tree above it, or by the
/// reader in this session; what counts is how it will be saved.
#[test]
fn only_pages_turned_like_the_source_take_a_copy() {
    let mut own = sheet(OWN);
    own.rotate = Some(90);
    let mut upright = sheet(OWN);
    upright.rotate = Some(0);
    let sheets = [sheet(STAMP), sheet(OWN), own, upright];
    let mut session = Session::open(file(&sheets, dictionary! { "Rotate" => 90 }));

    let error = repeat(&mut session, &[1, 2, 3]).expect_err("refused");
    assert_eq!(refusal(error), RepeatRefusal::Turned(PageId(3)));
    session.document.pages[3].rotation = Rotation::Clockwise90;
    assert_eq!(repeat(&mut session, &[1, 2, 3]).expect("repeats"), 3);
    assert_saved_as_shown(&session);

    session.document.pages[2].rotation = Rotation::Clockwise180;
    let error = repeat(&mut session, &[1, 2]).expect_err("refused");
    assert_eq!(refusal(error), RepeatRefusal::Turned(PageId(2)));
}

/// The copies are ordinary content: one is moved, retyped or deleted without
/// a save first, and the others stay as they are.
#[test]
fn a_copy_is_edited_alone_right_after() {
    let mut session = stamped(4);
    repeat(&mut session, &[1, 2, 3]).expect("repeats");
    let untouched = session.read_page(PageId(3));

    let item = session.read_page(PageId(1)).images[0].clone();
    let to = Rect {
        x: 200.0,
        y: 200.0,
        ..item.bbox
    };
    session
        .try_record(Command::MoveImage { item, to })
        .expect("records");
    let run = session.read_page(PageId(2)).text_runs[0].clone();
    session
        .try_record(Command::RemoveTextRun(run))
        .expect("records");

    let saved = assert_saved_as_shown(&session);
    assert!(close(saved.read_page(PageId(1)).images[0].bbox, to));
    assert_eq!(saved.read_page(PageId(1)).text_runs.len(), 1);
    assert!(saved.read_page(PageId(2)).text_runs.is_empty());
    assert_eq!(saved.read_page(PageId(2)).images.len(), 1);
    assert_same_boxes(&saved.read_page(PageId(3)), &untouched);
    // The checkpoint keeps the font and the picture single too.
    assert_eq!(count(&saved.bytes, b"Subtype", b"Image"), 2);

    // Each is a step of its own, and the repeat is still one.
    for _ in 0..3 {
        assert!(pdf_save::checkpoint::undo(&mut session));
    }
    assert!(!pdf_save::checkpoint::can_undo(&session));
    assert!(session.read_page(PageId(3)).images.is_empty());
    for _ in 0..3 {
        assert!(pdf_save::checkpoint::redo(&mut session));
    }
    assert!(close(session.read_page(PageId(1)).images[0].bbox, to));
}

/// Where no checkpoint may be taken, an edit of a copy asks for a save
/// instead of calling the copy unknown.
#[test]
fn an_edit_of_an_unsaved_copy_asks_for_a_save() {
    let mut session = stamped(2);
    repeat(&mut session, &[1]).expect("repeats");
    let content = session.read_page(PageId(1));
    let edits = [
        Command::RemoveImage {
            item: content.images[0].clone(),
            source: None,
        },
        Command::RemoveTextRun(content.text_runs[0].clone()),
        Command::MoveTextRun {
            item: content.text_runs[0].clone(),
            to: rect(10.0, 10.0, 0.0, 0.0),
        },
    ];
    let before = session.document.clone();
    for edit in edits {
        let batch = Command::Batch(vec![edit.clone()]);
        let sources = ImportedSources::none();
        let base = &session.base;
        let one = pdf_save::record_content_command(&mut session.document, base, sources, edit);
        assert!(matches!(one, Err(pdf_save::RecordError::SaveFirst)));
        let many = pdf_save::record_content_batch(&mut session.document, base, sources, batch);
        assert!(matches!(many, Err(pdf_save::RecordError::SaveFirst)));
        assert_eq!(session.document, before);
    }
}

/// An edit recorded after a repeat is checked against a page that already
/// has the copy on it: the stack a restack moves through includes it.
#[test]
fn a_later_edit_of_the_page_counts_the_copy() {
    let mut session = stamped(2);
    let own = session.read_page(PageId(1)).paths[0].clone();
    let selection = Selection {
        paths: vec![own.clone()],
        ..Selection::default()
    };
    let sources = ImportedSources::none();
    let offer = |session: &Session| {
        let offer =
            pdf_save::restack_offer_of(&session.document, &session.base, sources, &selection)
                .expect("an offer");
        let to_front = Restack::ALL.iter().position(|to| *to == Restack::ToFront);
        offer[to_front.expect("one of them")]
    };
    // Alone on its page there is nothing to bring it in front of.
    assert!(offer(&session).is_err());
    repeat(&mut session, &[1]).expect("repeats");
    assert!(offer(&session).is_ok());

    let restack = Command::RestackContent {
        runs: Vec::new(),
        images: Vec::new(),
        paths: vec![own.clone()],
        to: Restack::ToFront,
    };
    pdf_save::record_restack(&mut session.document, &session.base, sources, restack)
        .expect("restacks");
    let saved = Session::open(session.save()).read_page(PageId(1));
    assert!(close(saved.paths.last().unwrap().bbox, own.bbox));

    // And a mirror among them is replayed over the copy.
    session
        .try_record(Command::TransformContent {
            items: vec![pdf_document::TransformItem::Path(own)],
            by: Affine::mirror_x(100.0),
        })
        .expect("mirrors");
    session.save();
}

#[test]
fn a_repeat_follows_a_checkpoint_and_edits_still_pending() {
    let mut session = stamped(3);
    let item = session.read().images[0].clone();
    let to = Rect {
        x: 180.0,
        ..item.bbox
    };
    session.record(Command::MoveImage { item, to });
    let own = session.read_page(PageId(2)).paths[0].clone();
    session.record_after_checkpoint(Command::RemovePath(own));
    let run = session.read().text_runs[0].clone();
    session.record(Command::ReplaceTextRunContent {
        item: run,
        after: "Checked".to_string(),
    });
    // Copied with its edit, by the checkpoint a copy takes.
    repeat(&mut session, &[1, 2]).expect("repeats");

    let saved = assert_saved_as_shown(&session);
    for page in [1, 2] {
        let content = saved.read_page(PageId(page));
        assert!(close(content.images[0].bbox, to));
        assert_eq!(content.text_runs[0].text, "Checked");
    }
    assert_eq!(saved.read_page(PageId(2)).paths.len(), 1);
}

/// Read many at a time the pages are what each is alone, clips laid at a
/// place of their own on each and pages with none among them.
#[test]
fn pages_read_together_are_read_as_each_alone() {
    let mut taller = sheet(OWN);
    taller.media = [0, 100, 300, 500];
    let sheets = [sheet(STAMP), sheet(OWN), taller, sheet(OWN)];
    let mut session = Session::open(file(&sheets, Dictionary::new()));
    repeat(&mut session, &[1, 2]).expect("repeats");
    let own = session.read_page(PageId(3)).paths[0].clone();
    session.try_record(Command::RemovePath(own)).unwrap();

    let sources = ImportedSources::none();
    let mut reader = pdf_save::PendingReader::new(&session.document, &session.base, sources);
    for page in [2, 0, 1, 3, 2].map(PageId) {
        let mut whole = session.read_page(page);
        assert_eq!(reader.read(page).unwrap(), whole);
        let added = |id| pdf_edit::pending_log_index(id).is_some();
        whole.text_runs.retain(|run| added(run.id));
        whole.images.retain(|image| added(image.id));
        whole.paths.retain(|path| added(path.id));
        assert_eq!(reader.read_added(page).unwrap(), whole);
    }
    assert!(reader.read(PageId(9)).is_err());
}

#[test]
fn a_page_has_pending_content_when_an_edit_may_change_it() {
    let has =
        |session: &Session, page| pdf_save::has_pending_content(&session.document, PageId(page));
    let mut session = stamped(4);
    repeat(&mut session, &[1]).expect("repeats");
    let own = session.read_page(PageId(2)).paths[0].clone();
    let batch = Command::Batch(vec![Command::RemovePath(own)]);
    session.record_in_the_queue(batch).expect("records");
    assert_eq!(
        [0, 1, 2, 3].map(|page| has(&session, page)),
        [false, true, true, false]
    );

    // Laid under everything it numbers every item on the page anew.
    let mut log = std::mem::take(&mut session.document.pending_edits);
    let watermark = pdf_document::Watermark {
        pages: vec![PageId(3)],
        mark: pdf_document::WatermarkMark::Text {
            text: "Draft".to_string(),
            font_size: 20.0,
            color: pdf_document::Color { r: 0, g: 0, b: 0 },
        },
        opacity: 0.5,
        rotation_degrees: 0.0,
        layer: pdf_document::WatermarkLayer::UnderContent,
    };
    assert!(log.apply(&mut session.document, Command::AddWatermark(watermark)));
    session.document.pending_edits = log;
    assert!(has(&session, 3));
}

/// Saved and opened again, a copy is found and edited like anything else.
#[test]
fn a_saved_copy_is_ordinary_content() {
    let mut session = stamped(3);
    repeat(&mut session, &[1, 2]).expect("repeats");
    let mut reopened = Session::open(session.save());
    let run = reopened.read_page(PageId(2)).text_runs[0].clone();
    reopened
        .try_record(Command::ReplaceTextRunContent {
            item: run,
            after: "Rejected".to_string(),
        })
        .expect("retypes");
    let saved = Session::open(reopened.save());
    assert_eq!(saved.read_page(PageId(2)).text_runs[0].text, "Rejected");
    assert_eq!(saved.read_page(PageId(1)).text_runs[0].text, "Approved");
}

/// Places are page ids: they hold through an import, a move and a deletion.
#[test]
fn a_repeat_follows_its_pages_wherever_they_go() {
    let mut session = stamped(3);
    let mut foreign = sheet(OWN);
    foreign.media = [100, 100, 400, 400];
    let source = Session::open(file(&[sheet(OWN), foreign], Dictionary::new()));
    let source_id = pdf_document::ImportedDocumentId(1);
    let list = [(source_id, &source.base)];
    let sources = ImportedSources::new(&list);
    let imported = PageId(77);
    session.document.pages.push(Page::imported(
        imported,
        source_id,
        1,
        PageSize::Custom {
            width_pt: 300.0,
            height_pt: 300.0,
        },
        Orientation::Portrait,
        Rotation::None,
    ));
    // The last page of the file now comes first.
    let moved = session.document.pages.remove(2);
    session.document.pages.insert(0, moved);

    let clip = copied(&mut session);
    let pages = [PageId(2), PageId(1), imported];
    let count = record_repeat(
        &mut session.document,
        &session.base,
        sources,
        FIRST,
        clip,
        &pages,
    );
    assert_eq!(count.expect("repeats"), 3);
    // One of its pages is deleted after.
    session.document.pages.retain(|page| page.id != PageId(1));

    let bytes = pdf_save::save_document(pdf_save::SaveInput {
        document: &session.document,
        base: &session.base,
        original_bytes: None,
        intent: pdf_save::SaveIntent::Default,
        signatures: pdf_save::SignatureAcknowledgement::Unacknowledged,
        imported_sources: sources,
    })
    .expect("saves");
    let saved = Session::open(bytes);
    let picture = |page| {
        let images = saved.read_page(PageId(page)).images;
        assert_eq!(images.len(), 1, "page {page}");
        images[0].bbox
    };
    assert_eq!(saved.document.pages.len(), 3);
    assert!(close(picture(0), rect(100.0, 50.0, 60.0, 40.0)));
    assert!(close(picture(1), rect(100.0, 50.0, 60.0, 40.0)));
    assert!(close(picture(2), rect(200.0, 150.0, 60.0, 40.0)));
}

/// What came out of a protected file is known for it on every page it went
/// to, before and after a checkpoint, so recovery never writes it down.
#[test]
fn a_repeat_of_protected_content_stays_known() {
    let mut session = stamped(3);
    let clip = ContentClip {
        from_encrypted: true,
        ..copied(&mut session)
    };
    record_repeat(
        &mut session.document,
        &session.base,
        ImportedSources::none(),
        FIRST,
        clip,
        &[PageId(1), PageId(2)],
    )
    .expect("repeats");
    let known = |session: &Session| {
        pdf_save::checkpoint::holds_encrypted_content(
            &session.document,
            &session.base,
            ImportedSources::none(),
            &session.checkpoints,
            false,
        )
    };
    assert!(known(&session));
    let item = session.read_page(PageId(1)).images[0].clone();
    session
        .try_record(Command::RemoveImage { item, source: None })
        .expect("records");
    assert!(known(&session));
}

/// A protected file: its content is copied, repeated and written back under
/// its own passwords, and the copies are known to come from it.
#[test]
fn a_protected_file_takes_copies_of_its_own_content() {
    let plain = stamped(3);
    let (user, owner) = ("open-test", "owner-test");
    let source = pdf_save::SaveSource {
        document: &plain.document,
        base: &plain.base,
        original_bytes: Some(&plain.bytes),
        imported_sources: ImportedSources::none(),
    };
    let bytes = pdf_save::protected_bytes(
        source,
        user,
        owner,
        pdf_save::SignatureAcknowledgement::Unacknowledged,
    )
    .expect("protects");
    let unlock = |bytes: Vec<u8>| {
        let (base, security) =
            pdf_manip::open_document_with_passwords_from_bytes(&bytes, user, owner).unwrap();
        Session {
            document: pdf_save::document_from_lopdf(&base, security).unwrap(),
            base,
            bytes,
            checkpoints: pdf_save::Checkpoints::default(),
        }
    };
    let mut session = unlock(bytes);
    repeat(&mut session, &[1, 2]).expect("repeats");
    let [Command::RepeatContent { clip, .. }] = session.document.pending_edits.entries() else {
        panic!("one step");
    };
    assert!(clip.from_encrypted);

    let saved = session.save();
    assert!(!saved.windows(8).any(|bytes| bytes == b"Approved"));
    let saved = unlock(saved);
    for page in [1, 2] {
        let page = saved.read_page(PageId(page));
        assert_eq!(page.text_runs[0].text, "Approved");
        assert_eq!(page.images.len(), 1);
    }
}

/// The recorded inverse is not something the file can be written from.
#[test]
fn a_recorded_removal_is_refused_by_the_save() {
    let mut session = stamped(2);
    repeat(&mut session, &[1]).expect("repeats");
    let inverse = session.document.pending_edits.entries()[0].inverse();
    let sources = ImportedSources::none();
    assert!(pdf_save::validate_content_command(
        &session.document,
        &session.base,
        sources,
        &inverse
    )
    .is_err());
}

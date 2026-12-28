//! Mirroring and turning images and shapes through the FFI: as the reader
//! sees it, one undo step, and what cannot be done as an answer.

use std::sync::Arc;

use gen_fixtures::content_edit as gen_fixtures;
use lopdf::{dictionary, Document, Object, Stream};
use pdf_ffi::{
    apply_edit, open_from_bytes, read_page_image_turns, save_to_bytes, transform_content_selection,
    undo, DocumentHandle, FfiContentSelection, FfiContentTransform, FfiEditCommand, FfiRect,
    FfiSaveIntent, FfiSignatureAcknowledgement, FfiTransformOutcome, FfiTransformRefusal,
};

/// A wide shape on the left, a tall one on the right and a word above them.
fn page(rotate: i64) -> Arc<DocumentHandle> {
    let content = "100 100 60 20 re f 260 100 20 60 re f \
                   BT /F1 12 Tf 100 300 Td (Word) Tj ET";
    open_page(rotate, content)
}

fn open_page(rotate: i64, content: &str) -> Arc<DocumentHandle> {
    open_from_bytes(page_bytes(rotate, content), None).expect("open")
}

fn page_bytes(rotate: i64, content: &str) -> Vec<u8> {
    let mut document = Document::with_version("1.7");
    let pages_id = document.new_object_id();
    let content_id = document.add_object(Stream::new(dictionary! {}, content.as_bytes().to_vec()));
    let font_id = document.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let page_id = document.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Rotate" => rotate,
        "Contents" => content_id,
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
    });
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog_id = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    document.trailer.set("Root", catalog_id);
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("fixture serialization");
    bytes
}

fn shapes(handle: &DocumentHandle) -> FfiContentSelection {
    FfiContentSelection {
        paths: handle.read_page_paths(0).expect("paths"),
        ..Default::default()
    }
}

/// The shapes' boxes, rounded, as a saved copy holds them.
fn saved(handle: &DocumentHandle) -> Vec<[i64; 4]> {
    let bytes = save_to_bytes(
        handle,
        FfiSaveIntent::Default,
        FfiSignatureAcknowledgement::Unacknowledged,
    )
    .expect("save");
    let reopened = open_from_bytes(bytes, None).expect("reopen");
    let rounded = |one: FfiRect| [one.x, one.y, one.width, one.height].map(|n| n.round() as i64);
    let paths = shapes(&reopened).paths;
    paths.into_iter().map(|path| rounded(path.bbox)).collect()
}

const WIDE: [i64; 4] = [100, 100, 60, 20];
const TALL: [i64; 4] = [260, 100, 20, 60];

#[test]
fn several_change_as_one_about_their_middle_in_one_undo_step() {
    use FfiContentTransform as T;
    let across = [[220, 100, 60, 20], [100, 100, 20, 60]];
    let over = [[100, 140, 60, 20], [260, 100, 20, 60]];
    // Their box is 100..280 by 100..160, its middle at 190, 130.
    let right = [[160, 160, 20, 60], [160, 40, 60, 20]];
    let left = [[200, 40, 20, 60], [160, 200, 60, 20]];
    for (rotate, change, expected) in [
        (0, T::MirrorHorizontally, across),
        (0, T::MirrorVertically, over),
        (90, T::MirrorHorizontally, over),
        (270, T::MirrorVertically, across),
        (180, T::MirrorHorizontally, across),
        (0, T::Turn { degrees: 90.0 }, right),
        (90, T::Turn { degrees: 90.0 }, right),
        (0, T::Turn { degrees: -90.0 }, left),
    ] {
        let handle = page(rotate);
        let before = shapes(&handle);
        let ids: Vec<u64> = before.paths.iter().map(|path| path.id).collect();
        let done = transform_content_selection(&handle, before, change).expect("transform");
        let expected_done = FfiTransformOutcome::Done {
            images: vec![],
            paths: ids,
        };
        assert_eq!(done, expected_done, "{change:?} at {rotate}");
        assert_eq!(saved(&handle), expected, "{change:?} at {rotate}");
        assert!(undo(&handle));
        assert!(!undo(&handle), "{change:?} was one step");
        assert_eq!(saved(&handle), [WIDE, TALL], "{change:?} undone");
    }
}

#[test]
fn text_is_refused_and_nonsense_is_an_error() {
    let handle = page(0);
    let mut with_text = shapes(&handle);
    with_text.runs = handle.read_page_content(0).expect("read").text_runs;
    let refused = FfiTransformOutcome::Refused {
        refusal: FfiTransformRefusal::Text,
    };
    let change = FfiContentTransform::Turn { degrees: 90.0 };
    assert_eq!(
        transform_content_selection(&handle, with_text, change).expect("answer"),
        refused
    );
    let nothing = FfiContentSelection::default();
    assert!(transform_content_selection(&handle, nothing, change).is_err());
    let endless = FfiContentTransform::Turn { degrees: f64::NAN };
    assert!(transform_content_selection(&handle, shapes(&handle), endless).is_err());
    assert!(!undo(&handle), "a refusal records nothing");
}

/// A form the page draws twice has one stream for both, so a change of one
/// would show in the other.
#[test]
fn what_the_page_draws_twice_is_refused_by_name() {
    let mut document =
        Document::load_mem(&page_bytes(0, "/Stamp Do q 1 0 0 1 200 0 cm /Stamp Do Q"))
            .expect("load");
    let form = document.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), 600.into(), 800.into()],
        },
        b"1 0 0 rg 100 300 50 50 re f".to_vec(),
    ));
    let page = document.get_pages()[&1];
    let page = document.get_dictionary_mut(page).expect("page");
    let resources = dictionary! { "XObject" => dictionary! { "Stamp" => form } };
    page.set("Resources", resources);
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("fixture serialization");
    let handle = open_from_bytes(bytes, None).expect("open");
    for change in [
        FfiContentTransform::MirrorVertically,
        FfiContentTransform::Turn { degrees: 90.0 },
    ] {
        let mut stamp = shapes(&handle);
        stamp.paths.truncate(1);
        let refusal = FfiTransformRefusal::DrawnAgain;
        assert_eq!(
            transform_content_selection(&handle, stamp, change).expect("answer"),
            FfiTransformOutcome::Refused { refusal }
        );
    }
    assert!(!undo(&handle), "a refusal records nothing");
}

#[test]
fn a_whole_turn_records_nothing() {
    let handle = page(0);
    let ids: Vec<u64> = shapes(&handle).paths.iter().map(|path| path.id).collect();
    for degrees in [0.0, 360.0, -720.0] {
        let change = FfiContentTransform::Turn { degrees };
        let done = transform_content_selection(&handle, shapes(&handle), change).expect("turn");
        let paths = ids.clone();
        assert_eq!(
            done,
            FfiTransformOutcome::Done {
                images: vec![],
                paths
            }
        );
    }
    assert!(!undo(&handle));
}

/// An image inside the content stream, replaced and not saved, has to be
/// written into the session's base first. With the one before it removed, the
/// page then calls it by another id.
#[test]
fn a_replaced_inline_image_is_turned_through_a_checkpoint() {
    let inline = "BI /W 1 /H 1 /CS /RGB /BPC 8 ID abc EI";
    let handle = open_page(
        0,
        &format!("q 50 0 0 50 100 500 cm {inline} Q q 40 0 0 20 300 300 cm {inline} Q"),
    );
    let images = || handle.read_page_content(0).expect("read").images;
    let [first, second] = &images()[..] else {
        panic!("{:?}", images());
    };
    let remove = FfiEditCommand::RemoveImage {
        item: first.clone(),
        source: None,
    };
    apply_edit(&handle, remove).expect("remove");
    let replace = FfiEditCommand::ReplaceImageSource {
        item: second.clone(),
        after: gen_fixtures::replacement_image_png_bytes(),
    };
    apply_edit(&handle, replace).expect("replace");
    let before = images().remove(0);
    let selection = FfiContentSelection {
        images: vec![before.clone()],
        ..Default::default()
    };
    let change = FfiContentTransform::Turn { degrees: 90.0 };
    let done = transform_content_selection(&handle, selection, change).expect("turn");
    assert_eq!(
        handle.content_base_generation(),
        1,
        "a checkpoint was taken"
    );
    let now = images().remove(0);
    assert_ne!(now.id, before.id, "the checkpoint names it anew");
    let images_done = vec![now.id];
    assert_eq!(
        done,
        FfiTransformOutcome::Done {
            images: images_done,
            paths: vec![]
        }
    );
    let bbox = [now.bbox.x, now.bbox.y, now.bbox.width, now.bbox.height];
    assert_eq!(bbox.map(f64::round), [310.0, 290.0, 20.0, 40.0]);
    assert!(undo(&handle));
    assert_eq!(
        images()[0].bbox,
        before.bbox,
        "undo takes back the turn only"
    );
}

#[test]
fn an_image_reads_the_angle_it_is_seen_at() {
    let content = "q 40 0 0 20 300 300 cm BI /W 1 /H 1 /CS /RGB /BPC 8 ID abc EI Q";
    for (rotate, upright) in [(0, 0.0), (90, 90.0), (180, 180.0), (270, -90.0)] {
        let handle = open_page(rotate, content);
        let read = || {
            let turns = read_page_image_turns(&handle, 0).expect("turns");
            let images = handle.read_page_content(0).expect("read").images;
            assert_eq!((turns.len(), turns[0].id), (1, images[0].id));
            let selection = FfiContentSelection {
                images,
                ..Default::default()
            };
            (turns[0], selection)
        };
        let (turn, selection) = read();
        assert_eq!((turn.degrees, turn.oblique), (upright, false), "{rotate}");
        let change = FfiContentTransform::Turn { degrees: 30.0 };
        transform_content_selection(&handle, selection, change).expect("turn");
        let (turn, _) = read();
        let by = (turn.degrees - upright).rem_euclid(360.0);
        assert!(
            (by - 30.0).abs() < 1e-6 && turn.oblique,
            "{rotate}: {turn:?}"
        );
    }
    assert!(read_page_image_turns(&page(0), 7).is_err());
}

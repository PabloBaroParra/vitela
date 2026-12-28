//! Bring forward, Send backward, Bring to front and Send to back through the
//! FFI: one undo step, the ids that name the members afterwards, and what
//! cannot go the way asked as an answer.

use std::sync::Arc;

use lopdf::{dictionary, Document, Object, Stream};
use pdf_ffi::{
    apply_edit, move_content_selection, open_from_bytes, restack_annotation,
    restack_content_selection, save_to_bytes, undo, DocumentHandle, FfiAnnotationRestackRefusal,
    FfiColor, FfiContentPathItem, FfiContentSelection, FfiContentTextRun, FfiEditCommand,
    FfiFontKind, FfiRect, FfiRestack, FfiRestackOutcome, FfiRestackRefusal, FfiSaveIntent,
    FfiSignatureAcknowledgement,
};

/// Squares at x 100, 120 and 140, each over the one before, and one apart at
/// 400; `wrap` goes around the first.
fn page(wrap: (&str, &str)) -> Arc<DocumentHandle> {
    let mut document = Document::with_version("1.7");
    let pages_id = document.new_object_id();
    let content = format!(
        "{} 1 0 0 rg 100 100 50 50 re f {} 0 1 0 rg 120 100 50 50 re f \
         0 0 1 rg 140 100 50 50 re f 400 100 50 50 re f",
        wrap.0, wrap.1
    );
    let content_id = document.add_object(Stream::new(dictionary! {}, content.into_bytes()));
    let page_id = document.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Contents" => content_id,
        "Resources" => dictionary! {},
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
    open_from_bytes(bytes, None).expect("open")
}

fn paths(handle: &DocumentHandle) -> Vec<FfiContentPathItem> {
    handle.read_page_paths(0).expect("paths")
}

fn at(handle: &DocumentHandle, x: f64) -> FfiContentPathItem {
    let mut found = paths(handle);
    found.retain(|path| (path.bbox.x - x).abs() < 0.5);
    assert_eq!(found.len(), 1, "one square at {x}");
    found.remove(0)
}

fn select(paths: Vec<FfiContentPathItem>) -> FfiContentSelection {
    FfiContentSelection {
        paths,
        ..Default::default()
    }
}

/// The squares' left sides, in the order a saved copy paints them.
fn painted(handle: &DocumentHandle) -> Vec<i64> {
    let bytes = save_to_bytes(
        handle,
        FfiSaveIntent::Default,
        FfiSignatureAcknowledgement::Unacknowledged,
    )
    .expect("save");
    let saved = open_from_bytes(bytes, None).expect("reopen");
    paths(&saved)
        .iter()
        .map(|path| path.bbox.x.round() as i64)
        .collect()
}

#[test]
fn each_way_is_one_undo_step_and_names_the_members_after_it() {
    for (x, to, expected) in [
        (100.0, FfiRestack::Forward, [120, 100, 140, 400]),
        (140.0, FfiRestack::Backward, [100, 140, 120, 400]),
        (100.0, FfiRestack::ToFront, [120, 140, 400, 100]),
        (140.0, FfiRestack::ToBack, [140, 100, 120, 400]),
    ] {
        let handle = page(("", ""));
        let square = at(&handle, x);
        let done = restack_content_selection(&handle, select(vec![square]), to).expect("restack");
        let FfiRestackOutcome::Done { paths: named, .. } = done else {
            panic!("{to:?}: {done:?}");
        };
        assert_eq!(painted(&handle), expected, "{to:?}");
        assert_eq!(named, [at(&handle, x).id], "{to:?}");
        assert!(undo(&handle));
        assert!(!undo(&handle), "{to:?} was one step");
        assert_eq!(painted(&handle), [100, 120, 140, 400], "{to:?} undone");
    }
}

#[test]
fn several_keep_their_own_order_and_can_go_on_from_the_ids_answered() {
    let handle = page(("", ""));
    let both = || select(vec![at(&handle, 100.0), at(&handle, 120.0)]);
    restack_content_selection(&handle, both(), FfiRestack::ToFront).expect("front");
    assert_eq!(painted(&handle), [140, 400, 100, 120]);
    move_content_selection(&handle, both(), 0.0, 300.0).expect("move");
    restack_content_selection(&handle, both(), FfiRestack::ToBack).expect("back");
    assert_eq!(painted(&handle), [100, 120, 140, 400]);
}

#[test]
fn what_cannot_go_is_answered_with_its_reason_and_records_nothing() {
    let plain = ("", "");
    for (wrap, x, to, expected) in [
        (
            plain,
            400.0,
            FfiRestack::Forward,
            FfiRestackRefusal::NothingAbove,
        ),
        (
            plain,
            400.0,
            FfiRestack::Backward,
            FfiRestackRefusal::NothingBelow,
        ),
        (
            plain,
            400.0,
            FfiRestack::ToFront,
            FfiRestackRefusal::AlreadyFront,
        ),
        (
            plain,
            100.0,
            FfiRestack::ToBack,
            FfiRestackRefusal::AlreadyBack,
        ),
        (
            ("/Span BMC", "EMC"),
            100.0,
            FfiRestack::ToFront,
            FfiRestackRefusal::MarkedContent,
        ),
    ] {
        let handle = page(wrap);
        let square = at(&handle, x);
        let refused = restack_content_selection(&handle, select(vec![square]), to).expect("answer");
        assert_eq!(refused, FfiRestackOutcome::Refused { refusal: expected });
        assert!(!undo(&handle), "{expected:?} recorded something");
    }
    let handle = page(plain);
    assert!(restack_content_selection(&handle, select(vec![]), FfiRestack::Forward).is_err());
}

/// Text that is not in the file yet has no place in it to leave: the session
/// checkpoints, and the text is then called by the id that page gives it.
#[test]
fn unsaved_text_goes_back_through_a_checkpoint() {
    let handle = page(("", ""));
    apply_edit(
        &handle,
        FfiEditCommand::InsertTextRun {
            item: FfiContentTextRun {
                id: 0,
                page: 0,
                bbox: FfiRect {
                    x: 110.0,
                    y: 110.0,
                    width: 30.0,
                    height: 12.0,
                },
                resource_font_name: "InsertedFont".to_string(),
                font_kind: FfiFontKind::Standard14,
                text: "Over".to_string(),
            },
        },
    )
    .expect("insert");
    let runs = || handle.read_page_content(0).expect("read").text_runs;
    let selection = FfiContentSelection {
        runs: runs(),
        ..Default::default()
    };
    let done = restack_content_selection(&handle, selection, FfiRestack::ToBack).expect("back");
    let FfiRestackOutcome::Done { runs: named, .. } = done else {
        panic!("{done:?}");
    };
    assert_eq!(named, [runs()[0].id]);
    let again = FfiContentSelection {
        runs: runs(),
        ..Default::default()
    };
    assert_eq!(
        restack_content_selection(&handle, again, FfiRestack::ToBack).expect("again"),
        FfiRestackOutcome::Refused {
            refusal: FfiRestackRefusal::AlreadyBack
        }
    );
    assert!(undo(&handle));
    assert_eq!(runs().len(), 1, "undo takes back the order, not the text");
}

fn draw(handle: &DocumentHandle, x: f64) -> u64 {
    let rect = FfiRect {
        x,
        y: 300.0,
        width: 50.0,
        height: 50.0,
    };
    let color = FfiColor { r: 255, g: 0, b: 0 };
    let command = FfiEditCommand::AddHighlight {
        page: 0,
        rect,
        color,
    };
    apply_edit(handle, command).expect("draw");
    let drawn = handle.annotations();
    drawn.last().expect("drawn").id
}

fn drawn(handle: &DocumentHandle) -> Vec<u64> {
    handle.annotations().iter().map(|one| one.id).collect()
}

#[test]
fn annotations_go_each_way_one_undo_step_at_a_time() {
    let handle = page(("", ""));
    let (a, b, c) = (
        draw(&handle, 100.0),
        draw(&handle, 120.0),
        draw(&handle, 400.0),
    );
    for (id, to, expected) in [
        (a, FfiRestack::Forward, [b, a, c]),
        (b, FfiRestack::Backward, [b, a, c]),
        (a, FfiRestack::ToFront, [b, c, a]),
        (c, FfiRestack::ToBack, [c, a, b]),
    ] {
        assert_eq!(restack_annotation(&handle, id, to).expect("restack"), None);
        assert_eq!(drawn(&handle), expected, "{to:?}");
        assert!(undo(&handle));
        assert_eq!(drawn(&handle), [a, b, c], "{to:?} undone");
    }
}

#[test]
fn an_annotation_that_cannot_go_is_answered_with_its_reason() {
    let handle = page(("", ""));
    let (first, apart) = (draw(&handle, 100.0), draw(&handle, 400.0));
    for (id, to, expected) in [
        (
            first,
            FfiRestack::Forward,
            FfiAnnotationRestackRefusal::NothingAbove,
        ),
        (
            apart,
            FfiRestack::Backward,
            FfiAnnotationRestackRefusal::NothingBelow,
        ),
        (
            apart,
            FfiRestack::ToFront,
            FfiAnnotationRestackRefusal::AlreadyFront,
        ),
        (
            first,
            FfiRestack::ToBack,
            FfiAnnotationRestackRefusal::AlreadyBack,
        ),
        (
            999,
            FfiRestack::ToBack,
            FfiAnnotationRestackRefusal::NotFound,
        ),
    ] {
        assert_eq!(
            restack_annotation(&handle, id, to).expect("answer"),
            Some(expected)
        );
    }
    assert!(undo(&handle) && undo(&handle));
    assert!(!undo(&handle), "a refusal recorded something");
}

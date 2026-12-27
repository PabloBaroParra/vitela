use super::*;
use crate::model::{pdfs, ImageEdit, PageEdit, PathEdit, SelectionEdit, TextRunEdit};
use pdf_document::{Orientation, Rect};
use pdf_manip::OpenCredentials;

/// A red square under a blue one, overlapping, and a green one apart.
const SQUARES: &[u8] =
    b"1 0 0 rg 100 300 100 100 re f 0 0 1 rg 150 350 100 100 re f 0 1 0 rg 400 600 50 50 re f";
const RED: f64 = 100.0;
const BLUE: f64 = 150.0;
const GREEN: f64 = 400.0;

fn open(bytes: &[u8]) -> DocumentModel {
    DocumentModel::open(bytes, &OpenCredentials::NoPassword).expect("opens")
}

fn squares() -> DocumentModel {
    open(&pdfs::content_document_with(SQUARES))
}

/// The shapes with these left edges, by the ids the page has for them now.
fn shapes(model: &DocumentModel, lefts: &[f64]) -> ContentMembers {
    let paths = model.read_page_content(0).expect("reads").paths;
    let id = |left: &f64| {
        let found = paths.iter().find(|path| (path.bbox.x - left).abs() < 1e-6);
        found.unwrap_or_else(|| panic!("no {left} in {paths:?}")).id
    };
    ContentMembers {
        paths: lefts.iter().map(id).collect(),
        ..ContentMembers::default()
    }
}

/// The left edges of the shapes named by `members`, in their order.
fn lefts(model: &DocumentModel, members: &ContentMembers) -> Vec<f64> {
    let paths = model.read_page_content(0).expect("reads").paths;
    (members.paths.iter())
        .map(|id| paths.iter().find(|path| path.id == *id).unwrap().bbox.x)
        .collect()
}

/// The shapes' left edges in the order the saved file paints them.
fn saved_order(model: &DocumentModel) -> Vec<f64> {
    let saved = open(&model.save_to_bytes(false).expect("saves"));
    let paths = saved.read_page_content(0).expect("reads").paths;
    paths.iter().map(|path| path.bbox.x.round()).collect()
}

fn steps(model: &mut DocumentModel) -> usize {
    let mut undone = 0;
    while model.undo() {
        undone += 1;
    }
    (0..undone).for_each(|_| assert!(model.redo()));
    undone
}

fn shift(model: &mut DocumentModel, members: &ContentMembers, dx: f64) {
    let edit = SelectionEdit::Move {
        page: 0,
        members: members.clone(),
        dx,
        dy: 0.0,
    };
    model.apply_selection_edit(edit).expect("moves");
}

#[test]
fn each_direction_is_one_step_a_save_paints_in() {
    for (left, to, order) in [
        // Past the one it overlaps, not past the one apart.
        (RED, Restack::Forward, [BLUE, RED, GREEN]),
        (RED, Restack::ToFront, [BLUE, GREEN, RED]),
        (BLUE, Restack::Backward, [BLUE, RED, GREEN]),
        (GREEN, Restack::ToBack, [GREEN, RED, BLUE]),
    ] {
        let mut model = squares();
        let members = shapes(&model, &[left]);
        let now = model.restack_content(0, &members, to).expect("restacks");
        assert_eq!(lefts(&model, &now), [left], "{to:?}");
        assert_eq!(saved_order(&model), order, "{to:?}");
        assert!(model.preview_stale());
        assert_eq!(steps(&mut model), 1);
        assert!(model.undo());
        assert_eq!(saved_order(&model), [RED, BLUE, GREEN]);
    }
}

#[test]
fn the_offer_says_what_each_direction_would_do() {
    use RestackRefusal as R;
    let mut model = squares();
    let blue = shapes(&model, &[BLUE]);
    let offer = model.restack_offer(0, &blue).expect("reads");
    assert_eq!(offer, Some([Err(R::NothingAbove), Ok(()), Ok(()), Ok(())]));

    // Pending edits count.
    let now = model
        .restack_content(0, &blue, Restack::ToBack)
        .expect("restacks");
    let offer = model.restack_offer(0, &now).expect("reads");
    assert_eq!(
        offer,
        Some([Ok(()), Err(R::NothingBelow), Ok(()), Err(R::AlreadyBack)])
    );
}

#[test]
fn what_would_change_nothing_is_refused_by_its_own_name_and_records_nothing() {
    let mut model = squares();
    let green = shapes(&model, &[GREEN]);
    for (to, name) in [
        (Restack::Forward, "RestackNothingAbove"),
        (Restack::Backward, "RestackNothingBelow"),
        (Restack::ToFront, "RestackAlreadyFront"),
    ] {
        let refused = model.restack_content(0, &green, to).unwrap_err();
        assert_eq!(refused.kind.name(), name);
    }
    assert!(!model.undo());
}

#[test]
fn an_item_drawn_as_part_of_tagged_content_says_so() {
    let content: &[u8] = b"/Span <<>> BDC 100 300 100 100 re f EMC 0 0 1 rg 150 350 100 100 re f";
    let mut model = open(&pdfs::content_document_with(content));
    let tagged = shapes(&model, &[RED]);
    let offer = model.restack_offer(0, &tagged).expect("reads");
    assert_eq!(offer, Some([Err(RestackRefusal::MarkedContent); 4]));
    let refused = model
        .restack_content(0, &tagged, Restack::ToFront)
        .unwrap_err();
    assert_eq!(refused.kind.name(), "RestackMarkedContent");
}

#[test]
fn several_items_go_together_and_come_back_in_the_order_asked() {
    let mut model = squares();
    let members = shapes(&model, &[BLUE, RED]);
    let now = model
        .restack_content(0, &members, Restack::ToFront)
        .expect("restacks");
    assert_eq!(lefts(&model, &now), [BLUE, RED]);
    assert_eq!(saved_order(&model), [GREEN, RED, BLUE]);
    assert_eq!(steps(&mut model), 1);
}

#[test]
fn a_text_and_an_image_change_places() {
    let content: &[u8] = b"BT /F1 24 Tf 80 510 Td (Under) Tj ET q 100 0 0 50 72 500 cm /Im1 Do Q";
    let mut model = open(&pdfs::content_document_with(content));
    let run = model.read_page_content(0).unwrap().runs[0].id;
    let text = ContentMembers {
        runs: vec![run],
        ..ContentMembers::default()
    };
    let now = model
        .restack_content(0, &text, Restack::Forward)
        .expect("restacks");
    assert_eq!(now.runs.len(), 1);
    let saved = open(&model.save_to_bytes(false).unwrap());
    let run = saved.read_page_content(0).unwrap().runs[0].id;
    let text = ContentMembers {
        runs: vec![run],
        ..ContentMembers::default()
    };
    let offer = saved.restack_offer(0, &text).unwrap().unwrap();
    assert_eq!(offer[2], Err(RestackRefusal::AlreadyFront));
}

/// Moved, restacked and moved again: the last one needs a checkpoint, and
/// every answer names the item in the read it left.
#[test]
fn an_item_is_followed_by_its_id_through_edits_before_and_after() {
    let mut model = squares();
    let red = shapes(&model, &[RED]);
    shift(&mut model, &red, 10.0);
    let red = shapes(&model, &[110.0]);
    let red = model
        .restack_content(0, &red, Restack::ToFront)
        .expect("restacks");
    assert_eq!(lefts(&model, &red), [110.0]);
    shift(&mut model, &red, 10.0);
    let red = shapes(&model, &[120.0]);
    let red = model
        .restack_content(0, &red, Restack::ToBack)
        .expect("restacks");
    assert_eq!(lefts(&model, &red), [120.0]);
    assert_eq!(saved_order(&model), [120.0, BLUE, GREEN]);
    for order in [
        [BLUE, GREEN, 120.0],
        [BLUE, GREEN, 110.0],
        [110.0, BLUE, GREEN],
        [RED, BLUE, GREEN],
    ] {
        assert!(model.undo());
        assert_eq!(saved_order(&model), order);
    }
}

/// Step by step up a pile, by what each step answered.
#[test]
fn an_item_climbs_a_pile_one_step_at_a_time() {
    let content: &[u8] = b"100 300 100 100 re f 110 310 100 100 re f 120 320 100 100 re f";
    let mut model = open(&pdfs::content_document_with(content));
    let mut bottom = shapes(&model, &[100.0]);
    for order in [[110.0, 100.0, 120.0], [110.0, 120.0, 100.0]] {
        bottom = model
            .restack_content(0, &bottom, Restack::Forward)
            .expect("restacks");
        assert_eq!(lefts(&model, &bottom), [100.0]);
        assert_eq!(saved_order(&model), order);
    }
    let refused = model.restack_content(0, &bottom, Restack::Forward);
    assert_eq!(refused.unwrap_err().kind.name(), "RestackNothingAbove");
    assert_eq!(steps(&mut model), 2);
}

/// Two alike in one place: the one asked for goes, and once nothing tells
/// them apart but a save, neither does.
#[test]
fn of_two_shapes_in_one_place_never_the_other_one_goes() {
    let content: &[u8] =
        b"1 0 0 rg 100 300 100 100 re f 0 0 1 rg 100 300 100 100 re f 0 1 0 rg 100 300 90 90 re f";
    let mut model = open(&pdfs::content_document_with(content));
    let red = ContentMembers {
        paths: vec![model.read_page_content(0).unwrap().paths[0].id],
        ..ContentMembers::default()
    };
    let red = model
        .restack_content(0, &red, Restack::Forward)
        .expect("restacks");
    let saved = lopdf::Document::load_mem(&model.save_to_bytes(false).unwrap()).unwrap();
    let content = saved.get_page_content(saved.get_pages()[&1]);
    let content = String::from_utf8_lossy(&content).into_owned();
    let painted = |colour| content.rfind(colour).expect("painted");
    assert!(painted("0 0 1 rg") < painted("1 0 0 rg"), "{content}");
    assert!(painted("1 0 0 rg") < painted("0 1 0 rg"), "{content}");

    assert_eq!(model.restack_offer(0, &red).unwrap(), None);
    let refused = model.restack_content(0, &red, Restack::Forward);
    assert_eq!(refused.unwrap_err().kind, ErrorKind::SaveFirst);
    assert_eq!(steps(&mut model), 1);
}

#[test]
fn an_item_pasted_and_not_saved_can_be_sent_back() {
    let mut model = squares();
    let green = shapes(&model, &[GREEN]);
    let clip = model.copy_content_selection(0, &green, false).unwrap();
    model.paste_content(0, clip, (110.0, 390.0)).unwrap();
    let pasted = shapes(&model, &[110.0]);
    let now = model
        .restack_content(0, &pasted, Restack::ToBack)
        .expect("restacks");
    assert_eq!(lefts(&model, &now), [110.0]);
    assert_eq!(saved_order(&model), [110.0, RED, BLUE, GREEN]);
}

#[test]
fn an_item_on_a_blank_page_added_here_can_change_order() {
    let mut model = squares();
    let members = shapes(&model, &[RED, BLUE]);
    let clip = model.copy_content_selection(0, &members, false).unwrap();
    model
        .apply_edit(PageEdit::InsertBlank {
            index: 0,
            orientation: Orientation::Portrait,
        })
        .unwrap();
    model.paste_content(0, clip, (100.0, 450.0)).unwrap();
    let red = shapes(&model, &[RED]);
    let now = model
        .restack_content(0, &red, Restack::Forward)
        .expect("restacks");
    assert_eq!(lefts(&model, &now), [RED]);
    assert_eq!(saved_order(&model), [BLUE, RED]);
}

#[test]
fn an_edited_item_that_only_a_save_can_name_says_to_save_first() {
    let mut model = squares();
    let red = shapes(&model, &[RED]);
    let blue = shapes(&model, &[BLUE]);
    let clip = model.copy_content_selection(0, &blue, false).unwrap();
    // A page added here leaves no checkpoint to take.
    model
        .apply_edit(PageEdit::InsertBlank {
            index: 1,
            orientation: Orientation::Portrait,
        })
        .unwrap();
    // A copy just where the original is: nothing on the page tells them apart.
    model.paste_content(0, clip, (150.0, 450.0)).unwrap();
    let copies = model.read_page_content(0).unwrap().paths;
    let copy = ContentMembers {
        paths: vec![copies.iter().find(|path| path.pending).unwrap().id],
        ..ContentMembers::default()
    };
    assert_eq!(model.restack_offer(0, &copy).unwrap(), None);
    let refused = model
        .restack_content(0, &copy, Restack::ToBack)
        .unwrap_err();
    assert_eq!(refused.kind, ErrorKind::SaveFirst);
    // The others still can.
    assert!(model.restack_content(0, &red, Restack::ToFront).is_ok());
}

#[test]
fn it_is_refused_where_content_cannot_be_edited_and_for_stale_ids() {
    let password = OpenCredentials::Password(pdfs::USER_PASSWORD.into());
    let mut locked = DocumentModel::open(&pdfs::unmodifiable_document(), &password).unwrap();
    let runs = vec![locked.read_page_content(0).unwrap().runs[0].id];
    let members = ContentMembers {
        runs,
        ..ContentMembers::default()
    };
    let refused = locked.restack_content(0, &members, Restack::ToFront);
    assert_eq!(refused.unwrap_err().kind, ErrorKind::EditNotPermitted);

    let mut model = squares();
    let kind = |model: &mut DocumentModel, page, members: &ContentMembers| {
        let refused = model.restack_content(page, members, Restack::ToFront);
        let kind = refused.unwrap_err().kind;
        assert_eq!(model.restack_offer(page, members).unwrap_err().kind, kind);
        kind
    };
    let red = shapes(&model, &[RED]);
    assert_eq!(kind(&mut model, 7, &red), ErrorKind::PageIndexOutOfBounds);
    let gone = ContentMembers {
        paths: vec![99],
        ..ContentMembers::default()
    };
    assert_eq!(kind(&mut model, 0, &gone), ErrorKind::UnsupportedOperation);
    let none = ContentMembers::default();
    assert_eq!(kind(&mut model, 0, &none), ErrorKind::UnsupportedOperation);
}

#[test]
fn a_direction_is_known_by_its_name_only() {
    let names = ["forward", "backward", "toFront", "toBack"];
    assert_eq!(
        names.map(|name| restack_from_name(name).unwrap()),
        Restack::ALL
    );
    let refused = restack_from_name("up").unwrap_err();
    assert_eq!(refused.kind, ErrorKind::UnsupportedOperation);
}

/// A line, an image and a shape, apart, each under a wide shape's reach.
const KINDS: &[u8] = b"BT /F1 24 Tf 80 700 Td (Line) Tj ET \
      q 60 0 0 40 80 600 cm /Im1 Do Q 80 500 60 40 re f 70 300 300 100 re f";

/// `KINDS` with a copy of `kinds` pasted at 200, 380 and sent to the back,
/// and what the copy is called.
fn restacked_paste(kinds: &str) -> (DocumentModel, ContentMembers) {
    let mut model = open(&pdfs::content_document_with(KINDS));
    let read = model.read_page_content(0).unwrap();
    let only = |kind: &str, id: u64| {
        if kinds.contains(kind) {
            vec![id]
        } else {
            vec![]
        }
    };
    let originals = ContentMembers {
        runs: only("run", read.runs[0].id),
        images: only("image", read.images[0].id),
        paths: only("path", read.paths[0].id),
    };
    let clip = model.copy_content_selection(0, &originals, false).unwrap();
    model.paste_content(0, clip, (200.0, 380.0)).unwrap();
    let read = model.read_page_content(0).unwrap();
    let copies = ContentMembers {
        runs: read
            .runs
            .iter()
            .filter(|run| run.pending)
            .map(|run| run.id)
            .collect(),
        images: read
            .images
            .iter()
            .filter(|image| image.pending)
            .map(|image| image.id)
            .collect(),
        paths: read
            .paths
            .iter()
            .filter(|path| path.pending)
            .map(|path| path.id)
            .collect(),
    };
    let now = model
        .restack_content(0, &copies, Restack::ToBack)
        .expect("restacks");
    (model, now)
}

/// The boxes of every item of each kind in the saved file, in its order.
fn saved_boxes(model: &DocumentModel) -> [Vec<Rect>; 3] {
    let saved = open(&model.save_to_bytes(false).expect("saves"));
    let read = saved.read_page_content(0).expect("reads");
    [
        read.runs.iter().map(|run| run.bbox).collect(),
        read.images.iter().map(|image| image.bbox).collect(),
        read.paths.iter().map(|path| path.bbox).collect(),
    ]
}

const ALL_KINDS: [&str; 4] = ["run", "image", "path", "run image path"];

/// Linux's `gtk_ui_a_restacked_paste_can_still_be_moved`.
#[test]
fn a_restacked_paste_can_still_be_moved_as_one_step() {
    for kinds in ALL_KINDS {
        let (mut model, copy) = restacked_paste(kinds);
        let before = saved_boxes(&model);
        shift(&mut model, &copy, 20.0);
        let after = saved_boxes(&model);
        // By place: the core paints a text it moves on top of the page.
        let lefts = |boxes: &[Rect]| {
            let mut lefts: Vec<f64> = boxes.iter().map(|at| at.x.round()).collect();
            lefts.sort_by(f64::total_cmp);
            lefts
        };
        let mut moved = Vec::new();
        for (before, after) in before.iter().zip(&after) {
            assert_eq!(before.len(), after.len(), "{kinds}");
            let shifts = lefts(before).into_iter().zip(lefts(after));
            moved.extend(shifts.map(|(a, b)| b - a).filter(|dx| *dx != 0.0));
        }
        // The copy, whole, and nothing else.
        assert_eq!(moved, vec![20.0; kinds.split(' ').count()], "{kinds}");
        assert!(model.undo());
        assert_eq!(saved_boxes(&model), before, "{kinds}");
        assert_eq!(steps(&mut model), 2, "{kinds}");
    }
}

#[test]
fn a_restacked_paste_can_still_be_deleted_and_copied() {
    for kinds in ALL_KINDS {
        let (mut model, copy) = restacked_paste(kinds);
        let count = |model: &DocumentModel| saved_boxes(model).map(|boxes| boxes.len());
        let with = count(&model);
        let clip = model.copy_content_selection(0, &copy, false).expect(kinds);
        model.paste_content(0, clip, (300.0, 200.0)).expect(kinds);
        let twice = count(&model);
        assert!(twice != with, "{kinds}");
        assert!(model.undo());
        let edit = SelectionEdit::Remove {
            page: 0,
            members: copy,
        };
        model.apply_selection_edit(edit).expect(kinds);
        let without = count(&model);
        for kind in 0..3 {
            assert_eq!(
                twice[kind] - with[kind],
                with[kind] - without[kind],
                "{kinds}"
            );
        }
    }
}

/// The edits of one item, by the edit of its own kind.
#[test]
fn one_restacked_pasted_item_can_still_be_edited() {
    let to = Rect {
        x: 210.0,
        y: 330.0,
        width: 90.0,
        height: 60.0,
    };
    let has = |boxes: &[Rect]| {
        boxes
            .iter()
            .any(|at| (at.x - to.x).abs() < 0.01 && (at.width - to.width).abs() < 0.01)
    };
    let image_edits: [fn(u64, Rect) -> ImageEdit; 3] = [
        |image, _| ImageEdit::Move {
            page: 0,
            image,
            dx: 5.0,
            dy: 0.0,
        },
        |image, to| ImageEdit::Resize { page: 0, image, to },
        |image, _| ImageEdit::Remove { page: 0, image },
    ];
    for (nth, edit) in image_edits.iter().enumerate() {
        let (mut model, copy) = restacked_paste("image");
        model
            .apply_image_edit(edit(copy.images[0], to))
            .unwrap_or_else(|error| panic!("image {nth}: {error:?}"));
        let [_, images, _] = saved_boxes(&model);
        assert_eq!(images.len(), if nth == 2 { 1 } else { 2 });
        assert_eq!(has(&images), nth == 1);
    }
    let path_edits: [fn(u64, Rect) -> PathEdit; 3] = [
        |path, _| PathEdit::Move {
            page: 0,
            path,
            dx: 5.0,
            dy: 0.0,
        },
        |path, to| PathEdit::Resize { page: 0, path, to },
        |path, _| PathEdit::Remove { page: 0, path },
    ];
    for (nth, edit) in path_edits.iter().enumerate() {
        let (mut model, copy) = restacked_paste("path");
        model
            .apply_path_edit(edit(copy.paths[0], to))
            .unwrap_or_else(|error| panic!("path {nth}: {error:?}"));
        let [_, _, paths] = saved_boxes(&model);
        assert_eq!(paths.len(), if nth == 2 { 2 } else { 3 });
        assert_eq!(has(&paths), nth == 1);
    }
    let run_edits: [fn(u64) -> TextRunEdit; 3] = [
        |run| TextRunEdit::Move {
            page: 0,
            run,
            dx: 5.0,
            dy: 0.0,
        },
        |run| TextRunEdit::Retype {
            page: 0,
            run,
            text: "Other".into(),
        },
        |run| TextRunEdit::Remove { page: 0, run },
    ];
    for (nth, edit) in run_edits.iter().enumerate() {
        let (mut model, copy) = restacked_paste("run");
        model
            .apply_text_run_edit(edit(copy.runs[0]))
            .unwrap_or_else(|error| panic!("run {nth}: {error:?}"));
        let saved = open(&model.save_to_bytes(false).unwrap());
        let runs = saved.read_page_content(0).unwrap().runs;
        let texts: Vec<&str> = runs.iter().map(|run| run.text.as_str()).collect();
        assert_eq!(
            texts,
            [&["Line", "Line"][..], &["Other", "Line"], &["Line"]][nth]
        );
    }
}

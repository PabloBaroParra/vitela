//! Mirroring images and shapes (#946), checked where it shows: pdfium's
//! raster of the saved file.

mod editing_session;

use editing_session::*;
use lopdf::{dictionary, Stream};
use pdf_document::{
    Affine, Command, ContentItemId, ImageItem, ImageSource, Orientation, PageSize, PathItem, Rect,
};
use pdf_edit::{mirror_selection, MirrorAxis, Selection};
use pdf_save::ImportedSources;

#[test]
fn a_mirrored_picture_is_painted_the_other_way_round_in_its_own_box() {
    for file in [resource_picture(b""), inline_picture()] {
        let mut session = Session::open(file);
        let before = session.image().bbox;
        assert_eq!(session.picture(), UPRIGHT);

        session.mirror_image(MirrorAxis::X);
        assert!(close(session.image().bbox, before));
        assert_eq!(session.picture(), LEFT_RIGHT);

        session.mirror_image(MirrorAxis::Y);
        assert_eq!(session.picture(), "KGBR");
        session.mirror_image(MirrorAxis::X);
        assert_eq!(session.picture(), TOP_BOTTOM);
        session.mirror_image(MirrorAxis::Y);
        assert_eq!(session.picture(), UPRIGHT);
        assert!(close(session.image().bbox, before));

        // Four steps, though the box never changed.
        for expected in [TOP_BOTTOM, "KGBR", LEFT_RIGHT, UPRIGHT] {
            session.undo();
            assert_eq!(session.picture(), expected);
        }
        assert!(!pdf_save::checkpoint::can_undo(&session));
        session.redo();
        assert_eq!(session.picture(), LEFT_RIGHT);
    }
}

/// Mirrors between moves and resizes, in both orders. Each is applied where
/// the one before left the picture, and each is one undo step.
#[test]
fn a_mirror_among_moves_and_resizes_keeps_every_step() {
    for file in [resource_picture(b""), inline_picture()] {
        let mut session = Session::open(file);
        let mut seen = vec![(session.image().bbox, session.picture())];
        let resize = |session: &mut Session| {
            let item = session.image();
            let to = rect(item.bbox.x, item.bbox.y, 50.0, 90.0);
            session.record(Command::ResizeImage { item, to });
        };
        let steps: [(Step, &str); 7] = [
            (&|s| s.move_image(100.0, 100.0), UPRIGHT),
            (&|s| s.mirror_image(MirrorAxis::X), LEFT_RIGHT),
            (&|s| s.move_image(150.0, 40.0), LEFT_RIGHT),
            (&|s| s.move_image(160.0, 50.0), LEFT_RIGHT),
            (&resize, LEFT_RIGHT),
            (&|s| s.mirror_image(MirrorAxis::Y), "KGBR"),
            (&|s| s.move_image(20.0, 20.0), "KGBR"),
        ];
        for (step, expected) in steps {
            step(&mut session);
            assert_eq!(session.picture(), expected);
            seen.push((session.image().bbox, session.picture()));
        }
        assert!(close(session.image().bbox, rect(20.0, 20.0, 50.0, 90.0)));
        for (bbox, picture) in seen.iter().rev().skip(1) {
            session.undo();
            assert!(close(session.image().bbox, *bbox));
            assert_eq!(session.picture(), *picture);
        }
        assert!(!pdf_save::checkpoint::can_undo(&session));
        for (bbox, picture) in &seen[1..] {
            session.redo();
            assert!(close(session.image().bbox, *bbox));
            assert_eq!(session.picture(), *picture);
        }
    }
}

/// A new picture goes in where the mirrored one is, mirrored too; and one
/// replaced first is mirrored after. An inline picture becomes an XObject on
/// the way, which takes a checkpoint, and undo walks back through it.
#[test]
fn a_mirror_and_a_replacement_go_either_way() {
    // The same quarters with every colour one place on: blue, green over
    // black, red.
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(20, 20, |x, y| {
        image::Rgb(match (y < 10, x < 10) {
            (true, true) => [0, 0, 255],
            (true, false) => [0, 255, 0],
            (false, true) => [0, 0, 0],
            (false, false) => [255, 0, 0],
        })
    }))
    .write_to(&mut bytes, image::ImageFormat::Png)
    .unwrap();
    let png = bytes.into_inner();
    let replace = |session: &mut Session| {
        let item = session.image();
        let after = png.clone();
        session.record(Command::ReplaceImageSource { item, after });
    };
    for file in [resource_picture(b""), inline_picture()] {
        let mut session = Session::open(file.clone());
        session.move_image(30.0, 100.0);
        session.mirror_image(MirrorAxis::X);
        replace(&mut session);
        assert_eq!(session.picture(), "GBRK");
        session.undo();
        assert_eq!(session.picture(), LEFT_RIGHT);
        session.undo();
        assert_eq!(session.picture(), UPRIGHT);
        session.redo();
        session.redo();
        assert_eq!(session.picture(), "GBRK");

        let mut session = Session::open(file);
        replace(&mut session);
        assert_eq!(session.picture(), "BGKR");
        session.mirror_image(MirrorAxis::Y);
        assert_eq!(session.picture(), "KRBG");
        session.move_image(100.0, 100.0);
        assert_eq!(session.picture(), "KRBG");
        session.undo();
        session.undo();
        assert_eq!(session.picture(), "BGKR");
        session.undo();
        assert_eq!(session.picture(), UPRIGHT);
        session.redo();
        session.redo();
        assert_eq!(session.picture(), "KRBG");
    }
}

/// Copied after a mirror, it is copied mirrored; and what was pasted this
/// session is mirrored before any save.
#[test]
fn a_mirrored_picture_copies_mirrored_and_a_pasted_one_mirrors() {
    let mut session = Session::open(resource_picture(b""));
    session.mirror_image(MirrorAxis::X);
    let copied = Selection {
        images: vec![session.image()],
        ..Selection::default()
    };
    session.paste(FIRST, &copied, 150.0, 100.0);
    session.assert_saved_as_shown();
    let pasted = session.read().images[1].clone();
    assert!(close(pasted.bbox, rect(150.0, 40.0, 100.0, 60.0)));
    assert_eq!(quarters_at(session.save(), 0, pasted.bbox), LEFT_RIGHT);

    let selection = Selection {
        images: vec![pasted.clone()],
        ..Selection::default()
    };
    session.mirror(&selection, MirrorAxis::Y);
    assert_eq!(quarters_at(session.save(), 0, pasted.bbox), "KGBR");
    assert_eq!(session.picture(), LEFT_RIGHT);

    session.undo();
    assert_eq!(quarters_at(session.save(), 0, pasted.bbox), LEFT_RIGHT);
    session.undo();
    assert_eq!(session.read().images.len(), 1);
}

/// The two rules of a corner, one paint and one origin: pasted, mirrored as
/// one, and moved after it. The pasted picture goes by another name once it is
/// written, so the mirror takes a checkpoint, and the move edits what is there.
#[test]
fn a_pasted_table_corner_is_mirrored_as_one_and_moves_after() {
    let mut session = Session::open(resource_picture(b"20 20 m 80 20 l S 20 20 m 20 50 l S"));
    let copied = Selection {
        images: session.read().images,
        paths: session.read().paths,
        ..Selection::default()
    };
    session.paste(FIRST, &copied, 150.0, 280.0);
    let pasted = |session: &Session| {
        let content = session.read();
        Selection {
            images: content.images[1..].to_vec(),
            paths: content.paths[2..].to_vec(),
            ..Selection::default()
        }
    };
    let corner = |session: &Session, expected: [Rect; 2]| {
        let boxes: Vec<Rect> = (pasted(session).paths.iter())
            .map(|path| path.bbox)
            .collect();
        let same = boxes
            .iter()
            .zip(expected)
            .all(|(is, want)| close(*is, want));
        assert!(boxes.len() == 2 && same, "{boxes:?}");
    };
    let selection = pasted(&session);
    session.mirror(&selection, MirrorAxis::X);
    assert_eq!(session.checkpoints.generation(), 1);
    // The clip is 100 wide from x = 150, so its corner goes to x = 250.
    let mirrored = [rect(190.0, 40.0, 60.0, 0.0), rect(250.0, 40.0, 0.0, 30.0)];
    corner(&session, mirrored);

    let shift = pdf_edit::move_selection(&pasted(&session), -20.0, 5.0).unwrap();
    session.record(shift);
    corner(
        &session,
        [rect(170.0, 45.0, 60.0, 0.0), rect(230.0, 45.0, 0.0, 30.0)],
    );
    session.undo();
    corner(&session, mirrored);
}

#[test]
fn a_picture_inserted_this_session_is_mirrored() {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_raw(20, 20, quarters())
        .unwrap()
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let png = png.into_inner();
    let mut session = Session::open(resource_picture(b""));
    let blank = Command::insert_blank_page(
        &mut session.document,
        1,
        PageSize::A4,
        Orientation::Portrait,
    )
    .unwrap();
    let Command::InsertPage { page, .. } = &blank else {
        unreachable!("insert_blank_page builds an InsertPage")
    };
    let blank_page = page.id;
    for (page, position, checkpoints) in [(FIRST, 0, true), (blank_page, 1, false)] {
        if !checkpoints {
            let mut log = std::mem::take(&mut session.document.pending_edits);
            assert!(log.apply(&mut session.document, blank.clone()));
            session.document.pending_edits = log;
        }
        let item = ImageItem {
            id: ContentItemId(0),
            page,
            bbox: rect(150.0, 40.0, 80.0, 60.0),
            source: ImageSource::Resource(format!("New{position}")),
        };
        let source = Some(png.clone());
        session
            .try_record(Command::InsertImage { item, source })
            .unwrap();
        let inserted = session.read_page(page).images.pop().unwrap();
        let selection = Selection {
            images: vec![inserted.clone()],
            ..Selection::default()
        };
        session.mirror(&selection, MirrorAxis::X);
        let shown = session.read_page(page).images.pop().unwrap();
        assert!(close(shown.bbox, inserted.bbox));
        assert_eq!(
            quarters_at(session.save(), position, shown.bbox),
            LEFT_RIGHT
        );

        // And moved after it, mirrored still.
        let to = rect(40.0, 40.0, 80.0, 60.0);
        session.record(Command::MoveImage { item: shown, to });
        assert_eq!(quarters_at(session.save(), position, to), LEFT_RIGHT);
    }
}

/// A page inserted this session has no file to check a name against, and a
/// pasted picture is written under another one.
#[test]
fn a_picture_pasted_on_a_new_page_is_mirrored() {
    let mut session = Session::open(resource_picture(b""));
    let copied = Selection {
        images: session.read().images,
        ..Selection::default()
    };
    let blank = Command::insert_blank_page(
        &mut session.document,
        1,
        PageSize::A4,
        Orientation::Portrait,
    )
    .unwrap();
    let Command::InsertPage { page, .. } = &blank else {
        unreachable!("insert_blank_page builds an InsertPage")
    };
    let page = page.id;
    let mut log = std::mem::take(&mut session.document.pending_edits);
    assert!(log.apply(&mut session.document, blank));
    session.document.pending_edits = log;
    session.paste(page, &copied, 40.0, 400.0);

    let pasted = session.read_page(page).images[0].clone();
    let selection = Selection {
        images: vec![pasted.clone()],
        ..Selection::default()
    };
    session.mirror(&selection, MirrorAxis::Y);
    assert_eq!(quarters_at(session.save(), 1, pasted.bbox), TOP_BOTTOM);
}

fn paths_at(session: &Session, xs: &[f64]) -> Vec<PathItem> {
    let paths = session.read().paths;
    xs.iter()
        .map(|x| {
            let mut found = paths.iter().filter(|path| (path.bbox.x - x).abs() < 1e-6);
            found.next().expect("a shape there").clone()
        })
        .collect()
}

/// Two equal squares change places, after an earlier removal renumbered the
/// page — the red one must end up right, and the blue one left.
#[test]
fn equal_shapes_change_places_after_a_removal() {
    let shapes = b"10 10 5 5 re f 1 0 0 rg 50 50 40 40 re f 0 0 1 rg 150 50 40 40 re f";
    let mut session = Session::open(resource_picture(shapes));
    let gone = paths_at(&session, &[10.0]).remove(0);
    session.record(Command::RemovePath(gone));
    let selection = Selection {
        paths: paths_at(&session, &[50.0, 150.0]),
        ..Selection::default()
    };
    session.mirror(&selection, MirrorAxis::X);
    let at = |session: &Session, x: f64| quarters_at(session.save(), 0, rect(x, 50.0, 40.0, 40.0));
    assert_eq!(at(&session, 50.0), "BBBB");
    assert_eq!(at(&session, 150.0), "RRRR");

    // Each is still itself: the one shown at 150 now is the red one.
    let red = paths_at(&session, &[150.0]).remove(0);
    let to = rect(150.0, 120.0, 40.0, 40.0);
    session.record(Command::MovePath { item: red, to });
    assert_eq!(quarters_at(session.save(), 0, to), "RRRR");
    assert_eq!(at(&session, 50.0), "BBBB");
}

/// A selection moved, mirrored, moved again and deleted: nothing folds into
/// a step on the far side of the mirror.
#[test]
fn a_selection_is_moved_around_a_mirror() {
    let shapes = b"1 0 0 rg 150 50 m 190 50 l 150 90 l f";
    let mut session = Session::open(resource_picture(shapes));
    let all = |session: &Session| Selection {
        images: session.read().images,
        paths: session.read().paths,
        ..Selection::default()
    };
    let shift = |session: &mut Session, dx: f64, dy: f64| {
        let command = pdf_edit::move_selection(&all(session), dx, dy).unwrap();
        session.record(command);
    };
    // The picture and the triangle cover x from 20 to 190 between them.
    shift(&mut session, 50.0, 0.0);
    let selection = all(&session);
    session.mirror(&selection, MirrorAxis::X);
    assert_eq!(session.picture(), LEFT_RIGHT);
    assert!(close(session.image().bbox, rect(140.0, 200.0, 100.0, 60.0)));
    // The corner with the right angle was at the lower left.
    let triangle = session.read().paths[0].bbox;
    assert!(close(triangle, rect(70.0, 50.0, 40.0, 40.0)));
    assert_eq!(quarters_at(session.save(), 0, triangle)[3..], *"R");
    assert_eq!(quarters_at(session.save(), 0, triangle)[..1], *".");

    shift(&mut session, -30.0, 10.0);
    shift(&mut session, -10.0, 0.0);
    assert!(close(session.image().bbox, rect(100.0, 210.0, 100.0, 60.0)));
    let gone = pdf_edit::remove_selection(&all(&session)).unwrap();
    session.record(gone);
    assert!(session.read().images.is_empty() && session.read().paths.is_empty());
    session.undo();
    assert_eq!(session.picture(), LEFT_RIGHT);
    // All of it from the queue: a session that may take no checkpoint can.
    assert_eq!(session.checkpoints.generation(), 0);
}

/// A mirror inside a batch counts as one: a second batch follows it, and is
/// not folded into the move the mirror was made after.
#[test]
fn a_batch_that_mirrors_is_not_folded_into() {
    let mut session = Session::open(resource_picture(b""));
    let item = session.image();
    let to = rect(100.0, 100.0, 100.0, 60.0);
    let moved = ImageItem {
        bbox: to,
        ..item.clone()
    };
    let mirror = Command::TransformContent {
        items: vec![pdf_document::TransformItem::Image(moved)],
        by: Affine::mirror_x(150.0),
    };
    session.record(Command::Batch(vec![
        Command::MoveImage { item, to },
        mirror,
    ]));
    let selection = Selection {
        images: vec![session.image()],
        ..Selection::default()
    };
    session.record(pdf_edit::move_selection(&selection, 10.0, 0.0).unwrap());
    assert_eq!(session.picture(), LEFT_RIGHT);
    assert_eq!(session.document.pending_edits.entries().len(), 2);
    assert_eq!(session.checkpoints.generation(), 0);
}

/// A paste moved whole is moved in place, which would leave a mirror of it
/// nothing to find: it is refused, and the items move as any others.
#[test]
fn a_mirrored_paste_is_not_moved_from_under_its_mirror() {
    let mut session = Session::open(resource_picture(b"20 20 m 80 20 l 80 50 l S"));
    let copied = Selection {
        paths: session.read().paths,
        ..Selection::default()
    };
    session.paste(FIRST, &copied, 150.0, 100.0);
    let pasted = |session: &Session| Selection {
        paths: session.read().paths[1..].to_vec(),
        ..Selection::default()
    };
    let selection = pasted(&session);
    session.mirror(&selection, MirrorAxis::Y);
    assert!(pdf_save::move_pending_paste(&mut session.document, 0, 5.0, 5.0).is_err());
    session.record(pdf_edit::move_selection(&pasted(&session), 5.0, 5.0).unwrap());
    let bbox = pasted(&session).paths[0].bbox;
    assert!(close(bbox, rect(155.0, 75.0, 60.0, 30.0)), "{bbox:?}");
}

/// What cannot be mirrored queues nothing, and says it is about the item.
#[test]
fn a_matrix_that_collapses_the_page_is_refused() {
    let mut session = Session::open(resource_picture(b""));
    let command = |by| Command::TransformContent {
        items: vec![pdf_document::TransformItem::Image(
            Session::open(resource_picture(b"")).image(),
        )],
        by,
    };
    let flat = Affine {
        a: 0.0,
        ..Affine::mirror_x(10.0)
    };
    let refused = session.try_record(command(flat)).unwrap_err();
    assert!(refused.contains("transformed"), "{refused}");
    assert!(session.document.pending_edits.entries().is_empty());
}

/// A page painting one form twice, with a square of its own beside it.
fn stamped_twice() -> Vec<u8> {
    let stamps = b"/Fm1 Do q 1 0 0 1 100 0 cm /Fm1 Do Q 200 20 10 10 re f";
    let mut doc = lopdf::Document::load_mem(&resource_picture(stamps)).unwrap();
    let form = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), 300.into(), 300.into()],
        },
        b"20 20 40 10 re f".to_vec(),
    ));
    let page = doc.get_pages()[&1];
    let page = doc.get_dictionary_mut(page).unwrap();
    let resources = page.get_mut(b"Resources").unwrap().as_dict_mut().unwrap();
    let xobjects = resources.get_mut(b"XObject").unwrap();
    xobjects.as_dict_mut().unwrap().set("Fm1", form);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

/// What a menu greys is what the edit refuses, for the same reason, whether
/// or not the page has edits queued.
#[test]
fn a_form_drawn_twice_is_refused_before_and_when_pressed() {
    let mut session = Session::open(stamped_twice());
    for queued in [false, true] {
        if queued {
            session.move_image(30.0, 210.0);
        }
        let offered = |session: &Session, selection: &Selection| {
            let (document, base) = (&session.document, &session.base);
            pdf_save::selection_offer_of(document, base, ImportedSources::none(), selection)
        };
        let paths = session.read().paths;
        let (stamp, square) = (paths[0].clone(), paths[2].clone());
        let own = Selection {
            images: session.read().images,
            paths: vec![square.clone()],
            ..Selection::default()
        };
        let offer = offered(&session, &own);
        assert_eq!(offer.transform, Some(Ok(())));
        assert!(offer.restack.is_some());
        let both = Selection {
            paths: vec![square, stamp],
            ..Selection::default()
        };
        let refusal = pdf_edit::TransformRefusal::DrawnAgain;
        assert_eq!(offered(&session, &both).transform, Some(Err(refusal)));
        let before = session.document.pending_edits.entries().len();
        let error = pdf_save::record_content_command(
            &mut session.document,
            &session.base,
            ImportedSources::none(),
            mirror_selection(&both, MirrorAxis::X).unwrap(),
        )
        .unwrap_err();
        assert_eq!(pdf_save::transform_refusal(&error), Some(refusal));
        assert_eq!(session.document.pending_edits.entries().len(), before);
    }
}

/// Said of images and shapes as often as of text, and of several.
#[test]
fn an_edit_that_needs_a_save_first_does_not_call_its_item_a_text() {
    let said = pdf_save::RecordError::SaveFirst.to_string();
    assert!(
        said.contains("save the document") && !said.contains("text"),
        "{said}"
    );
}

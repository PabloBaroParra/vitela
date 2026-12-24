//! Turning images and shapes by any angle (#948), checked where it shows:
//! pdfium's raster of the saved file, and the page read back from it.

mod editing_session;

use editing_session::*;
use lopdf::dictionary;
use pdf_document::{
    Affine, Command, ContentItemId, ImageItem, ImageSource, Orientation, PageId, PageSize, Rect,
    Restack, TransformItem,
};
use pdf_edit::{rotate_selection, MirrorAxis, Selection, TransformRefusal};
use pdf_save::ImportedSources;

/// Which way the picture's red quarter lies from its middle as the page is
/// seen, in degrees clockwise from straight right.
fn red_lies(bytes: Vec<u8>) -> f64 {
    let (width, _, pixels) = raster(bytes, 0);
    let middle = |keep: fn(&[u8]) -> bool| {
        let (mut x, mut y, mut count) = (0.0, 0.0, 0.0);
        for (at, pixel) in pixels.chunks(4).enumerate() {
            if keep(pixel) {
                x += (at % width) as f64;
                y += (at / width) as f64;
                count += 1.0;
            }
        }
        assert!(count > 100.0, "nothing painted");
        (x / count, y / count)
    };
    let red = middle(|pixel| pixel[0] > 200 && pixel[1] < 60 && pixel[2] < 60);
    let all = middle(|pixel| pixel[..3].iter().any(|channel| *channel < 128));
    (red.1 - all.1).atan2(red.0 - all.0).to_degrees()
}

fn apart(a: f64, b: f64) -> f64 {
    let turn = (a - b).rem_euclid(360.0);
    turn.min(360.0 - turn)
}

fn on_page_turned(by: i64) -> Vec<u8> {
    let mut doc = lopdf::Document::load_mem(&resource_picture(b"")).unwrap();
    let page = doc.get_pages()[&1];
    doc.get_dictionary_mut(page).unwrap().set("Rotate", by);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

/// Clockwise is clockwise for the reader, however the page itself is turned,
/// and the angle read back is the one the pixels have.
#[test]
fn a_picture_turns_clockwise_as_seen_on_every_page() {
    for page in [0, 90, 180, 270] {
        for degrees in [90.0, 30.0, -45.0, 180.0] {
            let mut session = Session::open(on_page_turned(page));
            let before = red_lies(session.save());
            session.rotate_image(degrees);
            let saved = session.save();
            let off = apart(red_lies(saved.clone()), before + degrees);
            assert!(off < 2.0, "{degrees} on {page} is off by {off}");

            let expected = page as f64 + degrees;
            for session in [session, Session::open(saved)] {
                let angle = session.turn_of(&session.image()).clockwise(page as f64);
                assert!(apart(angle, expected) < 1e-6, "{angle} on {page}");
                assert!(angle > -180.0 && angle <= 180.0);
            }
        }
    }
}

/// A turn among moves, resizes, mirrors and restacks, in both orders: each
/// is applied where the one before left the picture, each is one step, and
/// a resize that keeps the proportions of its box keeps its angle.
#[test]
fn a_turn_among_other_edits_keeps_every_step() {
    let grow = |session: &mut Session| {
        let item = session.image();
        let to = Rect {
            width: item.bbox.width * 1.5,
            height: item.bbox.height * 1.5,
            ..item.bbox
        };
        session.record(Command::ResizeImage { item, to });
    };
    let to_front = |session: &mut Session| {
        let images = vec![session.image()];
        let to = Restack::ToFront;
        let command = Command::RestackContent {
            runs: Vec::new(),
            images,
            paths: Vec::new(),
            to,
        };
        let sources = ImportedSources::none();
        pdf_save::record_restack(&mut session.document, &session.base, sources, command)
            .expect("restacks");
        session.assert_saved_as_shown();
    };
    for file in [
        resource_picture(b"1 0 0 rg 10 10 280 280 re f"),
        inline_picture(),
    ] {
        let mut session = Session::open(file);
        let restacks = !session.read().paths.is_empty();
        let mut steps: Vec<(Step, f64)> = vec![
            (&|s| s.move_image(100.0, 100.0), 0.0),
            (&|s| s.rotate_image(30.0), 30.0),
            (&|s| s.move_image(60.0, 90.0), 30.0),
            (&grow, 30.0),
            (&|s| s.rotate_image(-50.0), -20.0),
            // Mirrored left to right it leans the other way.
            (&|s| s.mirror_image(MirrorAxis::X), 20.0),
            (&|s| s.mirror_image(MirrorAxis::Y), 160.0),
            (&|s| s.rotate_image(20.0), 180.0),
            (&|s| s.move_image(20.0, 20.0), 180.0),
        ];
        if restacks {
            steps.insert(3, (&to_front, 30.0));
        }
        let mut seen = vec![(session.image().bbox, session.angle())];
        for (step, angle) in steps {
            step(&mut session);
            assert!(apart(session.angle(), angle) < 1e-6, "{}", session.angle());
            let reopened = Session::open(session.save());
            assert!(apart(reopened.angle(), angle) < 1e-6);
            seen.push((session.image().bbox, session.angle()));
        }
        let is = |session: &Session, (bbox, angle): &(Rect, f64)| {
            assert!(close(session.image().bbox, *bbox));
            assert!(apart(session.angle(), *angle) < 1e-6);
        };
        for was in seen.iter().rev().skip(1) {
            session.undo();
            is(&session, was);
        }
        assert!(!pdf_save::checkpoint::can_undo(&session));
        for now in &seen[1..] {
            session.redo();
            is(&session, now);
        }
        assert_eq!(session.checkpoints.generation(), 0);
    }
}

/// The steps before a checkpoint are taken back through it and made again.
#[test]
fn a_turn_is_undone_and_redone_across_a_checkpoint() {
    for file in [resource_picture(b""), inline_picture()] {
        let mut session = Session::open(file);
        session.rotate_image(25.0);
        let selection = Selection {
            images: vec![session.image()],
            ..Selection::default()
        };
        session.record_after_checkpoint(rotate_selection(&selection, 10.0).unwrap());
        assert_eq!(session.checkpoints.generation(), 1);
        for (undo, angle) in [
            (None, 35.0),
            (Some(true), 25.0),
            (Some(true), 0.0),
            (Some(false), 25.0),
            (Some(false), 35.0),
        ] {
            match undo {
                Some(true) => session.undo(),
                Some(false) => session.redo(),
                None => {}
            }
            assert!(apart(session.angle(), angle) < 1e-6, "{}", session.angle());
        }
    }
}

/// A turn copies with the picture, and what was pasted or inserted this
/// session turns before any save — on the page and on a new blank one.
#[test]
fn a_new_picture_turns_and_a_turned_one_copies_turned() {
    let mut session = Session::open(resource_picture(b""));
    session.rotate_image(30.0);
    let copied = Selection {
        images: vec![session.image()],
        ..Selection::default()
    };
    let clip = pdf_save::checkpoint::copy_selection(&session, ImportedSources::none(), &copied)
        .expect("copies");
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
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_raw(20, 20, quarters())
        .unwrap()
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let png = png.into_inner();
    for page in [PageId(0), blank_page] {
        if page == blank_page {
            let mut log = std::mem::take(&mut session.document.pending_edits);
            assert!(log.apply(&mut session.document, blank.clone()));
            session.document.pending_edits = log;
        }
        for paste in [true, false] {
            let start = if paste {
                session.paste_clip(page, clip.clone(), 120.0, 200.0);
                30.0
            } else {
                let item = ImageItem {
                    id: ContentItemId(0),
                    page,
                    bbox: rect(150.0, 40.0, 80.0, 60.0),
                    source: ImageSource::Resource("New".to_string()),
                };
                let source = Some(png.clone());
                session
                    .try_record(Command::InsertImage { item, source })
                    .unwrap();
                0.0
            };
            let last = |session: &Session| session.read_page(page).images.pop().unwrap();
            let angle = |session: &Session| session.turn_of(&last(session)).clockwise(0.0);
            assert!(apart(angle(&session), start) < 1e-6);
            let selection = Selection {
                images: vec![last(&session)],
                ..Selection::default()
            };
            session.record(rotate_selection(&selection, 12.5).unwrap());
            assert!(apart(angle(&session), start + 12.5) < 1e-6);
            assert!(session.turn_of(&last(&session)).is_oblique());
            // And it is found where it is shown by what comes next.
            let item = last(&session);
            let to = Rect {
                x: item.bbox.x - 30.0,
                ..item.bbox
            };
            session.record(Command::MoveImage { item, to });
            assert!(close(last(&session).bbox, to));
        }
    }
}

/// A turned rectangle is written as its four sides: one item still, moved,
/// copied and turned back as one.
#[test]
fn a_turned_rectangle_is_one_shape_after_it() {
    let shapes = b"3 w 150 50 60 40 re S 20 20 m 60 20 l 20 50 l f";
    let mut session = Session::open(resource_picture(shapes));
    let all = |session: &Session| Selection {
        images: session.read().images,
        paths: session.read().paths,
        ..Selection::default()
    };
    let start = all(&session);
    session.record(rotate_selection(&start, 33.0).unwrap());
    assert_eq!(session.read().paths.len(), 2);
    session.record(pdf_edit::move_selection(&all(&session), 5.0, -5.0).unwrap());
    let shape = |session: &Session| Selection {
        paths: session.read().paths[..1].to_vec(),
        ..Selection::default()
    };
    // The rectangle alone, about its own middle, on a base written after the
    // first turn: back to its own size.
    session.record_after_checkpoint(rotate_selection(&shape(&session), -33.0).unwrap());
    let bbox = shape(&session).paths[0].bbox;
    assert!((bbox.width - 60.0).abs() < 1e-6 && (bbox.height - 40.0).abs() < 1e-6);
    session.paste(PageId(0), &shape(&session), 200.0, 150.0);
    session.assert_saved_as_shown();
    assert_eq!(session.read().paths.len(), 3);
}

/// 360 turns of a degree, with the queue written into a new base half way.
/// Each turns about the middle of the box the last one left.
#[test]
fn a_full_turn_in_single_degrees_comes_back() {
    let shapes = b"150 50 60 40 re S 20 20 m 60 20 l 20 50 l f";
    let mut session = Session::open(resource_picture(shapes));
    let before = session.read();
    for nth in 0..360 {
        let now = session.read();
        let singles = [
            Selection {
                images: now.images,
                ..Selection::default()
            },
            Selection {
                paths: now.paths[..1].to_vec(),
                ..Selection::default()
            },
            Selection {
                paths: now.paths[1..].to_vec(),
                ..Selection::default()
            },
        ];
        // Straight into the queue: recording checks an edit against all of
        // it, which a thousand of them in a row make slow. The checkpoint
        // and the save below write every one.
        for (which, selection) in singles.iter().enumerate() {
            let command = rotate_selection(selection, 1.0).unwrap();
            if nth == 180 && which == 0 {
                session.record_after_checkpoint(command);
            } else {
                let mut log = std::mem::take(&mut session.document.pending_edits);
                assert!(log.apply(&mut session.document, command));
                session.document.pending_edits = log;
            }
        }
    }
    assert_eq!(session.checkpoints.generation(), 1);
    session.assert_saved_as_shown();
    let after = Session::open(session.save()).read();
    let boxes = |content: &pdf_document::PageContent| {
        let images = content.images.iter().map(|image| image.bbox);
        let paths = content.paths.iter().map(|path| path.bbox);
        images.chain(paths).collect::<Vec<_>>()
    };
    let drift = boxes(&before)
        .iter()
        .zip(boxes(&after))
        .flat_map(|(a, b)| [a.x - b.x, a.y - b.y, a.width - b.width, a.height - b.height])
        .fold(0.0f64, |most, by| most.max(by.abs()));
    println!("drift: {drift:e} pt");
    assert!(drift < 1e-6, "{drift:e}");
    assert!(apart(session.angle(), 0.0) < 1e-6 && !session.turn_of(&session.image()).is_oblique());
    assert_eq!(session.picture(), UPRIGHT);
}

/// An item that goes by another name than the page has for it is found by
/// what it paints and where, so it could be written. What box to show for it
/// after an odd turn could not be told: refused, for that reason.
#[test]
fn a_turn_whose_box_cannot_be_told_is_refused() {
    let mut session = Session::open(resource_picture(b""));
    let mut item = session.image();
    item.id = ContentItemId(77);
    let mut turn = |degrees: f64| {
        let command = Command::TransformContent {
            items: vec![TransformItem::Image(item.clone())],
            by: Affine::rotation(degrees, (70.0, 230.0)),
        };
        pdf_save::record_content_command(
            &mut session.document,
            &session.base,
            ImportedSources::none(),
            command,
        )
    };
    let error = turn(20.0).unwrap_err();
    let refusal = pdf_save::transform_refusal(&error);
    assert_eq!(refusal, Some(TransformRefusal::Unmeasured));
    turn(90.0).expect("a quarter turn is exact from the box alone");
    assert_eq!(session.document.pending_edits.entries().len(), 1);
}

/// The names of what is on the page do not matter to the turn: a picture in
/// a form is turned in it.
#[test]
fn a_picture_in_a_form_turns() {
    let mut doc = lopdf::Document::load_mem(&resource_picture(b"/Fm1 Do")).unwrap();
    let page = doc.get_pages()[&1];
    let picture = {
        let page = doc.get_dictionary(page).unwrap();
        let resources = page.get(b"Resources").unwrap().as_dict().unwrap();
        let xobjects = resources.get(b"XObject").unwrap().as_dict().unwrap();
        xobjects.get(b"Im1").unwrap().clone()
    };
    let form = doc.add_object(lopdf::Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), 300.into(), 300.into()],
            "Resources" => dictionary! { "XObject" => dictionary! { "Im1" => picture } },
        },
        b"q 50 0 0 50 150 50 cm /Im1 Do Q".to_vec(),
    ));
    let page = doc.get_dictionary_mut(page).unwrap();
    let resources = page.get_mut(b"Resources").unwrap().as_dict_mut().unwrap();
    let xobjects = resources.get_mut(b"XObject").unwrap();
    xobjects.as_dict_mut().unwrap().set("Fm1", form);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();

    let mut session = Session::open(bytes);
    let selection = Selection {
        images: session.read().images[1..].to_vec(),
        ..Selection::default()
    };
    session.record(rotate_selection(&selection, 40.0).unwrap());
    let turned = session.read().images[1].clone();
    assert!(apart(session.turn_of(&turned).clockwise(0.0), 40.0) < 1e-6);
    assert_eq!(session.angle(), 0.0);
}

/// A rule turned and turned back is as flat as it was, on the page shown and
/// on the one saved: made taller it is a rule still in both.
#[test]
fn a_rule_turned_and_turned_back_does_not_become_a_diagonal() {
    for (x, y) in [(50.3, 233.7), (71.9, 101.123), (33.3, 640.1), (12.7, 77.77)] {
        let rule = format!("{x} {y} m {} {y} l S", x + 411.3);
        let mut session = Session::open(resource_picture(rule.as_bytes()));
        for degrees in [9.0, -9.0] {
            let selection = Selection {
                paths: session.read().paths,
                ..Selection::default()
            };
            session.record(rotate_selection(&selection, degrees).unwrap());
        }
        let item = session.read().paths.remove(0);
        let to = Rect {
            height: 20.0,
            width: 200.0,
            ..item.bbox
        };
        session.record(Command::ResizePath { item, to });
        for content in [session.read(), Session::open(session.save()).read()] {
            let bbox = content.paths[0].bbox;
            assert!(
                bbox.height < 1e-6 && (bbox.width - 200.0).abs() < 1e-6,
                "{bbox:?}"
            );
        }
    }
}

/// How many pixels are dark, over how many rows or columns: the thickness of
/// the one line on the page.
fn thickness(bytes: Vec<u8>, length: f64) -> f64 {
    let (_, _, pixels) = raster(bytes, 0);
    let ink: f64 = pixels
        .chunks(4)
        .map(|pixel| 1.0 - f64::from(pixel[1]) / 255.0)
        .sum();
    ink / length
}

/// The line drawn by pdfium is as thick turned as it was, under a matrix
/// that stretches one way; and it is found, copied and mirrored so.
#[test]
fn a_line_under_a_stretched_matrix_is_drawn_as_thick_when_turned() {
    let content = b"1 0 0 rg q 10 0 0 1 0 0 cm 4 w 5 100 m 25 100 l S Q";
    let mut session = Session::open(page_with(b"", content));
    let lines = |session: &Session| Selection {
        paths: session.read().paths,
        ..Selection::default()
    };
    let before = thickness(session.save(), 200.0);
    assert!((before - 4.0).abs() < 0.3, "{before}");
    for degrees in [90.0, 25.0, -40.0] {
        session.record(rotate_selection(&lines(&session), degrees).unwrap());
        let now = thickness(session.save(), 200.0);
        assert!((now - before).abs() < 0.3, "{now} after {degrees}");
    }
    session.mirror(&lines(&session), MirrorAxis::X);
    let now = thickness(session.save(), 200.0);
    assert!((now - before).abs() < 0.3, "{now} mirrored");

    let line = session.read().paths.remove(0);
    session.paste(FIRST, &lines(&session), 60.0, 250.0);
    session.assert_saved_as_shown();
    let both = session.read().paths;
    assert_eq!(both.len(), 2);
    for path in both {
        let (low, high) = (path.bbox.y, path.bbox.y + path.bbox.height);
        assert!(low > 0.0 && high < PAGE_PT, "all of it on the page");
    }
    let now = thickness(session.save(), 400.0);
    assert!((now - before).abs() < 0.4, "{now} with its copy");
    session.record(Command::RemovePath(line));
    let now = thickness(session.save(), 200.0);
    assert!((now - before).abs() < 0.3, "{now} the copy");
}

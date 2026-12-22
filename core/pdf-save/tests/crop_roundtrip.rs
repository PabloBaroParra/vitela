//! Cropping a picture (#963), from the recorded step to the saved file and
//! back: what is hidden is not painted, what is seen stays where it was, and
//! every other edit of the picture takes the crop along.
//!
//! `Session::record` holds each step's boxes and crops as shown to the ones
//! saved, so the tests below only say what those have to be.

mod editing_session;

use editing_session::*;
use lopdf::dictionary;
use pdf_document::{
    Command, ContentClip, Document, ImageCrop, ImageItem, ImageSource, ImportedDocumentId,
    Orientation, Page, PageId, PageSize, Rect, Restack, Rotation, Watermark, WatermarkLayer,
    WatermarkMark,
};
use pdf_edit::{CropRefusal, ImageFrame, MirrorAxis, SeenSide, Selection};
use pdf_manip::LopdfDocument;
use pdf_save::{record_repeat, ImportedSources};

/// The left half hidden, which is the red and the green, and a fifth of what
/// is on top: a crop no turn or mirror takes for another.
const CROP: ImageCrop = ImageCrop {
    left: 0.5,
    top: 0.2,
    right: 0.0,
    bottom: 0.0,
};
/// What is left to see of the picture [`resource_picture`] paints.
const SEEN: [f64; 4] = [70.0, 200.0, 50.0, 48.0];

/// One green pixel.
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 144, 119, 83, 222, 0, 0, 0, 15, 73, 68, 65, 84, 120, 1, 1, 4, 0, 251, 255, 0, 0, 255, 0,
    2, 2, 1, 0, 65, 21, 221, 66, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn seen() -> Rect {
    let [x, y, width, height] = SEEN;
    rect(x, y, width, height)
}

/// Straight, lying on its side, turned by an odd angle, mirrored, and
/// slanted.
const LIES: [&str; 5] = [
    "100 0 0 60 20 200",
    "0 80 -50 0 120 160",
    "80 40 -25 50 100 150",
    "-100 0 0 60 160 180",
    "80 0 30 60 60 160",
];

/// The page of [`resource_picture`] with the picture lying as `matrix` says,
/// turned by `rotate`, and a rectangle nobody sees painted over nothing.
fn page(matrix: &str, rotate: i64) -> Vec<u8> {
    page_of(matrix, rotate, b"/Im1 Do", "1 g 5 5 8 8 re f")
}

fn page_of(matrix: &str, rotate: i64, picture: &[u8], shapes: &str) -> Vec<u8> {
    let mut doc = lopdf::Document::load_mem(&page_with(picture, shapes.as_bytes())).unwrap();
    let page = doc.get_pages()[&1];
    let content = String::from_utf8(doc.get_page_content(page)).unwrap();
    let content = content.replacen("100 0 0 60 20 200", matrix, 1);
    doc.change_page_content(page, content.into_bytes()).unwrap();
    doc.get_dictionary_mut(page).unwrap().set("Rotate", rotate);
    saved(&mut doc)
}

fn saved(doc: &mut lopdf::Document) -> Vec<u8> {
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

/// The box `bbox` of a square page turned by `rotate` is seen in, from the
/// top left corner.
fn on_screen(bbox: Rect, rotate: i64) -> [f64; 4] {
    let (left, right) = (bbox.x, bbox.x + bbox.width);
    let (bottom, top) = (bbox.y, bbox.y + bbox.height);
    match rotate {
        0 => [left, PAGE_PT - top, right, PAGE_PT - bottom],
        90 => [bottom, left, top, right],
        180 => [PAGE_PT - right, bottom, PAGE_PT - left, top],
        270 => [
            PAGE_PT - top,
            PAGE_PT - right,
            PAGE_PT - bottom,
            PAGE_PT - left,
        ],
        other => panic!("{other} is no quarter"),
    }
}

/// The page is painted on in `boxes` and nowhere else, out to their edges.
fn assert_painted_in(bytes: Vec<u8>, page: u32, rotate: i64, boxes: &[Rect], case: &str) {
    let (width, _, pixels) = raster(bytes, page);
    let boxes: Vec<[f64; 4]> = boxes.iter().map(|bbox| on_screen(*bbox, rotate)).collect();
    let mut inked = vec![[f64::MAX, f64::MAX, f64::MIN, f64::MIN]; boxes.len()];
    for (at, pixel) in pixels.chunks(4).enumerate() {
        if pixel[..3].iter().all(|channel| *channel > 200) {
            continue;
        }
        let (x, y) = ((at % width) as f64, (at / width) as f64);
        let near = |[left, top, right, bottom]: &[f64; 4]| {
            x >= left - 1.0 && x <= *right && y >= top - 1.0 && y <= *bottom
        };
        let of = boxes.iter().position(near);
        let of = of.unwrap_or_else(|| panic!("{case}: painted at {x}, {y}, not in {boxes:?}"));
        let ink = &mut inked[of];
        *ink = [
            ink[0].min(x),
            ink[1].min(y),
            ink[2].max(x + 1.0),
            ink[3].max(y + 1.0),
        ];
    }
    for (ink, bbox) in inked.iter().zip(&boxes) {
        for (ink, edge) in ink.iter().zip(bbox) {
            assert!((ink - edge).abs() < 2.5, "{case}: {ink:?} is not {edge:?}");
        }
    }
}

fn picture(session: &Session) -> Selection {
    Selection {
        images: vec![session.image()],
        ..Selection::default()
    }
}

#[test]
fn a_crop_hides_a_part_and_moves_nothing() {
    for lies in LIES {
        for rotate in [0, 90, 180, 270] {
            let case = format!("{lies} on {rotate}");
            let mut session = Session::open(page(lies, rotate));
            let (_, _, whole) = raster(session.save(), 0);
            session.crop_image(CROP);
            let (bytes, seen) = (session.save(), session.image().bbox);
            assert_painted_in(bytes.clone(), 0, rotate, &[seen], &case);
            // Each pixel is what it was, or hidden: one at the edge, partly.
            let (width, _, cropped) = raster(bytes, 0);
            let white = |pixel: &[u8]| pixel[..3].iter().all(|channel| *channel > 250);
            let changed = (cropped.chunks(4).zip(whole.chunks(4)))
                .filter(|(now, before)| !white(now) && now != before)
                .count();
            assert!(changed < width, "{case}: {changed} pixels are others");
            let left = cropped.chunks(4).filter(|pixel| !white(pixel)).count();
            let all = whole.chunks(4).filter(|pixel| !white(pixel)).count();
            assert!((left as f64 / all as f64 - 0.4).abs() < 0.05, "{case}");
        }
    }
}

#[test]
fn what_is_seen_is_the_part_that_is_not_hidden() {
    let mut session = Session::open(resource_picture(b""));
    assert_eq!(session.picture(), "RBGK");
    session.crop_image(CROP);
    assert!(close(session.image().bbox, seen()));
    assert_eq!(session.picture(), "BBKK");
}

/// The samples are all still in the file.
#[test]
fn a_reset_after_a_save_gives_the_whole_picture_back() {
    let mut session = Session::open(resource_picture(b""));
    let whole = session.image().bbox;
    session.crop_image(CROP);
    let mut session = Session::open(session.save());
    assert!(same_crop(session.crop(), CROP));
    session.crop_image(ImageCrop::NONE);
    assert!(close(session.image().bbox, whole));
    assert_eq!(session.picture(), "RBGK");
    assert_eq!(session.document.pending_edits.entries().len(), 1);
}

#[test]
fn a_second_crop_takes_the_place_of_the_first_and_undoes_to_it() {
    let mut session = Session::open(resource_picture(b""));
    let bottom = ImageCrop {
        bottom: 0.5,
        ..ImageCrop::NONE
    };
    session.crop_image(CROP);
    session.crop_image(bottom);
    assert!(close(session.image().bbox, rect(20.0, 230.0, 100.0, 30.0)));
    assert_eq!(session.picture(), "RBRB");
    session.undo();
    assert!(same_crop(session.crop(), CROP));
    session.undo();
    assert!(session.crop().is_none());
    session.redo();
    session.redo();
    assert!(same_crop(session.crop(), bottom));
}

fn move_it(session: &mut Session) {
    session.move_image(60.0, 40.0);
}

fn resize_it(session: &mut Session) {
    let item = session.image();
    let Rect {
        x,
        y,
        width,
        height,
    } = item.bbox;
    let to = rect(x + 3.0, y - 20.0, width * 1.2, height * 0.8);
    session.record(Command::ResizeImage { item, to });
}

fn replace_it(session: &mut Session) {
    let item = session.image();
    let after = PNG.to_vec();
    session.record(Command::ReplaceImageSource { item, after });
}

fn restack_it(session: &mut Session, to: Restack) {
    let images = vec![session.image()];
    session.record(Command::RestackContent {
        runs: Vec::new(),
        images,
        paths: Vec::new(),
        to,
    });
}

/// Every edit that leaves the picture on its page.
const EDITS: [(&str, Step<'static>); 9] = [
    ("move", &move_it),
    ("resize", &resize_it),
    ("mirror across", &|session| {
        session.mirror_image(MirrorAxis::X)
    }),
    ("mirror up", &|session| session.mirror_image(MirrorAxis::Y)),
    ("a quarter", &|session| session.rotate_image(90.0)),
    ("an odd turn", &|session| session.rotate_image(17.0)),
    ("restack", &|session| restack_it(session, Restack::ToFront)),
    ("replace", &replace_it),
    ("a checkpoint", &|session| {
        move_it(session);
        let item = session.image();
        let to = Rect {
            x: item.bbox.x + 9.0,
            ..item.bbox
        };
        session.record_after_checkpoint(Command::MoveImage { item, to });
    }),
];

/// The crop comes along with every edit, and every edit can come before it.
#[test]
fn a_crop_goes_before_and_after_every_edit() {
    for lies in LIES {
        for rotate in [0, 90, 180, 270] {
            for (name, edit) in EDITS {
                for crop_first in [true, false] {
                    let case = format!("{name}, {lies} on {rotate}, first: {crop_first}");
                    let mut session = Session::open(page(lies, rotate));
                    if crop_first {
                        session.crop_image(CROP);
                        edit(&mut session);
                    } else {
                        edit(&mut session);
                        session.crop_image(CROP);
                    }
                    assert!(same_crop(session.crop(), CROP), "{case}");
                    let shown = session.image().bbox;
                    assert_painted_in(session.save(), 0, rotate, &[shown], &case);
                }
            }
        }
    }
}

/// An edit does to what is seen just what it says.
#[test]
fn a_cropped_picture_is_edited_by_what_is_seen_of_it() {
    let after = |edit: Step<'_>| {
        let mut session = Session::open(page(LIES[0], 0));
        session.crop_image(CROP);
        edit(&mut session);
        (session.image().bbox, session.picture())
    };
    let (moved, colours) = after(&move_it);
    assert!(close(moved, rect(60.0, 40.0, 50.0, 48.0)));
    assert_eq!(colours, "BBKK");
    let (resized, colours) = after(&resize_it);
    assert!(close(resized, rect(73.0, 180.0, 60.0, 38.4)));
    assert_eq!(colours, "BBKK");
    let (mirrored, colours) = after(&|session| session.mirror_image(MirrorAxis::X));
    assert!(close(mirrored, seen()));
    assert_eq!(colours, "BBKK");
    let (mirrored, colours) = after(&|session| session.mirror_image(MirrorAxis::Y));
    assert!(close(mirrored, seen()));
    assert_eq!(colours, "KKBB");
    let (turned, colours) = after(&|session| session.rotate_image(90.0));
    assert!(close(turned, rect(71.0, 199.0, 48.0, 50.0)));
    assert_eq!(colours, "KBKB");
}

#[test]
fn removing_a_cropped_picture_leaves_nothing_of_it() {
    for save_between in [false, true] {
        let mut session = Session::open(page(LIES[2], 0));
        session.crop_image(CROP);
        if save_between {
            session = Session::open(session.save());
        }
        let item = session.image();
        session.record(Command::RemoveImage { item, source: None });
        let bytes = session.save();
        assert_painted_in(bytes.clone(), 0, 0, &[], "removed");
        let doc = lopdf::Document::load_mem(&bytes).unwrap();
        let content = doc.get_page_content(doc.get_pages()[&1]);
        assert!(!String::from_utf8(content).unwrap().contains("VCrop"));
    }
}

/// Over a shape and under it, with its crop.
#[test]
fn a_cropped_picture_changes_places_with_what_covers_it() {
    let mut session = Session::open(page_of(
        LIES[0],
        0,
        b"/Im1 Do",
        "0 1 0 rg 0 180 200 100 re f",
    ));
    session.crop_image(CROP);
    assert_eq!(session.picture(), "GGGG");
    restack_it(&mut session, Restack::ToFront);
    assert_eq!(session.picture(), "BBKK");
    assert!(close(session.image().bbox, seen()));
    restack_it(&mut session, Restack::ToBack);
    assert_eq!(session.picture(), "GGGG");
    assert!(same_crop(session.crop(), CROP));
}

#[test]
fn steps_after_one_another_keep_the_crop_and_undo_one_by_one() {
    let other = ImageCrop {
        right: 0.25,
        ..CROP
    };
    let steps: [(Step<'_>, ImageCrop); 7] = [
        (&move_it, ImageCrop::NONE),
        (&|session| session.crop_image(CROP), CROP),
        (&|session| session.rotate_image(33.0), CROP),
        (&resize_it, CROP),
        (&|session| session.crop_image(other), other),
        (&move_it, other),
        (
            &|session| session.crop_image(ImageCrop::NONE),
            ImageCrop::NONE,
        ),
    ];
    for rotate in [0, 90] {
        let mut session = Session::open(page(LIES[0], rotate));
        let mut states = vec![(session.image().bbox, ImageCrop::NONE)];
        for (step, crop) in &steps {
            step(&mut session);
            states.push((session.image().bbox, *crop));
            assert!(same_crop(session.crop(), *crop));
            let shown = [session.image().bbox];
            assert_painted_in(session.save(), 0, rotate, &shown, "a step");
        }
        let assert_at = |session: &Session, at: usize| {
            assert!(close(session.image().bbox, states[at].0), "{at}");
            assert!(same_crop(session.crop(), states[at].1), "{at}");
        };
        for at in (0..steps.len()).rev() {
            session.undo();
            assert_at(&session, at);
        }
        for at in 1..=steps.len() {
            session.redo();
            assert_at(&session, at);
        }
    }
}

/// The copies show what the original does, and can be shown whole again.
#[test]
fn a_copy_takes_the_crop_and_what_is_hidden_with_it() {
    for lies in LIES {
        for save_between in [false, true] {
            let case = format!("{lies}, saved: {save_between}");
            let mut session = Session::open(page(lies, 0));
            let whole = session.image().bbox;
            session.crop_image(CROP);
            if save_between {
                session = Session::open(session.save());
            }
            let own = session.image().bbox;
            session.paste(FIRST, &picture(&session), 150.0, 130.0);
            session.assert_saved_as_shown();
            let copy = session.read().images[1].clone();
            let at = rect(150.0, 130.0 - own.height, own.width, own.height);
            assert!(close(copy.bbox, at), "{case}: {:?}", copy.bbox);
            assert!(same_crop(session.frame_of(&copy).crop(), CROP), "{case}");
            assert_painted_in(session.save(), 0, 0, &[own, copy.bbox], &case);

            let crop = ImageCrop::NONE;
            session.record(Command::CropImage { item: copy, crop });
            let copy = session.read().images[1].clone();
            assert!((copy.bbox.width - whole.width).abs() < 1e-6, "{case}");
            assert!((copy.bbox.height - whole.height).abs() < 1e-6, "{case}");
            assert!(same_crop(session.crop(), CROP), "{case}");
        }
    }
}

/// Two pages that paint one content stream.
fn sharing() -> Vec<u8> {
    let mut doc = lopdf::Document::load_mem(&page(LIES[0], 0)).unwrap();
    let first = doc.get_pages()[&1];
    let page = doc.get_dictionary(first).unwrap().clone();
    let pages = page.get(b"Parent").unwrap().as_reference().unwrap();
    let second = doc.add_object(page);
    let tree = doc.get_dictionary_mut(pages).unwrap();
    tree.set("Kids", vec![first.into(), second.into()]);
    tree.set("Count", 2);
    saved(&mut doc)
}

#[test]
fn a_crop_stays_on_its_page_when_another_shares_the_stream() {
    let mut session = Session::open(sharing());
    session.crop_image(CROP);
    let saved = Session::open(session.save());
    let images = |page| saved.read_page(PageId(page)).images[0].bbox;
    assert!(close(images(0), seen()));
    assert!(close(images(1), rect(20.0, 200.0, 100.0, 60.0)));
}

#[test]
fn a_cropped_picture_repeats_cropped() {
    let mut session = Session::open(sharing());
    session.crop_image(CROP);
    session.move_image(150.0, 50.0);
    let selection = picture(&session);
    let sources = ImportedSources::none();
    let clip: ContentClip =
        pdf_save::checkpoint::copy_selection(&session, sources, &selection).unwrap();
    let pages = [PageId(1)];
    record_repeat(
        &mut session.document,
        &session.base,
        sources,
        FIRST,
        clip,
        &pages,
    )
    .unwrap();

    let saved = Session::open(session.save());
    let copy = saved.read_page(PageId(1)).images[1].clone();
    assert!(close(copy.bbox, rect(150.0, 50.0, 50.0, 48.0)));
    assert!(same_crop(saved.frame_of(&copy).crop(), CROP));
    let whole = rect(20.0, 200.0, 100.0, 60.0);
    assert_painted_in(saved.save(), 1, 0, &[whole, copy.bbox], "repeated");
}

/// A clip another program put around the picture is the page's own.
#[test]
fn a_foreign_clip_is_left_as_it_is_around_a_crop() {
    let foreign: &[u8] = b"/Other BMC q 0 0 0.75 1 re W n /Im1 Do Q EMC";
    let mut session = Session::open(page_of(LIES[0], 0, foreign, ""));
    assert!(session.crop().is_none());
    let content = |session: &Session| {
        let doc = lopdf::Document::load_mem(&session.save()).unwrap();
        String::from_utf8(doc.get_page_content(doc.get_pages()[&1])).unwrap()
    };
    let before = content(&session);
    session.crop_image(CROP);
    assert!(content(&session).contains("/Other BMC q 0 0 0.75 1 re W n /VCrop BMC"));
    // What either of them hides is not painted.
    let painted = rect(70.0, 200.0, 25.0, 48.0);
    assert_painted_in(session.save(), 0, 0, &[painted], "foreign");
    session.crop_image(ImageCrop::NONE);
    assert_eq!(content(&session).trim(), before.trim());
}

/// A page of another file with a cropped picture on it keeps the crop, and
/// what it hides can be shown again.
#[test]
fn an_imported_page_keeps_its_crop_and_lets_it_be_changed() {
    let mut source = Session::open(page(LIES[0], 0));
    source.crop_image(CROP);
    let source = Session::open(source.save()).base;
    let base = Session::open(page(LIES[1], 0)).base;
    let mut document = pdf_save::document_from_lopdf(&base, None).unwrap();
    let imported = PageId(900);
    document.pages.push(Page::imported(
        imported,
        ImportedDocumentId(1),
        0,
        PageSize::Letter,
        Orientation::Portrait,
        Rotation::None,
    ));
    let held = [(ImportedDocumentId(1), &source)];
    let sources = || ImportedSources::new(&held);
    let read = |document: &Document| -> (ImageItem, ImageCrop) {
        let image = pdf_save::read_pending_page_content_of(document, imported, &base, sources())
            .unwrap()
            .images[0]
            .clone();
        let frames = pdf_save::image_frames_of(document, imported, &base, sources()).unwrap();
        let crop = frames[&image.id].crop();
        (image, crop)
    };
    let save = |document: &Document, base: &LopdfDocument| {
        Session::open(
            pdf_save::save_document(pdf_save::SaveInput {
                document,
                base,
                original_bytes: None,
                intent: pdf_save::SaveIntent::Default,
                signatures: pdf_save::SignatureAcknowledgement::Unacknowledged,
                imported_sources: sources(),
            })
            .unwrap(),
        )
    };

    let (item, crop) = read(&document);
    assert!(close(item.bbox, seen()) && same_crop(crop, CROP));
    let saved = save(&document, &base).read_page(PageId(1)).images[0].bbox;
    assert!(close(saved, seen()));

    let crop = ImageCrop::NONE;
    let command = Command::CropImage { item, crop };
    pdf_save::record_content_command(&mut document, &base, sources(), command).unwrap();
    let whole = rect(20.0, 200.0, 100.0, 60.0);
    assert!(close(read(&document).0.bbox, whole));
    let saved = save(&document, &base).read_page(PageId(1)).images[0].bbox;
    assert!(close(saved, whole));
}

/// Three on one name, the last two seen in the same box, of which one is
/// cropped. With the first gone each is still the one it was.
#[test]
fn a_cropped_picture_is_told_from_its_twin_after_another_is_deleted() {
    let twins = "q 100 0 0 60 20 40 cm /VCrop BMC q 0.5 0 0.5 1 re W n /Im1 Do Q EMC Q \
                 q 50 0 0 60 70 40 cm /Im1 Do Q";
    let mut session = Session::open(page_of(LIES[0], 0, b"/Im1 Do", twins));
    let crops = |session: &Session| -> Vec<bool> {
        let images = session.read().images;
        assert!(close(
            images[images.len() - 2].bbox,
            rect(70.0, 40.0, 50.0, 60.0)
        ));
        let frames = images.iter().map(|image| session.frame_of(image).crop());
        frames.map(|crop| !crop.is_none()).collect()
    };
    assert_eq!(crops(&session), [false, true, false]);
    let item = session.image();
    session.record(Command::RemoveImage { item, source: None });
    assert_eq!(crops(&session), [true, false]);
    let item = session.image();
    let to = Rect {
        y: 150.0,
        ..item.bbox
    };
    session.record(Command::MoveImage { item, to });
    let saved = Session::open(session.save());
    let moved = saved.image();
    assert!(close(moved.bbox, to));
    assert!(!saved.frame_of(&moved).crop().is_none());
}

/// Refused where it is asked for, with its reason, and nothing recorded.
#[test]
fn a_crop_that_cannot_be_is_refused_when_it_is_recorded() {
    let half = ImageCrop {
        left: 0.5,
        ..ImageCrop::NONE
    };
    for (bytes, why) in [
        (inline_picture(), CropRefusal::Inline),
        (page("100 0 0 0 20 200", 0), CropRefusal::Collapses),
    ] {
        let mut session = Session::open(bytes);
        let item = session.image();
        assert_eq!(session.frame_of(&item).refusal(), Some(why));
        let error = session
            .record_in_the_queue(Command::CropImage { item, crop: half })
            .unwrap_err();
        assert_eq!(pdf_save::crop_refusal(&error), Some(why));
        assert!(session.document.pending_edits.entries().is_empty());
    }
    let mut session = Session::open(resource_picture(b""));
    let item = session.image();
    let crop = ImageCrop { right: 0.5, ..half };
    let error = session
        .record_in_the_queue(Command::CropImage { item, crop })
        .unwrap_err();
    assert_eq!(
        pdf_save::crop_refusal(&error),
        Some(CropRefusal::OutOfRange)
    );
    assert!(session.document.pending_edits.entries().is_empty());
}

/// An inline picture given another source is an object of the file once
/// written, and is cropped as one.
#[test]
fn an_inline_picture_crops_once_it_is_replaced() {
    let mut session = Session::open(inline_picture());
    replace_it(&mut session);
    assert_eq!(session.frame_of(&session.image()).refusal(), None);
    session.crop_image(CROP);
    assert!(close(session.image().bbox, seen()));
    assert_painted_in(session.save(), 0, 0, &[seen()], "replaced");
}

/// A picture put on the page since the last save.
#[test]
fn a_new_picture_crops_before_it_is_saved() {
    let mut session = Session::open(page(LIES[0], 0));
    let item = ImageItem {
        bbox: rect(150.0, 60.0, 100.0, 60.0),
        source: ImageSource::Resource("New".to_string()),
        ..session.image()
    };
    let source = Some(PNG.to_vec());
    session
        .try_record(Command::InsertImage { item, source })
        .unwrap();
    let item = session.read().images[1].clone();
    session.record(Command::CropImage { item, crop: CROP });
    let item = session.read().images[1].clone();
    assert!(close(item.bbox, rect(200.0, 60.0, 50.0, 48.0)));
    assert!(same_crop(session.frame_of(&item).crop(), CROP));
}

/// A picture seen through a matrix its page is under is measured by it.
#[test]
fn a_crop_among_others_turned_together_goes_with_them() {
    let mut session = Session::open(page(LIES[0], 0));
    session.crop_image(CROP);
    let content = session.read();
    let selection = Selection {
        images: content.images,
        paths: content.paths,
        ..Selection::default()
    };
    session.mirror(&selection, MirrorAxis::X);
    let mirrored = session.image().bbox;
    // About the middle of the two together: 5 to 120.
    assert!(close(mirrored, rect(5.0, 200.0, 50.0, 48.0)));
    assert!(same_crop(session.crop(), CROP));
}

/// Moved as one with a shape, before the crop and again after it: the second
/// move does not go into the first, which the crop comes after.
#[test]
fn a_cropped_picture_moves_with_a_selection_it_moved_with_before() {
    let mut session = Session::open(page(LIES[0], 0));
    let up = |session: &Session| {
        let content = session.read();
        let to = |bbox: Rect| Rect {
            y: bbox.y + 10.0,
            ..bbox
        };
        let images = (content.images.into_iter()).map(|item| Command::MoveImage {
            to: to(item.bbox),
            item,
        });
        let paths = (content.paths.into_iter()).map(|item| Command::MovePath {
            to: to(item.bbox),
            item,
        });
        Command::Batch(images.chain(paths).collect())
    };
    session.record(up(&session));
    session.crop_image(CROP);
    session.record(up(&session));
    assert!(same_crop(session.crop(), CROP));
    let moved = session.image().bbox;
    assert!(close(moved, rect(70.0, 220.0, 50.0, 48.0)));
    assert_painted_in(session.save(), 0, 0, &[moved], "moved together");
}

/// A shape and three pictures: one alone, and two in one box, painted by
/// `below` and by `above`.
fn with_twins(below: &str, above: &str) -> Session {
    let content = format!("Q 1 g 5 5 8 8 re f q 100 0 0 60 20 200 cm /Im1 Do Q {below} {above} q");
    Session::open(page_of(LIES[0], 0, content.as_bytes(), ""))
}

const PLAIN: &str = "q 50 0 0 60 70 40 cm /Im1 Do Q";
const CROPPED: &str = "q 100 0 0 60 20 40 cm /VCrop BMC q 0.5 0 0.5 1 re W n /Im1 Do Q EMC Q";
const MIRRORED: &str = "q -50 0 0 60 120 40 cm /Im1 Do Q";

/// What of a queue changes nothing about which of two pictures alike is which.
fn unrelated(session: &mut Session, what: &str) {
    match what {
        "restack" => {
            let paths = session.read().paths;
            session
                .record_in_the_queue(Command::RestackContent {
                    runs: Vec::new(),
                    images: Vec::new(),
                    paths,
                    to: Restack::ToFront,
                })
                .unwrap();
        }
        "delete" => {
            let item = session.image();
            let removal = Command::RemoveImage { item, source: None };
            session.record_in_the_queue(removal).unwrap();
        }
        "watermark" => {
            let stamp = Watermark {
                layer: WatermarkLayer::UnderContent,
                mark: WatermarkMark::Image {
                    bytes: PNG.to_vec(),
                    scale: 0.1,
                },
                ..Watermark::diagonal(vec![FIRST], "")
            };
            session
                .record_in_the_queue(Command::AddWatermark(stamp))
                .unwrap();
        }
        other => panic!("{other}"),
    }
}

/// The pictures in the box the twins are in, as the page shows them.
fn twins(session: &Session) -> Vec<ImageItem> {
    let mut images = session.read().images;
    images.retain(|image| close(image.bbox, rect(70.0, 40.0, 50.0, 60.0)));
    images
}

fn moved_up(item: ImageItem) -> Command {
    let to = Rect {
        y: 120.0,
        ..item.bbox
    };
    Command::MoveImage { item, to }
}

/// What is queued puts no picture before another: a doubled one is edited in
/// the queue, and a menu offers for it what it offered before.
#[test]
fn a_doubled_picture_is_edited_after_a_restack_that_leaves_the_pictures_in_order() {
    for twin in [PLAIN, CROPPED, MIRRORED] {
        for nth in [0, 1] {
            let case = format!("{twin}, {nth}");
            let mut session = with_twins(twin, twin);
            unrelated(&mut session, "restack");
            let item = twins(&session)[nth].clone();
            let selection = Selection {
                images: vec![item.clone()],
                ..Selection::default()
            };
            let sources = ImportedSources::none();
            let (document, base) = (&session.document, &session.base);
            let offer = pdf_save::selection_offer_of(document, base, sources, &selection);
            assert_eq!(offer.transform, Some(Ok(())), "{case}");
            assert!(offer.restack.is_some(), "{case}");
            session.record_in_the_queue(moved_up(item)).expect(&case);
            // The lone one, and the twins in the order they were painted in.
            let saved = Session::open(session.save()).read().images;
            let up: Vec<bool> = saved.iter().map(|image| image.bbox.y == 120.0).collect();
            assert_eq!(up, [false, nth == 0, nth == 1], "{case}");
        }
    }
}

/// A picture as a saved file paints it: what tells it from one of the same
/// name in the same box.
#[derive(Clone, Debug, PartialEq)]
struct Painted {
    samples: Vec<u8>,
    state: Option<String>,
    /// How many shapes are painted before it.
    over: usize,
    y: f64,
}

/// Every picture of the first page, forms included, in paint order.
fn painted(bytes: &[u8]) -> Vec<Painted> {
    let doc = lopdf::Document::load_mem(bytes).unwrap();
    let page = doc.get_pages()[&1];
    let dict = doc.get_dictionary(page).unwrap();
    let resources = doc.dereference(dict.get(b"Resources").unwrap()).unwrap().1;
    let mut found = Vec::new();
    let start = ([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], None);
    let content = doc.get_page_content(page);
    let resources = resources.as_dict().unwrap();
    paint(&doc, &content, resources, start, &mut (0, &mut found));
    found
}

type State = ([f64; 6], Option<String>);

fn paint(
    doc: &lopdf::Document,
    content: &[u8],
    resources: &lopdf::Dictionary,
    mut now: State,
    found: &mut (usize, &mut Vec<Painted>),
) {
    let mut outer = Vec::new();
    for operation in lopdf::content::Content::decode(content).unwrap().operations {
        let name = || operation.operands[0].as_name().unwrap();
        match operation.operator.as_str() {
            "q" => outer.push(now.clone()),
            "Q" => now = outer.pop().unwrap_or(now),
            "gs" => now.1 = Some(String::from_utf8(name().to_vec()).unwrap()),
            "re" => found.0 += usize::from(outer.is_empty()),
            "cm" => {
                let m = |at: usize| f64::from(operation.operands[at].as_float().unwrap());
                let [a, b, c, d, e, f] = now.0;
                let by = |x: f64, y: f64| (x * a + y * c, x * b + y * d);
                let ((a1, b1), (c1, d1), (e1, f1)) =
                    (by(m(0), m(1)), by(m(2), m(3)), by(m(4), m(5)));
                now.0 = [a1, b1, c1, d1, e1 + e, f1 + f];
            }
            "Do" => {
                let named = |of: &lopdf::Dictionary| {
                    let objects = doc.dereference(of.get(b"XObject").unwrap()).unwrap().1;
                    let object = objects.as_dict().unwrap().get(name()).unwrap();
                    doc.dereference(object)
                        .unwrap()
                        .1
                        .as_stream()
                        .unwrap()
                        .clone()
                };
                let object = named(resources);
                let samples = || {
                    let plain = object.decompressed_content();
                    plain.unwrap_or_else(|_| object.content.clone())
                };
                if object.dict.get(b"Subtype").unwrap().as_name().unwrap() == b"Form" {
                    let own = doc.dereference(object.dict.get(b"Resources").unwrap());
                    let own = own.unwrap().1.as_dict().unwrap().clone();
                    paint(doc, &samples(), &own, now.clone(), found);
                } else {
                    let (over, y) = (found.0, now.0[5].round());
                    let (samples, state) = (samples(), now.1.clone());
                    found.1.push(Painted {
                        samples,
                        state,
                        over,
                        y,
                    });
                }
            }
            _ => {}
        }
    }
}

/// [`with_twins`], where the two are told by how they are painted: one is
/// half there, each is in a form that means another picture by the name, or
/// there is a shape between them.
fn told_by(what: &str) -> Session {
    let content = |below: &str, above: &str| {
        format!("Q 5 5 8 8 re f q 100 0 0 60 20 200 cm /Im1 Do Q {below} {above} q")
    };
    let content = match what {
        "opacity" => content("q /Half gs 50 0 0 60 70 40 cm /Im1 Do Q", PLAIN),
        "scope" => content("/FormA Do", "/FormB Do"),
        "stacking" => content(PLAIN, &format!("60 50 90 20 re f {PLAIN}")),
        other => panic!("{other}"),
    };
    let bytes = page_of(LIES[0], 0, content.as_bytes(), "");
    let mut doc = lopdf::Document::load_mem(&bytes).unwrap();
    let page = doc.get_pages()[&1];
    let half = dictionary! { "Half" => lopdf::dictionary! { "ca" => 0.5 } };
    let mut form = |gray: u8| {
        let picture = dictionary! {
            "Type" => "XObject", "Subtype" => "Image", "Width" => 1, "Height" => 1,
            "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8,
        };
        let picture = doc.add_object(lopdf::Stream::new(picture, vec![gray]));
        let form = dictionary! {
            "Type" => "XObject", "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), 300.into(), 300.into()],
            "Resources" => dictionary! {
                "XObject" => dictionary! { "Im1" => picture },
            },
        };
        doc.add_object(lopdf::Stream::new(form, PLAIN.as_bytes().to_vec()))
    };
    let (dark, light) = (form(20), form(120));
    doc.add_xobject(page, "FormA", dark).unwrap();
    doc.add_xobject(page, "FormB", light).unwrap();
    let resources = doc.get_or_create_resources(page).unwrap();
    resources.as_dict_mut().unwrap().set("ExtGState", half);
    Session::open(saved(&mut doc))
}

/// Same name, same matrix, same crop, and not the same picture: it is the one
/// named that is moved, or none and the reader is told to save first.
#[test]
fn of_two_pictures_told_only_by_how_they_are_painted_the_one_named_is_edited() {
    for told in ["opacity", "scope", "stacking"] {
        for what in ["delete", "watermark", "restack", "lift", "raise"] {
            // What is in a form is not restacked.
            if (told, what) == ("scope", "lift") {
                continue;
            }
            for nth in [0, 1] {
                for in_the_queue in [true, false] {
                    let case = format!("{told}, {what}, {nth}, {in_the_queue}");
                    let mut session = told_by(told);
                    let before = painted(&session.save());
                    let [_, below, above] = &before[..] else {
                        panic!("{case}: {before:?}")
                    };
                    assert_ne!(below, above, "{case}");
                    let named = [below, above][nth].clone();
                    match what {
                        // One of the two, or the one painted before them.
                        "lift" => to_front(&mut session, |all| all[1].clone()),
                        "raise" => to_front(&mut session, |all| all[0].clone()),
                        other => unrelated(&mut session, other),
                    }
                    let queued = painted(&session.save());
                    let command = moved_up(twins(&session)[nth].clone());
                    let is_recorded = if in_the_queue {
                        session.record_in_the_queue(command).is_ok()
                    } else {
                        session.try_record(command).is_ok()
                    };
                    // The shapes' restack leaves the pictures in order; the
                    // other two are told once the queue is written; of a
                    // picture restacked there is no telling.
                    let is_told = match what {
                        "restack" => true,
                        "delete" | "watermark" => !in_the_queue,
                        _ => false,
                    };
                    assert_eq!(is_recorded, is_told, "{case}");
                    let after = painted(&session.save());
                    if !is_told {
                        assert_eq!(after, queued, "{case}");
                        continue;
                    }
                    let mut moved = after.iter().filter(|one| one.y == 120.0);
                    let now = moved.next().expect(&case);
                    assert!(moved.next().is_none(), "{case}");
                    // Both shapes but the one between are painted later then.
                    let over = if what == "restack" {
                        now.over
                    } else {
                        named.over
                    };
                    let expected = Painted {
                        y: 120.0,
                        over,
                        ..named
                    };
                    assert_eq!(*now, expected, "{case}");
                    if what == "restack" {
                        let at = after.iter().position(|one| one.y == 120.0);
                        assert_eq!(at, Some(nth + 1), "{case}");
                    }
                }
            }
        }
    }
}

fn to_front(session: &mut Session, which: impl Fn(&[ImageItem]) -> ImageItem) {
    let restack = Command::RestackContent {
        runs: Vec::new(),
        images: vec![which(&session.read().images)],
        paths: Vec::new(),
        to: Restack::ToFront,
    };
    session.record_in_the_queue(restack).unwrap();
}

/// A picture put over all the others numbers none of those before it anew,
/// and one put under them none of those after it.
#[test]
fn a_restack_of_a_picture_away_from_two_alike_leaves_them_told() {
    for (to, nth_of_page, twin) in [(Restack::ToFront, 2, 0), (Restack::ToBack, 0, 1)] {
        let mut session = if twin == 0 {
            // The two first, and the lone one over them.
            let content =
                format!("Q {PLAIN} {PLAIN} q 100 0 0 60 20 200 cm /Im1 Do Q 5 5 8 8 re f q");
            Session::open(page_of(LIES[0], 0, content.as_bytes(), ""))
        } else {
            let content =
                format!("Q 5 5 8 8 re f q 100 0 0 60 20 200 cm /Im1 Do Q {PLAIN} {PLAIN} q");
            Session::open(page_of(LIES[0], 0, content.as_bytes(), ""))
        };
        let restack = Command::RestackContent {
            runs: Vec::new(),
            images: vec![session.read().images[nth_of_page].clone()],
            paths: Vec::new(),
            to,
        };
        session.record_in_the_queue(restack).unwrap();
        for nth in [0, 1] {
            let item = twins(&session)[0].clone();
            let recorded = session.record_in_the_queue(moved_up(item));
            recorded.unwrap_or_else(|error| panic!("{to:?}, {nth}: {error}"));
        }
        let saved = painted(&session.save());
        let up = saved.iter().filter(|one| one.y == 120.0).count();
        assert_eq!(up, 2, "{to:?}");
    }
}

/// Of two that differ it is the one named that is edited, or none.
#[test]
fn of_two_pictures_in_one_box_that_differ_the_one_named_is_edited() {
    for what in ["restack", "delete", "watermark"] {
        for (below, above) in [(PLAIN, CROPPED), (CROPPED, PLAIN), (PLAIN, MIRRORED)] {
            for nth in [0, 1] {
                for in_the_queue in [true, false] {
                    let case = format!("{what}, {below}, {above}, {nth}, {in_the_queue}");
                    let mut session = with_twins(below, above);
                    unrelated(&mut session, what);
                    let item = twins(&session)[nth].clone();
                    let was = session.frame_of(&item);
                    let command = moved_up(item);
                    let recorded = if in_the_queue {
                        let recorded = session.record_in_the_queue(command);
                        recorded.map_err(|error| error.to_string())
                    } else {
                        session.try_record(command)
                    };
                    // A shape put elsewhere numbers no picture anew.
                    if what == "restack" || !in_the_queue {
                        recorded.clone().expect(&case);
                    }
                    if recorded.is_err() {
                        continue;
                    }
                    let saved = Session::open(session.save());
                    let images = saved.read().images;
                    let mut moved = images.iter().filter(|image| image.bbox.y == 120.0);
                    let now = saved.frame_of(moved.next().expect(&case));
                    assert!(same_crop(now.crop(), was.crop()), "{case}");
                    // Which side that is on the picture tells a mirrored one.
                    let left = |frame: ImageFrame| frame.hiding(SeenSide::Left, 0.0, 10.0);
                    assert!(same_crop(left(now), left(was)), "{case}");
                }
            }
        }
    }
}

/// Less than is written of a crop is none.
#[test]
fn a_crop_too_small_to_be_written_is_none() {
    let mut session = Session::open(resource_picture(b""));
    let speck = ImageCrop {
        left: 1e-13,
        ..ImageCrop::NONE
    };
    session.crop_image(speck);
    assert!(session.crop().is_none(), "as shown");
    let saved = lopdf::Document::load_mem(&session.save()).unwrap();
    let content = saved.get_page_content(saved.get_pages()[&1]);
    assert!(!String::from_utf8(content).unwrap().contains("VCrop"));
}

/// Around a picture written in the page the tag and its operators are
/// somebody else's, and are still once the picture is an object of the file.
#[test]
fn an_inline_picture_replaced_inside_a_clip_like_ours_is_not_cropped_by_it() {
    let inline = b"/VCrop BMC q 0.5 0 0.5 1 re W n BI /W 1 /H 1 /CS /G /BPC 8 ID \x80 EI Q EMC";
    let mut session = Session::open(page_with(inline, b""));
    let whole = rect(20.0, 200.0, 100.0, 60.0);
    replace_it(&mut session);
    assert!(close(session.image().bbox, whole));
    assert!(session.crop().is_none());
    let mut session = Session::open(session.save());
    assert!(close(session.image().bbox, whole));
    assert!(session.crop().is_none());
    session.crop_image(CROP);
    assert_painted_in(session.save(), 0, 0, &[seen()], "in a foreign clip");
}

/// A page put in since the last save, which no checkpoint can write.
#[test]
fn a_picture_pasted_on_a_new_blank_page_is_cropped_there() {
    let mut session = Session::open(resource_picture(b""));
    let selection = picture(&session);
    let command = Command::insert_blank_page(
        &mut session.document,
        1,
        PageSize::Letter,
        Orientation::Portrait,
    )
    .unwrap();
    let Command::InsertPage { page, .. } = &command else {
        panic!("an insertion")
    };
    let blank = page.id;
    let mut log = std::mem::take(&mut session.document.pending_edits);
    assert!(log.apply(&mut session.document, command));
    session.document.pending_edits = log;
    session.paste(blank, &selection, 100.0, 300.0);

    let shown = |session: &Session| session.read_page(blank).images[0].clone();
    let item = shown(&session);
    let crop = Command::CropImage { item, crop: CROP };
    session.record_in_the_queue(crop).expect("takes it");
    let expected = rect(150.0, 240.0, 50.0, 48.0);
    let item = shown(&session);
    assert!(close(item.bbox, expected), "{:?}", item.bbox);
    assert!(same_crop(session.frame_of(&item).crop(), CROP));
    let saved = Session::open(session.save());
    let written = saved.read_page(PageId(1)).images[0].clone();
    assert!(close(written.bbox, expected));
    assert!(same_crop(saved.frame_of(&written).crop(), CROP));
}

/// One stream a page lists twice paints two pictures, each cropped alone.
#[test]
fn a_crop_is_of_one_picture_of_a_stream_listed_twice() {
    let mut doc = lopdf::Document::load_mem(&page(LIES[0], 0)).unwrap();
    let first = doc.get_pages()[&1];
    let stream = doc.get_dictionary(first).unwrap().get(b"Contents").unwrap();
    let stream = stream.clone();
    let down = lopdf::Stream::new(dictionary! {}, b" 1 0 0 1 100 -120 cm ".to_vec());
    let down = doc.add_object(down);
    let contents = vec![stream.clone(), down.into(), stream];
    doc.get_dictionary_mut(first)
        .unwrap()
        .set("Contents", contents);
    for nth in [0, 1] {
        let mut session = Session::open(saved(&mut doc));
        let before = session.read().images;
        assert_eq!(before.len(), 2);
        let (item, crop) = (before[nth].clone(), CROP);
        session.record(Command::CropImage { item, crop });
        let after = Session::open(session.save()).read().images;
        assert!(close(after[1 - nth].bbox, before[1 - nth].bbox));
        assert!((after[nth].bbox.width - 50.0).abs() < 1e-6);
    }
}

/// A protected file is written back under its own passwords.
#[test]
fn a_protected_file_takes_a_crop_and_gives_it_back() {
    // Made up as the test runs: one written here is a secret to a scanner.
    let made_up = [1, 2].map(|nth| (std::process::id() + nth).to_string());
    let passwords = (made_up[0].as_str(), made_up[1].as_str());
    let mut session = Session::open(resource_picture(b"")).protected(passwords);
    let item = session.image();
    let crop = Command::CropImage { item, crop: CROP };
    session.record_in_the_queue(crop).expect("takes it");
    session
        .record_in_the_queue(moved_up(session.image()))
        .expect("and a move");

    let mut session = Session::unlocked(session.save(), passwords);
    assert!(close(session.image().bbox, rect(70.0, 120.0, 50.0, 48.0)));
    assert!(same_crop(session.crop(), CROP));
    let (item, crop) = (session.image(), ImageCrop::NONE);
    let reset = Command::CropImage { item, crop };
    session.record_in_the_queue(reset).expect("resets");
    let session = Session::unlocked(session.save(), passwords);
    assert!(close(session.image().bbox, rect(20.0, 120.0, 100.0, 60.0)));
}

/// Deleted in one step with a picture painted before it, the twin named goes.
/// The step names the last painted first; one that does not numbers the twin
/// anew before its turn, and is refused.
#[test]
fn a_twin_deleted_with_a_picture_before_it_is_the_one_named() {
    for nth in [0, 1] {
        let mut session = told_by("scope");
        let before = painted(&session.save());
        let (alone, twin) = (session.image(), twins(&session)[nth].clone());
        let selection = Selection {
            images: vec![alone, twin],
            ..Selection::default()
        };
        let Some(Command::Batch(mut children)) = pdf_edit::remove_selection(&selection) else {
            panic!("a deletion of two")
        };
        children.reverse();
        let ascending = Command::Batch(children.clone());
        assert!(session.record_in_the_queue(ascending).is_err(), "{nth}");
        children.reverse();
        let deletion = Command::Batch(children);
        session.record_in_the_queue(deletion).expect("takes it");
        assert_eq!(painted(&session.save()), [before[2 - nth].clone()], "{nth}");
    }
}

use super::*;
use crate::model::{pdfs, ImageEdit, PageEdit, PreparedSources, SelectionEdit};
use lopdf::dictionary;
use pdf_document::{Affine, Orientation, Rect};
use pdf_manip::OpenCredentials;

/// A line, a picture 100 by 50 at (300, 100), a triangle whose right angle is
/// at the lower left of (100, 300), and two squares apart.
const MIXED: &[u8] = b"BT /F1 24 Tf 80 700 Td (Line) Tj ET \
    q 100 0 0 50 300 100 cm /Im1 Do Q \
    100 300 m 160 300 l 100 340 l h f \
    400 500 50 50 re f 500 600 50 50 re f";
const TRIANGLE: usize = 0;
const SQUARE: usize = 1;
const OTHER: usize = 2;

fn open(bytes: &[u8]) -> DocumentModel {
    DocumentModel::open(bytes, &OpenCredentials::NoPassword).expect("opens")
}

fn mixed() -> DocumentModel {
    open(&pdfs::content_document_with(MIXED))
}

/// [`mixed`] on a page the reader sees turned clockwise.
fn turned(rotation: i64) -> DocumentModel {
    let mut document = lopdf::Document::load_mem(&pdfs::content_document_with(MIXED)).unwrap();
    let page = document.get_pages()[&1];
    let page = document.get_dictionary_mut(page).unwrap();
    page.set("Rotate", rotation);
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).unwrap();
    open(&bytes)
}

fn picture(model: &DocumentModel) -> ContentMembers {
    ContentMembers {
        images: vec![model.read_page_content(0).expect("reads").images[0].id],
        ..ContentMembers::default()
    }
}

/// The shapes at these places in the page's list.
fn shapes(model: &DocumentModel, places: &[usize]) -> ContentMembers {
    let paths = model.read_page_content(0).expect("reads").paths;
    ContentMembers {
        paths: places.iter().map(|place| paths[*place].id).collect(),
        ..ContentMembers::default()
    }
}

/// The boxes of `members` in the read they are named in, images first.
fn boxes(model: &DocumentModel, members: &ContentMembers) -> Vec<Rect> {
    let read = model.read_page_content(0).expect("reads");
    let image = |id: &u64| read.images.iter().find(|image| image.id == *id);
    let path = |id: &u64| read.paths.iter().find(|path| path.id == *id);
    let images = (members.images.iter()).map(|id| image(id).expect("an image").bbox);
    let paths = (members.paths.iter()).map(|id| path(id).expect("a shape").bbox);
    images.chain(paths).collect()
}

fn near(a: Rect, b: [f64; 4]) -> bool {
    let pairs = [(a.x, b[0]), (a.y, b[1]), (a.width, b[2]), (a.height, b[3])];
    pairs.iter().all(|(a, b)| (a - b).abs() < 1e-3)
}

fn assert_near(a: Rect, b: [f64; 4]) {
    assert!(near(a, b), "{a:?} is not at {b:?}");
}

/// What `model`'s saved page paints: each picture's matrix, and the corners
/// of its shapes.
fn painted(model: &DocumentModel) -> (Vec<Affine>, Vec<(i64, i64)>) {
    let saved = lopdf::Document::load_mem(&model.save_to_bytes(false).expect("saves")).unwrap();
    let content = saved.get_page_content(saved.get_pages()[&1]);
    let content = lopdf::content::Content::decode(&content).unwrap();
    let mut now = Affine::rotation(0.0, (0.0, 0.0));
    let (mut kept, mut images, mut corners) = (Vec::new(), Vec::new(), Vec::new());
    for operation in content.operations {
        let number = |index: usize| f64::from(operation.operands[index].as_float().unwrap());
        let through =
            |at: Affine, x: f64, y: f64| (at.a * x + at.c * y + at.e, at.b * x + at.d * y + at.f);
        match operation.operator.as_str() {
            "q" => kept.push(now),
            "Q" => now = kept.pop().unwrap(),
            "cm" => {
                let origin = through(now, number(4), number(5));
                let side = |x: f64, y: f64| (now.a * x + now.c * y, now.b * x + now.d * y);
                let (across, up) = (side(number(0), number(1)), side(number(2), number(3)));
                now = Affine {
                    a: across.0,
                    b: across.1,
                    c: up.0,
                    d: up.1,
                    e: origin.0,
                    f: origin.1,
                };
            }
            "Do" => images.push(now),
            "m" | "l" => {
                let (x, y) = through(now, number(0), number(1));
                corners.push((x.round() as i64, y.round() as i64));
            }
            _ => {}
        }
    }
    (images, corners)
}

fn matrix(model: &DocumentModel) -> [f64; 6] {
    let Affine { a, b, c, d, e, f } = painted(model).0[0];
    [a, b, c, d, e, f].map(|number| (number * 100.0).round() / 100.0 + 0.0)
}

fn steps(model: &mut DocumentModel) -> usize {
    let mut undone = 0;
    while model.undo() {
        undone += 1;
    }
    (0..undone).for_each(|_| assert!(model.redo()));
    undone
}

fn turn(model: &mut DocumentModel, members: &ContentMembers, by: f64) -> ContentMembers {
    let turned = model.transform_content(0, members, Transform::Turn(by));
    turned.unwrap_or_else(|error| panic!("turns by {by}: {error:?}"))
}

fn mirror(model: &mut DocumentModel, members: &ContentMembers, way: Mirror) -> ContentMembers {
    let mirrored = model.transform_content(0, members, Transform::Mirror(way));
    mirrored.unwrap_or_else(|error| panic!("mirrors {way:?}: {error:?}"))
}

/// The angle the reader is shown, to two decimals.
fn angle(model: &DocumentModel, members: &ContentMembers) -> Option<f64> {
    let offer = model.transform_offer(0, members).expect("reads");
    offer
        .angle
        .map(|angle| (angle * 100.0).round() / 100.0 + 0.0)
}

#[test]
fn a_picture_is_mirrored_in_place_as_one_step() {
    for (way, painted) in [
        (Mirror::Horizontal, [-100.0, 0.0, 0.0, 50.0, 400.0, 100.0]),
        (Mirror::Vertical, [100.0, 0.0, 0.0, -50.0, 300.0, 150.0]),
    ] {
        let mut model = mixed();
        let image = picture(&model);
        let now = mirror(&mut model, &image, way);
        assert_near(boxes(&model, &now)[0], [300.0, 100.0, 100.0, 50.0]);
        assert_eq!(matrix(&model), painted, "{way:?}");
        assert!(model.preview_stale());
        assert_eq!(steps(&mut model), 1);
        assert!(model.undo());
        assert_eq!(matrix(&model), [100.0, 0.0, 0.0, 50.0, 300.0, 100.0]);
    }
}

#[test]
fn a_shape_is_mirrored_and_turned_about_its_middle() {
    for (change, corners) in [
        (
            Transform::Mirror(Mirror::Horizontal),
            [(160, 300), (100, 300), (160, 340)],
        ),
        (
            Transform::Mirror(Mirror::Vertical),
            [(100, 340), (160, 340), (100, 300)],
        ),
        // Clockwise as seen: its lower left corner goes to the upper left.
        (Transform::Turn(90.0), [(110, 350), (110, 290), (150, 350)]),
        (Transform::Turn(-90.0), [(150, 290), (150, 350), (110, 290)]),
    ] {
        let mut model = mixed();
        let triangle = shapes(&model, &[TRIANGLE]);
        model
            .transform_content(0, &triangle, change)
            .expect("changes");
        assert_eq!(painted(&model).1, corners, "{change:?}");
        assert_eq!(steps(&mut model), 1);
    }
}

/// "Horizontal" is the reader's: on a page turned a quarter it is the file's
/// other axis. Clockwise is clockwise on any page.
#[test]
fn a_turned_page_is_changed_as_the_reader_sees_it() {
    for rotation in [90, 180, 270] {
        let quarter = rotation != 180;
        for (way, swaps_x) in [(Mirror::Horizontal, !quarter), (Mirror::Vertical, quarter)] {
            let mut model = turned(rotation);
            let image = picture(&model);
            mirror(&mut model, &image, way);
            let [a, _, _, d, ..] = matrix(&model);
            assert_eq!((a < 0.0, d < 0.0), (swaps_x, !swaps_x), "{rotation}");
        }
        let mut model = turned(rotation);
        let image = picture(&model);
        let seen = if rotation == 270 {
            -90.0
        } else {
            rotation as f64
        };
        assert_eq!(angle(&model, &image), Some(seen));
        let image = turn(&mut model, &image, 30.0);
        let now = if rotation == 180 { -150.0 } else { seen + 30.0 };
        assert_eq!(angle(&model, &image), Some(now));
        assert!(matrix(&model)[1] < 0.0, "clockwise on screen");
    }
}

#[test]
fn a_picture_has_an_angle_and_leans_until_it_is_upright_again() {
    let mut model = mixed();
    let mut image = picture(&model);
    let mut lies = |by: f64, reads: f64, oblique: bool| {
        image = turn(&mut model, &image, by);
        let offer = model.transform_offer(0, &image).unwrap();
        assert_eq!((offer.refusal, offer.oblique), (None, oblique), "{reads}");
        assert_eq!(angle(&model, &image), Some(reads));
        // The saved file reads the same.
        let saved = open(&model.save_to_bytes(false).unwrap());
        assert_eq!(angle(&saved, &picture(&saved)), Some(reads));
    };
    lies(30.0, 30.0, true);
    lies(-42.5, -12.5, true);
    lies(102.5, 90.0, false);
    lies(90.0, 180.0, false);
    lies(-180.0, 0.0, false);
    assert_eq!(steps(&mut model), 5, "no turn is folded into another");
    assert_eq!(matrix(&model), [100.0, 0.0, 0.0, 50.0, 300.0, 100.0]);
}

#[test]
fn a_picture_that_came_leaning_in_the_file_says_so() {
    let model = open(&pdfs::content_document_with(
        b"q 80 60 -30 40 330 100 cm /Im1 Do Q",
    ));
    let offer = model.transform_offer(0, &picture(&model)).unwrap();
    assert!(offer.oblique);
    assert!((offer.angle.unwrap() + 36.87).abs() < 0.01);
}

/// A shape is only its points, and several items have as many angles as
/// there are of them.
#[test]
fn only_one_picture_alone_has_an_angle() {
    let mut model = mixed();
    let square = shapes(&model, &[SQUARE]);
    let square = turn(&mut model, &square, 30.0);
    let offer = model.transform_offer(0, &square).unwrap();
    assert_eq!(offer, TransformOffer::default());
    let mut both = square;
    both.images = picture(&model).images;
    assert_eq!(angle(&model, &both), None);
}

/// Two alike change places, and each is still the item it was.
#[test]
fn several_items_change_about_the_middle_of_them_all_in_one_step() {
    let mut model = mixed();
    let squares = shapes(&model, &[SQUARE, OTHER]);
    let now = mirror(&mut model, &squares, Mirror::Horizontal);
    let [first, second] = boxes(&model, &now)[..] else {
        panic!("two")
    };
    assert_near(first, [500.0, 500.0, 50.0, 50.0]);
    assert_near(second, [400.0, 600.0, 50.0, 50.0]);
    let now = turn(&mut model, &now, 90.0);
    let [first, second] = boxes(&model, &now)[..] else {
        panic!("two")
    };
    assert_near(first, [400.0, 500.0, 50.0, 50.0]);
    assert_near(second, [500.0, 600.0, 50.0, 50.0]);
    assert_eq!(steps(&mut model), 2);
}

#[test]
fn text_is_refused_alone_and_among_others_and_records_nothing() {
    let mut model = mixed();
    let run = model.read_page_content(0).unwrap().runs[0].id;
    for mut members in [ContentMembers::default(), picture(&model)] {
        members.runs = vec![run];
        let offer = model.transform_offer(0, &members).unwrap();
        assert_eq!(offer.refusal, Some(TransformBlock::Text));
        for change in [
            Transform::Mirror(Mirror::Vertical),
            Transform::Turn(90.0),
            Transform::Turn(5.0),
        ] {
            let refused = model.transform_content(0, &members, change).unwrap_err();
            assert_eq!(refused.kind.name(), "TransformText");
        }
    }
    assert!(!model.can_undo());
}

/// A form the page draws twice has one stream for both.
fn stamped() -> DocumentModel {
    let page =
        pdfs::content_document_with(b"/Stamp Do q 1 0 0 1 200 0 cm /Stamp Do Q 100 500 30 30 re f");
    let mut document = lopdf::Document::load_mem(&page).unwrap();
    let form = document.add_object(lopdf::Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), 600.into(), 800.into()],
        },
        b"1 0 0 rg 100 300 50 50 re f".to_vec(),
    ));
    let page = document.get_pages()[&1];
    let page = document.get_dictionary_mut(page).unwrap();
    let resources = dictionary! { "XObject" => dictionary! { "Stamp" => form } };
    page.set("Resources", resources);
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).unwrap();
    open(&bytes)
}

#[test]
fn what_the_page_draws_twice_says_so() {
    let mut model = stamped();
    let read = model.read_page_content(0).unwrap().paths;
    let place = |own: bool| {
        let at = |path: &crate::model::ContentPathView| (path.bbox.width - 30.0).abs() < 1e-6;
        read.iter().position(|path| at(path) == own).unwrap()
    };
    let stamp = shapes(&model, &[place(false)]);
    let refusal = Some(TransformBlock::Page(TransformRefusal::DrawnAgain));
    assert_eq!(model.transform_offer(0, &stamp).unwrap().refusal, refusal);
    let refused = model.transform_content(0, &stamp, Transform::Turn(90.0));
    assert_eq!(refused.unwrap_err().kind.name(), "TransformDrawnAgain");
    let own = shapes(&model, &[place(true)]);
    assert_eq!(model.transform_offer(0, &own).unwrap().refusal, None);
    turn(&mut model, &own, 90.0);
}

#[test]
fn a_turn_by_none_or_by_whole_ones_records_nothing_and_no_number_is_refused() {
    let mut model = mixed();
    let image = picture(&model);
    for by in [0.0, -0.0, 360.0, -720.0] {
        assert_eq!(turn(&mut model, &image, by), image);
    }
    for by in [f64::NAN, f64::INFINITY] {
        let refused = model.transform_content(0, &image, Transform::Turn(by));
        assert_eq!(
            refused.unwrap_err().kind,
            ErrorKind::UnsupportedOperation,
            "{by}"
        );
    }
    assert!(!model.can_undo());
}

/// Moved before and after: every answer names the picture in the read it
/// left, and it stays as turned.
#[test]
fn a_picture_is_followed_through_the_edits_around_it() {
    let mut model = mixed();
    let shift = |model: &mut DocumentModel| {
        let image = picture(model).images[0];
        let edit = ImageEdit::Move {
            page: 0,
            image,
            dx: 10.0,
            dy: 0.0,
        };
        model.apply_image_edit(edit).expect("moves");
        picture(model)
    };
    let image = shift(&mut model);
    let image = turn(&mut model, &image, 90.0);
    assert_near(boxes(&model, &image)[0], [335.0, 75.0, 50.0, 100.0]);
    let image = shift(&mut model);
    assert_near(boxes(&model, &image)[0], [345.0, 75.0, 50.0, 100.0]);
    let image = mirror(&mut model, &image, Mirror::Vertical);
    assert_near(boxes(&model, &image)[0], [345.0, 75.0, 50.0, 100.0]);
    assert_eq!(steps(&mut model), 4);
}

/// A leaning picture whose box keeps its proportions is not slanted.
#[test]
fn a_leaning_picture_resized_in_proportion_keeps_its_angle() {
    let mut model = mixed();
    let image = picture(&model);
    let image = turn(&mut model, &image, 30.0);
    let at = boxes(&model, &image)[0];
    let to = Rect {
        width: at.width * 2.0,
        height: at.height * 2.0,
        ..at
    };
    let edit = ImageEdit::Resize {
        page: 0,
        image: image.images[0],
        to,
    };
    model.apply_image_edit(edit).expect("resizes");
    assert_eq!(angle(&model, &picture(&model)), Some(30.0));
    let [a, b, c, d, ..] = matrix(&model);
    assert!((a.hypot(b) - 200.0).abs() < 0.1 && (c.hypot(d) - 100.0).abs() < 0.1);
    assert!((a * c + b * d).abs() < 1.0, "square corners");
}

/// A copy of the picture and the triangle, pasted and not saved, by its ids.
fn pasted(model: &mut DocumentModel) -> ContentMembers {
    let mut originals = shapes(model, &[TRIANGLE]);
    originals.images = picture(model).images;
    let clip = model.copy_content_selection(0, &originals, false).unwrap();
    model.paste_content(0, clip, (50.0, 780.0)).unwrap();
    let read = model.read_page_content(0).unwrap();
    let images = read.images.iter().filter(|image| image.pending);
    let paths = read.paths.iter().filter(|path| path.pending);
    ContentMembers {
        runs: vec![],
        images: images.map(|image| image.id).collect(),
        paths: paths.map(|path| path.id).collect(),
    }
}

#[test]
fn a_fresh_paste_is_turned_and_can_still_be_moved_whole() {
    let mut model = mixed();
    let copy = pasted(&mut model);
    assert_eq!((copy.images.len(), copy.paths.len()), (1, 1));
    let copy = turn(&mut model, &copy, 30.0);
    let copy = mirror(&mut model, &copy, Mirror::Horizontal);
    let before = boxes(&model, &copy);
    let edit = SelectionEdit::Move {
        page: 0,
        members: copy.clone(),
        dx: 20.0,
        dy: 0.0,
    };
    model.apply_selection_edit(edit).expect("moves");
    let read = model.read_page_content(0).unwrap();
    for was in before {
        let to = [was.x + 20.0, was.y, was.width, was.height];
        let images = read.images.iter().map(|image| image.bbox);
        let mut all = images.chain(read.paths.iter().map(|path| path.bbox));
        assert!(all.any(|bbox| near(bbox, to)), "{to:?} in {read:?}");
    }
    assert_eq!(steps(&mut model), 4);
}

#[test]
fn a_restacked_shape_is_turned_too() {
    let mut model = mixed();
    let square = shapes(&model, &[SQUARE]);
    let square = model
        .restack_content(0, &square, pdf_document::Restack::ToBack)
        .expect("restacks");
    let square = turn(&mut model, &square, 45.0);
    let side = 50.0 * 2f64.sqrt();
    let at = 25.0 - side / 2.0;
    assert_near(
        boxes(&model, &square)[0],
        [400.0 + at, 500.0 + at, side, side],
    );
    assert_eq!(steps(&mut model), 2);
}

#[test]
fn a_picture_on_a_blank_page_added_here_is_turned() {
    let mut model = mixed();
    let clip = {
        let image = picture(&model);
        model.copy_content_selection(0, &image, false).unwrap()
    };
    let blank = PageEdit::InsertBlank {
        index: 1,
        orientation: Orientation::Portrait,
    };
    model.apply_edit(blank).unwrap();
    model.paste_content(1, clip, (100.0, 400.0)).unwrap();
    let image = ContentMembers {
        images: vec![model.read_page_content(1).unwrap().images[0].id],
        ..ContentMembers::default()
    };
    model
        .transform_content(1, &image, Transform::Turn(90.0))
        .expect("turns");
    let saved = open(&model.save_to_bytes(false).unwrap());
    let bbox = saved.read_page_content(1).unwrap().images[0].bbox;
    assert_near(bbox, [125.0, 325.0, 50.0, 100.0]);
}

/// `bytes` with a page added from another file: a session that takes no
/// checkpoint.
fn with_an_import(bytes: &[u8]) -> DocumentModel {
    let mut prepared = PreparedSources::new();
    let other = pdfs::text_document(&["other"]);
    let ready = prepared.prepare(&other, None).expect("prepares");
    let mut model = open(bytes);
    let added = model.import_prepared(&mut prepared, &[ready.id], 1);
    added.expect("imports");
    model
}

/// Where no checkpoint may be taken, what has to be written before it can be
/// turned says to save first; where one may be, it is turned.
#[test]
fn what_only_a_save_can_name_says_to_save_first() {
    let replaced = |mut model: DocumentModel| {
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::new(2, 3))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let replace = ImageEdit::Replace {
            page: 0,
            image: picture(&model).images[0],
            bytes: png.into_inner(),
        };
        model.apply_image_edit(replace).expect("replaces");
        let image = picture(&model);
        (model, image)
    };
    let inline = b"q 100 0 0 50 300 100 cm BI /W 1 /H 1 /CS /RGB /BPC 8 ID abc EI Q";
    let inline = pdfs::content_document_with(inline);
    let (mut model, image) = replaced(open(&inline));
    turn(&mut model, &image, 90.0);

    let mut copied = with_an_import(&pdfs::content_document_with(MIXED));
    let copy = pasted(&mut copied);
    for (mut model, members) in [replaced(with_an_import(&inline)), (copied, copy)] {
        let before = steps(&mut model);
        let refused = model.transform_content(0, &members, Transform::Turn(90.0));
        assert_eq!(refused.unwrap_err().kind, ErrorKind::SaveFirst);
        assert_eq!(steps(&mut model), before);
    }
}

#[test]
fn refusals_come_in_the_order_said() {
    let nothing = ContentMembers::default();
    let mut model = mixed();
    let image = picture(&model);
    let kind = |model: &mut DocumentModel, page, members: &ContentMembers| {
        let change = Transform::Mirror(Mirror::Horizontal);
        let refused = model.transform_content(page, members, change);
        refused.unwrap_err().kind
    };
    assert_eq!(kind(&mut model, 7, &image), ErrorKind::PageIndexOutOfBounds);
    assert_eq!(
        kind(&mut model, 0, &nothing),
        ErrorKind::UnsupportedOperation
    );
    let stale = ContentMembers {
        images: vec![999],
        ..nothing.clone()
    };
    assert_eq!(kind(&mut model, 0, &stale), ErrorKind::UnsupportedOperation);
    let password = OpenCredentials::Password(pdfs::USER_PASSWORD.into());
    let mut locked = DocumentModel::open(&pdfs::unmodifiable_document(), &password).unwrap();
    assert_eq!(kind(&mut locked, 0, &nothing), ErrorKind::EditNotPermitted);
}

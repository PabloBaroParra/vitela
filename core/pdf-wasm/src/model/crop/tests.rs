use super::*;
use crate::model::{pdfs, ImageEdit, Mirror, PreparedSources, Transform};
use pdf_document::Rect;
use pdf_manip::OpenCredentials;

/// A picture 100 by 50 at (300, 100).
const PICTURE: &[u8] = b"q 100 0 0 50 300 100 cm /Im1 Do Q";
/// The same one twice in one place, and once beside it.
const THRICE: &[u8] = b"q 100 0 0 50 300 100 cm /Im1 Do Q \
    q 100 0 0 50 300 100 cm /Im1 Do Q q 100 0 0 50 100 100 cm /Im1 Do Q";
const INLINE: &[u8] = b"q 100 0 0 50 300 100 cm BI /W 1 /H 1 /CS /RGB /BPC 8 ID abc EI Q";
const NONE: [f64; 4] = [0.0; 4];

fn open(bytes: &[u8]) -> DocumentModel {
    DocumentModel::open(bytes, &OpenCredentials::NoPassword).expect("opens")
}

fn with(content: &[u8]) -> DocumentModel {
    open(&pdfs::content_document_with(content))
}

/// A page painting [`PICTURE`] that the reader sees turned clockwise.
fn turned(rotation: i64) -> DocumentModel {
    let bytes = pdfs::content_document_with(PICTURE);
    let mut document = lopdf::Document::load_mem(&bytes).unwrap();
    let page = document.get_pages()[&1];
    let page = document.get_dictionary_mut(page).unwrap();
    page.set("Rotate", rotation);
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).unwrap();
    open(&bytes)
}

fn first(model: &DocumentModel) -> u64 {
    model.read_page_content(0).expect("reads").images[0].id
}

fn bbox(model: &DocumentModel, image: u64) -> Rect {
    let read = model.read_page_content(0).expect("reads");
    let image = read.images.iter().find(|one| one.id == image);
    image.expect("is on the page").bbox
}

fn assert_near(a: Rect, b: [f64; 4]) {
    let pairs = [(a.x, b[0]), (a.y, b[1]), (a.width, b[2]), (a.height, b[3])];
    let near = pairs.iter().all(|(a, b)| (a - b).abs() < 1e-3);
    assert!(near, "{a:?} is not at {b:?}");
}

fn crop(model: &mut DocumentModel, image: u64, hidden: [f64; 4]) -> u64 {
    let now = model.crop_image(0, image, hidden);
    now.unwrap_or_else(|error| panic!("hides {hidden:?}: {error:?}"))
        .images[0]
}

fn hidden(model: &DocumentModel, image: u64) -> [f64; 4] {
    let offer = model.crop_offer(0, image).expect("reads");
    offer.hidden.map(|side| (side * 1e6).round() / 1e6 + 0.0)
}

fn steps(model: &mut DocumentModel) -> usize {
    let mut undone = 0;
    while model.undo() {
        undone += 1;
    }
    (0..undone).for_each(|_| assert!(model.redo()));
    undone
}

/// How often a crop is written on the first page of `bytes`.
fn crops_written(bytes: &[u8]) -> usize {
    let document = lopdf::Document::load_mem(bytes).unwrap();
    let content = document.get_page_content(document.get_pages()[&1]);
    String::from_utf8_lossy(&content).matches("/VCrop").count()
}

#[test]
fn a_crop_is_one_step_that_a_save_keeps_and_no_crop_takes_away() {
    let mut model = with(PICTURE);
    let image = first(&model);
    assert_eq!(hidden(&model, image), NONE);
    let image = crop(&mut model, image, [20.0, 5.0, 10.0, 15.0]);
    assert_near(bbox(&model, image), [320.0, 115.0, 70.0, 30.0]);
    assert_eq!(hidden(&model, image), [20.0, 5.0, 10.0, 15.0]);
    assert!(model.preview_stale());
    assert_eq!(steps(&mut model), 1);

    // Read back from the saved file, wider, and then whole again.
    let mut saved = open(&model.save_to_bytes(false).unwrap());
    let image = first(&saved);
    assert_eq!(hidden(&saved, image), [20.0, 5.0, 10.0, 15.0]);
    let image = crop(&mut saved, image, [0.0, 5.0, 10.0, 15.0]);
    assert_near(bbox(&saved, image), [300.0, 115.0, 90.0, 30.0]);
    let image = crop(&mut saved, image, NONE);
    assert_near(bbox(&saved, image), [300.0, 100.0, 100.0, 50.0]);
    assert_eq!(crops_written(&saved.save_to_bytes(false).unwrap()), 0);
    assert_eq!(steps(&mut saved), 2);
    assert!(saved.undo() && saved.undo());
    let image = first(&saved);
    assert_eq!(hidden(&saved, image), [20.0, 5.0, 10.0, 15.0]);
}

/// The sides are the reader's, however the page and the picture lie.
#[test]
fn a_side_is_the_one_seen_there() {
    for (rotation, left_of_the_file) in [
        (0, [310.0, 100.0, 90.0, 50.0]),
        (90, [300.0, 110.0, 100.0, 40.0]),
        (180, [300.0, 100.0, 90.0, 50.0]),
        (270, [300.0, 100.0, 100.0, 40.0]),
    ] {
        for mirrored in [false, true] {
            let mut model = turned(rotation);
            let mut image = first(&model);
            if mirrored {
                let members = ContentMembers {
                    images: vec![image],
                    ..ContentMembers::default()
                };
                let flip = Transform::Mirror(Mirror::Horizontal);
                let now = model.transform_content(0, &members, flip).unwrap();
                image = now.images[0];
            }
            let image = crop(&mut model, image, [10.0, 0.0, 0.0, 0.0]);
            assert_near(bbox(&model, image), left_of_the_file);
            assert_eq!(hidden(&model, image), [10.0, 0.0, 0.0, 0.0]);
        }
    }
}

/// The corners are the whole picture's, from the one seen at the top left on.
#[test]
fn the_offer_says_where_the_whole_picture_is() {
    let mut model = turned(90);
    let image = first(&model);
    let whole = [
        (300.0, 100.0),
        (300.0, 150.0),
        (400.0, 150.0),
        (400.0, 100.0),
    ];
    let near = |corners: Option<[(f64, f64); 4]>| {
        let pairs = corners.expect("is measured").into_iter().zip(whole);
        pairs
            .into_iter()
            .all(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1) < 1e-3)
    };
    assert!(near(model.crop_offer(0, image).unwrap().corners));
    let image = crop(&mut model, image, [10.0, 20.0, 5.0, 0.0]);
    let offer = model.crop_offer(0, image).unwrap();
    assert!(near(offer.corners));
    assert_eq!((offer.refusal, offer.least), (None, 0.01));
}

#[test]
fn a_leaning_picture_is_measured_along_its_edges() {
    let mut model = with(b"q 80 60 -30 40 330 100 cm /Im1 Do Q");
    let image = first(&model);
    let image = crop(&mut model, image, [25.0, 10.0, 0.0, 0.0]);
    assert_eq!(hidden(&model, image), [25.0, 10.0, 0.0, 0.0]);
    let members = ContentMembers {
        images: vec![image],
        ..ContentMembers::default()
    };
    assert!(model.transform_offer(0, &members).unwrap().oblique);
}

#[test]
fn what_is_hidden_already_records_nothing() {
    let mut model = with(PICTURE);
    let image = first(&model);
    assert_eq!(crop(&mut model, image, NONE), image);
    assert!(!model.can_undo());
    let image = crop(&mut model, image, [100.0 / 3.0, 0.0, 0.1, 0.2]);
    let again = model.crop_offer(0, image).unwrap().hidden;
    assert_eq!(crop(&mut model, image, again), image);
    assert_eq!(steps(&mut model), 1);
}

#[test]
fn too_much_or_no_length_is_refused_and_records_nothing() {
    let mut model = with(PICTURE);
    let image = first(&model);
    for hides in [
        [50.0, 0.0, 50.0, 0.0],
        [99.5, 0.0, 0.0, 0.0],
        [0.0, 25.0, 0.0, 24.9],
        [-1.0, 0.0, 0.0, 0.0],
        [f64::NAN, 0.0, 0.0, 0.0],
        [0.0, f64::INFINITY, 0.0, 0.0],
    ] {
        let refused = model.crop_image(0, image, hides).unwrap_err();
        assert_eq!(refused.kind.name(), "CropOutOfRange", "{hides:?}");
    }
    assert!(!model.can_undo());
    // The hundredth that has to stay.
    crop(&mut model, image, [99.0, 0.0, 0.0, 49.5]);
}

#[test]
fn a_picture_written_in_the_page_says_so_until_it_is_replaced() {
    let mut model = with(INLINE);
    let image = first(&model);
    let offer = model.crop_offer(0, image).unwrap();
    assert_eq!(offer.refusal, Some(CropRefusal::Inline));
    for hides in [10.0, -1.0] {
        let refused = model.crop_image(0, image, [hides, 0.0, 0.0, 0.0]);
        assert_eq!(refused.unwrap_err().kind.name(), "CropInline");
    }
    assert!(!model.can_undo());

    let image = replaced(&mut model);
    assert_eq!(model.crop_offer(0, image).unwrap().refusal, None);
    let image = crop(&mut model, image, [10.0, 0.0, 0.0, 0.0]);
    assert_near(bbox(&model, image), [310.0, 100.0, 90.0, 50.0]);
    assert_eq!(steps(&mut model), 2);
}

/// Shows another picture in place of the first image; answers its id.
fn replaced(model: &mut DocumentModel) -> u64 {
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::new(2, 3))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let replace = ImageEdit::Replace {
        page: 0,
        image: first(model),
        bytes: png.into_inner(),
    };
    model.apply_image_edit(replace).expect("replaces");
    first(model)
}

/// Where no checkpoint may be taken, one only a save can name says so.
#[test]
fn what_only_a_save_can_name_says_to_save_first() {
    let mut prepared = PreparedSources::new();
    let other = pdfs::text_document(&["other"]);
    let ready = prepared.prepare(&other, None).expect("prepares");
    let mut model = with(INLINE);
    let added = model.import_prepared(&mut prepared, &[ready.id], 1);
    added.expect("imports");
    let image = replaced(&mut model);
    let before = steps(&mut model);
    let refused = model.crop_image(0, image, [10.0, 0.0, 0.0, 0.0]);
    assert_eq!(refused.unwrap_err().kind, ErrorKind::SaveFirst);
    assert_eq!(steps(&mut model), before);
}

/// The one named is cropped, and named again, though another is just like it.
#[test]
fn of_pictures_alike_only_the_one_named_is_cropped() {
    for at in 0..3 {
        let mut model = with(THRICE);
        let image = model.read_page_content(0).unwrap().images[at].id;
        let image = crop(&mut model, image, [10.0, 0.0, 0.0, 0.0]);
        let read = model.read_page_content(0).unwrap().images;
        for one in &read {
            let hides = if one.id == image { 10.0 } else { 0.0 };
            assert_eq!(hidden(&model, one.id), [hides, 0.0, 0.0, 0.0], "{at}");
        }
        assert_eq!(read.iter().position(|one| one.id == image), Some(at));
    }
}

/// Writing a copy just pasted, to crop it, names it anew.
#[test]
fn a_fresh_copy_is_cropped_under_the_name_it_gets() {
    let mut model = with(PICTURE);
    let original = alone(first(&model));
    let clip = model.copy_content_selection(0, &original, false).unwrap();
    model.paste_content(0, clip, (50.0, 780.0)).unwrap();
    let read = model.read_page_content(0).unwrap().images;
    let copy = read.iter().find(|image| image.pending).unwrap();
    let Rect { x, y, .. } = copy.bbox;
    let copy = crop(&mut model, copy.id, [10.0, 0.0, 0.0, 0.0]);
    assert_near(bbox(&model, copy), [x + 10.0, y, 90.0, 50.0]);
    let copy = crop(&mut model, copy, [0.0, 0.0, 0.0, 20.0]);
    assert_near(bbox(&model, copy), [x, y + 20.0, 100.0, 30.0]);
    let read = model.read_page_content(0).unwrap().images;
    let other = read.iter().find(|image| image.id != copy).unwrap();
    assert_eq!(hidden(&model, other.id), NONE);
    assert_eq!(steps(&mut model), 3);
}

/// A copy hides what its original does, and all of it is still in it.
#[test]
fn a_cropped_picture_is_copied_and_pasted_with_its_crop() {
    let hides = [20.0, 0.0, 0.0, 10.0];
    let mut model = with(PICTURE);
    let image = first(&model);
    let image = crop(&mut model, image, hides);
    let clip = |model: &DocumentModel, image| model.copy_content_selection(0, &alone(image), false);
    let unsaved = clip(&model, image).unwrap();
    let saved = open(&model.save_to_bytes(false).unwrap());
    let saved = clip(&saved, first(&saved)).unwrap();
    for clip in [unsaved, saved] {
        // Into the same document and into another one.
        for mut target in [open(&model.save_to_bytes(false).unwrap()), with(PICTURE)] {
            let before = first(&target);
            let kept = hidden(&target, before);
            target
                .paste_content(0, clip.clone(), (50.0, 780.0))
                .unwrap();
            let read = target.read_page_content(0).unwrap().images;
            let copy = read.iter().find(|image| image.pending).unwrap();
            assert_near(copy.bbox, [50.0, 740.0, 80.0, 40.0]);
            assert_eq!(hidden(&target, copy.id), hides);
            let copy = crop(&mut target, copy.id, NONE);
            assert_near(bbox(&target, copy), [30.0, 730.0, 100.0, 50.0]);
            let read = target.read_page_content(0).unwrap().images;
            let other = read.iter().find(|image| image.id != copy).unwrap();
            assert_eq!(hidden(&target, other.id), kept);
        }
    }
}

/// Every other edit of a cropped picture takes the crop along.
#[test]
fn a_cropped_picture_is_edited_with_its_crop() {
    let mut model = with(PICTURE);
    let image = first(&model);
    crop(&mut model, image, [20.0, 0.0, 0.0, 10.0]);
    let image = first(&model);
    let shift = ImageEdit::Move {
        page: 0,
        image,
        dx: 5.0,
        dy: 5.0,
    };
    model.apply_image_edit(shift).expect("moves");
    let image = first(&model);
    assert_near(bbox(&model, image), [325.0, 115.0, 80.0, 40.0]);
    let grow = ImageEdit::Resize {
        page: 0,
        image,
        to: Rect {
            x: 325.0,
            y: 115.0,
            width: 160.0,
            height: 80.0,
        },
    };
    model.apply_image_edit(grow).expect("resizes");
    let image = first(&model);
    assert_eq!(hidden(&model, image), [40.0, 0.0, 0.0, 20.0]);
    let image = replaced(&mut model);
    assert_eq!(hidden(&model, image), [40.0, 0.0, 0.0, 20.0]);
    assert_eq!(steps(&mut model), 4);
}

/// The page with the whole picture is only to be looked at.
#[test]
fn the_uncropped_page_shows_it_all_and_changes_nothing() {
    let mut model = with(PICTURE);
    let image = first(&model);
    let image = crop(&mut model, image, [20.0, 0.0, 0.0, 0.0]);
    model.mark_preview_fresh();
    assert_eq!(crops_written(&model.preview_bytes().unwrap()), 1);
    let whole = model.uncropped_preview(0, image).unwrap();
    assert_eq!(crops_written(&whole), 0);
    assert!(!model.preview_stale());
    assert_eq!(hidden(&model, image), [20.0, 0.0, 0.0, 0.0]);
    assert_eq!(steps(&mut model), 1);

    // Of a crop the file came with too, and of that one alone.
    let mut saved = open(&model.save_to_bytes(false).unwrap());
    let image = first(&saved);
    let whole = saved.uncropped_preview(0, image).unwrap();
    assert_eq!(crops_written(&whole), 0);
    assert!(!saved.can_undo());
    crop(&mut saved, image, [30.0, 0.0, 0.0, 0.0]);
    let image = first(&saved);
    assert_eq!(
        crops_written(&saved.uncropped_preview(0, image).unwrap()),
        0
    );
}

#[test]
fn refusals_come_in_the_order_said() {
    let mut model = with(PICTURE);
    let image = first(&model);
    let kind = |model: &mut DocumentModel, page, image| {
        let refused = model.crop_image(page, image, [1.0, 0.0, 0.0, 0.0]);
        refused.unwrap_err().kind
    };
    assert_eq!(kind(&mut model, 7, image), ErrorKind::PageIndexOutOfBounds);
    assert_eq!(kind(&mut model, 0, 999), ErrorKind::UnsupportedOperation);
    let asked = model.crop_offer(0, 999).unwrap_err().kind;
    assert_eq!(asked, ErrorKind::UnsupportedOperation);
    let shown = model.uncropped_preview(7, image).unwrap_err().kind;
    assert_eq!(shown, ErrorKind::PageIndexOutOfBounds);
    let password = OpenCredentials::Password(pdfs::USER_PASSWORD.into());
    let mut locked = DocumentModel::open(&pdfs::unmodifiable_document(), &password).unwrap();
    assert_eq!(kind(&mut locked, 0, 999), ErrorKind::EditNotPermitted);
}

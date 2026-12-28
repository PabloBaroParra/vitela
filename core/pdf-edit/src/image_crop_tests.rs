//! How a crop is written, and what is read as one.

use super::*;
use crate::fixture;
use crate::parse::read_page_object_content;
use crate::pending::overlay_pending_content;
use lopdf::{dictionary, Stream};
use pdf_document::{Command, EditLog, PageId};

const PLAIN: &[u8] = b"q 200 0 0 100 50 60 cm /Im1 Do Q";
/// The left quarter and the top tenth hidden.
const CORNER: ImageCrop = ImageCrop {
    left: 0.25,
    top: 0.1,
    right: 0.0,
    bottom: 0.0,
};

fn page(content: &[u8]) -> (Document, ObjectId) {
    fixture::document_with_content(content, fixture::image_resources())
}

fn image(document: &Document, page: ObjectId) -> LocatedImage {
    read_located_content(document, page).unwrap().images[0].clone()
}

fn text(document: &Document, page: ObjectId) -> String {
    let located = read_located_content(document, page).unwrap();
    String::from_utf8(located.streams[0].bytes.clone()).unwrap()
}

fn crop(document: &mut Document, page: ObjectId, by: ImageCrop) {
    let item = image(document, page).item;
    crop_image(document, page, &item, by).expect("crops");
}

fn assert_box(actual: Rect, [x, y, width, height]: [f64; 4]) {
    let expected = Rect {
        x,
        y,
        width,
        height,
    };
    assert!(
        crate::edit::same_rect(actual, expected),
        "{actual:?} is not {expected:?}"
    );
}

#[test]
fn a_crop_takes_the_place_of_the_do_and_is_read_back() {
    let (mut document, page) = page(PLAIN);
    crop(&mut document, page, CORNER);

    assert_eq!(
        text(&document, page),
        "q 200 0 0 100 50 60 cm /VCrop BMC q 0.25 0 0.75 0.9 re W n /Im1 Do Q EMC Q"
    );
    let found = image(&document, page);
    assert_eq!(found.crop, CORNER);
    assert_box(found.item.bbox, [100.0, 60.0, 150.0, 90.0]);
    assert_eq!(
        found.ctm_at_paint,
        Matrix::new(200.0, 0.0, 0.0, 100.0, 50.0, 60.0)
    );
    assert!(found.wrapper.is_some(), "the cm is around the crop");
}

#[test]
fn a_second_crop_is_of_the_whole_picture_and_none_gives_it_back() {
    let (mut document, page) = page(PLAIN);
    crop(&mut document, page, CORNER);
    let other = ImageCrop {
        bottom: 1.0 / 3.0,
        ..ImageCrop::NONE
    };
    crop(&mut document, page, other);
    assert_eq!(text(&document, page).matches("VCrop").count(), 1);
    let third = 100.0 / 3.0;
    let shown = image(&document, page).item.bbox;
    assert_box(shown, [50.0, 60.0 + third, 200.0, 100.0 - third]);

    crop(&mut document, page, ImageCrop::NONE);
    assert_eq!(text(&document, page).as_bytes(), PLAIN);
}

/// What is read back is what was written, to the last figure.
#[test]
fn an_awkward_crop_reads_back_as_it_is_written_again() {
    let (mut document, page) = page(PLAIN);
    let awkward = ImageCrop {
        left: 1.0 / 3.0,
        top: 0.1 + 0.2,
        right: 1.0 / 7.0,
        bottom: 1.0 / 11.0,
    };
    crop(&mut document, page, awkward);
    let written = text(&document, page);
    let read = image(&document, page).crop;
    crop(&mut document, page, read);
    assert_eq!(text(&document, page), written);
    assert_eq!(image(&document, page).crop, read);
    assert!(!read.is_none());
}

/// Anything but the tag with its eight operators is somebody else's.
#[test]
fn only_our_tag_with_our_operators_is_a_crop() {
    let foreign = [
        // The shape and no tag, or another.
        "q 0.25 0 0.5 1 re W n /Im1 Do Q",
        "/Other BMC q 0.25 0 0.5 1 re W n /Im1 Do Q EMC",
        "/VCrop /P BDC q 0.25 0 0.5 1 re W n /Im1 Do Q EMC",
        // The tag and another shape.
        "/VCrop BMC /Im1 Do EMC",
        "/VCrop BMC q /Im1 Do Q EMC",
        "/VCrop BMC q 0.25 0 0.5 1 re W* n /Im1 Do Q EMC",
        "/VCrop BMC q 0.25 0 0.5 1 re W n 1 0 0 1 0 0 cm /Im1 Do Q EMC",
        "/VCrop BMC q 0.25 0 0.5 1 re W n /Im1 Do /Im1 Do Q EMC",
        "/VCrop BMC q 0.25 0 0.5 1 re W n /Im1 Do Q 0 g EMC",
        "/VCrop BMC q 0 0 m 1 0 l 1 1 l h W n /Im1 Do Q EMC",
        // A rectangle no crop has.
        "/VCrop BMC q -0.1 0 0.5 1 re W n /Im1 Do Q EMC",
        "/VCrop BMC q 0.25 0 0.8 1 re W n /Im1 Do Q EMC",
        "/VCrop BMC q 0.75 0 -0.5 1 re W n /Im1 Do Q EMC",
        "/VCrop BMC q 0.25 0 0 1 re W n /Im1 Do Q EMC",
        "/VCrop BMC q 0.25 0 0.5 re W n /Im1 Do Q EMC",
    ];
    for inner in foreign {
        let content = format!("q 200 0 0 100 50 60 cm {inner} Q");
        let (mut document, page) = page(content.as_bytes());
        let found = image(&document, page);
        assert!(found.crop.is_none(), "{inner}");
        assert_eq!(found.operation_span, found.paint_span, "{inner}");
        assert_box(found.item.bbox, [50.0, 60.0, 200.0, 100.0]);

        // Given back whole, it changes nothing; cropped, the crop is put
        // inside and taken out again and the rest is as it was.
        crop(&mut document, page, ImageCrop::NONE);
        assert_eq!(text(&document, page), content);
        crop(&mut document, page, CORNER);
        assert_eq!(image(&document, page).crop, CORNER, "{inner}");
        crop(&mut document, page, ImageCrop::NONE);
        assert_eq!(text(&document, page), content);
    }
}

#[test]
fn what_cannot_be_cropped_says_why_and_changes_nothing() {
    let half = ImageCrop {
        left: 0.5,
        ..ImageCrop::NONE
    };
    let nothing_left = ImageCrop { right: 0.5, ..half };
    let not_a_number = ImageCrop {
        top: f64::NAN,
        ..half
    };
    let inline: &[u8] = b"q 200 0 0 100 50 60 cm BI /W 1 /H 1 /CS /G /BPC 8 ID \x80 EI Q";
    for (content, by, why) in [
        (inline, half, CropRefusal::Inline),
        (
            b"q 200 0 0 0 50 60 cm /Im1 Do Q",
            half,
            CropRefusal::Collapses,
        ),
        (PLAIN, nothing_left, CropRefusal::OutOfRange),
        (PLAIN, not_a_number, CropRefusal::OutOfRange),
    ] {
        let (mut document, page) = page(content);
        let before = document.objects.len();
        let item = image(&document, page).item;
        let refused = crop_image(&mut document, page, &item, by);
        assert_eq!(refused, Err(EditError::NotCroppable(why)));
        assert_eq!(document.objects.len(), before);
    }
}

#[test]
fn an_image_inside_a_form_is_refused() {
    let (mut document, page) = page(b"/Fm1 Do");
    let resources = fixture::image_resources();
    let form = document.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), 300.into(), 300.into()],
            "Resources" => resources,
        },
        PLAIN.to_vec(),
    ));
    document.get_dictionary_mut(page).unwrap().set(
        "Resources",
        dictionary! { "XObject" => dictionary! { "Fm1" => form } },
    );
    let item = image(&document, page).item;
    assert_eq!(
        crop_image(&mut document, page, &item, CORNER),
        Err(EditError::NotCroppable(CropRefusal::InForm))
    );
}

/// The page shown with a crop queued is the page read with it written,
/// however the picture lies.
#[test]
fn a_queued_crop_shows_the_box_it_is_written_with() {
    for matrix in [
        "200 0 0 100 50 60",
        "0 200 -100 0 150 60",
        "-200 0 0 100 250 60",
        "160 120 -40 80 90 60",
        "100 0 35 80 50 60",
    ] {
        let content = format!("0.7 0 0 1.3 3 4 cm q {matrix} cm /Im1 Do Q");
        let (mut document, page) = page(content.as_bytes());
        let mut shown = read_page_object_content(&document, page, PageId(0)).unwrap();
        let item = shown.images[0].clone();
        let mut log = EditLog::new();
        let command = Command::CropImage {
            item: item.clone(),
            crop: CORNER,
        };
        assert!(log.apply(&mut pdf_document::Document::blank(), command));
        overlay_pending_content(&mut shown, &log, PageId(0), &document, page);

        crop_image(&mut document, page, &item, CORNER).unwrap();
        let written = image(&document, page).item.bbox;
        assert!(
            crate::edit::same_rect(shown.images[0].bbox, written),
            "{matrix}"
        );
        assert!(!crate::edit::same_rect(item.bbox, written), "{matrix}");
    }
}

/// The samples hidden are as many to the inch as those seen, so what says
/// how far an image can be sampled down is the whole of it.
#[test]
fn compression_measures_the_whole_picture() {
    let resources = dictionary! {
        "XObject" => dictionary! {
            "Im1" => Stream::new(
                dictionary! {
                    "Type" => "XObject", "Subtype" => "Image", "Width" => 1, "Height" => 1,
                    "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8,
                },
                vec![0],
            ),
        },
    };
    let (mut document, page) = fixture::document_with_content(PLAIN, resources);
    let placed = |document: &Document| {
        let placements = crate::parse::page_image_placements(document, page).unwrap();
        (placements.iter())
            .map(|image| (image.drawn_width(), image.drawn_height()))
            .collect::<Vec<_>>()
    };
    assert_eq!(placed(&document), [(200.0, 100.0)]);
    crop(&mut document, page, CORNER);
    assert_eq!(placed(&document), [(200.0, 100.0)]);
}

fn frame(matrix: [f64; 4], crop: ImageCrop) -> ImageFrame {
    let [a, b, c, d] = matrix;
    ImageFrame::new(Matrix::new(a, b, c, d, 7.0, 9.0), crop, None)
}

/// Where the middle of what a crop hides on `side` lies from the picture's
/// own middle, as the reader sees it: across to the right, and down.
fn hidden_part_lies(frame: ImageFrame, side: SeenSide, page: f64) -> (f64, f64) {
    let by = frame.hiding(side, page, 10.0);
    let [left, top, right, bottom] = [by.left, by.top, by.right, by.bottom];
    // From the unit square's middle, on its own axes.
    let (u, v) = match (left > 0.0, top > 0.0, right > 0.0, bottom > 0.0) {
        (true, false, false, false) => (-0.5, 0.0),
        (false, true, false, false) => (0.0, 0.5),
        (false, false, true, false) => (0.5, 0.0),
        (false, false, false, true) => (0.0, -0.5),
        other => panic!("one side hides something: {other:?}"),
    };
    let Matrix { a, b, c, d, .. } = frame.placed;
    let (x, y) = (a * u + c * v, b * u + d * v);
    let (sin, cos) = page.to_radians().sin_cos();
    (x * cos + y * sin, x * sin - y * cos)
}

/// "Left" hides what the reader sees on the left: on pages turned any way,
/// with the picture turned, mirrored, slanted, or at an odd angle.
#[test]
fn a_side_is_the_one_the_reader_sees_there() {
    for page in [0.0, 90.0, 180.0, 270.0] {
        for matrix in [
            [200.0, 0.0, 0.0, 100.0],
            [0.0, 200.0, -100.0, 0.0],
            [-200.0, 0.0, 0.0, -100.0],
            [0.0, -200.0, 100.0, 0.0],
            [-200.0, 0.0, 0.0, 100.0],
            [200.0, 0.0, 0.0, -100.0],
            [0.0, 200.0, 100.0, 0.0],
            [160.0, 60.0, -30.0, 80.0],
            [100.0, 0.0, 35.0, 80.0],
        ] {
            let frame = frame(matrix, ImageCrop::NONE);
            for side in SeenSide::ALL {
                let (across, down) = hidden_part_lies(frame, side, page);
                let there = match side {
                    SeenSide::Left => -across > down.abs(),
                    SeenSide::Right => across > down.abs(),
                    SeenSide::Top => -down > across.abs(),
                    SeenSide::Bottom => down > across.abs(),
                };
                assert!(there, "{side:?} of {matrix:?} on {page}: {across}, {down}");
            }
        }
    }
}

/// A side is as long as the picture's own edge, whatever its turn, and the
/// other three keep what they hide.
#[test]
fn a_side_is_measured_along_the_picture() {
    let was = ImageCrop {
        left: 0.1,
        top: 0.2,
        right: 0.3,
        bottom: 0.4,
    };
    // 200 along its rows and 100 up its columns, turned by 3-4-5.
    let frame = frame([160.0, 120.0, -60.0, 80.0], was);
    let hidden = SeenSide::ALL.map(|side| frame.hidden(side, 0.0));
    for (hidden, expected) in hidden.iter().zip([20.0, 20.0, 60.0, 40.0]) {
        assert!((hidden - expected).abs() < 1e-9, "{hidden} {expected}");
    }
    let by = frame.hiding(SeenSide::Left, 0.0, 50.0);
    assert_eq!(by, ImageCrop { left: 0.25, ..was });
    // Turned a quarter with its page, its bottom is what is on the left.
    let by = frame.hiding(SeenSide::Left, 90.0, 10.0);
    assert_eq!(by, ImageCrop { bottom: 0.1, ..was });
}

/// Slanted so far that both its axes run across, it still has four sides.
#[test]
fn a_strongly_slanted_picture_keeps_four_different_sides() {
    let frame = frame([100.0, 10.0, 100.0, 30.0], ImageCrop::NONE);
    for page in [0.0, 90.0, 180.0, 270.0] {
        let all = SeenSide::ALL.map(|side| frame.hiding(side, page, 5.0));
        for (at, one) in all.iter().enumerate() {
            assert!(all[at + 1..].iter().all(|other| other != one), "{page}");
        }
    }
}

/// The corners are the whole picture's, hidden parts included, from the one
/// the reader sees at the top left on clockwise.
#[test]
fn the_corners_go_round_the_whole_picture_as_the_reader_sees_it() {
    let hides = ImageCrop {
        left: 0.5,
        ..ImageCrop::NONE
    };
    let (low, high) = ((7.0, 9.0), (207.0, 109.0));
    let upright = [
        (low.0, high.1),
        (high.0, high.1),
        (high.0, low.1),
        (low.0, low.1),
    ];
    // Mirrored in its own place, it has the same corners.
    let mirrored = ImageFrame::new(
        Matrix::new(-200.0, 0.0, 0.0, 100.0, 207.0, 9.0),
        hides,
        None,
    );
    for frame in [frame([200.0, 0.0, 0.0, 100.0], hides), mirrored] {
        assert_eq!(frame.corners(0.0), upright);
        // A page turned clockwise shows its lower left at the top left.
        let mut turned = upright;
        turned.rotate_right(1);
        assert_eq!(frame.corners(90.0), turned);
    }
}

/// Between the corners of a side lies what that side is measured along.
#[test]
fn the_corners_agree_with_the_sides() {
    for page in [0.0, 90.0, 180.0, 270.0] {
        for matrix in [
            [160.0, 60.0, -30.0, 80.0],
            [0.0, -200.0, 100.0, 0.0],
            [100.0, 10.0, 100.0, 30.0],
        ] {
            let frame = frame(matrix, ImageCrop::NONE);
            let [top_left, top_right, bottom_right, bottom_left] = frame.corners(page);
            let long = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).hypot(a.1 - b.1);
            for (side, along) in [
                (SeenSide::Left, long(top_left, top_right)),
                (SeenSide::Right, long(bottom_left, bottom_right)),
                (SeenSide::Top, long(top_left, bottom_left)),
                (SeenSide::Bottom, long(top_right, bottom_right)),
            ] {
                let all = frame.hiding(side, page, along);
                let hidden = all.left + all.top + all.right + all.bottom;
                assert!((hidden - 1.0).abs() < 1e-9, "{side:?} {matrix:?} {page}");
            }
        }
    }
}

#[test]
fn four_sides_are_hidden_at_once_as_one_by_one() {
    let was = ImageCrop {
        left: 0.1,
        top: 0.2,
        right: 0.3,
        bottom: 0.4,
    };
    let frame = frame([160.0, 120.0, -60.0, 80.0], was);
    // On a page turned a quarter, left is the picture's bottom, and so on.
    let by = frame.hiding_all(90.0, [10.0, 20.0, 30.0, 40.0]);
    let expected = ImageCrop {
        left: 0.1,
        top: 0.3,
        right: 0.2,
        bottom: 0.1,
    };
    let sides = |crop: ImageCrop| [crop.left, crop.top, crop.right, crop.bottom];
    for (is, expected) in sides(by).into_iter().zip(sides(expected)) {
        assert!((is - expected).abs() < 1e-9, "{by:?}");
    }
    let same = frame.hiding_all(90.0, SeenSide::ALL.map(|side| frame.hidden(side, 90.0)));
    for (is, was) in sides(same).into_iter().zip(sides(was)) {
        assert!((is - was).abs() < 1e-12);
    }
}

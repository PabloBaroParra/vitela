//! What a page paints after its images and shapes went through a matrix.

use super::*;
use crate::fixture;
use crate::parse::read_page_object_content;
use lopdf::{dictionary, Dictionary, Stream};
use pdf_document::{PageContent, PageId, Rect};

fn page(content: &[u8]) -> (Document, ObjectId) {
    fixture::document_with_content(content, fixture::image_resources())
}

fn read(document: &Document, page_object: ObjectId) -> PageContent {
    read_page_object_content(document, page_object, PageId(0)).expect("readable page")
}

fn bytes(document: &Document, page_object: ObjectId) -> Vec<u8> {
    let located = read_located_content(document, page_object).expect("readable page");
    located.streams[0].bytes.clone()
}

fn text(document: &Document, page_object: ObjectId) -> String {
    String::from_utf8(bytes(document, page_object)).expect("ascii content")
}

/// Everything the page paints, images first.
fn everything(document: &Document, page_object: ObjectId) -> Vec<TransformItem> {
    let content = read(document, page_object);
    let images = content.images.into_iter().map(TransformItem::Image);
    images
        .chain(content.paths.into_iter().map(TransformItem::Path))
        .collect()
}

fn assert_box(actual: Rect, [x, y, width, height]: [f64; 4]) {
    let close = [
        (actual.x, x),
        (actual.y, y),
        (actual.width, width),
        (actual.height, height),
    ]
    .iter()
    .all(|(actual, expected)| (actual - expected).abs() < 1e-6);
    assert!(close, "{actual:?} is not {:?}", [x, y, width, height]);
}

/// The matrix the first image is painted with.
fn assert_placed(document: &Document, page_object: ObjectId, expected: [f64; 6]) {
    let m = read_located_content(document, page_object).unwrap().images[0].ctm_at_paint;
    let actual = [m.a, m.b, m.c, m.d, m.e, m.f];
    let close = (actual.iter().zip(expected)).all(|(actual, want)| (actual - want).abs() < 1e-9);
    assert!(close, "painted by {actual:?}, not {expected:?}");
}

#[test]
fn an_image_is_mirrored_whatever_way_it_stood() {
    // Upright, turned a quarter, mirrored already, and turned by 3-4-5: each
    // about the middle of its own box, x = 60.
    let cases: [(&[u8], [f64; 6]); 4] = [
        (
            b"q 100 0 0 50 10 20 cm /Im1 Do Q",
            [-100.0, 0.0, 0.0, 50.0, 110.0, 20.0],
        ),
        (
            b"q 0 200 -100 0 110 20 cm /Im1 Do Q",
            [0.0, 200.0, 100.0, 0.0, 10.0, 20.0],
        ),
        (
            b"q -100 0 0 50 110 20 cm /Im1 Do Q",
            [100.0, 0.0, 0.0, 50.0, 10.0, 20.0],
        ),
        (
            b"q 80 60 -20 40 30 20 cm /Im1 Do Q",
            [-80.0, 60.0, 20.0, 40.0, 90.0, 20.0],
        ),
    ];
    for (content, expected) in cases {
        let (mut document, page_object) = page(content);
        let items = everything(&document, page_object);
        let before = read(&document, page_object).images[0].bbox;

        transform_content(&mut document, page_object, &items, Affine::mirror_x(60.0)).unwrap();

        assert_placed(&document, page_object, expected);
        let after = read(&document, page_object).images[0].bbox;
        assert_box(after, [before.x, before.y, before.width, before.height]);
    }
}

#[test]
fn mirroring_twice_paints_the_image_as_it_was() {
    // Thirds all round, so a rounded correction would show.
    let (mut document, page_object) =
        page(b"0.333333 0 0 0.7 1 2 cm q 31 7 -3 11 10.1 20.2 cm /Im1 Do Q");
    let m = read_located_content(&document, page_object).unwrap().images[0].ctm_at_paint;
    for _ in 0..2 {
        let items = everything(&document, page_object);
        transform_content(&mut document, page_object, &items, Affine::mirror_y(17.3)).unwrap();
    }
    assert_placed(&document, page_object, [m.a, m.b, m.c, m.d, m.e, m.f]);
}

/// The samples of an inline image are the file's, byte for byte.
#[test]
fn an_inline_image_keeps_its_bytes() {
    let inline = b"BI /W 1 /H 1 /CS /G /BPC 8 ID \x80 EI";
    let mut content = b"q 100 0 0 50 10 20 cm ".to_vec();
    content.extend_from_slice(inline);
    content.extend_from_slice(b" Q");
    let (mut document, page_object) = page(&content);
    let items = everything(&document, page_object);

    transform_content(&mut document, page_object, &items, Affine::mirror_y(45.0)).unwrap();

    assert_placed(&document, page_object, [100.0, 0.0, 0.0, -50.0, 10.0, 70.0]);
    let after = bytes(&document, page_object);
    assert!(after.windows(inline.len()).any(|window| window == inline));
}

#[test]
fn a_shape_has_its_points_mirrored_and_its_line_left_alone() {
    let (mut document, page_object) = page(b"3 w 1 0 0 RG 10 10 m 40 10 l 40 30 l S");
    let items = everything(&document, page_object);

    transform_content(&mut document, page_object, &items, Affine::mirror_x(25.0)).unwrap();

    assert_eq!(
        text(&document, page_object),
        "3 w 1 0 0 RG 40 10 m\n10 10 l\n10 30 l\nS"
    );
}

/// A rectangle stays one, its curve neighbour keeps every control point, and
/// the box read back is the mirrored one, control points included.
#[test]
fn a_rectangle_joined_to_a_curve_is_mirrored_whole() {
    let (mut document, page_object) =
        page(b"q 2 0 0 2 0 0 cm 10 10 20 5 re 30 10 m 35 40 50 0 60 10 c f* Q");
    let items = everything(&document, page_object);
    assert_box(
        read(&document, page_object).paths[0].bbox,
        [20.0, 0.0, 100.0, 80.0],
    );

    transform_content(&mut document, page_object, &items, Affine::mirror_x(60.0)).unwrap();

    assert_eq!(
        text(&document, page_object),
        "q 2 0 0 2 0 0 cm 50 10 -20 5 re\n30 10 m\n25 40 10 0 0 10 c\nf* Q"
    );
    assert_box(
        read(&document, page_object).paths[0].bbox,
        [0.0, 0.0, 100.0, 80.0],
    );
}

/// Two equal squares mirrored about their middle change places. The second
/// must not be looked for on a page where it is already there twice.
#[test]
fn equal_shapes_that_change_places_are_each_mirrored_once() {
    let (mut document, page_object) = page(b"0 0 10 10 re f 1 0 0 rg 90 0 10 10 re f");
    let mut items = everything(&document, page_object);
    // Ids of another parse, as after an earlier edit took something out.
    for item in &mut items {
        if let TransformItem::Path(path) = item {
            path.id.0 += 1;
        }
    }

    transform_content(&mut document, page_object, &items, Affine::mirror_x(50.0)).unwrap();

    assert_eq!(
        text(&document, page_object),
        "100 0 -10 10 re\nf 1 0 0 rg 10 0 -10 10 re\nf"
    );
}

/// A quarter turn: nothing here is only about mirrors.
#[test]
fn any_matrix_of_the_page_is_applied() {
    let (mut document, page_object) = page(b"q 100 0 0 50 0 0 cm /Im1 Do Q 0 0 100 50 re f");
    let items = everything(&document, page_object);
    let quarter = Affine {
        a: 0.0,
        b: 1.0,
        c: -1.0,
        d: 0.0,
        e: 50.0,
        f: 0.0,
    };

    transform_content(&mut document, page_object, &items, quarter).unwrap();

    let after = read(&document, page_object);
    assert_box(after.images[0].bbox, [0.0, 0.0, 50.0, 100.0]);
    assert_box(after.paths[0].bbox, [0.0, 0.0, 50.0, 100.0]);
}

#[test]
fn a_matrix_that_collapses_or_overflows_writes_nothing() {
    let content = b"0 0 10 10 re f";
    let (mut document, page_object) = page(content);
    let items = everything(&document, page_object);
    let mirror = Affine::mirror_x(5.0);
    for bad in [
        Affine { a: 0.0, ..mirror },
        Affine {
            f: f64::NAN,
            ..mirror
        },
    ] {
        let refused = transform_content(&mut document, page_object, &items, bad);
        let collapses = EditError::NotTransformable(TransformRefusal::Collapses);
        assert_eq!(refused, Err(collapses));
        assert_eq!(bytes(&document, page_object), content);
    }
}

/// A missing second item leaves the first where it was.
#[test]
fn an_item_that_is_not_there_writes_nothing() {
    let content = b"0 0 10 10 re f 90 0 10 10 re f";
    let (mut document, page_object) = page(content);
    let mut items = everything(&document, page_object);
    if let TransformItem::Path(path) = &mut items[1] {
        path.bbox.x += 5.0;
    }
    let refused = transform_content(&mut document, page_object, &items, Affine::mirror_x(50.0));
    assert!(matches!(refused, Err(EditError::ItemNotFound(_))));
    assert_eq!(bytes(&document, page_object), content);
}

fn form_resources() -> Dictionary {
    let mut resources = fixture::image_resources();
    let mut xobjects = (resources.get(b"XObject").and_then(|x| x.as_dict()).cloned()).unwrap();
    let mut form = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Form",
        "BBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
    };
    form.set(
        "Matrix",
        vec![1.into(), 0.into(), 0.into(), 1.into(), 5.into(), 0.into()],
    );
    xobjects.set(
        "Fm1",
        Stream::new(
            form,
            b"q 10 0 0 10 0 0 cm /Im1 Do Q 20 0 10 10 re f".to_vec(),
        ),
    );
    resources.set("XObject", xobjects);
    resources
}

#[test]
fn items_inside_a_form_are_mirrored_in_the_page() {
    let (mut document, page_object) = fixture::document_with_content(b"/Fm1 Do", form_resources());
    let items = everything(&document, page_object);
    assert_eq!(items.len(), 2);

    transform_content(&mut document, page_object, &items, Affine::mirror_x(20.0)).unwrap();

    let after = read(&document, page_object);
    assert_box(after.images[0].bbox, [25.0, 0.0, 10.0, 10.0]);
    assert_box(after.paths[0].bbox, [5.0, 0.0, 10.0, 10.0]);
    assert_placed(&document, page_object, [-10.0, 0.0, 0.0, 10.0, 35.0, 0.0]);
}

/// Both invocations read one stream: mirroring an item of it would take the
/// other one along, and naming both would take each through twice.
#[test]
fn an_item_of_a_form_drawn_twice_is_refused() {
    let (mut document, page_object) =
        fixture::document_with_content(b"/Fm1 Do q 1 0 0 1 100 0 cm /Fm1 Do Q", form_resources());
    let items = everything(&document, page_object);
    assert_eq!(items.len(), 4);
    for item in items {
        let mirror = Affine::mirror_x(20.0);
        let items = [item];
        let offered = transform_offer(&document, page_object, &items);
        assert_eq!(offered, Ok(Err(TransformRefusal::DrawnAgain)));
        let refused = transform_content(&mut document, page_object, &items, mirror);
        let drawn_again = EditError::NotTransformable(TransformRefusal::DrawnAgain);
        assert_eq!(refused, Err(drawn_again));
    }
}

/// Items of the page, of a form and of a form inside it, all in one go: each
/// stream is written once and none of the writes loses another.
#[test]
fn items_of_several_streams_and_nested_forms_are_each_mirrored() {
    let mut resources = form_resources();
    let mut xobjects = (resources.get(b"XObject").and_then(|x| x.as_dict()).cloned()).unwrap();
    let outer = Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        },
        b"40 0 10 10 re f /Fm1 Do 60 0 10 10 re f".to_vec(),
    );
    // Without resources of its own: it reads the page's, `/Fm1` included.
    xobjects.set("Fm2", outer);
    resources.set("XObject", xobjects);
    let streams: [&[u8]; 2] = [
        b"0 100 10 10 re f /Fm2 Do 20 100 10 10 re f",
        b"q 10 0 0 10 80 100 cm /Im1 Do Q",
    ];
    let (mut document, page_object) = fixture::document_with_streams(&streams, resources);
    let before = read(&document, page_object);
    let items = everything(&document, page_object);
    assert_eq!((before.images.len(), before.paths.len()), (2, 5));
    assert_eq!(transform_offer(&document, page_object, &items), Ok(Ok(())));

    transform_content(&mut document, page_object, &items, Affine::mirror_x(100.0)).unwrap();

    let after = read(&document, page_object);
    let boxes = |content: &PageContent| -> Vec<Rect> {
        let images = content.images.iter().map(|image| image.bbox);
        images
            .chain(content.paths.iter().map(|path| path.bbox))
            .collect()
    };
    for (was, is) in boxes(&before).iter().zip(boxes(&after)) {
        assert_box(
            is,
            [200.0 - was.x - was.width, was.y, was.width, was.height],
        );
    }
}

/// A picture and a rectangle turned a quarter and by a third of one, as seen
/// clockwise. The rectangle is written as its four sides and is still one
/// item, under the pen it had.
#[test]
fn what_is_rotated_stays_one_item_each() {
    let content = b"2 w 10 20 40 20 re S q 40 0 0 20 100 20 cm /Im1 Do Q";
    for (degrees, width, height) in [(90.0, 20.0, 40.0), (30.0, 44.641016151378, 37.320508075689)] {
        let (mut document, page_object) = page(content);
        for item in everything(&document, page_object) {
            let mut selection = crate::Selection::default();
            match item {
                TransformItem::Image(item) => selection.images.push(item),
                TransformItem::Path(item) => selection.paths.push(item),
            }
            let Some(pdf_document::Command::TransformContent { items, by }) =
                crate::rotate_selection(&selection, degrees)
            else {
                panic!("an image or a shape turns");
            };
            transform_content(&mut document, page_object, &items, by).unwrap();
        }
        let read = read(&document, page_object);
        assert_eq!((read.images.len(), read.paths.len()), (1, 1));
        let around = |x: f64, y: f64| [x - width / 2.0, y - height / 2.0, width, height];
        assert_box(read.paths[0].bbox, around(30.0, 30.0));
        assert_box(read.images[0].bbox, around(120.0, 30.0));
        assert!(text(&document, page_object).starts_with("2 w "));
        let image = read_located_content(&document, page_object).unwrap().images[0].ctm_at_paint;
        // Its bottom edge points down: clockwise.
        assert!(image.b < 0.0);
    }
}

/// Turns everything on the page by `degrees` clockwise, about `about`.
fn turned(document: &mut Document, page_object: ObjectId, degrees: f64, about: (f64, f64)) {
    let items = everything(document, page_object);
    let by = Affine::rotation(-degrees, about);
    transform_content(document, page_object, &items, by).unwrap();
}

/// How deep the page's `q` nest.
fn depth(document: &Document, page_object: ObjectId) -> usize {
    let (mut now, mut most) = (0usize, 0);
    for operation in crate::parse::lexer::tokenize(&bytes(document, page_object)).unwrap() {
        match operation.operator.as_str() {
            "q" => now += 1,
            "Q" => now -= 1,
            _ => {}
        }
        most = most.max(now);
    }
    assert_eq!(now, 0);
    most
}

/// How wide the line of the one path is across and up the page: the pen, a
/// circle one unit across, under the CTM it is drawn with.
fn pen(document: &Document, page_object: ObjectId) -> (f64, f64) {
    let m = read_located_content(document, page_object).unwrap().paths[0].ctm;
    (m.a.hypot(m.c), m.b.hypot(m.d))
}

/// Forty turns of a picture, and of a line whose pen has to turn with it,
/// nest no deeper than the first.
#[test]
fn many_turns_nest_no_deeper_than_one() {
    let inline: &[u8] = b"q 40 0 0 20 100 20 cm BI /W 1 /H 1 /CS /G /BPC 8 ID \x80 EI Q";
    for (content, first, deep) in [
        (&b"q 40 0 0 20 100 20 cm /Im1 Do Q"[..], 1, 1),
        (inline, 1, 1),
        // A matrix something else is painted under is left alone.
        (b"q 40 0 0 20 100 20 cm /Im1 Do 0 0 1 1 re f Q", 2, 2),
        (b"q 40 0 0 20 100 20 cm /Gs0 gs /Im1 Do Q", 2, 2),
        (b"40 0 0 20 100 20 cm /Im1 Do", 1, 1),
        (b"10 0 0 1 0 0 cm 1 20 m 8 20 l S", 1, 1),
        (b"q 10 0 0 1 0 0 cm 1 20 m 8 20 l S Q", 1, 1),
    ] {
        let name = String::from_utf8_lossy(content).into_owned();
        let (mut document, page_object) = page(content);
        let before = read_located_content(&document, page_object).unwrap();
        turned(&mut document, page_object, 9.0, (120.0, 30.0));
        assert_eq!(depth(&document, page_object), first, "{name}");
        for _ in 1..40 {
            turned(&mut document, page_object, 9.0, (120.0, 30.0));
        }
        assert_eq!(depth(&document, page_object), deep, "{name}");
        // Once round: painted as it was.
        let after = read_located_content(&document, page_object).unwrap();
        let matrices = |content: &LocatedContent| -> Vec<Matrix> {
            let images = content.images.iter().map(|image| image.ctm_at_paint);
            images
                .chain(content.paths.iter().map(|path| path.ctm))
                .collect()
        };
        let boxes = |content: &LocatedContent| -> Vec<Rect> {
            let images = content.images.iter().map(|image| image.item.bbox);
            images
                .chain(content.paths.iter().map(|path| path.item.bbox))
                .collect()
        };
        for (was, is) in matrices(&before).iter().zip(matrices(&after)) {
            for (was, is) in [(was.a, is.a), (was.b, is.b), (was.c, is.c), (was.d, is.d)] {
                assert!((was - is).abs() < 1e-8, "{name}");
            }
        }
        for (was, is) in boxes(&before).iter().zip(boxes(&after)) {
            assert_box(is, [was.x, was.y, was.width, was.height]);
        }
    }
}

/// A move or a resize takes over the picture's own `cm` as well.
#[test]
fn moving_a_picture_nests_no_deeper() {
    let (mut document, page_object) = page(b"q 40 0 0 20 100 20 cm /Im1 Do Q");
    for step in 1..10 {
        let item = read(&document, page_object).images.remove(0);
        let to = Rect {
            x: 10.0 * f64::from(step),
            y: 5.0,
            width: 30.0,
            height: 60.0,
        };
        crate::resize_image(&mut document, page_object, &item, to).unwrap();
        assert_box(
            read(&document, page_object).images[0].bbox,
            [to.x, 5.0, 30.0, 60.0],
        );
    }
    assert_eq!(depth(&document, page_object), 1);
}

/// A line a point thick drawn under a matrix that stretches one way. Turned
/// upright it is a point thick still, and so after what is done to it next:
/// the pen went with it.
#[test]
fn a_line_under_a_stretched_matrix_keeps_its_width_when_turned() {
    let (mut document, page_object) = page(b"10 0 0 1 0 0 cm 1 20 m 8 20 l S");
    // The line lies across, so it is as thick as the pen is tall.
    assert_eq!(pen(&document, page_object), (10.0, 1.0));
    turned(&mut document, page_object, 90.0, (45.0, 20.0));
    let thin = |document: &Document| {
        let (across, up) = pen(document, page_object);
        assert!(
            (across - 1.0).abs() < 1e-9 && (up - 10.0).abs() < 1e-9,
            "{across} {up}"
        );
        let content = read(document, page_object);
        assert_eq!(content.paths.len(), 1);
        content.paths[0].clone()
    };
    let item = thin(&document);
    assert_box(item.bbox, [45.0, -15.0, 0.0, 70.0]);

    // Moved, stretched and mirrored.
    let to = Rect {
        x: 60.0,
        y: 10.0,
        ..item.bbox
    };
    crate::move_path(&mut document, page_object, &item, to).unwrap();
    let item = thin(&document);
    assert_box(item.bbox, [60.0, 10.0, 0.0, 70.0]);
    let to = Rect {
        height: 140.0,
        ..item.bbox
    };
    crate::resize_path(&mut document, page_object, &item, to).unwrap();
    let item = thin(&document);
    assert_box(item.bbox, [60.0, 10.0, 0.0, 140.0]);
    let mirror = Affine::mirror_x(50.0);
    transform_content(
        &mut document,
        page_object,
        &[TransformItem::Path(item)],
        mirror,
    )
    .unwrap();
    assert_box(thin(&document).bbox, [40.0, 10.0, 0.0, 140.0]);
    // A pen at an angle is mirrored with its line.
    turned(&mut document, page_object, 30.0, (40.0, 80.0));
    let tilt = |document: &Document| {
        let m = read_located_content(document, page_object).unwrap().paths[0].ctm;
        m.a * m.b + m.c * m.d
    };
    let before = tilt(&document);
    assert!(before.abs() > 1.0);
    let items = everything(&document, page_object);
    transform_content(&mut document, page_object, &items, mirror).unwrap();
    assert!((tilt(&document) + before).abs() < 1e-6);
}

/// Where the matrix stretches both ways alike, and where nothing is
/// stroked, the points are rewritten and nothing is wrapped.
#[test]
fn a_shape_with_a_round_pen_or_none_is_not_wrapped() {
    for content in [
        &b"2 0 0 2 0 0 cm 1 20 m 8 20 l S"[..],
        b"0 -0.24 0.24 0 0 0 cm 1 20 m 8 20 l S",
        b"10 0 0 1 0 0 cm 1 20 5 5 re f",
    ] {
        let (mut document, page_object) = page(content);
        turned(&mut document, page_object, 30.0, (45.0, 20.0));
        assert_eq!(depth(&document, page_object), 0);
    }
}

use super::*;
use crate::fixture;
use crate::parse::read_page_object_content;
use pdf_document::{PageContent, PageId};

fn page(content: &[u8]) -> (Document, ObjectId) {
    fixture::document_with_content(content, fixture::text_and_image_resources())
}

fn content(document: &Document, page_object: ObjectId) -> PageContent {
    read_page_object_content(document, page_object, PageId(0)).expect("readable page")
}

/// Every item the page paints, bottom to top, named by what it is: a path or
/// an image by the left edge of its box, a run by its text.
fn stacking(document: &Document, page_object: ObjectId) -> Vec<String> {
    let located = read_located_content(document, page_object).expect("readable page");
    let mut items: Vec<((usize, usize), String)> = Vec::new();
    let at = |form: &[crate::parse::FormStep], stream: usize, start: usize| match form.first() {
        Some(step) => (step.stream_index, step.operation_span.start),
        None => (stream, start),
    };
    for run in &located.text_runs {
        if !run.run.text.is_empty() {
            items.push((
                at(&run.form_path, run.stream_index, run.operation_span.start),
                run.run.text.clone(),
            ));
        }
    }
    for image in &located.images {
        items.push((
            at(
                &image.form_path,
                image.stream_index,
                image.operation_span.start,
            ),
            format!("image@{}", image.item.bbox.x),
        ));
    }
    for path in &located.paths {
        items.push((
            at(
                &path.form_path,
                path.stream_index,
                path.operation_span.start,
            ),
            format!("path@{}", path.item.bbox.x),
        ));
    }
    items.sort_by_key(|(at, _)| *at);
    items.into_iter().map(|(_, name)| name).collect()
}

fn paths_named(document: &Document, page_object: ObjectId, x: f64) -> Selection {
    Selection {
        paths: content(document, page_object)
            .paths
            .into_iter()
            .filter(|path| path.bbox.x == x)
            .collect(),
        ..Selection::default()
    }
}

fn run_named(document: &Document, page_object: ObjectId, text: &str) -> Selection {
    Selection {
        runs: content(document, page_object)
            .text_runs
            .into_iter()
            .filter(|run| run.text == text)
            .collect(),
        ..Selection::default()
    }
}

/// Three overlapping squares, painted 10 → 20 → 30.
const THREE: &[u8] =
    b"1 0 0 rg 10 10 50 50 re f 0 1 0 rg 20 20 50 50 re f 0 0 1 rg 30 30 50 50 re f";

fn restacked(content: &[u8], x: f64, to: Restack) -> (Document, ObjectId) {
    let (mut document, page_object) = page(content);
    let selection = paths_named(&document, page_object, x);
    restack_selection(&mut document, page_object, &selection, to).expect("restacked");
    (document, page_object)
}

#[test]
fn forward_goes_past_the_next_overlapping_item_only() {
    let (document, page_object) = restacked(THREE, 10.0, Restack::Forward);
    assert_eq!(
        stacking(&document, page_object),
        ["path@20", "path@10", "path@30"]
    );
}

#[test]
fn backward_goes_under_the_previous_overlapping_item_only() {
    let (document, page_object) = restacked(THREE, 30.0, Restack::Backward);
    assert_eq!(
        stacking(&document, page_object),
        ["path@10", "path@30", "path@20"]
    );
}

#[test]
fn to_front_and_to_back_go_past_everything() {
    let (document, page_object) = restacked(THREE, 10.0, Restack::ToFront);
    assert_eq!(
        stacking(&document, page_object),
        ["path@20", "path@30", "path@10"]
    );
    let (document, page_object) = restacked(THREE, 30.0, Restack::ToBack);
    assert_eq!(
        stacking(&document, page_object),
        ["path@30", "path@10", "path@20"]
    );
}

/// The moved square keeps its colour: its fill is replayed, and the squares
/// painted after its old place keep theirs.
#[test]
fn a_restacked_item_keeps_its_look_and_its_neighbours_keep_theirs() {
    let (document, page_object) = restacked(THREE, 10.0, Restack::ToFront);
    let located = read_located_content(&document, page_object).unwrap();
    let paint_of = |x: f64| {
        let path = located
            .paths
            .iter()
            .find(|path| path.item.bbox.x == x)
            .expect("the square is still there");
        String::from_utf8(path.paint_state.clone()).unwrap()
    };
    assert!(paint_of(10.0).contains("1 0 0 rg"), "{}", paint_of(10.0));
    assert!(paint_of(20.0).contains("0 1 0 rg"), "{}", paint_of(20.0));
    assert!(paint_of(30.0).contains("0 0 1 rg"), "{}", paint_of(30.0));
    // Same boxes as before.
    let (before, before_page) = page(THREE);
    assert_eq!(
        content(&document, page_object)
            .paths
            .iter()
            .map(|path| path.bbox)
            .collect::<Vec<_>>()
            .len(),
        content(&before, before_page).paths.len()
    );
}

#[test]
fn what_would_change_nothing_is_offered_greyed_with_its_reason() {
    let (document, page_object) = page(THREE);
    let top = paths_named(&document, page_object, 30.0);
    assert_eq!(
        restack_offer(&document, page_object, &top).unwrap(),
        [
            Err(RestackRefusal::NothingAbove),
            Ok(()),
            Err(RestackRefusal::AlreadyFront),
            Ok(()),
        ]
    );
    let bottom = paths_named(&document, page_object, 10.0);
    assert_eq!(
        restack_offer(&document, page_object, &bottom).unwrap(),
        [
            Ok(()),
            Err(RestackRefusal::NothingBelow),
            Ok(()),
            Err(RestackRefusal::AlreadyBack),
        ]
    );
    let mut document = document;
    assert_eq!(
        restack_selection(&mut document, page_object, &top, Restack::ToFront),
        Err(EditError::NotRestackable(RestackRefusal::AlreadyFront))
    );
}

/// Forward ignores what is above but does not overlap: the far square is
/// not what it goes past, and with only that above it there is nothing to do.
#[test]
fn forward_ignores_items_above_that_do_not_overlap() {
    let far = b"1 0 0 rg 10 10 50 50 re f 0 0 1 rg 400 400 50 50 re f 0 1 0 rg 20 20 50 50 re f";
    let (document, page_object) = restacked(far, 10.0, Restack::Forward);
    assert_eq!(
        stacking(&document, page_object),
        ["path@400", "path@20", "path@10"]
    );
    let (document, page_object) = page(b"1 0 0 rg 10 10 50 50 re f 0 0 1 rg 400 400 50 50 re f");
    let selection = paths_named(&document, page_object, 10.0);
    assert_eq!(
        restack_offer(&document, page_object, &selection).unwrap()[0],
        Err(RestackRefusal::NothingAbove)
    );
}

/// A run restacked out of a line keeps its place, and the run after it on
/// the same line keeps its own: the removal leaves the advance behind.
#[test]
fn a_run_restacked_out_of_a_line_leaves_the_rest_of_the_line_in_place() {
    let line = b"BT /F1 12 Tf 100 700 Td (Hello) Tj ( world) Tj ET 1 1 0 rg 90 690 200 30 re f";
    let (mut document, page_object) = page(line);
    let before = content(&document, page_object);
    let selection = run_named(&document, page_object, "Hello");
    restack_selection(&mut document, page_object, &selection, Restack::ToFront).unwrap();

    assert_eq!(
        stacking(&document, page_object),
        [" world", "path@90", "Hello"]
    );
    let after = content(&document, page_object);
    for text in ["Hello", " world"] {
        let bbox = |content: &PageContent| {
            content
                .text_runs
                .iter()
                .find(|run| run.text == text)
                .map(|run| run.bbox)
                .unwrap()
        };
        let (was, is) = (bbox(&before), bbox(&after));
        assert!(
            (was.x - is.x).abs() < 1e-6 && (was.y - is.y).abs() < 1e-6,
            "{text}"
        );
    }
}

/// A multi-selection keeps its own order and goes past what overlaps any of
/// its members.
#[test]
fn a_selection_keeps_its_own_order() {
    let (mut document, page_object) = page(THREE);
    let paths = content(&document, page_object).paths;
    let selection = Selection {
        paths: paths
            .into_iter()
            .filter(|path| path.bbox.x != 30.0)
            .collect(),
        ..Selection::default()
    };
    restack_selection(&mut document, page_object, &selection, Restack::Forward).unwrap();
    assert_eq!(
        stacking(&document, page_object),
        ["path@30", "path@10", "path@20"]
    );
}

/// An item painted under a clip is repainted under the same clip, and a
/// place the clip is still open is not where it goes past the clip's end.
#[test]
fn a_clip_travels_with_the_item() {
    let clipped = b"q 0 0 40 40 re W n 1 0 0 rg 10 10 50 50 re f Q 0 0 1 rg 20 20 50 50 re f";
    let (document, page_object) = restacked(clipped, 10.0, Restack::Forward);
    assert_eq!(stacking(&document, page_object), ["path@20", "path@10"]);
    let located = read_located_content(&document, page_object).unwrap();
    let bytes: Vec<u8> = located
        .streams
        .iter()
        .flat_map(|stream| stream.bytes.clone())
        .collect();
    let text = String::from_utf8(bytes).unwrap();
    assert_eq!(text.matches("re W n").count(), 2, "{text}");
}

/// An alpha the item was painted under comes with it; one it was not is
/// never inherited.
#[test]
fn a_gs_is_replayed_and_never_inherited() {
    let (mut document, page_object) =
        page(b"q /GS1 gs 1 0 0 rg 10 10 50 50 re f Q 0 0 1 rg 20 20 50 50 re f");
    let selection = paths_named(&document, page_object, 10.0);
    restack_selection(&mut document, page_object, &selection, Restack::ToFront).unwrap();
    let located = read_located_content(&document, page_object).unwrap();
    let red = located
        .paths
        .iter()
        .find(|path| path.item.bbox.x == 10.0)
        .unwrap();
    let blue = located
        .paths
        .iter()
        .find(|path| path.item.bbox.x == 20.0)
        .unwrap();
    assert!(String::from_utf8_lossy(&red.paint_state).contains("/GS1 gs"));

    // Sending the blue square under the red one must not land it inside the
    // red one's `gs`.
    let (mut document, page_object) = page(b"q /GS1 gs 1 0 0 rg 10 10 50 50 re f 0 0 1 rg 30 30 50 50 re f Q 0 1 0 rg 20 20 50 50 re f");
    let selection = paths_named(&document, page_object, 20.0);
    restack_selection(&mut document, page_object, &selection, Restack::Backward).unwrap();
    let located = read_located_content(&document, page_object).unwrap();
    let green = located
        .paths
        .iter()
        .find(|path| path.item.bbox.x == 20.0)
        .unwrap();
    assert!(!String::from_utf8_lossy(&green.paint_state).contains("gs"));
    assert_eq!(
        stacking(&document, page_object),
        ["path@20", "path@10", "path@30"]
    );
    let _ = blue;
}

#[test]
fn marked_content_and_forms_are_refused_with_a_reason() {
    let (document, page_object) =
        page(b"/P <</MCID 0>> BDC 1 0 0 rg 10 10 50 50 re f EMC 0 0 1 rg 20 20 50 50 re f");
    let selection = paths_named(&document, page_object, 10.0);
    assert_eq!(
        restack_offer(&document, page_object, &selection).unwrap(),
        [Err(RestackRefusal::MarkedContent); 4]
    );
}

#[test]
fn text_shown_with_the_spacing_operator_is_refused() {
    let (document, page_object) =
        page(b"BT /F1 12 Tf 14 TL 100 700 Td 1 2 (Hello) \" ET 90 690 200 30 re f");
    let selection = run_named(&document, page_object, "Hello");
    assert_eq!(
        restack_offer(&document, page_object, &selection).unwrap()[2],
        Err(RestackRefusal::SpacingOperator)
    );
}

#[test]
fn an_image_restacks_like_any_item() {
    let (mut document, page_object) =
        page(b"q 50 0 0 50 10 10 cm /Im1 Do Q 0 0 1 rg 20 20 50 50 re f");
    let images = content(&document, page_object).images;
    let selection = Selection {
        images,
        ..Selection::default()
    };
    restack_selection(&mut document, page_object, &selection, Restack::Forward).unwrap();
    assert_eq!(stacking(&document, page_object), ["path@20", "image@10"]);
    let image = &content(&document, page_object).images[0];
    assert!((image.bbox.width - 50.0).abs() < 1e-6 && (image.bbox.x - 10.0).abs() < 1e-6);
}

/// A page that ends with a clip still open is closed into a `q … Q` of its
/// own, so a piece sent to the front is not clipped by it.
#[test]
fn to_front_closes_what_the_page_leaves_open() {
    let open = b"1 0 0 rg 10 10 50 50 re f 0 0 1 rg 20 20 50 50 re f 0 0 30 30 re W n";
    let (document, page_object) = restacked(open, 10.0, Restack::ToFront);
    assert_eq!(stacking(&document, page_object), ["path@20", "path@10"]);
    let contents = document
        .get_dictionary(page_object)
        .unwrap()
        .get(b"Contents")
        .unwrap()
        .as_array()
        .unwrap()
        .len();
    assert_eq!(contents, 3, "a stream in front, the page's, and the piece");
}

/// The transform a page leaves in effect is cancelled: the item lands where
/// it was.
#[test]
fn a_restacked_item_lands_where_it_was_under_any_transform() {
    let scaled = b"0 0 1 rg 20 20 50 50 re f q 2 0 0 2 0 0 cm 1 0 0 rg 5 5 25 25 re f Q 2 0 0 2 0 0 cm 0 1 0 rg 15 15 10 10 re f";
    let (mut document, page_object) = page(scaled);
    let before = content(&document, page_object).paths;
    let selection = paths_named(&document, page_object, 20.0);
    restack_selection(&mut document, page_object, &selection, Restack::ToFront).unwrap();
    let after = content(&document, page_object).paths;
    let moved = after
        .iter()
        .find(|path| (path.bbox.x - 20.0).abs() < 1e-6)
        .unwrap();
    let was = before.iter().find(|path| path.bbox.x == 20.0).unwrap();
    assert!((moved.bbox.width - was.bbox.width).abs() < 1e-6);
    assert!((moved.bbox.y - was.bbox.y).abs() < 1e-6);
}

#[test]
fn an_item_inside_a_form_xobject_is_refused() {
    use lopdf::{dictionary, Stream};
    let mut resources = fixture::helvetica_resources();
    resources.set(
        "XObject",
        dictionary! {
            "Fm1" => Stream::new(
                dictionary! {
                    "Type" => "XObject",
                    "Subtype" => "Form",
                    "BBox" => vec![0.into(), 0.into(), 200.into(), 200.into()],
                },
                b"1 0 0 rg 10 10 50 50 re f".to_vec(),
            ),
        },
    );
    let (document, page_object) =
        fixture::document_with_content(b"/Fm1 Do 0 0 1 rg 20 20 50 50 re f", resources);
    let selection = paths_named(&document, page_object, 10.0);
    assert_eq!(
        restack_offer(&document, page_object, &selection).unwrap(),
        [Err(RestackRefusal::InForm); 4]
    );
    // The form is an item of its own to what sits beside it.
    let blue = paths_named(&document, page_object, 20.0);
    assert_eq!(
        restack_offer(&document, page_object, &blue).unwrap()[1],
        Ok(())
    );
}

/// The underline this crate draws under a run goes where the run goes.
#[test]
fn an_underline_travels_with_its_run() {
    use pdf_document::TextRunLook;
    let (mut document, page_object) =
        page(b"BT /F1 12 Tf 100 700 Td (Hello) Tj ET 1 1 0 rg 90 690 200 30 re f");
    let run = content(&document, page_object).text_runs[0].clone();
    let plain = TextRunLook::default();
    crate::restyle_text_run(
        &mut document,
        page_object,
        &run,
        plain,
        TextRunLook {
            underline: true,
            ..plain
        },
    )
    .unwrap();
    let selection = run_named(&document, page_object, "Hello");
    // The line is painted last, but the run is what is covered.
    restack_selection(&mut document, page_object, &selection, Restack::Forward).unwrap();

    let order = stacking(&document, page_object);
    assert_eq!(
        order.first().map(String::as_str),
        Some("path@90"),
        "{order:?}"
    );
    assert_eq!(order.len(), 3, "{order:?}");
    let located = read_located_content(&document, page_object).unwrap();
    let run = resolve_text_run(&located, &content(&document, page_object).text_runs[0]).unwrap();
    assert_eq!(
        decoration::of_run(&decoration::find(&located), run).len(),
        1
    );
}

/// A resource name is written back escaped, or the item would paint nothing.
#[test]
fn an_escaped_resource_name_survives() {
    let mut resources = fixture::text_and_image_resources();
    for (category, old, new) in [("XObject", "Im1", "My Im"), ("Font", "F1", "My F")] {
        let entries = resources.get_mut(category.as_bytes()).unwrap();
        let entries = entries.as_dict_mut().unwrap();
        let value = entries.get(old.as_bytes()).unwrap().clone();
        entries.set(new, value);
    }
    let (mut document, page_object) = fixture::document_with_content(
        b"q 50 0 0 50 10 10 cm /My#20Im Do Q BT /My#20F 12 Tf 20 20 Td (Hi) Tj ET 0 0 1 rg 15 15 50 50 re f",
        resources,
    );
    let before = content(&document, page_object);
    let selection = Selection {
        runs: before.text_runs.clone(),
        images: before.images.clone(),
        ..Selection::default()
    };
    restack_selection(&mut document, page_object, &selection, Restack::ToFront).unwrap();
    let after = content(&document, page_object);
    assert_eq!(after.images[0].source, before.images[0].source);
    assert_eq!(after.text_runs[0].text, "Hi");
}

/// A soft mask is set under the transform it was set under, not the item's.
#[test]
fn a_soft_mask_keeps_its_transform() {
    let mut resources = fixture::text_and_image_resources();
    let masked = lopdf::dictionary! { "SMask" => lopdf::dictionary! { "S" => "Alpha" } };
    resources.set("ExtGState", lopdf::dictionary! { "GM" => masked });
    let (mut document, page_object) = fixture::document_with_content(
        b"q 2 0 0 2 0 0 cm /GM gs 5 0 0 5 7 7 cm 0 0 9 9 re f Q 0 0 1 rg 15 15 50 50 re f",
        resources,
    );
    let selection = paths_named(&document, page_object, 14.0);
    restack_selection(&mut document, page_object, &selection, Restack::ToFront).unwrap();
    let located = read_located_content(&document, page_object).unwrap();
    let walk = Walk::of(&document, page_object, &located.streams).unwrap();
    let set = located
        .streams
        .iter()
        .enumerate()
        .find_map(|(index, stream)| {
            let at = stream
                .bytes
                .windows(6)
                .position(|bytes| bytes == b"/GM gs")?;
            // The first one is the page's own, left where it was.
            let again = stream.bytes[at + 1..]
                .windows(6)
                .position(|b| b == b"/GM gs");
            (index > 0 || again.is_some()).then(|| walk.at(index, again.map_or(at, |n| at + 1 + n)))
        });
    let ctm = set.expect("the mask is replayed").ctm;
    assert!((ctm.a - 2.0).abs() < 1e-6 && ctm.e.abs() < 1e-6, "{ctm:?}");
}

/// Text that clips what follows it cannot leave: the clip would go with it.
#[test]
fn text_that_makes_a_clip_is_refused() {
    let (document, page_object) =
        page(b"q BT /F1 12 Tf 7 Tr 10 10 Td (Hi) Tj ET 0 0 60 60 re f Q 1 0 0 rg 5 5 50 50 re f");
    let selection = run_named(&document, page_object, "Hi");
    let offer = restack_offer(&document, page_object, &selection).unwrap();
    assert_eq!(offer, [Err(RestackRefusal::TextClip); 4]);
}

/// Put back inside a transform with no exact decimal inverse, an item is
/// still where a later edit looks for it.
#[test]
fn a_restack_past_a_scaled_image_does_not_drift() {
    let (mut document, page_object) =
        page(b"q 200 0 0 150 50 150 cm /Im1 Do Q q 300 0 0 170 100 100 cm /Im1 Do Q");
    let held = content(&document, page_object).images[0].clone();
    let selection = Selection {
        images: vec![held.clone()],
        ..Selection::default()
    };
    restack_selection(&mut document, page_object, &selection, Restack::Forward).unwrap();
    let located = read_located_content(&document, page_object).unwrap();
    assert!(resolve_image(&located, &held).is_ok(), "found again");
}

/// Operators written without a space between them stay apart.
#[test]
fn a_compact_next_line_run_leaves_its_neighbours() {
    let (mut document, page_object) =
        page(b"BT /F1 12 Tf 14 TL 20 100 Td (a)'(b)'(c)' ET 0 0 1 rg 15 15 50 90 re f");
    let selection = run_named(&document, page_object, "b");
    restack_selection(&mut document, page_object, &selection, Restack::ToFront).unwrap();
    let order = stacking(&document, page_object);
    assert_eq!(order, ["a", "c", "path@15", "b"]);
}

/// A `Q` with nothing to restore does not close the `q` put around the page.
#[test]
fn a_stray_restore_does_not_open_the_wrap() {
    let stray = b"2 0 0 2 0 0 cm 1 0 0 rg 5 5 25 25 re f Q 0 0 1 rg 10 10 25 25 re f 0 0 15 15 re W n 0 1 0 rg 12 12 1 1 re f";
    let (document, page_object) = restacked(stray, 10.0, Restack::ToFront);
    assert_eq!(
        stacking(&document, page_object),
        ["path@20", "path@24", "path@10"]
    );
    let located = read_located_content(&document, page_object).unwrap();
    let walk = Walk::of(&document, page_object, &located.streams).unwrap();
    let red = located.paths.last().unwrap();
    let state = walk.at(red.stream_index, red.operation_span.start);
    assert_eq!(walk.clips_of(state.clip).len(), 0, "not clipped");
}

const YELLOW: [f64; 3] = [1.0, 1.0, 0.0];

/// "Hello" given a background, and selected with its box or without. `/GS1` is
/// half transparent.
fn with_background(source: &[u8], box_too: bool) -> (Document, ObjectId, Selection) {
    let mut resources = fixture::helvetica_resources();
    let states = lopdf::dictionary! { "GS1" => lopdf::dictionary! { "ca" => 0.5 } };
    resources.set("ExtGState", states);
    let (mut document, page_object) = fixture::document_with_content(source, resources);
    let run = run_named(&document, page_object, "Hello").runs.remove(0);
    crate::set_text_run_background(&mut document, page_object, &run, Some(YELLOW)).unwrap();
    let mut selection = run_named(&document, page_object, "Hello");
    if box_too {
        selection.paths = paths_named(&document, page_object, 100.0).paths;
        assert_eq!(selection.paths.len(), 1);
    }
    (document, page_object, selection)
}

#[test]
fn a_background_travels_with_its_run() {
    let source = b"1 0 0 rg 90 690 200 30 re f 0 1 0 rg 91 690 200 30 re f 0 g \
        BT /F1 12 Tf 100 700 Td (Hello) Tj ET 92 690 200 30 re S 93 690 200 30 re S";
    for (to, place) in [
        (Restack::Forward, 3),
        (Restack::Backward, 1),
        (Restack::ToFront, 4),
        (Restack::ToBack, 0),
    ] {
        for box_too in [false, true] {
            let (mut document, page_object, selection) = with_background(source, box_too);
            let before = content(&document, page_object);
            let offer = restack_offer(&document, page_object, &selection);
            assert_eq!(offer, Ok([Ok(()); 4]));
            restack_selection(&mut document, page_object, &selection, to).unwrap();

            let mut expected = vec!["path@90", "path@91", "path@92", "path@93"];
            expected.splice(place..place, ["path@100", "Hello"]);
            let order = stacking(&document, page_object);
            assert_eq!(order, expected, "{to:?} {box_too}");
            let run = content(&document, page_object).text_runs.remove(0);
            assert_eq!(run.bbox, before.text_runs[0].bbox);
            let colour = crate::text_run_background(&document, page_object, &run);
            assert_eq!(colour, Ok(Some(YELLOW)));
        }
    }
}

#[test]
fn a_background_named_without_its_run_is_refused() {
    let source = b"BT /F1 12 Tf 100 700 Td (Hello) Tj ET 92 690 200 30 re S";
    let (document, page_object, mut selection) = with_background(source, true);
    selection.runs.clear();
    let offer = restack_offer(&document, page_object, &selection);
    assert_eq!(offer, Ok([Err(RestackRefusal::MarkedContent); 4]));
}

/// The colour is painted before the `gs` or the clip of its text, so it has no
/// place under those: the two go past all of it, not just past the next item.
#[test]
fn a_background_is_not_restacked_under_what_only_its_run_is_in() {
    let (text, above) = (
        "/F1 12 Tf 100 700 Td (Hello) Tj ET",
        "92 690 200 30 re S 93 690 200 30 re S",
    );
    for source in [
        format!("0 g 101 698 20 1 re f BT /GS1 gs {text} {above}"),
        format!("0 g 101 698 20 1 re f q 0 0 600 790 re W n BT {text} {above} Q"),
    ] {
        let (mut document, page_object, selection) = with_background(source.as_bytes(), false);
        restack_selection(&mut document, page_object, &selection, Restack::Forward).unwrap();
        let order = ["path@101", "path@92", "path@93", "path@100", "Hello"];
        assert_eq!(stacking(&document, page_object), order, "{source}");
        let located = read_located_content(&document, page_object).unwrap();
        let own = (located.paths.iter()).find(|path| path.item.bbox.x == 100.0);
        assert!(!String::from_utf8_lossy(&own.unwrap().paint_state).contains("GS1"));
    }
}

/// The same the other way: under all that is in the clip with the text.
#[test]
fn a_background_sent_backward_leaves_the_clip_of_its_run() {
    let source = b"0 g 101 698 20 1 re f q 0 0 600 790 re W n \
        92 690 200 30 re S 93 690 200 30 re S BT /F1 12 Tf 100 700 Td (Hello) Tj ET Q";
    let (mut document, page_object, selection) = with_background(source, false);
    restack_selection(&mut document, page_object, &selection, Restack::Backward).unwrap();
    assert_eq!(
        stacking(&document, page_object),
        ["path@101", "path@100", "Hello", "path@92", "path@93"]
    );
}

/// Text whited out, and other text with a background written in its place.
#[test]
fn a_background_is_not_of_the_text_painted_before_it() {
    let source = b"BT /F1 12 Tf 100 700 Td (Old) Tj ET 1 g 90 680 200 40 re f 0 g \
        BT /F1 12 Tf 100 700 Td (Hello) Tj ET";
    let (mut document, page_object, _) = with_background(source, false);
    let old = run_named(&document, page_object, "Old");
    let colour = crate::text_run_background(&document, page_object, &old.runs[0]);
    assert_eq!(colour, Ok(None));

    let mut deleted = document.clone();
    crate::remove_text_run(&mut deleted, page_object, &old.runs[0]).unwrap();
    let order = stacking(&deleted, page_object);
    assert_eq!(order, ["path@90", "path@100", "Hello"]);
    restack_selection(&mut document, page_object, &old, Restack::ToFront).unwrap();
    let order = stacking(&document, page_object);
    assert_eq!(order, ["path@90", "path@100", "Hello", "Old"]);
}

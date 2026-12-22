//! Re-finding a set of items across a rewrite, both ways.

use super::*;
use pdf_document::{ContentItemId, FontKind, ImageSource, PageId, PathPaint, Rect};

fn rect(x: f64, y: f64) -> Rect {
    Rect {
        x,
        y,
        width: 40.0,
        height: 12.0,
    }
}

fn run(id: u64, text: &str, x: f64, y: f64) -> TextRun {
    TextRun {
        id: ContentItemId(id),
        page: PageId(0),
        bbox: rect(x, y),
        resource_font_name: "F1".to_string(),
        font_kind: FontKind::Standard14,
        text: text.to_string(),
    }
}

fn image(id: u64, name: &str, x: f64, y: f64) -> ImageItem {
    ImageItem {
        id: ContentItemId(id),
        page: PageId(0),
        bbox: rect(x, y),
        source: ImageSource::Resource(name.to_string()),
    }
}

fn path(id: u64, x: f64, y: f64) -> PathItem {
    PathItem {
        id: ContentItemId(id),
        page: PageId(0),
        bbox: rect(x, y),
        paint: PathPaint::Stroke,
    }
}

fn page(text_runs: Vec<TextRun>, images: Vec<ImageItem>, paths: Vec<PathItem>) -> PageContent {
    PageContent {
        text_runs,
        images,
        paths,
    }
}

fn held() -> Selection {
    Selection {
        runs: vec![run(1, "cell", 10.0, 20.0)],
        images: vec![image(1, "Im1", 100.0, 20.0)],
        paths: vec![path(1, 10.0, 200.0)],
    }
}

/// Renumbered, a hair away, on a page the reopened file numbers anew: every
/// member is found, in the order it was held.
#[test]
fn a_selection_is_followed_to_the_items_of_the_new_base() {
    let mut text = run(7, "cell", 10.4, 20.0);
    text.page = PageId(5);
    let new = page(
        vec![run(3, "other", 10.0, 20.0), text.clone()],
        vec![image(9, "Im1", 100.0, 20.0)],
        vec![path(4, 10.0, 200.0), path(5, 300.0, 200.0)],
    );

    let followed = follow_selection(&held(), &new).expect("every member is there");

    assert_eq!(followed.runs, [vec![text]]);
    assert_eq!(followed.images, [image(9, "Im1", 100.0, 20.0)]);
    assert_eq!(followed.paths, [path(4, 10.0, 200.0)]);
}

#[test]
fn one_member_not_found_fails_the_whole_selection() {
    let new = page(
        vec![run(7, "cell", 10.0, 20.0)],
        vec![image(9, "Im1", 100.0, 20.0)],
        Vec::new(),
    );
    assert_eq!(follow_selection(&held(), &new), None);
}

#[test]
fn two_lookalikes_at_one_spot_are_not_guessed_between() {
    let new = page(
        vec![run(7, "cell", 10.0, 20.0)],
        vec![image(9, "Im1", 100.0, 20.0)],
        vec![path(4, 10.0, 200.0), path(5, 10.5, 200.0)],
    );
    assert_eq!(follow_selection(&held(), &new), None);
}

/// Each finds one candidate, but the same one: only one of them can be it.
#[test]
fn two_members_never_share_one_item() {
    let held = Selection {
        paths: vec![path(1, 10.0, 200.0), path(2, 11.0, 200.0)],
        ..Selection::default()
    };
    let new = page(Vec::new(), Vec::new(), vec![path(4, 10.5, 200.0)]);
    assert_eq!(follow_selection(&held, &new), None);
}

/// A line written in two fonts is one held run and two runs of the base.
fn split_line() -> (TextRun, [TextRun; 2]) {
    let mut fallback = run(8, "ő", 50.0, 20.0);
    fallback.resource_font_name = "VFb1.F1".to_string();
    (
        run(1, "cellő", 10.0, 20.0),
        [run(7, "cell", 10.0, 20.0), fallback],
    )
}

#[test]
fn a_run_written_as_several_is_followed_to_all_of_them() {
    let (whole, pieces) = split_line();
    let held = Selection {
        runs: vec![whole],
        ..Selection::default()
    };
    let new = page(pieces.to_vec(), Vec::new(), Vec::new());
    let followed = follow_selection(&held, &new).expect("the line is there");
    assert_eq!(followed.runs, [pieces.to_vec()]);
}

/// The way back: a paste's image is named by its clip before the write and
/// by the page after it, which only the forward rule knows.
#[test]
fn a_selection_is_traced_back_to_the_items_it_was_written_from() {
    let pasted = image(pdf_edit::PENDING_ITEM_ID_BASE, "Im1", 100.0, 20.0);
    let old = page(
        vec![run(2, "cell", 10.0, 20.0), run(3, "other", 10.0, 90.0)],
        vec![pasted.clone()],
        vec![path(6, 10.0, 200.0)],
    );
    let new = page(
        vec![run(1, "cell", 10.0, 20.0)],
        vec![image(1, "VClip1", 100.0, 20.0)],
        vec![path(1, 10.0, 200.0)],
    );
    let held = Selection {
        images: new.images.clone(),
        ..held()
    };

    let traced = trace_selection(&held, &old, &new).expect("every member came from one item");

    assert_eq!(traced.runs, [vec![run(2, "cell", 10.0, 20.0)]]);
    assert_eq!(traced.images, [pasted]);
    assert_eq!(traced.paths, [path(6, 10.0, 200.0)]);
}

#[test]
fn a_whole_split_line_is_traced_to_its_run_and_half_of_one_is_not() {
    let (whole, pieces) = split_line();
    let old = page(vec![whole.clone()], Vec::new(), Vec::new());
    let new = page(pieces.to_vec(), Vec::new(), Vec::new());
    let of = |runs: &[TextRun]| Selection {
        runs: runs.to_vec(),
        ..Selection::default()
    };
    let traced = trace_selection(&of(&pieces), &old, &new).expect("the whole line");
    assert_eq!(traced.runs, [vec![whole.clone()], vec![whole]]);
    assert_eq!(trace_selection(&of(&pieces[..1]), &old, &new), None);
}

#[test]
fn a_member_two_items_could_have_become_is_not_traced() {
    let old = page(
        Vec::new(),
        Vec::new(),
        vec![path(1, 10.0, 200.0), path(2, 11.0, 200.0)],
    );
    let new = page(Vec::new(), Vec::new(), vec![path(4, 10.5, 200.0)]);
    let held = Selection {
        paths: new.paths.clone(),
        ..Selection::default()
    };
    assert_eq!(trace_selection(&held, &old, &new), None);
}

fn sized(id: u64, width: f64, height: f64) -> PathItem {
    let mut path = path(id, 100.0, 300.0);
    path.bbox.width = width;
    path.bbox.height = height;
    path
}

fn paths(paths: &[PathItem]) -> Selection {
    Selection {
        paths: paths.to_vec(),
        ..Selection::default()
    }
}

/// `held` on a page that holds `items`, renumbered: followed there and
/// traced back again.
fn assert_told_apart(held: &[PathItem], written: &[PathItem]) {
    let old = page(Vec::new(), Vec::new(), held.to_vec());
    let new = page(Vec::new(), Vec::new(), written.to_vec());
    for (held, written) in held.iter().zip(written) {
        let one = |path: &PathItem| paths(std::slice::from_ref(path));
        let followed = follow_selection(&one(held), &new).expect("it is there");
        assert_eq!(followed.paths, std::slice::from_ref(written));
        let traced = trace_selection(&one(written), &old, &new).expect("it came from one");
        assert_eq!(traced.paths, std::slice::from_ref(held));
    }
}

/// A table's bottom and left rules start at one corner.
#[test]
fn shapes_at_one_corner_are_told_apart_by_their_size() {
    assert_told_apart(
        &[sized(1, 300.0, 0.0), sized(2, 0.0, 200.0)],
        &[sized(7, 300.0, 0.0), sized(8, 0.0, 200.0)],
    );
}

/// Sizes a couple of points apart are different sizes on a small shape, and
/// a rounded coordinate is the same size on a large one.
#[test]
fn size_tells_small_shapes_apart_and_forgives_rounding_on_large_ones() {
    assert_told_apart(
        &[sized(1, 1.0, 1.0), sized(2, 2.0, 2.0)],
        &[sized(7, 1.0, 1.0), sized(8, 2.0, 2.0)],
    );
    assert_told_apart(
        &[sized(1, 5000.0, 0.0), sized(2, 0.0, 5000.0)],
        &[sized(7, 5000.9, 0.0), sized(8, 0.0, 4999.1)],
    );
}

#[test]
fn a_shape_of_another_size_is_not_the_one_held() {
    let new = page(Vec::new(), Vec::new(), vec![sized(8, 0.0, 200.0)]);
    let held = paths(&[sized(1, 300.0, 0.0)]);
    assert_eq!(follow_selection(&held, &new), None);
}

#[test]
fn twins_of_one_size_are_still_not_guessed_between() {
    let new = page(
        Vec::new(),
        Vec::new(),
        vec![sized(7, 300.0, 0.0), sized(8, 300.0, 0.0)],
    );
    let held = paths(&[sized(1, 300.0, 0.0)]);
    assert_eq!(follow_selection(&held, &new), None);
}

/// The same word set twice from one origin, in two sizes. Alone, a run
/// whose width the pending read could only estimate is still found.
#[test]
fn runs_with_one_text_and_origin_are_told_apart_by_their_size() {
    let set = |id: u64, width: f64, height: f64| {
        let mut run = run(id, "Total", 10.0, 20.0);
        run.bbox.width = width;
        run.bbox.height = height;
        run
    };
    let runs = |runs: &[TextRun]| Selection {
        runs: runs.to_vec(),
        ..Selection::default()
    };
    let old = page(
        vec![set(1, 40.0, 12.0), set(2, 80.0, 24.0)],
        Vec::new(),
        Vec::new(),
    );
    let new = page(
        vec![set(7, 80.0, 24.0), set(8, 40.0, 12.0)],
        Vec::new(),
        Vec::new(),
    );

    let followed = follow_selection(&runs(&old.text_runs), &new).expect("both are there");
    assert_eq!(
        followed.runs,
        [
            vec![new.text_runs[1].clone()],
            vec![new.text_runs[0].clone()]
        ]
    );
    let traced = trace_selection(&runs(&new.text_runs), &old, &new).expect("both came from one");
    assert_eq!(
        traced.runs,
        [
            vec![old.text_runs[1].clone()],
            vec![old.text_runs[0].clone()]
        ]
    );

    let twins = page(vec![set(7, 40.0, 12.0), set(8, 40.0, 12.0)], vec![], vec![]);
    assert_eq!(follow_selection(&runs(&old.text_runs[..1]), &twins), None);

    let estimated = page(vec![set(7, 47.0, 12.0)], Vec::new(), Vec::new());
    assert!(follow_selection(&runs(&old.text_runs[..1]), &estimated).is_some());
}

/// A paste keeps its clip's name for an image until it is written, and that
/// can be the name of the image it was pasted over.
#[test]
fn a_pasted_image_is_not_taken_for_one_already_there_under_its_name() {
    let pasted = image(pdf_edit::PENDING_ITEM_ID_BASE, "Im1", 100.0, 20.0);
    let original = image(1, "Im1", 100.0, 20.0);
    let images = |images: &[ImageItem]| Selection {
        images: images.to_vec(),
        ..Selection::default()
    };
    let new = page(
        Vec::new(),
        vec![
            image(1, "Im1", 100.0, 20.0),
            image(2, "VClip1", 100.0, 20.0),
        ],
        Vec::new(),
    );

    assert_eq!(follow_selection(&images(&[pasted]), &new), None);
    let followed = follow_selection(&images(&[original]), &new).expect("its name is its own");
    assert_eq!(followed.images, new.images[..1]);
}

/// Asked one by one, an item that cannot be told takes no other with it.
#[test]
fn items_are_followed_each_on_its_own() {
    let held = Selection {
        runs: vec![run(1, "cell", 10.0, 20.0), run(2, "gone", 10.0, 60.0)],
        images: vec![image(1, "Im1", 100.0, 20.0)],
        paths: vec![path(1, 10.0, 200.0), path(2, 300.0, 200.0)],
    };
    let now = page(
        vec![run(7, "cell", 10.1, 20.0)],
        vec![image(8, "Im1", 100.0, 20.1)],
        // Two alike where the first shape was.
        vec![
            path(3, 10.0, 200.0),
            path(4, 10.0, 200.0),
            path(5, 300.0, 200.0),
        ],
    );
    let found = follow_items(&held, &Ranks::default(), &now);
    let ids = |runs: &Option<Vec<TextRun>>| {
        runs.as_ref()
            .map(|runs| runs.iter().map(|run| run.id.0).collect::<Vec<_>>())
    };
    assert_eq!(
        found.runs.iter().map(ids).collect::<Vec<_>>(),
        [Some(vec![7]), None]
    );
    assert_eq!(found.images[0].as_ref().map(|image| image.id.0), Some(8));
    let paths = found.paths.iter().map(|path| path.as_ref().map(|p| p.id.0));
    assert_eq!(paths.collect::<Vec<_>>(), [None, Some(5)]);
    assert_eq!(follow_selection(&held, &now), None);
}

/// Two items that would both be the one left are neither.
#[test]
fn an_item_claimed_twice_is_nobody_s() {
    let held = Selection {
        paths: vec![
            path(1, 10.0, 200.0),
            path(2, 11.0, 200.0),
            path(3, 300.0, 200.0),
        ],
        ..Selection::default()
    };
    let now = page(
        Vec::new(),
        Vec::new(),
        vec![path(5, 10.5, 200.0), path(6, 300.0, 200.0)],
    );
    let found = follow_items(&held, &Ranks::default(), &now).paths;
    assert_eq!((found[0].as_ref(), found[1].as_ref()), (None, None));
    assert_eq!(found[2].as_ref().map(|path| path.id.0), Some(6));
}

/// The way back, one by one too.
#[test]
fn items_are_traced_each_on_its_own() {
    let old = page(
        vec![run(1, "cell", 10.0, 20.0)],
        Vec::new(),
        vec![
            path(1, 10.0, 200.0),
            path(2, 10.0, 200.0),
            path(3, 300.0, 200.0),
        ],
    );
    let new = page(
        vec![run(4, "cell", 10.0, 20.0)],
        Vec::new(),
        vec![path(8, 10.0, 200.0), path(9, 300.0, 200.0)],
    );
    let held = Selection {
        runs: new.text_runs.clone(),
        paths: new.paths.clone(),
        ..Selection::default()
    };
    let found = trace_items(&held, &old, &new, &PaintOrder::default());
    assert_eq!(found.runs[0].as_ref().map(|runs| runs[0].id.0), Some(1));
    let paths = found.paths.iter().map(|path| path.as_ref().map(|p| p.id.0));
    assert_eq!(paths.collect::<Vec<_>>(), [None, Some(3)]);
}

/// The order of a page no edit in the queue changes.
fn unchanged() -> PaintOrder {
    PaintOrder::of(&pdf_document::Document::default(), PageId(0))
}

/// Exact twins are told by the order they are painted in, both ways, while
/// there are as many as there were.
#[test]
fn twins_are_told_by_their_order_where_it_is_kept() {
    let copy = |index| pdf_edit::pending_item_id(index, 0).0;
    let old = page(
        vec![run(1, "cell", 10.0, 20.0), run(copy(0), "cell", 10.0, 20.0)],
        vec![
            image(1, "Im1", 100.0, 20.0),
            image(2, "Im1", 100.0, 20.0),
            image(copy(0), "Im1", 100.0, 20.0),
        ],
        vec![path(1, 10.0, 200.0), path(copy(0), 10.0, 200.0)],
    );
    // Written a hair to the left, which is not the order that counts.
    let new = page(
        vec![run(1, "cell", 10.0, 20.0), run(2, "cell", 9.9, 20.0)],
        vec![
            image(1, "Im1", 100.0, 20.0),
            image(2, "Im1", 100.0, 20.0),
            image(3, "VClip1", 99.9, 20.0),
        ],
        vec![path(4, 10.0, 200.0), path(5, 9.9, 200.0)],
    );
    let all = |page: &PageContent| Selection {
        runs: page.text_runs.clone(),
        images: page.images.clone(),
        paths: page.paths.clone(),
    };
    let (held, written) = (all(&old), all(&new));

    let ranks = Ranks::of(&held, &old, true, &unchanged());
    let found = follow_items(&held, &ranks, &new).all().expect("all told");
    assert_eq!(found.runs.concat(), written.runs);
    assert_eq!(
        (found.images, found.paths),
        (new.images.clone(), new.paths.clone())
    );

    let traced = trace_items(&written, &old, &new, &unchanged())
        .all()
        .expect("all told");
    assert_eq!(traced.runs.concat(), held.runs);
    assert_eq!(
        (traced.images, traced.paths),
        (held.images.clone(), held.paths.clone())
    );

    // One more than there was: nothing says which is new.
    let mut more = new.clone();
    more.paths.push(path(6, 10.0, 200.0));
    let found = follow_items(&held, &ranks, &more);
    assert_eq!(found.paths, [None, None]);
}

/// What the queue adds is found from the last painted, the file's own under
/// it not having been read.
#[test]
fn a_copy_is_told_from_what_is_under_it_without_reading_that() {
    let copy = |index| path(pdf_edit::pending_item_id(index, 0).0, 10.0, 200.0);
    let added = page(vec![], vec![], vec![copy(0), copy(1)]);
    let new = page(
        vec![],
        vec![],
        (4..7).map(|id| path(id, 10.0, 200.0)).collect(),
    );
    let held = paths(&added.paths);
    let ranks = Ranks::of(&held, &added, false, &unchanged());
    let found = follow_items(&held, &ranks, &new).paths;
    assert_eq!(
        found,
        [Some(new.paths[1].clone()), Some(new.paths[2].clone())]
    );
    // Fewer than were added: one of them is gone.
    let fewer = page(vec![], vec![], vec![]);
    assert_eq!(follow_items(&held, &ranks, &fewer).paths, [None, None]);
}

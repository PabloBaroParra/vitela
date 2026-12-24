//! Matching sizes (#894), through the buttons: every shape takes the
//! largest one's width or height as the reader sees the page, keeps its
//! displayed top-left corner, text stays put — in one undo step, or nothing
//! changes at all.

use gtk::prelude::*;
use pdf_document::{
    Command, ContentItemId, ImageItem, ImageSource, PageContent, PageId, PathItem, PathPaint, Rect,
};
use pdf_render::PageRotation;

use super::{matched, Matched, Side};
use crate::app::content_edit::inspector::align::{self, Edge};
use crate::app::content_edit::inspector::frame::{self, Shown};
use crate::app::content_edit::multi;
use crate::app::content_edit::test_support::Fixture;
use crate::app::i18n::tr;
use crate::app::state::{ContentEditAccess, ContentSelection, DocumentSession, Viewer};
use crate::app::update_content_edit_controls;

/// A short line of text and three rectangles of different sizes: widths
/// 30, 80 and 20, heights 60, 40 and 120.
const PAGE: &[u8] = b"BT /F1 24 Tf 60 700 Td (Hi) Tj ET\n\
0 0 1 rg 100 500 30 60 re f\n\
1 0 0 rg 250 300 80 40 re f\n\
0 1 0 rg 400 100 20 120 re f";

/// Refreshes are held, so every edit lands in the model and none reopens
/// the page through pdfium.
fn page(rotation: PageRotation) -> Fixture {
    let fixture = Fixture::opened_page(PAGE, rotation);
    fixture
        .viewer()
        .state
        .borrow_mut()
        .preview_refresh_in_flight = true;
    fixture
}

fn pending_message(viewer: &Viewer) -> Option<String> {
    viewer.state.borrow().preview_refresh_pending.clone()
}

/// The page as the canvas shows it, pending edits layered on.
fn shown(viewer: &Viewer) -> PageContent {
    let state = viewer.state.borrow();
    let session = state.session.as_ref().expect("a session");
    let backing = session.save_backing.as_ref().expect("a backing");
    pdf_save::read_pending_page_content_of(
        session.document_model.as_ref().expect("a model"),
        PageId(0),
        &backing.base,
        pdf_save::ImportedSources::none(),
    )
    .expect("the page reads")
}

fn entries(viewer: &Viewer) -> Vec<Command> {
    let state = viewer.state.borrow();
    state
        .session
        .as_ref()
        .expect("a session")
        .document_model
        .as_ref()
        .expect("a model")
        .pending_edits
        .entries()
        .to_vec()
}

fn with_session(viewer: &Viewer, edit: impl FnOnce(&mut DocumentSession)) {
    {
        let mut state = viewer.state.borrow_mut();
        edit(state.session.as_mut().expect("a session"));
    }
    update_content_edit_controls(viewer);
}

fn hold(viewer: &Viewer, members: pdf_edit::Selection) {
    with_session(viewer, |session| {
        session.content_selection = Some(ContentSelection {
            page_index: 0,
            members,
        });
    });
}

/// Everything on the page, selected.
fn select_all(viewer: &Viewer) -> pdf_edit::Selection {
    let content = shown(viewer);
    let members = pdf_edit::Selection {
        runs: content.text_runs,
        images: content.images,
        paths: content.paths,
    };
    hold(viewer, members.clone());
    members
}

fn text_block(content: &PageContent) -> Rect {
    multi::union(&pdf_edit::Selection {
        runs: content.text_runs.clone(),
        ..pdf_edit::Selection::default()
    })
    .expect("the line is there")
}

fn path_boxes(content: &PageContent) -> Vec<Rect> {
    content.paths.iter().map(|path| path.bbox).collect()
}

fn displayed_shapes(viewer: &Viewer) -> Vec<Shown> {
    let placement = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .expect("a session")
        .pages[0]
        .placement();
    path_boxes(&shown(viewer))
        .into_iter()
        .map(|rect| frame::shown(rect, placement))
        .collect()
}

fn button(viewer: &Viewer, side: Side) -> gtk::Button {
    viewer.edit_panel.inspector.matching.button(side).clone()
}

/// A displayed box's matched side and its other one.
fn sides(side: Side, shown: Shown) -> (f64, f64) {
    match side {
        Side::Width => (shown.width, shown.height),
        Side::Height => (shown.height, shown.width),
    }
}

fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() < 0.05, "{what}: {a} vs {b}");
}

/// Presses `side` with everything selected and checks the result: every
/// shape as wide (or tall) as the largest was, top-left corners and the
/// other side unchanged, the text block exactly where it was.
fn matches(viewer: &Viewer, side: Side) {
    let before = displayed_shapes(viewer);
    let text_before = text_block(&shown(viewer));
    let largest = before
        .iter()
        .map(|shown| sides(side, *shown).0)
        .fold(0.0, f64::max);
    assert!(
        before
            .iter()
            .any(|shown| (sides(side, *shown).0 - largest).abs() > 1.0),
        "the fixture starts uneven"
    );
    select_all(viewer);
    let button = button(viewer, side);
    assert!(button.is_sensitive(), "{side:?} is offered");

    button.emit_clicked();

    let queued = entries(viewer);
    assert_eq!(queued.len(), 1, "{side:?}: {:?}", viewer.last_said());
    assert!(matches!(queued[0], Command::Batch(_)), "one batch");
    assert_eq!(pending_message(viewer), Some(tr("edit-inspector-matched")));
    let after = displayed_shapes(viewer);
    for (was, now) in before.iter().zip(&after) {
        close(sides(side, *now).0, largest, &format!("{side:?}: matched"));
        close(sides(side, *now).1, sides(side, *was).1, "the other side");
        close(now.left, was.left, "left kept");
        close(now.top, was.top, "top kept");
    }
    assert_eq!(text_block(&shown(viewer)), text_before, "text untouched");
}

fn undo(viewer: &Viewer) {
    crate::app::annotations::update_annotation_controls(viewer);
    assert!(viewer.undo_action.is_enabled(), "there is a step to undo");
    viewer.undo_action.activate(None);
}

#[gtk::test]
fn gtk_ui_each_side_matches_the_largest_and_one_undo_takes_it_back() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let original = path_boxes(&shown(viewer));
    for side in Side::ALL {
        matches(viewer, side);

        undo(viewer);

        assert!(entries(viewer).is_empty(), "{side:?}: one step");
        assert_eq!(path_boxes(&shown(viewer)), original, "{side:?}");
    }
}

/// On a quarter-turned page the width is what the reader sees as width:
/// the PDF height.
#[gtk::test]
fn gtk_ui_a_turned_page_matches_the_sides_the_reader_sees() {
    for rotation in [PageRotation::Clockwise90, PageRotation::Clockwise270] {
        let fixture = page(rotation);
        let viewer = fixture.viewer();
        for side in Side::ALL {
            let original = path_boxes(&shown(viewer));
            matches(viewer, side);
            // The displayed width is the PDF height, and the other way round.
            let changed_pdf_heights = path_boxes(&shown(viewer))
                .iter()
                .zip(&original)
                .any(|(now, was)| (now.height - was.height).abs() > 1.0);
            assert_eq!(
                changed_pdf_heights,
                side == Side::Width,
                "{rotation:?} {side:?}"
            );
            undo(viewer);
        }
    }
}

/// The widest shape sets the width whatever order the selection holds the
/// shapes in, and its own box is not touched.
#[gtk::test]
fn gtk_ui_the_largest_item_is_the_reference_in_any_selection_order() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let original = path_boxes(&shown(viewer));
    let mut members = select_all(viewer);
    members.paths.reverse();
    hold(viewer, members);

    super::match_side(viewer, Side::Width);

    let now = path_boxes(&shown(viewer));
    assert_eq!(now[1], original[1], "the widest stays exactly as it was");
    for rect in &now {
        assert!((rect.width - 80.0).abs() < 0.01, "{now:?}");
    }
}

#[gtk::test]
fn gtk_ui_a_selection_already_matched_records_nothing_more() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    matches(viewer, Side::Height);

    button(viewer, Side::Height).emit_clicked();

    assert_eq!(entries(viewer).len(), 1);
    assert_eq!(viewer.last_said(), tr("edit-inspector-already-matched"));
}

/// Align, then match: the resize folds into the align's queued batch and
/// lands where the reader expects it.
#[gtk::test]
fn gtk_ui_a_match_after_an_align_records_too() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    select_all(viewer);
    align::align(viewer, Edge::Left);
    assert_eq!(entries(viewer).len(), 1, "{:?}", viewer.last_said());

    super::match_side(viewer, Side::Width);

    assert_eq!(entries(viewer).len(), 1, "{:?}", viewer.last_said());
    let now = path_boxes(&shown(viewer));
    let left = now[0].x;
    for rect in &now {
        assert!((rect.width - 80.0).abs() < 0.01, "{now:?}");
        assert!((rect.x - left).abs() < 0.01, "still aligned: {now:?}");
    }
}

#[gtk::test]
fn gtk_ui_the_buttons_wait_for_two_resizable_items_on_one_editable_page() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let row = &viewer.edit_panel.inspector.matching;
    update_content_edit_controls(viewer);
    assert!(!row.root.get_visible(), "nothing selected");

    // Text and one shape: a multi-selection, but nothing to match it to.
    let content = shown(viewer);
    let text_and_one = pdf_edit::Selection {
        runs: content.text_runs.clone(),
        paths: content.paths[..1].to_vec(),
        ..pdf_edit::Selection::default()
    };
    hold(viewer, text_and_one);
    assert!(row.root.get_visible(), "the multi-selection view");
    assert!(
        viewer.edit_panel.inspector.distribute.root.get_visible(),
        "beside the distribute row"
    );
    for side in Side::ALL {
        assert!(
            !button(viewer, side).is_sensitive(),
            "{side:?} with one shape"
        );
        super::match_side(viewer, side);
    }
    assert!(entries(viewer).is_empty(), "one shape: nothing to do");

    let mut elsewhere = content.paths.clone();
    elsewhere[2].page = PageId(1);
    hold(
        viewer,
        pdf_edit::Selection {
            paths: elsewhere,
            ..pdf_edit::Selection::default()
        },
    );
    for side in Side::ALL {
        assert!(
            !button(viewer, side).is_sensitive(),
            "{side:?} across pages"
        );
    }

    // Text and two shapes: the shapes are enough.
    hold(
        viewer,
        pdf_edit::Selection {
            runs: content.text_runs.clone(),
            paths: content.paths[..2].to_vec(),
            ..pdf_edit::Selection::default()
        },
    );
    for side in Side::ALL {
        let button = button(viewer, side);
        assert!(button.is_sensitive(), "{side:?} with two shapes");
        assert!(button.is_focusable(), "{side:?} is reachable by Tab");
        let name = tr(side.name_key());
        assert_eq!(button.tooltip_text().as_deref(), Some(name.as_str()));
    }

    with_session(viewer, |session| {
        session.content_edit_access = ContentEditAccess::Forbidden;
    });
    for side in Side::ALL {
        assert!(
            !button(viewer, side).is_sensitive(),
            "{side:?} on a locked document"
        );
    }
}

/// A run open in the inline editor belongs to the editor: nothing is
/// offered, and a press does nothing.
#[gtk::test]
fn gtk_ui_a_run_being_retyped_is_not_offered() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    select_all(viewer);
    let run = shown(viewer).text_runs[0].clone();
    crate::app::content_edit::block::open_editor_at(viewer, 0, Fixture::middle(&run));
    select_all(viewer);
    assert!(
        viewer
            .state
            .borrow()
            .session
            .as_ref()
            .is_some_and(|session| session.content_editor.is_some()),
        "the editor is open"
    );
    for side in Side::ALL {
        assert!(!button(viewer, side).is_sensitive(), "{side:?}");
        super::match_side(viewer, side);
    }
    assert!(entries(viewer).is_empty());
}

/// A member the page cannot resize refuses the whole press: nothing
/// changes, not even the members that could.
#[gtk::test]
fn gtk_ui_one_item_that_cannot_be_resized_refuses_the_whole_match() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let original = path_boxes(&shown(viewer));
    let mut members = select_all(viewer);
    members.paths.push(shape(9_999, 200.0, 400.0, 20.0, 20.0));
    hold(viewer, members.clone());
    let before = viewer.last_said();

    button(viewer, Side::Width).emit_clicked();

    assert_ne!(viewer.last_said(), before, "the refusal is said");
    assert!(entries(viewer).is_empty(), "{:?}", viewer.last_said());
    assert_eq!(pending_message(viewer), None);
    assert_eq!(path_boxes(&shown(viewer)), original);
    let held = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.content_selection.as_ref())
        .map(|held| held.members.clone())
        .expect("the selection stays");
    assert_eq!(held, members);
}

#[gtk::test]
fn gtk_ui_a_document_that_refuses_content_edits_refuses_a_match() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    select_all(viewer);
    with_session(viewer, |session| {
        session.content_edit_access = ContentEditAccess::Forbidden;
    });

    super::match_side(viewer, Side::Height);

    assert!(entries(viewer).is_empty());
    assert_eq!(pending_message(viewer), None);
    assert_eq!(
        viewer.last_said(),
        viewer.content_edit_refusal().expect("a refusal")
    );
}

fn shape(id: u64, x: f64, y: f64, width: f64, height: f64) -> PathItem {
    PathItem {
        id: ContentItemId(id),
        page: PageId(0),
        bbox: Rect {
            x,
            y,
            width,
            height,
        },
        paint: PathPaint::Fill,
    }
}

fn picture(id: u64, x: f64, y: f64, width: f64, height: f64) -> ImageItem {
    ImageItem {
        id: ContentItemId(id),
        page: PageId(0),
        bbox: Rect {
            x,
            y,
            width,
            height,
        },
        source: ImageSource::Resource("Im1".to_string()),
    }
}

fn shapes(paths: Vec<PathItem>) -> pdf_edit::Selection {
    pdf_edit::Selection {
        paths,
        ..pdf_edit::Selection::default()
    }
}

fn resized(result: Option<Matched>) -> pdf_edit::Selection {
    match result {
        Some(Matched::Resized(selection)) => selection,
        other => panic!("expected a resize, got {other:?}"),
    }
}

/// An image and a shape match each other: the image is stretched on the
/// one side, as a typed W with the lock off would.
#[test]
fn images_and_shapes_match_each_other_on_one_side_only() {
    let selection = pdf_edit::Selection {
        images: vec![picture(1, 0.0, 0.0, 40.0, 30.0)],
        paths: vec![shape(2, 100.0, 0.0, 60.0, 10.0)],
        ..pdf_edit::Selection::default()
    };
    let placed = resized(matched(
        &selection,
        &[],
        Side::Width,
        PageRotation::None,
        &[],
    ));
    assert_eq!(placed.images[0].bbox.width, 60.0);
    assert_eq!(placed.images[0].bbox.height, 30.0, "no aspect lock");
    assert_eq!(placed.paths[0].bbox, selection.paths[0].bbox);
}

/// Upright, the displayed top is the PDF top: a taller box grows down.
/// Upside down the displayed left is the PDF right, which stays.
#[test]
fn the_displayed_top_left_corner_stays_at_every_turn() {
    let selection = shapes(vec![
        shape(1, 0.0, 100.0, 10.0, 10.0),
        shape(2, 50.0, 100.0, 30.0, 40.0),
    ]);
    let upright = resized(matched(
        &selection,
        &[],
        Side::Height,
        PageRotation::None,
        &[],
    ));
    let grown = upright.paths[0].bbox;
    assert_eq!((grown.y + grown.height, grown.height), (110.0, 40.0));

    let upside_down = resized(matched(
        &selection,
        &[],
        Side::Width,
        PageRotation::Clockwise180,
        &[],
    ));
    let grown = upside_down.paths[0].bbox;
    assert_eq!((grown.x + grown.width, grown.width), (10.0, 30.0));
}

/// A flat side has nothing to stretch: two rules match widths, not
/// heights, and a rule never takes a height.
#[test]
fn a_flat_side_neither_counts_nor_changes() {
    let rules = shapes(vec![
        shape(1, 0.0, 0.0, 100.0, 0.0),
        shape(2, 0.0, 50.0, 40.0, 0.0),
    ]);
    assert_eq!(
        matched(&rules, &[], Side::Height, PageRotation::None, &[]),
        None
    );
    let placed = resized(matched(&rules, &[], Side::Width, PageRotation::None, &[]));
    assert_eq!(placed.paths[1].bbox.width, 100.0);

    let mixed = shapes(vec![
        shape(1, 0.0, 0.0, 100.0, 0.0),
        shape(2, 0.0, 50.0, 40.0, 20.0),
        shape(3, 0.0, 90.0, 40.0, 30.0),
    ]);
    let placed = resized(matched(&mixed, &[], Side::Height, PageRotation::None, &[]));
    assert_eq!(placed.paths[0].bbox, mixed.paths[0].bbox, "the rule stays");
    assert_eq!(placed.paths[1].bbox.height, 30.0);
}

#[test]
fn a_reference_under_the_minimum_side_is_refused_and_equal_sides_are_already_there() {
    let tiny = shapes(vec![
        shape(1, 0.0, 0.0, 2.0, 10.0),
        shape(2, 20.0, 0.0, 3.0, 10.0),
    ]);
    assert_eq!(
        matched(&tiny, &[], Side::Width, PageRotation::None, &[]),
        Some(Matched::TooSmall)
    );
    assert_eq!(
        matched(&tiny, &[], Side::Height, PageRotation::None, &[]),
        Some(Matched::Already)
    );
    let near = shapes(vec![
        shape(1, 0.0, 0.0, 40.0, 10.0),
        shape(2, 20.0, 0.0, 40.005, 10.0),
    ]);
    assert_eq!(
        matched(&near, &[], Side::Width, PageRotation::None, &[]),
        Some(Matched::Already)
    );
}

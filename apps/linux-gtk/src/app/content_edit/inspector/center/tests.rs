//! Centering the selection on the page (#888), through the buttons: a single
//! item or a whole multi-selection lands in the middle of the displayed page
//! on one axis, in one undo step, or nothing moves at all.

use gtk::prelude::*;
use pdf_document::{Command, ContentItemId, PageContent, PageId, PathItem, PathPaint, Rect};
use pdf_render::{PagePlacement, PageRotation};

use super::{centered, Direction};
use crate::app::content_edit::inspector::frame::{self, Shown};
use crate::app::content_edit::multi;
use crate::app::content_edit::test_support::Fixture;
use crate::app::i18n::tr;
use crate::app::state::{
    ContentEditAccess, ContentSelection, DocumentSession, SelectedImage, SelectedPath, Viewer,
};
use crate::app::update_content_edit_controls;

/// A line of text and two rectangles, none of them centered either way.
const PAGE: &[u8] = b"BT /F1 24 Tf 100 700 Td (Hello world) Tj ET\n\
0 0 1 rg 250 300 80 40 re f\n\
1 0 0 rg 150 500 30 60 re f";

const TURNS: [PageRotation; 4] = [
    PageRotation::None,
    PageRotation::Clockwise90,
    PageRotation::Clockwise180,
    PageRotation::Clockwise270,
];

/// Refreshes are held, so every edit lands in the model and none reopens
/// the page through pdfium.
fn hold_refreshes(fixture: Fixture) -> Fixture {
    fixture
        .viewer()
        .state
        .borrow_mut()
        .preview_refresh_in_flight = true;
    fixture
}

fn page(rotation: PageRotation) -> Fixture {
    hold_refreshes(Fixture::opened_page(PAGE, rotation))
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

fn placement(viewer: &Viewer) -> PagePlacement {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .expect("a session")
        .pages[0]
        .placement()
}

fn displayed(viewer: &Viewer, rect: Rect) -> Shown {
    frame::shown(rect, placement(viewer))
}

fn button(viewer: &Viewer, direction: Direction) -> gtk::Button {
    viewer.edit_panel.inspector.center.button(direction).clone()
}

fn press(viewer: &Viewer, direction: Direction) {
    let button = button(viewer, direction);
    assert!(button.is_sensitive(), "{direction:?} is offered");
    button.emit_clicked();
}

fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() < 0.05, "{what}: {a} vs {b}");
}

/// `shown`'s middle along `direction`, and the page's.
fn middles(viewer: &Viewer, direction: Direction, shown: Shown) -> (f64, f64) {
    let page = placement(viewer);
    match direction {
        Direction::Horizontal => (
            shown.left + shown.width / 2.0,
            f64::from(page.width_pt) / 2.0,
        ),
        Direction::Vertical => (
            shown.top + shown.height / 2.0,
            f64::from(page.height_pt) / 2.0,
        ),
    }
}

/// The coordinate `direction` must leave alone.
fn across(direction: Direction, shown: Shown) -> f64 {
    match direction {
        Direction::Horizontal => shown.top,
        Direction::Vertical => shown.left,
    }
}

fn undo(viewer: &Viewer) {
    crate::app::annotations::update_annotation_controls(viewer);
    assert!(viewer.undo_action.is_enabled(), "there is a step to undo");
    viewer.undo_action.activate(None);
}

fn select_shape(viewer: &Viewer, index: usize) -> Rect {
    let path = shown(viewer).paths.remove(index);
    let bbox = path.bbox;
    with_session(viewer, |session| {
        session.selected_path = Some(SelectedPath {
            page_index: 0,
            item: path,
        });
    });
    bbox
}

fn shape_box(viewer: &Viewer, index: usize) -> Rect {
    shown(viewer).paths[index].bbox
}

/// Everything on the page, selected the way a marquee leaves it.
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

fn hold(viewer: &Viewer, members: pdf_edit::Selection) {
    with_session(viewer, |session| {
        session.content_selection = Some(ContentSelection {
            page_index: 0,
            members,
        });
    });
}

/// Each item's PDF box: the text block whole, then every shape.
fn items(content: &PageContent) -> Vec<Rect> {
    let block = multi::union(&pdf_edit::Selection {
        runs: content.text_runs.clone(),
        ..pdf_edit::Selection::default()
    })
    .expect("the line is there");
    std::iter::once(block)
        .chain(content.paths.iter().map(|path| path.bbox))
        .collect()
}

fn union_of(boxes: &[Shown]) -> Shown {
    let left = boxes.iter().map(|b| b.left).fold(f64::INFINITY, f64::min);
    let top = boxes.iter().map(|b| b.top).fold(f64::INFINITY, f64::min);
    let right = boxes
        .iter()
        .map(|b| b.left + b.width)
        .fold(f64::NEG_INFINITY, f64::max);
    let bottom = boxes
        .iter()
        .map(|b| b.top + b.height)
        .fold(f64::NEG_INFINITY, f64::max);
    Shown {
        left,
        top,
        width: right - left,
        height: bottom - top,
    }
}

/// Every turn, both ways: the destination sits in the middle of the
/// displayed page along that way, and nothing moves across it.
#[test]
fn a_box_lands_in_the_middle_of_the_displayed_page_on_every_turn() {
    let rect = Rect {
        x: 100.0,
        y: 300.0,
        width: 80.0,
        height: 40.0,
    };
    for rotation in TURNS {
        let quarter = matches!(
            rotation,
            PageRotation::Clockwise90 | PageRotation::Clockwise270
        );
        let page = PagePlacement {
            width_pt: if quarter { 842.0 } else { 595.0 },
            height_pt: if quarter { 595.0 } else { 842.0 },
            rotation,
            scale: 2.0,
            origin_x_pt: 50.0,
            origin_y_pt: -30.0,
        };
        let was = frame::shown(rect, page);
        for direction in Direction::ALL {
            let to = centered(rect, direction, page).expect("not centered yet");
            assert_eq!((to.width, to.height), (rect.width, rect.height));
            let now = frame::shown(to, page);
            let (middle, target) = match direction {
                Direction::Horizontal => {
                    (now.left + now.width / 2.0, f64::from(page.width_pt) / 2.0)
                }
                Direction::Vertical => {
                    (now.top + now.height / 2.0, f64::from(page.height_pt) / 2.0)
                }
            };
            close(middle, target, &format!("{rotation:?} {direction:?}"));
            close(
                across(direction, now),
                across(direction, was),
                &format!("{rotation:?} {direction:?} across"),
            );
            assert_eq!(
                centered(to, direction, page),
                None,
                "{rotation:?} {direction:?}: centered twice is nothing to do"
            );
        }
    }
}

/// A single shape, then a single image, each way: one undo step each, and
/// one undo puts it back.
#[gtk::test]
fn gtk_ui_a_single_shape_centers_on_each_axis_as_one_undo_step() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    for direction in Direction::ALL {
        let from = select_shape(viewer, 0);
        let was = displayed(viewer, from);

        press(viewer, direction);

        let queued = entries(viewer);
        assert_eq!(queued.len(), 1, "{direction:?}: {:?}", viewer.last_said());
        assert!(matches!(queued[0], Command::MovePath { .. }), "{queued:?}");
        let now = displayed(viewer, shape_box(viewer, 0));
        let (middle, target) = middles(viewer, direction, now);
        close(middle, target, &format!("{direction:?}"));
        close(across(direction, now), across(direction, was), "across");
        close(now.width, was.width, "width");

        undo(viewer);

        assert!(entries(viewer).is_empty(), "{direction:?}");
        assert_eq!(shape_box(viewer, 0), from, "{direction:?}");
        with_session(viewer, |session| session.selected_path = None);
    }
}

#[gtk::test]
fn gtk_ui_a_single_image_centers_vertically() {
    let fixture = hold_refreshes(Fixture::opened_image_page());
    let viewer = fixture.viewer();
    let image = shown(viewer).images.remove(0);
    let from = image.bbox;
    with_session(viewer, |session| {
        session.selected_image = Some(SelectedImage {
            page_index: 0,
            item: image,
        });
    });
    let was = displayed(viewer, from);

    press(viewer, Direction::Vertical);

    assert_eq!(entries(viewer).len(), 1, "{:?}", viewer.last_said());
    let now = displayed(viewer, shown(viewer).images[0].bbox);
    let (middle, target) = middles(viewer, Direction::Vertical, now);
    close(middle, target, "vertical middle");
    close(now.left, was.left, "left stays");
    undo(viewer);
    assert_eq!(shown(viewer).images[0].bbox, from);
}

/// The fixture's two lines make one block: a click selects both, and the
/// block centers as a whole.
#[gtk::test]
fn gtk_ui_a_single_text_block_centers_horizontally() {
    let fixture = Fixture::opened(PageRotation::None);
    let viewer = fixture.viewer();
    let block = |viewer: &Viewer| {
        multi::union(&pdf_edit::Selection {
            runs: shown(viewer).text_runs,
            ..pdf_edit::Selection::default()
        })
        .expect("the lines are there")
    };
    let from = block(viewer);
    crate::app::content_edit::resolve_click(viewer, 0, Fixture::middle(&fixture.runs[0]));
    let was = displayed(viewer, from);
    viewer.state.borrow_mut().preview_refresh_in_flight = true;

    press(viewer, Direction::Horizontal);

    assert_eq!(entries(viewer).len(), 1, "{:?}", viewer.last_said());
    let now = displayed(viewer, block(viewer));
    let (middle, target) = middles(viewer, Direction::Horizontal, now);
    close(middle, target, "block middle");
    close(now.top, was.top, "top stays");
    close(now.width, was.width, "width stays");
    undo(viewer);
    assert!(entries(viewer).is_empty());
}

/// A multi-selection centers its bounding box and keeps its layout, on an
/// upright page and on both quarter turns.
#[gtk::test]
fn gtk_ui_a_selection_centers_as_a_group_and_keeps_its_layout() {
    for rotation in [
        PageRotation::None,
        PageRotation::Clockwise90,
        PageRotation::Clockwise270,
    ] {
        let fixture = page(rotation);
        let viewer = fixture.viewer();
        let original = items(&shown(viewer));
        for direction in Direction::ALL {
            let before: Vec<Shown> = original
                .iter()
                .map(|&rect| displayed(viewer, rect))
                .collect();
            let union = union_of(&before);
            select_all(viewer);

            press(viewer, direction);

            let queued = entries(viewer);
            assert_eq!(
                queued.len(),
                1,
                "{rotation:?} {direction:?}: {:?}",
                viewer.last_said()
            );
            assert!(matches!(queued[0], Command::Batch(_)), "one batch");
            let after: Vec<Shown> = items(&shown(viewer))
                .into_iter()
                .map(|rect| displayed(viewer, rect))
                .collect();
            let moved = union_of(&after);
            let (middle, target) = middles(viewer, direction, moved);
            close(middle, target, &format!("{rotation:?} {direction:?}"));
            for (was, now) in before.iter().zip(&after) {
                let what = format!("{rotation:?} {direction:?} layout");
                close(now.left - moved.left, was.left - union.left, &what);
                close(now.top - moved.top, was.top - union.top, &what);
                close(now.width, was.width, &what);
            }

            undo(viewer);

            assert!(entries(viewer).is_empty(), "{rotation:?} {direction:?}");
            assert_eq!(items(&shown(viewer)), original, "{rotation:?}");
        }
    }
}

/// A single shape on a quarter-turned page centers on the axes the reader
/// sees.
#[gtk::test]
fn gtk_ui_a_turned_page_centers_on_the_displayed_axes() {
    for rotation in [PageRotation::Clockwise90, PageRotation::Clockwise270] {
        let fixture = page(rotation);
        let viewer = fixture.viewer();
        for direction in Direction::ALL {
            let from = select_shape(viewer, 1);
            let was = displayed(viewer, from);
            press(viewer, direction);
            let now = displayed(viewer, shape_box(viewer, 1));
            let (middle, target) = middles(viewer, direction, now);
            close(middle, target, &format!("{rotation:?} {direction:?}"));
            close(across(direction, now), across(direction, was), "across");
            undo(viewer);
            with_session(viewer, |session| session.selected_path = None);
        }
    }
}

#[gtk::test]
fn gtk_ui_a_selection_already_centered_records_nothing_more() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    select_shape(viewer, 0);
    press(viewer, Direction::Horizontal);
    assert_eq!(entries(viewer).len(), 1);
    select_shape(viewer, 0);

    press(viewer, Direction::Horizontal);

    assert_eq!(entries(viewer).len(), 1, "nothing more recorded");
    assert_eq!(viewer.last_said(), tr("edit-inspector-already-centered"));
}

/// A member the page cannot move refuses the whole action: nothing moves,
/// not even the members that could.
#[gtk::test]
fn gtk_ui_one_item_that_cannot_move_refuses_the_whole_centering() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let original = items(&shown(viewer));
    let mut members = select_all(viewer);
    members.paths.push(PathItem {
        id: ContentItemId(9_999),
        page: PageId(0),
        bbox: Rect {
            x: 400.0,
            y: 100.0,
            width: 20.0,
            height: 20.0,
        },
        paint: PathPaint::Fill,
    });
    hold(viewer, members);
    let before = viewer.last_said();

    press(viewer, Direction::Vertical);

    assert_ne!(viewer.last_said(), before, "the refusal is said");
    assert!(entries(viewer).is_empty(), "{:?}", viewer.last_said());
    assert_eq!(items(&shown(viewer)), original);
}

#[gtk::test]
fn gtk_ui_a_document_that_refuses_content_edits_refuses_centering() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    select_shape(viewer, 0);
    with_session(viewer, |session| {
        session.content_edit_access = ContentEditAccess::Forbidden;
    });

    super::center(viewer, Direction::Horizontal);

    assert!(entries(viewer).is_empty());
    assert_eq!(
        viewer.last_said(),
        viewer.content_edit_refusal().expect("a refusal")
    );
}

#[gtk::test]
fn gtk_ui_the_buttons_follow_the_selection_and_the_document() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let row = &viewer.edit_panel.inspector.center;
    update_content_edit_controls(viewer);
    assert!(!row.root.get_visible(), "nothing selected");

    select_shape(viewer, 0);
    assert!(row.root.get_visible(), "the single-selection view");
    for direction in Direction::ALL {
        let button = button(viewer, direction);
        assert!(button.is_sensitive(), "{direction:?}");
        assert!(
            button.is_focusable(),
            "{direction:?} is reachable by keyboard"
        );
        let name = tr(direction.name_key());
        assert_eq!(button.tooltip_text().as_deref(), Some(name.as_str()));
    }
    with_session(viewer, |session| session.selected_path = None);

    select_all(viewer);
    assert!(row.root.get_visible(), "the multi-selection view");
    assert!(
        viewer.edit_panel.inspector.align.root.get_visible(),
        "beside the align row"
    );
    for direction in Direction::ALL {
        assert!(button(viewer, direction).is_sensitive(), "{direction:?}");
    }

    with_session(viewer, |session| {
        session.content_edit_access = ContentEditAccess::Forbidden;
    });
    for direction in Direction::ALL {
        assert!(
            !button(viewer, direction).is_sensitive(),
            "{direction:?} on a locked document"
        );
    }
}

/// A run open in the inline editor belongs to the editor: the row shows,
/// but offers nothing until it closes.
#[gtk::test]
fn gtk_ui_a_run_being_retyped_is_not_offered() {
    let fixture = Fixture::opened(PageRotation::None);
    let viewer = fixture.viewer();
    crate::app::content_edit::block::open_editor_at(viewer, 0, Fixture::middle(&fixture.runs[0]));
    update_content_edit_controls(viewer);
    assert!(
        viewer
            .state
            .borrow()
            .session
            .as_ref()
            .is_some_and(|session| session.content_editor.is_some()),
        "the editor is open"
    );
    assert!(viewer.edit_panel.inspector.center.root.get_visible());
    for direction in Direction::ALL {
        assert!(!button(viewer, direction).is_sensitive(), "{direction:?}");
    }
}

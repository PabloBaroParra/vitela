//! The arrow keys on the Edit PDF selection (#898): a step on the displayed
//! page, through the door a drag goes through, refused whole or not at all.

use gtk::prelude::*;
use pdf_document::{Command, PageContent, PageId, Rect};
use pdf_render::{PagePlacement, PageRotation};

use super::nudge;
use crate::app::content_edit::inspector::frame::{self, Shown};
use crate::app::content_edit::test_support::Fixture;
use crate::app::i18n::tr;
use crate::app::nudge::OFF_PAGE;
use crate::app::state::{
    ContentEditAccess, ContentSelection, DocumentSession, SelectedPath, Viewer,
};
use crate::app::update_content_edit_controls;

/// A line of text and two rectangles.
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
fn page(rotation: PageRotation) -> Fixture {
    let fixture = Fixture::opened_page(PAGE, rotation);
    fixture
        .viewer()
        .state
        .borrow_mut()
        .preview_refresh_in_flight = true;
    fixture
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

fn undo(viewer: &Viewer) {
    crate::app::annotations::update_annotation_controls(viewer);
    assert!(viewer.undo_action.is_enabled(), "there is a step to undo");
    viewer.undo_action.activate(None);
}

fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() < 0.05, "{what}: {a} vs {b}");
}

/// On every turn, Right moves the shape right on screen and Down moves it
/// down, by exactly the step, and nothing else changes.
#[gtk::test]
fn gtk_ui_an_arrow_moves_a_shape_the_way_the_reader_sees_on_every_turn() {
    for rotation in TURNS {
        for (step, what) in [
            ((1.0, 0.0), "right"),
            ((-10.0, 0.0), "far left"),
            ((0.0, 1.0), "down"),
            ((0.0, -10.0), "far up"),
        ] {
            let fixture = page(rotation);
            let viewer = fixture.viewer();
            let from = select_shape(viewer, 0);
            let was = displayed(viewer, from);

            assert!(nudge(viewer, step), "{rotation:?} {what}: a selection");

            let queued = entries(viewer);
            assert_eq!(
                queued.len(),
                1,
                "{rotation:?} {what}: {:?}",
                viewer.last_said()
            );
            assert!(matches!(queued[0], Command::MovePath { .. }), "{queued:?}");
            let to = shape_box(viewer, 0);
            assert_eq!((to.width, to.height), (from.width, from.height));
            let now = displayed(viewer, to);
            let what = format!("{rotation:?} {what}");
            close(now.left - was.left, step.0, &what);
            close(now.top - was.top, step.1, &what);
        }
    }
}

/// Held down, the key repeats: every press follows the last from where the
/// selection now is, and each is taken back on its own, as a drag is.
#[gtk::test]
fn gtk_ui_repeated_presses_follow_the_selection_and_undo_one_at_a_time() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let from = select_shape(viewer, 0);

    for _ in 0..3 {
        assert!(nudge(viewer, (1.0, 0.0)));
    }

    assert_eq!(entries(viewer).len(), 1, "one queued move for one shape");
    close(shape_box(viewer, 0).x, from.x + 3.0, "three points right");
    undo(viewer);
    close(shape_box(viewer, 0).x, from.x + 2.0, "one press back");
    undo(viewer);
    undo(viewer);
    assert_eq!(shape_box(viewer, 0), from);
    assert!(entries(viewer).is_empty());
}

/// A multi-selection moves as one batch, every member by the same step.
#[gtk::test]
fn gtk_ui_a_multi_selection_moves_as_one_batch() {
    let fixture = page(PageRotation::Clockwise90);
    let viewer = fixture.viewer();
    let content = shown(viewer);
    let before: Vec<Shown> = content
        .paths
        .iter()
        .map(|path| displayed(viewer, path.bbox))
        .collect();
    with_session(viewer, |session| {
        session.content_selection = Some(ContentSelection {
            page_index: 0,
            members: pdf_edit::Selection {
                runs: content.text_runs.clone(),
                images: content.images.clone(),
                paths: content.paths.clone(),
            },
        });
    });

    assert!(nudge(viewer, (0.0, 10.0)));

    let queued = entries(viewer);
    assert_eq!(queued.len(), 1, "{:?}", viewer.last_said());
    assert!(matches!(queued[0], Command::Batch(_)), "{queued:?}");
    for (index, was) in before.iter().enumerate() {
        let now = displayed(viewer, shape_box(viewer, index));
        close(now.left, was.left, "left stays");
        close(now.top - was.top, 10.0, "ten points down");
    }
    undo(viewer);
    assert!(entries(viewer).is_empty());
}

#[gtk::test]
fn gtk_ui_nothing_selected_leaves_the_key_to_the_canvas() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();

    assert!(!nudge(viewer, (1.0, 0.0)));

    assert!(entries(viewer).is_empty());
}

#[gtk::test]
fn gtk_ui_a_document_that_refuses_content_edits_refuses_the_nudge() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let from = select_shape(viewer, 0);
    with_session(viewer, |session| {
        session.content_edit_access = ContentEditAccess::Forbidden;
    });

    assert!(nudge(viewer, (1.0, 0.0)), "the key is spent on the refusal");

    assert!(entries(viewer).is_empty());
    assert_eq!(shape_box(viewer, 0), from);
    assert_eq!(
        viewer.last_said(),
        viewer.content_edit_refusal().expect("a refusal")
    );
}

/// A press that would take the box clean off the page is refused, as a
/// typed X is.
#[gtk::test]
fn gtk_ui_a_nudge_off_the_page_is_refused() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let from = select_shape(viewer, 0);
    let was = displayed(viewer, from);
    let past_the_left_edge = -(was.left + was.width) - 1.0;

    assert!(nudge(viewer, (past_the_left_edge, 0.0)));

    assert!(entries(viewer).is_empty());
    assert_eq!(viewer.last_said(), tr(OFF_PAGE));
}

/// Through the router: in Edit PDF mode the arrows reach the content
/// selection.
#[gtk::test]
fn gtk_ui_the_router_sends_the_key_to_the_content_selection_in_edit_pdf() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    viewer.state.borrow_mut().content_edit_mode = true;
    let from = select_shape(viewer, 1);

    assert!(crate::app::nudge::nudge(viewer, (0.0, -1.0)));

    close(shape_box(viewer, 1).y, from.y + 1.0, "one point up in PDF");
}

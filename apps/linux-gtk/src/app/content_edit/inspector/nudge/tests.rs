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

/// Selects the line of text the way a click does, through the controls.
fn select_text(viewer: &Viewer) -> Rect {
    let run = shown(viewer)
        .text_runs
        .into_iter()
        .next()
        .expect("the line");
    let middle = (
        run.bbox.x + run.bbox.width / 2.0,
        run.bbox.y + run.bbox.height / 2.0,
    );
    crate::app::content_edit::resolve_click(viewer, 0, middle);
    selected_text_box(viewer).expect("the click selected the line")
}

/// The selected block's box, if a block is selected.
fn selected_text_box(viewer: &Viewer) -> Option<Rect> {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .expect("a session")
        .selected_text_block
        .as_ref()
        .map(|selected| selected.run.bbox)
}

/// The line's box as the canvas shows it now.
fn text_box(viewer: &Viewer) -> Rect {
    shown(viewer).text_runs[0].bbox
}

/// Counts every time one of `widgets` is hidden or dimmed from here on.
fn count_collapses(widgets: &[gtk::Widget]) -> std::rc::Rc<std::cell::Cell<usize>> {
    let collapses = std::rc::Rc::new(std::cell::Cell::new(0));
    for widget in widgets {
        widget.connect_visible_notify({
            let collapses = collapses.clone();
            move |widget| {
                if !widget.is_visible() {
                    collapses.set(collapses.get() + 1);
                }
            }
        });
        widget.connect_sensitive_notify({
            let collapses = collapses.clone();
            move |widget| {
                if !widget.is_sensitive() {
                    collapses.set(collapses.get() + 1);
                }
            }
        });
    }
    collapses
}

/// Held down on a text block, the arrow repeats without the panel blinking:
/// the block stays selected between presses, so the inspector keeps its
/// fields and the Text controls stay lit — only the values change. Every
/// press follows the last, and the moves are one queued edit.
#[gtk::test]
fn gtk_ui_a_held_arrow_moves_a_text_block_with_the_panel_steady() {
    for rotation in TURNS {
        let fixture = page(rotation);
        let viewer = fixture.viewer();
        let from = select_text(viewer);
        let was = displayed(viewer, from);
        let inspector = &viewer.edit_panel.inspector;
        assert!(inspector.geometry.get_visible(), "{rotation:?}");
        assert!(viewer.delete_text_button.is_sensitive(), "{rotation:?}");
        let collapses = count_collapses(&[
            inspector.root.clone().upcast(),
            inspector.geometry.clone().upcast(),
            inspector.center.root.clone().upcast(),
            viewer.delete_text_button.clone().upcast(),
            viewer.style_toggles.bold.clone().upcast(),
        ]);

        for press in 1..=3 {
            assert!(nudge(viewer, (1.0, 0.0)), "{rotation:?} press {press}");

            let what = format!("{rotation:?} press {press}");
            let held = selected_text_box(viewer)
                .unwrap_or_else(|| panic!("{what}: still selected ({:?})", viewer.last_said()));
            assert_eq!(held, text_box(viewer), "{what}: the box the page shows");
            close(
                displayed(viewer, held).left - was.left,
                f64::from(press),
                &what,
            );
            close(displayed(viewer, held).top, was.top, &what);
            assert!(inspector.root.get_visible(), "{what}");
            assert!(inspector.geometry.get_visible(), "{what}");
            assert_eq!(
                viewer.edit_panel.text_hint.text(),
                tr(crate::app::content_edit::panel::TEXT_SELECTED),
                "{what}"
            );
        }

        assert_eq!(collapses.get(), 0, "{rotation:?}: nothing blinked");
        assert_eq!(entries(viewer).len(), 1, "{rotation:?}: one queued move");
    }
}

/// The fields read the moved block after every press, in place.
#[gtk::test]
fn gtk_ui_the_fields_follow_a_nudged_text_block() {
    use crate::app::content_edit::inspector::frame::Field;
    use crate::app::i18n::coordinate;

    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    select_text(viewer);
    let unit = viewer.page_grid.unit();

    for _ in 0..2 {
        assert!(nudge(viewer, (0.0, 10.0)));
        let now = displayed(viewer, text_box(viewer));
        for field in [Field::X, Field::Y] {
            assert_eq!(
                viewer.edit_panel.inspector.field(field).text(),
                coordinate(unit, field.of(now)),
                "{field:?}"
            );
        }
    }
}

/// The refresh that lands meanwhile drops the block and selects it again
/// from its own parse; the next press still moves that block, from where
/// it is, into the same queued edit.
#[gtk::test]
fn gtk_ui_a_text_nudge_after_the_refresh_lands_moves_the_same_block() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let from = select_text(viewer);

    assert!(nudge(viewer, (1.0, 0.0)));
    {
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut().expect("a session");
        for page in &mut session.pages {
            page.content = None;
        }
        session.selected_text_block = None;
    }
    crate::app::content_edit::reload_after_refresh(viewer);
    assert!(selected_text_box(viewer).is_some(), "selected again");
    assert!(nudge(viewer, (1.0, 0.0)));

    close(text_box(viewer).x, from.x + 2.0, "two points right");
    assert_eq!(entries(viewer).len(), 1, "{:?}", viewer.last_said());
    while !entries(viewer).is_empty() {
        undo(viewer);
    }
    assert_eq!(text_box(viewer), from);
}

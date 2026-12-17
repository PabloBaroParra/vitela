//! Aligning a selection (#886), through the buttons: every item lands on
//! the selection's edge as the reader sees it, in one undo step, or nothing
//! moves at all.

use gtk::prelude::*;
use pdf_document::{Command, ContentItemId, PageContent, PageId, PathItem, PathPaint, Rect};
use pdf_render::PageRotation;

use super::{pdf_axis, Axis, Edge};
use crate::app::content_edit::inspector::frame::{self, Shown};
use crate::app::content_edit::multi;
use crate::app::content_edit::test_support::Fixture;
use crate::app::i18n::tr;
use crate::app::state::{
    ContentEditAccess, ContentSelection, DocumentSession, SelectedImage, Viewer,
};
use crate::app::update_content_edit_controls;

/// A line of text and two rectangles, no two sharing an edge or a center.
const PAGE: &[u8] = b"BT /F1 24 Tf 100 700 Td (Hello world) Tj ET\n\
0 0 1 rg 250 300 80 40 re f\n\
1 0 0 rg 150 500 30 60 re f";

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

/// What the held refresh will say once it lands.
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

/// Selects `members` on page 0, the way a marquee leaves them.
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

fn displayed(viewer: &Viewer, rect: Rect) -> Shown {
    let placement = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .expect("a session")
        .pages[0]
        .placement();
    frame::shown(rect, placement)
}

fn button(viewer: &Viewer, edge: Edge) -> gtk::Button {
    viewer.edit_panel.inspector.align.button(edge).clone()
}

/// What `edge` lines up, read off a displayed box.
fn line(edge: Edge, shown: Shown) -> f64 {
    match edge {
        Edge::Left => shown.left,
        Edge::Center => shown.left + shown.width / 2.0,
        Edge::Right => shown.left + shown.width,
        Edge::Top => shown.top,
        Edge::Middle => shown.top + shown.height / 2.0,
        Edge::Bottom => shown.top + shown.height,
    }
}

/// The coordinate `edge` must leave alone.
fn across(edge: Edge, shown: Shown) -> f64 {
    match edge {
        Edge::Left | Edge::Center | Edge::Right => shown.top,
        Edge::Top | Edge::Middle | Edge::Bottom => shown.left,
    }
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

fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() < 0.05, "{what}: {a} vs {b}");
}

/// Presses `edge` with everything selected and checks where it all landed.
fn aligns(viewer: &Viewer, edge: Edge) {
    let before: Vec<Shown> = items(&shown(viewer))
        .into_iter()
        .map(|rect| displayed(viewer, rect))
        .collect();
    let target = line(edge, union_of(&before));
    select_all(viewer);
    let button = button(viewer, edge);
    assert!(button.is_sensitive(), "{edge:?} is offered");

    button.emit_clicked();

    let queued = entries(viewer);
    assert_eq!(queued.len(), 1, "{edge:?}: {:?}", viewer.last_said());
    assert!(
        matches!(queued[0], Command::Batch(_)),
        "{edge:?} is one batch"
    );
    assert_eq!(pending_message(viewer), Some(tr("edit-inspector-aligned")));
    let after: Vec<Shown> = items(&shown(viewer))
        .into_iter()
        .map(|rect| displayed(viewer, rect))
        .collect();
    for (was, now) in before.iter().zip(&after) {
        close(line(edge, *now), target, &format!("{edge:?} lines up"));
        close(
            across(edge, *now),
            across(edge, *was),
            &format!("{edge:?} across"),
        );
        close(now.width, was.width, "width");
        close(now.height, was.height, "height");
    }
}

fn undo(viewer: &Viewer) {
    crate::app::annotations::update_annotation_controls(viewer);
    assert!(viewer.undo_action.is_enabled(), "there is a step to undo");
    viewer.undo_action.activate(None);
}

#[gtk::test]
fn gtk_ui_each_edge_lines_the_selection_up_and_one_undo_takes_it_back() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let original = items(&shown(viewer));
    for edge in Edge::ALL {
        aligns(viewer, edge);

        undo(viewer);

        assert!(
            entries(viewer).is_empty(),
            "{edge:?}: one step took it all back"
        );
        assert_eq!(items(&shown(viewer)), original, "{edge:?}");
    }
}

#[gtk::test]
fn gtk_ui_a_selection_already_lined_up_records_nothing_more() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    aligns(viewer, Edge::Left);

    button(viewer, Edge::Left).emit_clicked();

    assert_eq!(entries(viewer).len(), 1);
    assert_eq!(viewer.last_said(), tr("edit-inspector-already-aligned"));
}

/// On a turned page, left and top are the displayed page's.
#[gtk::test]
fn gtk_ui_a_turned_page_aligns_the_edges_the_reader_sees() {
    for rotation in [PageRotation::Clockwise90, PageRotation::Clockwise270] {
        let fixture = page(rotation);
        let viewer = fixture.viewer();
        for edge in [Edge::Left, Edge::Bottom] {
            aligns(viewer, edge);
            undo(viewer);
        }
    }
}

#[gtk::test]
fn gtk_ui_the_buttons_wait_for_two_items_on_an_editable_page() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let row = &viewer.edit_panel.inspector.align;
    update_content_edit_controls(viewer);
    assert!(!row.root.get_visible(), "nothing selected");

    let content = shown(viewer);
    with_session(viewer, |session| {
        session.selected_image = Some(SelectedImage {
            page_index: 0,
            item: pdf_document::ImageItem {
                id: ContentItemId(77),
                page: PageId(0),
                bbox: content.paths[0].bbox,
                source: pdf_document::ImageSource::Resource("Im1".into()),
            },
        });
    });
    assert!(
        !row.root.get_visible(),
        "one object has nothing to align with"
    );
    with_session(viewer, |session| session.selected_image = None);

    hold(
        viewer,
        pdf_edit::Selection {
            paths: vec![content.paths[0].clone()],
            ..pdf_edit::Selection::default()
        },
    );
    assert!(row.root.get_visible(), "the multi-selection view");
    for edge in Edge::ALL {
        assert!(
            !button(viewer, edge).is_sensitive(),
            "{edge:?} with one item"
        );
    }

    select_all(viewer);
    for edge in Edge::ALL {
        let button = button(viewer, edge);
        assert!(button.is_sensitive(), "{edge:?}");
        assert!(button.is_focusable(), "{edge:?} is reachable by keyboard");
        let name = tr(edge.name_key());
        assert_eq!(button.tooltip_text().as_deref(), Some(name.as_str()));
    }

    with_session(viewer, |session| {
        session.content_edit_access = ContentEditAccess::Forbidden;
    });
    for edge in Edge::ALL {
        assert!(
            !button(viewer, edge).is_sensitive(),
            "{edge:?} on a locked document"
        );
    }
}

/// A member the page cannot move refuses the whole align: nothing moves,
/// not even the members that could.
#[gtk::test]
fn gtk_ui_one_item_that_cannot_move_refuses_the_whole_align() {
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
    hold(viewer, members.clone());
    let before = viewer.last_said();

    button(viewer, Edge::Left).emit_clicked();

    assert_ne!(viewer.last_said(), before, "the refusal is said");
    assert!(entries(viewer).is_empty(), "{:?}", viewer.last_said());
    assert_eq!(pending_message(viewer), None, "nothing to show");
    assert_eq!(items(&shown(viewer)), original);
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
fn gtk_ui_a_document_that_refuses_content_edits_refuses_an_align() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    select_all(viewer);
    with_session(viewer, |session| {
        session.content_edit_access = ContentEditAccess::Forbidden;
    });

    super::align(viewer, Edge::Top);

    assert!(entries(viewer).is_empty());
    assert_eq!(pending_message(viewer), None);
    assert_eq!(
        viewer.last_said(),
        viewer.content_edit_refusal().expect("a refusal")
    );
}

/// The displayed directions agree with the inspector's own arithmetic
/// (`frame::to_pdf`): one point right or down lands on the PDF axis
/// `pdf_axis` names, the way it says.
#[test]
fn the_displayed_axes_follow_the_turn_the_way_the_fields_do() {
    let rect = Rect {
        x: 10.0,
        y: 20.0,
        width: 30.0,
        height: 40.0,
    };
    let was = Shown {
        left: 0.0,
        top: 0.0,
        width: 1.0,
        height: 1.0,
    };
    for rotation in [
        PageRotation::None,
        PageRotation::Clockwise90,
        PageRotation::Clockwise180,
        PageRotation::Clockwise270,
    ] {
        for horizontal in [true, false] {
            let now = if horizontal {
                Shown { left: 1.0, ..was }
            } else {
                Shown { top: 1.0, ..was }
            };
            let moved = frame::to_pdf(rect, was, now, rotation);
            let (dx, dy) = (moved.x - rect.x, moved.y - rect.y);
            let (axis, forward) = pdf_axis(horizontal, rotation);
            let sign = if forward { 1.0 } else { -1.0 };
            let expected = match axis {
                Axis::X => (sign, 0.0),
                Axis::Y => (0.0, sign),
            };
            assert_eq!((dx, dy), expected, "{rotation:?} horizontal={horizontal}");
        }
    }
}

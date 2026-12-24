//! Spacing a selection evenly (#892), through the buttons: the outer two
//! items stay, the ones between land with equal gaps as the reader sees the
//! page, in one undo step, or nothing moves at all.

use gtk::prelude::*;
use pdf_document::{Command, ContentItemId, PageContent, PageId, PathItem, PathPaint, Rect};
use pdf_render::PageRotation;

use super::{distributed, Direction, Spread};
use crate::app::content_edit::inspector::frame::{self, Shown};
use crate::app::content_edit::multi;
use crate::app::content_edit::test_support::Fixture;
use crate::app::i18n::tr;
use crate::app::state::{ContentEditAccess, ContentSelection, DocumentSession, Viewer};
use crate::app::update_content_edit_controls;

/// A short line of text and three rectangles of different sizes, spread
/// unevenly along both axes.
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

/// Each item's PDF box in page-content order: the text block whole, then
/// every shape.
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

fn displayed_items(viewer: &Viewer) -> Vec<Shown> {
    let placement = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .expect("a session")
        .pages[0]
        .placement();
    items(&shown(viewer))
        .into_iter()
        .map(|rect| frame::shown(rect, placement))
        .collect()
}

fn button(viewer: &Viewer, direction: Direction) -> gtk::Button {
    viewer
        .edit_panel
        .inspector
        .distribute
        .button(direction)
        .clone()
}

/// A displayed box's start and length along `direction`, and its start
/// across it.
fn along(direction: Direction, shown: Shown) -> (f64, f64, f64) {
    match direction {
        Direction::Horizontal => (shown.left, shown.width, shown.top),
        Direction::Vertical => (shown.top, shown.height, shown.left),
    }
}

fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() < 0.05, "{what}: {a} vs {b}");
}

/// Presses `direction` with everything selected and checks where it all
/// landed: outer two unmoved, equal gaps, nothing moved across or resized.
fn distributes(viewer: &Viewer, direction: Direction) {
    let before = displayed_items(viewer);
    let mut order: Vec<usize> = (0..before.len()).collect();
    order.sort_by(|&a, &b| {
        along(direction, before[a])
            .0
            .total_cmp(&along(direction, before[b]).0)
    });
    select_all(viewer);
    let button = button(viewer, direction);
    assert!(button.is_sensitive(), "{direction:?} is offered");

    button.emit_clicked();

    let queued = entries(viewer);
    assert_eq!(queued.len(), 1, "{direction:?}: {:?}", viewer.last_said());
    assert!(matches!(queued[0], Command::Batch(_)), "one batch");
    assert_eq!(
        pending_message(viewer),
        Some(tr("edit-inspector-distributed"))
    );
    let after = displayed_items(viewer);
    let (first, last) = (order[0], order[order.len() - 1]);
    for outer in [first, last] {
        close(
            along(direction, after[outer]).0,
            along(direction, before[outer]).0,
            &format!("{direction:?}: outer item {outer} stays"),
        );
    }
    for (was, now) in before.iter().zip(&after) {
        close(along(direction, *now).2, along(direction, *was).2, "across");
        close(now.width, was.width, "width");
        close(now.height, was.height, "height");
    }
    let gaps: Vec<f64> = order
        .windows(2)
        .map(|pair| {
            let (start, length, _) = along(direction, after[pair[0]]);
            along(direction, after[pair[1]]).0 - (start + length)
        })
        .collect();
    for gap in &gaps {
        close(
            *gap,
            gaps[0],
            &format!("{direction:?}: equal gaps {gaps:?}"),
        );
    }
    let gaps_before: Vec<f64> = order
        .windows(2)
        .map(|pair| {
            let (start, length, _) = along(direction, before[pair[0]]);
            along(direction, before[pair[1]]).0 - (start + length)
        })
        .collect();
    assert!(
        gaps_before
            .iter()
            .any(|gap| (gap - gaps_before[0]).abs() > 1.0),
        "the fixture starts uneven: {gaps_before:?}"
    );
}

fn undo(viewer: &Viewer) {
    crate::app::annotations::update_annotation_controls(viewer);
    assert!(viewer.undo_action.is_enabled(), "there is a step to undo");
    viewer.undo_action.activate(None);
}

#[gtk::test]
fn gtk_ui_each_direction_spaces_uneven_items_evenly_and_one_undo_takes_it_back() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let original = items(&shown(viewer));
    for direction in Direction::ALL {
        distributes(viewer, direction);

        undo(viewer);

        assert!(entries(viewer).is_empty(), "{direction:?}: one step");
        assert_eq!(items(&shown(viewer)), original, "{direction:?}");
    }
}

/// On a turned page, horizontal and vertical are the displayed page's.
#[gtk::test]
fn gtk_ui_a_turned_page_distributes_along_the_axes_the_reader_sees() {
    for rotation in [PageRotation::Clockwise90, PageRotation::Clockwise270] {
        let fixture = page(rotation);
        let viewer = fixture.viewer();
        for direction in Direction::ALL {
            distributes(viewer, direction);
            undo(viewer);
        }
    }
}

/// The page decides the order, not the order things were picked in.
#[gtk::test]
fn gtk_ui_the_result_does_not_depend_on_the_selection_order() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let members = select_all(viewer);
    button(viewer, Direction::Horizontal).emit_clicked();
    let forwards = items(&shown(viewer));
    undo(viewer);

    let mut reversed = members;
    reversed.paths.reverse();
    reversed.runs.reverse();
    hold(viewer, reversed);
    super::distribute(viewer, Direction::Horizontal);

    let backwards = items(&shown(viewer));
    for (a, b) in forwards.iter().zip(&backwards) {
        close(a.x, b.x, "x");
        close(a.y, b.y, "y");
    }
}

#[gtk::test]
fn gtk_ui_a_selection_already_spaced_evenly_records_nothing_more() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    distributes(viewer, Direction::Vertical);

    button(viewer, Direction::Vertical).emit_clicked();

    assert_eq!(entries(viewer).len(), 1);
    assert_eq!(viewer.last_said(), tr("edit-inspector-already-distributed"));
}

#[gtk::test]
fn gtk_ui_the_buttons_wait_for_three_items_on_one_editable_page() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let row = &viewer.edit_panel.inspector.distribute;
    update_content_edit_controls(viewer);
    assert!(!row.root.get_visible(), "nothing selected");

    let content = shown(viewer);
    hold(
        viewer,
        pdf_edit::Selection {
            paths: content.paths[..2].to_vec(),
            ..pdf_edit::Selection::default()
        },
    );
    assert!(row.root.get_visible(), "the multi-selection view");
    assert!(
        viewer.edit_panel.inspector.align.root.get_visible(),
        "beside the align row"
    );
    for direction in Direction::ALL {
        assert!(
            !button(viewer, direction).is_sensitive(),
            "{direction:?} with two items"
        );
    }
    super::distribute(viewer, Direction::Horizontal);
    assert!(entries(viewer).is_empty(), "two items: nothing to do");

    let mut elsewhere = content.paths.clone();
    elsewhere[2].page = PageId(1);
    hold(
        viewer,
        pdf_edit::Selection {
            paths: elsewhere,
            ..pdf_edit::Selection::default()
        },
    );
    for direction in Direction::ALL {
        assert!(
            !button(viewer, direction).is_sensitive(),
            "{direction:?} across pages"
        );
    }

    hold(
        viewer,
        pdf_edit::Selection {
            paths: content.paths.clone(),
            ..pdf_edit::Selection::default()
        },
    );
    for direction in Direction::ALL {
        let button = button(viewer, direction);
        assert!(button.is_sensitive(), "{direction:?} with three items");
        assert!(button.is_focusable(), "{direction:?} is reachable by Tab");
        let name = tr(direction.name_key());
        assert_eq!(button.tooltip_text().as_deref(), Some(name.as_str()));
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
    for direction in Direction::ALL {
        assert!(!button(viewer, direction).is_sensitive(), "{direction:?}");
        super::distribute(viewer, direction);
    }
    assert!(entries(viewer).is_empty());
}

/// A member the page cannot move refuses the whole press: nothing moves,
/// not even the members that could.
#[gtk::test]
fn gtk_ui_one_item_that_cannot_move_refuses_the_whole_distribution() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let original = items(&shown(viewer));
    let mut members = select_all(viewer);
    members.paths.push(PathItem {
        id: ContentItemId(9_999),
        page: PageId(0),
        bbox: Rect {
            x: 200.0,
            y: 400.0,
            width: 20.0,
            height: 20.0,
        },
        paint: PathPaint::Fill,
    });
    hold(viewer, members.clone());
    let before = viewer.last_said();

    button(viewer, Direction::Horizontal).emit_clicked();

    assert_ne!(viewer.last_said(), before, "the refusal is said");
    assert!(entries(viewer).is_empty(), "{:?}", viewer.last_said());
    assert_eq!(pending_message(viewer), None);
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
fn gtk_ui_a_document_that_refuses_content_edits_refuses_a_distribution() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    select_all(viewer);
    with_session(viewer, |session| {
        session.content_edit_access = ContentEditAccess::Forbidden;
    });

    super::distribute(viewer, Direction::Vertical);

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

fn shapes(paths: Vec<PathItem>) -> pdf_edit::Selection {
    pdf_edit::Selection {
        paths,
        ..pdf_edit::Selection::default()
    }
}

fn moved(spread: Option<Spread>) -> Vec<Rect> {
    match spread {
        Some(Spread::Moved(selection)) => selection.paths.iter().map(|p| p.bbox).collect(),
        other => panic!("expected a move, got {other:?}"),
    }
}

/// Items that overlap so much the gaps add up to less than nothing still
/// get equal gaps: equal overlaps, not a refusal.
#[test]
fn overlapping_items_get_equal_overlaps() {
    let selection = shapes(vec![
        shape(1, 0.0, 0.0, 50.0, 10.0),
        shape(2, 10.0, 0.0, 50.0, 10.0),
        shape(3, 40.0, 0.0, 30.0, 10.0),
    ]);
    // Lengths 130 over an extent of 70: three items, two gaps of -30.
    let boxes = moved(distributed(
        &selection,
        &[],
        Direction::Horizontal,
        PageRotation::None,
    ));
    assert_eq!(boxes[0].x, 0.0);
    assert_eq!(boxes[2].x, 40.0);
    assert!((boxes[1].x - 20.0).abs() < 1e-9, "{boxes:?}");
}

#[test]
fn even_spacing_is_already_there_and_two_items_are_not_enough() {
    let even = shapes(vec![
        shape(1, 0.0, 0.0, 10.0, 10.0),
        shape(2, 20.0, 0.0, 30.0, 10.0),
        shape(3, 60.0, 0.0, 5.0, 10.0),
    ]);
    assert_eq!(
        distributed(&even, &[], Direction::Horizontal, PageRotation::None),
        Some(Spread::Already)
    );
    let two = shapes(even.paths[..2].to_vec());
    assert_eq!(
        distributed(&two, &[], Direction::Horizontal, PageRotation::None),
        None
    );
}

/// Upside down the displayed left is the PDF right: the outer items are
/// still the displayed outer ones, and the gaps come out equal.
#[test]
fn a_page_turned_upside_down_spreads_along_the_displayed_axis() {
    let selection = shapes(vec![
        shape(1, 0.0, 0.0, 10.0, 10.0),
        shape(2, 15.0, 0.0, 20.0, 10.0),
        shape(3, 90.0, 0.0, 10.0, 10.0),
    ]);
    let boxes = moved(distributed(
        &selection,
        &[],
        Direction::Horizontal,
        PageRotation::Clockwise180,
    ));
    assert_eq!(boxes[0].x, 0.0);
    assert_eq!(boxes[2].x, 90.0);
    // Extent 100, lengths 40: gaps of 30.
    assert!((boxes[1].x - 40.0).abs() < 1e-9, "{boxes:?}");
}

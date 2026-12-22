//! Groups through the window: the presses, keys, menus and edits a reader
//! makes, over a real page opened from bytes.

mod editing;
mod history;
mod model;
mod offered;
mod picking;
mod saving;
mod together;

use gtk::prelude::*;
use pdf_document::{Command, PageContent, PageId};
use pdf_edit::Selection;
use pdf_render::PageRotation;

use super::act::Act;
use crate::app::content_edit::test_support::Fixture;
use crate::app::content_edit::{begin_drag, extend_drag, handle_drag_end};
use crate::app::state::{DocumentSession, Viewer};
use crate::app::{drag_copy, update_content_edit_controls};

/// Two lines of text and three rectangles, none touching another.
const PAGE: &[u8] = b"BT /F1 24 Tf 100 700 Td (Alpha) Tj ET\n\
BT /F1 24 Tf 100 500 Td (Beta) Tj ET\n\
1 0 0 rg 100 300 50 50 re f\n\
0 0 1 rg 250 300 60 40 re f\n\
0 1 0 rg 400 600 30 30 re f";

const ALPHA: (f64, f64) = (120.0, 708.0);
const BETA: (f64, f64) = (120.0, 508.0);
const RED: (f64, f64) = (125.0, 325.0);
const BLUE: (f64, f64) = (280.0, 320.0);
const GREEN: (f64, f64) = (415.0, 615.0);
const REACH: f64 = 4.0;

/// `PAGE`'s two lines and the four rules of a table, one stroke colour to
/// all of them: two start at its lower left corner, two more end where
/// another starts.
const TABLE: &[u8] = b"BT /F1 24 Tf 100 700 Td (Alpha) Tj ET\n\
BT /F1 24 Tf 100 500 Td (Beta) Tj ET\n\
100 200 m 400 200 l S\n100 200 m 100 350 l S\n\
100 350 m 400 350 l S\n400 200 m 400 350 l S";

/// The middle of each of [`TABLE`]'s rules: bottom, left, top, right.
const RULES: [(f64, f64); 4] = [
    (250.0, 200.0),
    (100.0, 275.0),
    (250.0, 350.0),
    (400.0, 275.0),
];

/// `PAGE`, opened, in content-edit mode. Refreshes are held, so every edit
/// lands in the model and none reopens the page through pdfium; [`settle`]
/// does what a refresh does to the page's items.
fn page() -> Fixture {
    page_of(PAGE)
}

fn page_of(content: &[u8]) -> Fixture {
    let fixture = Fixture::opened_page(content, PageRotation::None);
    let viewer = fixture.viewer();
    viewer.state.borrow_mut().preview_refresh_in_flight = true;
    fixture
}

fn with_session<R>(viewer: &Viewer, act: impl FnOnce(&mut DocumentSession) -> R) -> R {
    act(viewer
        .state
        .borrow_mut()
        .session
        .as_mut()
        .expect("a session"))
}

/// The page as the canvas shows it, pending edits layered on.
fn shown(viewer: &Viewer) -> PageContent {
    with_session(viewer, |session| {
        crate::app::content_edit::image::pending_content(session, PageId(0))
            .expect("the page reads")
    })
}

/// Reads the page again, as the refresh of an edit does.
fn settle(viewer: &Viewer) {
    let content = shown(viewer);
    with_session(viewer, |session| session.pages[0].content = Some(content));
}

fn held(viewer: &Viewer) -> Selection {
    with_session(viewer, |session| {
        session
            .content_selection
            .as_ref()
            .map(|held| held.members.clone())
            .unwrap_or_default()
    })
}

/// The selection as the reader would name it: its texts, then its shapes'
/// lower left corners, sorted.
fn picked(viewer: &Viewer) -> Vec<String> {
    let held = held(viewer);
    let texts = held.runs.iter().map(|run| run.text.clone());
    let shapes = held
        .paths
        .iter()
        .map(|path| format!("{:.0},{:.0}", path.bbox.x, path.bbox.y));
    let mut named: Vec<_> = texts.chain(shapes).collect();
    named.sort();
    named
}

/// A press at `from` let go at `to`, and the refresh that follows.
fn drag_with(fixture: &Fixture, from: (f64, f64), to: (f64, f64), shift: bool, copy: bool) {
    drag_unsettled(fixture, from, to, shift, copy);
    settle(fixture.viewer());
}

/// [`drag_with`], with the refresh still to come.
fn drag_unsettled(fixture: &Fixture, from: (f64, f64), to: (f64, f64), shift: bool, copy: bool) {
    let viewer = fixture.viewer();
    drag_copy::begin(viewer);
    begin_drag(viewer, 0, from, REACH, shift);
    if from != to {
        extend_drag(viewer, to, false);
        drag_copy::update(viewer, None, copy);
    }
    let (start, end) = (fixture.on_screen(from), fixture.on_screen(to));
    let offset = (end.0 - start.0, end.1 - start.1);
    if !drag_copy::finish(viewer, offset) {
        handle_drag_end(viewer, 0, Some(start), offset.0, offset.1);
    }
    drag_copy::end(viewer);
}

fn drag(fixture: &Fixture, from: (f64, f64), to: (f64, f64)) {
    drag_with(fixture, from, to, false, false);
}

fn click(fixture: &Fixture, at: (f64, f64)) {
    drag(fixture, at, at);
}

fn shift_click(fixture: &Fixture, at: (f64, f64)) {
    drag_with(fixture, at, at, true, false);
}

/// Lets go of the selection, on bare page.
fn deselect(fixture: &Fixture) {
    click(fixture, (550.0, 60.0));
    assert!(picked(fixture.viewer()).is_empty());
}

/// A key, as the window delivers it: through its action.
fn press(viewer: &Viewer, act: Act) {
    update_content_edit_controls(viewer);
    let action = &viewer.annotation_buttons.group_actions[act as usize];
    assert!(action.is_enabled(), "{act:?} is live");
    action.activate(None);
}

/// Groups the items at `points`, picked one by one.
fn group(fixture: &Fixture, points: &[(f64, f64)]) {
    deselect(fixture);
    for point in points {
        shift_click(fixture, *point);
    }
    press(fixture.viewer(), Act::Group);
}

fn step(viewer: &Viewer, undo: bool) {
    crate::app::annotations::update_annotation_controls(viewer);
    let action = if undo {
        &viewer.undo_action
    } else {
        &viewer.redo_action
    };
    assert!(action.is_enabled(), "there is a step, undo: {undo}");
    action.activate(None);
    settle(viewer);
}

fn undo(viewer: &Viewer) {
    step(viewer, true);
}

fn redo(viewer: &Viewer) {
    step(viewer, false);
}

fn delete(viewer: &Viewer) {
    assert!(crate::app::content_edit::delete_selection(viewer));
    settle(viewer);
}

fn duplicate(viewer: &Viewer) {
    crate::app::content_edit::duplicate::duplicate(viewer);
    settle(viewer);
}

fn entries(viewer: &Viewer) -> Vec<Command> {
    with_session(viewer, |session| {
        let document = session.document_model.as_ref().expect("a model");
        document.pending_edits.entries().to_vec()
    })
}

fn generation(viewer: &Viewer) -> u64 {
    with_session(viewer, |session| session.content_checkpoints.generation())
}

//! What the group and lock tests share: a real page opened from bytes, and
//! the presses, keys and edits a reader makes on it.

use gtk::prelude::*;
use pdf_document::{Command, PageContent, PageId, TextRun};
use pdf_edit::Selection;
use pdf_render::PageRotation;

use crate::app::content_edit::duplicate::duplicate_by;
use crate::app::content_edit::groups::act::Act;
use crate::app::content_edit::test_support::{self, Fixture};
use crate::app::content_edit::{begin_drag, extend_drag, handle_drag_end};
use crate::app::state::{DocumentSession, DocumentSource, Viewer};
use crate::app::test_support::{pump_for, FileDocument};
use crate::app::write::save;
use crate::app::{drag_copy, update_content_edit_controls};

/// Two lines of text and three rectangles, none touching another.
pub(crate) const PAGE: &[u8] = b"BT /F1 24 Tf 100 700 Td (Alpha) Tj ET\n\
BT /F1 24 Tf 100 500 Td (Beta) Tj ET\n\
1 0 0 rg 100 300 50 50 re f\n\
0 0 1 rg 250 300 60 40 re f\n\
0 1 0 rg 400 600 30 30 re f";

pub(crate) const ALPHA: (f64, f64) = (120.0, 708.0);
pub(crate) const BETA: (f64, f64) = (120.0, 508.0);
pub(crate) const RED: (f64, f64) = (125.0, 325.0);
pub(crate) const BLUE: (f64, f64) = (280.0, 320.0);
pub(crate) const GREEN: (f64, f64) = (415.0, 615.0);
pub(crate) const REACH: f64 = 4.0;

/// `PAGE`'s two lines and the four rules of a table, one stroke colour to
/// all of them: two start at its lower left corner, two more end where
/// another starts.
pub(crate) const TABLE: &[u8] = b"BT /F1 24 Tf 100 700 Td (Alpha) Tj ET\n\
BT /F1 24 Tf 100 500 Td (Beta) Tj ET\n\
100 200 m 400 200 l S\n100 200 m 100 350 l S\n\
100 350 m 400 350 l S\n400 200 m 400 350 l S";

/// The middle of each of [`TABLE`]'s rules: bottom, left, top, right.
pub(crate) const RULES: [(f64, f64); 4] = [
    (250.0, 200.0),
    (100.0, 275.0),
    (250.0, 350.0),
    (400.0, 275.0),
];

/// `PAGE`, opened, in content-edit mode. Refreshes are held, so every edit
/// lands in the model and none reopens the page through pdfium; [`settle`]
/// does what a refresh does to the page's items.
pub(crate) fn page() -> Fixture {
    page_of(PAGE)
}

pub(crate) fn page_of(content: &[u8]) -> Fixture {
    let fixture = Fixture::opened_page(content, PageRotation::None);
    let viewer = fixture.viewer();
    viewer.state.borrow_mut().preview_refresh_in_flight = true;
    fixture
}

pub(crate) fn with_session<R>(viewer: &Viewer, act: impl FnOnce(&mut DocumentSession) -> R) -> R {
    act(viewer
        .state
        .borrow_mut()
        .session
        .as_mut()
        .expect("a session"))
}

/// The page as the canvas shows it, pending edits layered on.
pub(crate) fn shown(viewer: &Viewer) -> PageContent {
    with_session(viewer, |session| {
        crate::app::content_edit::image::pending_content(session, PageId(0))
            .expect("the page reads")
    })
}

/// Reads the page again, as the refresh of an edit does.
pub(crate) fn settle(viewer: &Viewer) {
    let content = shown(viewer);
    with_session(viewer, |session| session.pages[0].content = Some(content));
}

pub(crate) fn held(viewer: &Viewer) -> Selection {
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
pub(crate) fn picked(viewer: &Viewer) -> Vec<String> {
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
pub(crate) fn drag_with(
    fixture: &Fixture,
    from: (f64, f64),
    to: (f64, f64),
    shift: bool,
    copy: bool,
) {
    drag_unsettled(fixture, from, to, shift, copy);
    settle(fixture.viewer());
}

/// [`drag_with`], with the refresh still to come.
pub(crate) fn drag_unsettled(
    fixture: &Fixture,
    from: (f64, f64),
    to: (f64, f64),
    shift: bool,
    copy: bool,
) {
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

pub(crate) fn drag(fixture: &Fixture, from: (f64, f64), to: (f64, f64)) {
    drag_with(fixture, from, to, false, false);
}

pub(crate) fn click(fixture: &Fixture, at: (f64, f64)) {
    drag(fixture, at, at);
}

pub(crate) fn shift_click(fixture: &Fixture, at: (f64, f64)) {
    drag_with(fixture, at, at, true, false);
}

/// Lets go of the selection, on bare page.
pub(crate) fn deselect(fixture: &Fixture) {
    click(fixture, (550.0, 60.0));
    assert!(picked(fixture.viewer()).is_empty());
}

/// A key, as the window delivers it: through its action.
pub(crate) fn press(viewer: &Viewer, act: Act) {
    update_content_edit_controls(viewer);
    let action = &viewer.annotation_buttons.group_actions[act as usize];
    assert!(action.is_enabled(), "{act:?} is live");
    action.activate(None);
}

/// Groups the items at `points`, picked one by one.
pub(crate) fn group(fixture: &Fixture, points: &[(f64, f64)]) {
    deselect(fixture);
    for point in points {
        shift_click(fixture, *point);
    }
    press(fixture.viewer(), Act::Group);
}

pub(crate) fn step(viewer: &Viewer, undo: bool) {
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

pub(crate) fn undo(viewer: &Viewer) {
    step(viewer, true);
}

pub(crate) fn redo(viewer: &Viewer) {
    step(viewer, false);
}

pub(crate) fn delete(viewer: &Viewer) {
    assert!(crate::app::content_edit::delete_selection(viewer));
    settle(viewer);
}

pub(crate) fn duplicate(viewer: &Viewer) {
    crate::app::content_edit::duplicate::duplicate(viewer);
    settle(viewer);
}

pub(crate) fn entries(viewer: &Viewer) -> Vec<Command> {
    with_session(viewer, |session| {
        let document = session.document_model.as_ref().expect("a model");
        document.pending_edits.entries().to_vec()
    })
}

pub(crate) fn generation(viewer: &Viewer) -> u64 {
    with_session(viewer, |session| session.content_checkpoints.generation())
}

/// Two edits, the second one the queue cannot take, so that the core writes
/// the first into a new base: a line is copied, and the copy retyped.
pub(crate) fn force_checkpoint(fixture: &Fixture) {
    let viewer = fixture.viewer();
    let line = Selection {
        runs: vec![run(viewer, "Beta")],
        ..Selection::default()
    };
    duplicate_by(viewer, 0, &line, (200.0, -100.0));
    settle(viewer);
    retype_the_copy(viewer);
}

pub(crate) fn run(viewer: &Viewer, text: &str) -> TextRun {
    let mut runs = shown(viewer).text_runs.into_iter();
    runs.find(|run| run.text == text).expect("the line")
}

/// Retypes the line pasted last, which takes a checkpoint.
pub(crate) fn retype_the_copy(viewer: &Viewer) {
    let before = generation(viewer);
    let pasted = |run: &TextRun| pdf_edit::pending_log_index(run.id).is_some();
    let item = shown(viewer).text_runs.into_iter().rfind(pasted);
    record(
        viewer,
        Command::ReplaceTextRunContent {
            item: item.expect("a pasted line"),
            after: "Gamma".to_string(),
        },
    );
    assert_eq!(generation(viewer), before + 1, "a checkpoint was taken");
}

pub(crate) fn record(viewer: &Viewer, command: Command) {
    with_session(viewer, |session| {
        test_support::record(session, command).expect("the edit records");
    });
    settle(viewer);
}

/// Queues a restack of `selection`. Until it is written the page is shown in
/// the order it had, so the order no longer tells twins apart.
pub(crate) fn restack(viewer: &Viewer, selection: Selection, to: pdf_document::Restack) {
    let Selection {
        runs,
        images,
        paths,
    } = selection;
    let command = Command::RestackContent {
        runs,
        images,
        paths,
        to,
    };
    with_session(viewer, |session| {
        test_support::record(session, command).expect("the restack records");
    });
}

/// [`restack`]s "Beta" over everything else.
pub(crate) fn restack_beta(viewer: &Viewer) {
    let beta = Selection {
        runs: vec![run(viewer, "Beta")],
        ..Selection::default()
    };
    restack(viewer, beta, pdf_document::Restack::ToFront);
}

/// The pointer comes to rest on `at`, by way of `inside` the item there.
/// Returns which part of an item it is on.
pub(crate) fn rest_on(
    fixture: &Fixture,
    inside: (f64, f64),
    at: (f64, f64),
) -> Option<crate::app::content_edit::hover::Zone> {
    let viewer = fixture.viewer();
    let area = with_session(viewer, |session| session.pages[0].highlights.clone());
    for point in [inside, at] {
        let (x, y) = fixture.on_screen(point);
        crate::app::content_edit::hover::pointer_moved(viewer, &area, 0, x, y);
    }
    with_session(viewer, |session| {
        session.content_hover.as_ref().map(|hover| hover.zone)
    })
}

/// [`rest_on`] the border band of the item there.
pub(crate) fn hover(fixture: &Fixture, inside: (f64, f64), at: (f64, f64)) {
    let zone = rest_on(fixture, inside, at);
    assert_eq!(zone, Some(crate::app::content_edit::hover::Zone::Border));
}

/// `base`, written to a file opened in content-edit mode.
pub(crate) fn open(name: &str, base: &mut lopdf::Document) -> FileDocument {
    let file = FileDocument::new(name);
    let path = file.folder.join("groups.pdf");
    base.save(&path).expect("write the test file");
    file.open(DocumentSource::File(path));
    file.built.viewer.state.borrow_mut().content_edit_mode = true;
    file
}

/// [`PAGE`], as a document.
pub(crate) fn painted() -> lopdf::Document {
    document_of(PAGE)
}

pub(crate) fn document_of(content: &[u8]) -> lopdf::Document {
    let mut base = gen_fixtures::build_multi_line_page_document(&["Hello world"]);
    let page = *base.get_pages().get(&1).expect("the fixture's page");
    base.change_page_content(page, content.to_vec())
        .expect("the page takes the new content");
    base
}

/// Every item of page `index` as it is shown.
pub(crate) fn items(viewer: &Viewer, index: usize) -> Selection {
    with_session(viewer, |session| {
        let page = session.document_model.as_ref().expect("a model").pages[index].id;
        let content = crate::app::content_edit::image::pending_content(session, page)
            .expect("the page reads");
        crate::app::content_edit::tracked::all_of(&content)
    })
}

pub(crate) fn save_and_wait(file: &FileDocument) {
    file.mark_dirty();
    save(&file.built.window, &file.built.viewer);
    file.wait_for_the_save();
    pump_for(std::time::Duration::from_millis(50));
}

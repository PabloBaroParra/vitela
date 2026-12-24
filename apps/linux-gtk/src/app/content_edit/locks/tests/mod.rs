//! Locks through the window: the presses, keys, menus and edits a reader
//! makes on locked items, over a real page opened from bytes.

mod allowed;
mod doors;
mod history;
mod offered;
mod painted;
mod picking;
mod saving;
mod toggling;

use gtk::prelude::*;
use pdf_document::{Command, PageId, TextRun};
use pdf_edit::Selection;

use super::{LINE_LOCKED, LOCKED, SEVERAL_LOCKED};
use crate::app::content_edit::clipboard;
use crate::app::content_edit::test_support::Fixture;
use crate::app::content_edit::tracked::testing::{press as press_group, *};
use crate::app::i18n::tr;
use crate::app::state::{DocumentSession, Viewer};
use crate::app::update_content_edit_controls;

/// A picture over most of the page, with a line of text and a square on it.
const BACKDROP: &[u8] = b"q 500 0 0 700 40 60 cm BI /W 1 /H 1 /CS /G /BPC 8 ID \x80 EI Q\n\
BT /F1 24 Tf 100 700 Td (Alpha) Tj ET\n\
1 0 0 rg 100 300 50 50 re f";
/// On the picture, and on nothing else.
const BARE: (f64, f64) = (300.0, 200.0);

/// What is selected, by name: its texts, then the lower left corners of its
/// images and shapes, sorted.
fn chosen(viewer: &Viewer) -> Vec<String> {
    let (_, held) =
        with_session(viewer, |session| clipboard::current_selection(session)).unwrap_or_default();
    let texts = held.runs.iter().map(|run| run.text.clone());
    let images = held.images.iter().map(|image| image.bbox);
    let shapes = held.paths.iter().map(|path| path.bbox);
    let boxes = images.chain(shapes);
    let boxes = boxes.map(|bbox| format!("{:.0},{:.0}", bbox.x, bbox.y));
    let mut named: Vec<_> = texts.chain(boxes).collect();
    named.sort();
    named
}

/// Lets go of everything, single items included.
fn let_go(viewer: &Viewer) {
    with_session(viewer, |session| {
        session.content_selection = None;
        session.selected_text_block = None;
        session.selected_image = None;
        session.selected_path = None;
    });
}

/// The key, as the window delivers it: through its action.
fn press_lock(viewer: &Viewer) {
    update_content_edit_controls(viewer);
    let action = &viewer.annotation_buttons.lock_action;
    assert!(action.is_enabled(), "the key is live");
    action.activate(None);
}

/// Selects the items at `points` and locks them; one is clicked, several are
/// gathered with Shift.
fn lock(fixture: &Fixture, points: &[(f64, f64)]) {
    let viewer = fixture.viewer();
    pick(fixture, points);
    press_lock(viewer);
    let_go(viewer);
}

fn pick(fixture: &Fixture, points: &[(f64, f64)]) {
    let_go(fixture.viewer());
    if let [point] = points {
        click(fixture, *point);
        return;
    }
    for point in points {
        shift_click(fixture, *point);
    }
}

/// How many items of the page are locked, a text block counting as one.
fn locked_count(viewer: &Viewer) -> usize {
    let all = crate::app::content_edit::tracked::all_of(&shown(viewer));
    with_session(viewer, |session| {
        let locked = super::keys_on(session, PageId(0));
        crate::app::content_edit::groups::units(&all, &[])
            .iter()
            .filter(|unit| unit.items().any(|item| locked.contains(&item)))
            .count()
    })
}

/// Everything a refusal must leave as it was.
#[derive(Debug, PartialEq)]
struct Untouched {
    entries: Vec<Command>,
    selected: Option<(usize, Selection)>,
    dirty: bool,
    revision: u64,
    generation: u64,
    editor: bool,
}

fn untouched(viewer: &Viewer) -> Untouched {
    let entries = entries(viewer);
    with_session(viewer, |session| Untouched {
        entries,
        selected: clipboard::current_selection(session),
        dirty: session.unsaved_to_disk,
        revision: session.edit_revision,
        generation: session.content_checkpoints.generation(),
        editor: session.content_editor.is_some(),
    })
}

/// What is said of the selection, which has something locked in it: one
/// object, or several.
fn why(viewer: &Viewer) -> String {
    let one = chosen(viewer).len() <= 1;
    tr(if one { LOCKED } else { SEVERAL_LOCKED })
}

/// Locks `item` as the toggle would, without selecting it.
fn lock_item(session: &mut DocumentSession, page: PageId, item: &Selection) {
    let item = crate::app::content_edit::tracked::keys(item);
    assert_eq!(session.content_tracked.lock(page, &[item]), 1);
}

/// Runs `door` on the selection, which must say it is locked and change
/// nothing.
fn refused(viewer: &Viewer, name: &str, door: impl FnOnce()) {
    let before = untouched(viewer);
    viewer.info("-");
    door();
    let reason = why(viewer);
    assert_eq!(viewer.last_said(), reason, "{name} says it is locked");
    assert_eq!(untouched(viewer), before, "{name} changes nothing");
}

/// The first line named `text`.
fn line(viewer: &Viewer, text: &str) -> TextRun {
    run(viewer, text)
}

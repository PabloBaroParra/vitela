//! Where the editor's reader comes back to after a page op changed the
//! height of pages above them — made from Organize, where the editor is not
//! on show and its scroller is not laid out, or from the editor itself.
//!
//! The position kept is page-anchored (a page and how far down it), and only
//! turned into a scroll offset against the pages as laid out when it is
//! applied. These cases pin each path that carries it: a turn laid out in
//! place, a full rebuild, and a tab parked and brought back.

use gtk::Adjustment;

use crate::app::home::show_editor;
use crate::app::page_stack::ReadingPosition;
use crate::app::state::DocumentSource;
use crate::app::test_support::{wait_until, FileDocument};

use super::command::rotate_page;
use super::*;

fn adjustment(viewer: &Viewer) -> Adjustment {
    viewer.scroll.vadjustment()
}

/// How tall the editor's pages are together, as laid out now.
fn extent(viewer: &Viewer) -> f64 {
    let state = viewer.state.borrow();
    let stack = &state.session.as_ref().unwrap().page_stack;
    let last = stack.len() - 1;
    stack.top(last) + f64::from(stack.height(last).unwrap())
}

/// Whether the scroller has been laid out for the pages as they are now —
/// an extent left over from taller pages does not count.
fn laid_out(viewer: &Viewer) -> bool {
    let adjustment = adjustment(viewer);
    (adjustment.upper() - extent(viewer).max(adjustment.page_size())).abs() <= 1.0
}

/// Where the scroller says the reader is, read against the pages as laid
/// out — not through anything the shell remembers.
fn reading_now(viewer: &Viewer) -> ReadingPosition {
    session(viewer)
        .page_stack
        .reading_position(adjustment(viewer).value())
}

/// Whether the scroller shows `reading`, against the pages as laid out now.
fn shows(viewer: &Viewer, reading: ReadingPosition) -> bool {
    let expected = session(viewer).page_stack.position_offset(reading);
    laid_out(viewer) && (adjustment(viewer).value() - expected).abs() < 1.0
}

fn wait_for_refresh(viewer: &Viewer) {
    assert!(wait_until(|| !viewer
        .state
        .borrow()
        .preview_refresh_in_flight));
}

/// Scrolls the editor to `value` (clamped as a user's scroll would be) and
/// waits for it to be laid out there.
fn scroll_to(viewer: &Viewer, value: f64) -> ReadingPosition {
    assert!(wait_until(|| laid_out(viewer)), "the editor is laid out");
    adjustment(viewer).set_value(value);
    assert!(wait_until(|| laid_out(viewer)));
    reading_now(viewer)
}

fn scroll_to_bottom(viewer: &Viewer) -> ReadingPosition {
    assert!(wait_until(|| laid_out(viewer)), "the editor is laid out");
    let adjustment = adjustment(viewer);
    scroll_to(viewer, adjustment.upper() - adjustment.page_size())
}

/// Halfway down page `index`.
fn scroll_into_page(viewer: &Viewer, index: usize) -> ReadingPosition {
    assert!(wait_until(|| laid_out(viewer)), "the editor is laid out");
    let value = {
        let state = viewer.state.borrow();
        let stack = &state.session.as_ref().unwrap().page_stack;
        stack.top(index) + f64::from(stack.height(index).unwrap()) / 2.0
    };
    scroll_to(viewer, value)
}

fn organize_pages(viewer: &Viewer) {
    show(viewer);
    viewer.organize.pages_toggle.set_active(true);
    let card = viewer.organize.cards.snapshot()[0].clone();
    assert!(wait_until(|| card.picture.paintable().is_some()));
}

/// Turns page `index` from its Organize card, and waits for the turn's
/// refresh to land.
fn turn_in_organize(viewer: &Viewer, index: usize) {
    organize_pages(viewer);
    rotate_right_button(viewer, index).emit_clicked();
    wait_for_refresh(viewer);
}

/// Turns page `index` with the editor on show.
fn turn_in_editor(viewer: &Viewer, index: usize) {
    let page = session(viewer).document_model.as_ref().unwrap().pages[index].id;
    assert!(rotate_page(viewer, page, 90));
    wait_for_refresh(viewer);
}

fn assert_back_at(viewer: &Viewer, reading: ReadingPosition) {
    assert!(
        wait_until(|| shows(viewer, reading)),
        "expected {reading:?}, shows {:?} (offset {}, upper {}, extent {})",
        reading_now(viewer),
        adjustment(viewer).value(),
        adjustment(viewer).upper(),
        extent(viewer)
    );
}

/// The first page turned landscape and the editor back on show, so the next
/// turn of it makes it taller.
fn opened_with_a_landscape_first_page(name: &str) -> FileDocument {
    let window = FileDocument::new(name);
    window.open_file();
    let viewer = &window.built.viewer;
    turn_in_organize(viewer, 0);
    show_editor(viewer);
    window
}

/// The page above the reader grows while the editor is not on show — a
/// scroller that has not been given the new extent cannot hold the reader's
/// position at the bottom until it is.
#[gtk::test]
fn gtk_ui_a_turn_in_organize_brings_the_editor_back_to_its_reading_position() {
    let window = opened_with_a_landscape_first_page("reading-organize-turn");
    let viewer = &window.built.viewer;
    let reading = scroll_to_bottom(viewer);

    turn_in_organize(viewer, 0);
    show_editor(viewer);

    assert_back_at(viewer, reading);
}

/// A second page op from Organize while the first one's restore still waits
/// for the editor: the reopen starts a new generation, and the position it
/// carries must still be the waiting one, not the scroller's clamped offset.
#[gtk::test]
fn gtk_ui_a_second_turn_in_organize_keeps_the_waiting_reading_position() {
    let window = opened_with_a_landscape_first_page("reading-two-organize-turns");
    let viewer = &window.built.viewer;
    let reading = scroll_to_bottom(viewer);

    turn_in_organize(viewer, 0);
    turn_in_organize(viewer, 0);
    show_editor(viewer);

    assert_back_at(viewer, reading);
}

/// The same with the editor on show: the turn's own restore is what must
/// wait for the extent.
#[gtk::test]
fn gtk_ui_a_turn_in_the_editor_keeps_its_reading_position() {
    let window = opened_with_a_landscape_first_page("reading-editor-turn");
    let viewer = &window.built.viewer;
    let reading = scroll_to_bottom(viewer);

    turn_in_editor(viewer, 0);

    assert_back_at(viewer, reading);
}

/// A turn from Organize, then a page op that rebuilds the document — a move
/// among pages of different sizes: the rebuild must carry the reader's
/// position, not the scroller's offset, which was measured against the pages
/// before the turn. (The position is kept by page index, as every rebuild
/// keeps it.)
#[gtk::test]
fn gtk_ui_a_rebuild_after_a_turn_in_organize_keeps_the_reading_position() {
    let window = FileDocument::new("reading-turn-then-rebuild");
    window.open_file();
    let viewer = &window.built.viewer;
    let reading = scroll_into_page(viewer, 1);

    turn_in_organize(viewer, 0);
    assert!(move_page(viewer, 2, 0));
    wait_for_refresh(viewer);
    show_editor(viewer);

    assert_back_at(viewer, reading);
}

/// A turn from Organize, then the tab parked and brought back: the parked
/// view is the reader's position, not the stale offset.
#[gtk::test]
fn gtk_ui_a_tab_parked_after_a_turn_in_organize_comes_back_to_its_reading_position() {
    let window = FileDocument::new("reading-turn-then-park");
    window.open_file();
    let viewer = &window.built.viewer;
    let reading = scroll_into_page(viewer, 1);

    turn_in_organize(viewer, 0);
    window.open(DocumentSource::Bytes(
        crate::app::document::SAMPLE_PDF.to_vec(),
    ));
    crate::app::tabs::switch_to(viewer, 0);
    show_editor(viewer);

    assert_back_at(viewer, reading);
}

/// Once the reader is back, a scroll of their own is theirs: nothing left
/// over from the restore pulls them back when the scroller is next laid out.
#[gtk::test]
fn gtk_ui_a_scroll_after_a_turn_is_not_pulled_back() {
    let window = opened_with_a_landscape_first_page("reading-scroll-after-turn");
    let viewer = &window.built.viewer;
    let reading = scroll_to_bottom(viewer);
    turn_in_organize(viewer, 0);
    show_editor(viewer);
    assert_back_at(viewer, reading);

    let adjustment = adjustment(viewer);
    adjustment.set_value(0.0);
    adjustment.emit_by_name::<()>("changed", &[]);
    crate::app::layout::refresh_layout(viewer);
    assert!(wait_until(|| laid_out(viewer)));

    assert_eq!(adjustment.value(), 0.0);
}

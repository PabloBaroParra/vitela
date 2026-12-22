//! What a lock does not stand in the way of.

use pdf_document::{Restack, WatermarkLayer};

use super::*;
use crate::app::content_edit::watermark;
use crate::app::content_edit::{command, restack};

#[gtk::test]
fn gtk_ui_a_locked_item_is_copied_and_every_copy_is_loose() {
    let fixture = page();
    let viewer = fixture.viewer();
    lock(&fixture, &[ALPHA, RED]);
    pick(&fixture, &[ALPHA, RED]);
    duplicate(viewer);
    assert_eq!(shown(viewer).paths.len(), 4);
    assert_eq!(locked_count(viewer), 2, "the originals alone");
    delete(viewer);
    assert_eq!(shown(viewer).paths.len(), 3, "the copy is not locked");

    let_go(viewer);
    click(&fixture, RED);
    assert!(clipboard::try_copy(viewer));
    with_session(viewer, |session| {
        session.content_pointer = Some((0, (420.0, 200.0)));
    });
    assert!(clipboard::try_paste(viewer));
    settle(viewer);
    assert_eq!(shown(viewer).paths.len(), 4);
    assert_eq!(locked_count(viewer), 2);
    drag(&fixture, (440.0, 180.0), (460.0, 180.0));
    let copy = shown(viewer).paths.last().expect("the copy").bbox;
    assert_eq!((copy.x, copy.y), (440.0, 150.0), "it moves");
}

#[gtk::test]
fn gtk_ui_ctrl_drag_leaves_a_loose_copy_of_a_locked_item() {
    for item in [ALPHA, RED] {
        let fixture = page();
        let viewer = fixture.viewer();
        lock(&fixture, &[item]);
        let before = shown(viewer);
        let to = (item.0 + 60.0, item.1 - 130.0);
        drag_with(&fixture, item, to, false, true);
        let after = shown(viewer);
        let count = |page: &pdf_document::PageContent| page.text_runs.len() + page.paths.len();
        assert_eq!(count(&after), count(&before) + 1);
        assert_eq!(after.text_runs[0].bbox, before.text_runs[0].bbox);
        assert_eq!(after.paths[0].bbox, before.paths[0].bbox);
        assert_eq!(locked_count(viewer), 1);
    }
}

/// Copied out of a selection that holds a locked item: all of it.
#[gtk::test]
fn gtk_ui_ctrl_drag_copies_a_selection_with_a_locked_item() {
    let fixture = page();
    let viewer = fixture.viewer();
    lock(&fixture, &[RED]);
    pick(&fixture, &[RED, BLUE]);
    drag_with(&fixture, BLUE, (BLUE.0, BLUE.1 - 150.0), false, true);
    assert_eq!(shown(viewer).paths.len(), 5);
    assert_eq!(locked_count(viewer), 1);
}

/// Other items go over and under a locked one, and move across it.
#[gtk::test]
fn gtk_ui_other_items_are_restacked_and_moved_past_a_locked_one() {
    let fixture = page();
    let viewer = fixture.viewer();
    lock(&fixture, &[BLUE]);
    click(&fixture, RED);
    restack::restack(viewer, Restack::ToFront);
    settle(viewer);
    assert!(matches!(
        entries(viewer).as_slice(),
        [Command::RestackContent { .. }]
    ));
    drag(&fixture, RED, BLUE);
    assert_eq!(entries(viewer).len(), 2);
    assert_eq!(locked_count(viewer), 1);
}

/// What acts on whole pages is not held up by an item of one.
#[gtk::test]
fn gtk_ui_page_wide_edits_are_not_blocked() {
    let fixture = page();
    let viewer = fixture.viewer();
    lock(&fixture, &[ALPHA]);
    with_session(viewer, |session| {
        let options = watermark::WatermarkOptions {
            pages: vec![0],
            mark: watermark::MarkOptions::Text {
                text: "DRAFT".to_string(),
                font_size: 24.0,
            },
            opacity: 0.5,
            rotation_degrees: 0.0,
            layer: WatermarkLayer::OverContent,
        };
        assert_eq!(watermark::record(session, options), Ok(1));
        let document = session.document_model.as_mut().expect("a model");
        let turn = Command::RotatePage {
            page: PageId(0),
            delta_degrees: 90,
        };
        command::apply_command(document, turn);
        assert_eq!(document.pending_edits.entries().len(), 2);
    });
}

//! Locks across undo, redo and the bases a checkpoint swaps.

use super::*;
use crate::app::content_edit::duplicate::duplicate_by;

#[gtk::test]
fn gtk_ui_undo_and_redo_step_over_a_lock() {
    let fixture = page();
    let viewer = fixture.viewer();
    drag(&fixture, RED, (RED.0 + 40.0, RED.1));
    let moved = (RED.0 + 40.0, RED.1);
    lock(&fixture, &[moved]);

    undo(viewer);
    assert_eq!(shown(viewer).paths[0].bbox.x, 100.0, "undone all the same");
    assert_eq!(locked_count(viewer), 1);
    click(&fixture, RED);
    refused(viewer, "Delete", || {
        crate::app::content_edit::delete_selection(viewer);
    });
    redo(viewer);
    assert_eq!(shown(viewer).paths[0].bbox.x, 140.0);
    assert_eq!(locked_count(viewer), 1);
}

#[gtk::test]
fn gtk_ui_a_lock_follows_its_item_across_a_checkpoint_and_back() {
    let fixture = page();
    let viewer = fixture.viewer();
    lock(&fixture, &[ALPHA, BLUE]);
    let still = |step: &str| {
        assert_eq!(locked_count(viewer), 2, "{step}");
        let_go(viewer);
        click(&fixture, BLUE);
        refused(viewer, step, || {
            crate::app::content_edit::delete_selection(viewer);
        });
    };
    force_checkpoint(&fixture);
    still("after the checkpoint");
    undo(viewer);
    undo(viewer);
    still("back before it");
    redo(viewer);
    redo(viewer);
    still("and forward again");
}

/// The edit that takes the checkpoint is judged by the item it names now:
/// a loose neighbour is not mistaken for a locked one, nor the other way.
#[gtk::test]
fn gtk_ui_a_lock_made_after_a_checkpoint_holds_before_it() {
    let fixture = page();
    let viewer = fixture.viewer();
    force_checkpoint(&fixture);
    lock(&fixture, &[RED]);
    undo(viewer);
    undo(viewer);
    assert_eq!(locked_count(viewer), 1);
    click(&fixture, RED);
    assert_eq!(chosen(viewer), ["100,300"]);
    refused(viewer, "Delete", || {
        crate::app::content_edit::delete_selection(viewer);
    });
}

/// Once a paste is undone the next one gets its ids, and is not locked.
#[gtk::test]
fn gtk_ui_a_lock_is_not_handed_to_the_next_paste() {
    let fixture = page();
    let viewer = fixture.viewer();
    click(&fixture, RED);
    duplicate(viewer);
    press_lock(viewer);
    assert_eq!(locked_count(viewer), 1);
    undo(viewer);
    assert_eq!(locked_count(viewer), 0);
    redo(viewer);
    assert_eq!(locked_count(viewer), 1, "the same paste, locked again");
    undo(viewer);

    let_go(viewer);
    click(&fixture, BLUE);
    duplicate(viewer);
    assert_eq!(locked_count(viewer), 0);
    delete(viewer);
}

/// Two shapes painted alike in one place cannot be told apart in a new
/// base that paints the page in another order. The locks on them go; the
/// others stay.
#[gtk::test]
fn gtk_ui_an_item_that_cannot_be_told_loses_its_lock_alone() {
    let fixture = page_of(
        b"BT /F1 24 Tf 100 700 Td (Alpha) Tj ET\n\
        BT /F1 24 Tf 100 500 Td (Beta) Tj ET\n\
        1 0 0 rg 100 300 50 50 re f\n1 0 0 rg 100 300 50 50 re f\n\
        0 0 1 rg 250 300 60 40 re f",
    );
    let viewer = fixture.viewer();
    let twins = shown(viewer).paths;
    lock(&fixture, &[ALPHA, BLUE]);
    with_session(viewer, |session| {
        for twin in &twins[..2] {
            let held = Selection {
                paths: vec![twin.clone()],
                ..Selection::default()
            };
            lock_item(session, PageId(0), &held);
        }
    });
    assert_eq!(locked_count(viewer), 4);

    force_checkpoint(&fixture);
    assert_eq!(locked_count(viewer), 4, "told by their order");

    crate::app::content_edit::tracked::testing::restack_beta(viewer);
    force_checkpoint(&fixture);

    assert_eq!(locked_count(viewer), 2);
    click(&fixture, RED);
    delete(viewer);
    for held in [ALPHA, BLUE] {
        let_go(viewer);
        click(&fixture, held);
        refused(viewer, "Delete", || {
            crate::app::content_edit::delete_selection(viewer);
        });
    }
}

/// Retypes "Alpha" to "First", with a line of its own added `below` it.
fn retype_adding_a_line(viewer: &Viewer, below: f64) {
    let template = line(viewer, "Alpha");
    let mut added = template.clone();
    added.text = "Added".to_string();
    added.bbox.y -= below;
    record(
        viewer,
        Command::Batch(vec![
            Command::InsertTextRunLike {
                item: added,
                template: template.clone(),
            },
            Command::ReplaceTextRunContent {
                item: template,
                after: "First".to_string(),
            },
        ]),
    );
}

fn text_is_locked(viewer: &Viewer, text: &str) -> bool {
    let held = Selection {
        runs: vec![line(viewer, text)],
        ..Selection::default()
    };
    with_session(viewer, |session| super::super::is_locked(session, &held))
}

/// A paragraph is one item: the lines a retype gave it are locked with it,
/// before a checkpoint and after, and unlocked with it.
#[gtk::test]
fn gtk_ui_a_paragraph_s_added_lines_are_locked_with_it() {
    let fixture = page();
    let viewer = fixture.viewer();
    retype_adding_a_line(viewer, 26.0);
    lock(&fixture, &[ALPHA]);
    assert!(text_is_locked(viewer, "First") && text_is_locked(viewer, "Added"));
    force_checkpoint(&fixture);
    assert!(text_is_locked(viewer, "First") && text_is_locked(viewer, "Added"));

    click(&fixture, ALPHA);
    press_lock(viewer);
    assert!(!text_is_locked(viewer, "First") && !text_is_locked(viewer, "Added"));
}

/// A lock is on what was selected: a line the same retype put elsewhere is
/// another block, which has a lock of its own or none.
#[gtk::test]
fn gtk_ui_a_line_apart_is_not_locked_with_the_block_it_was_added_after() {
    let apart = (ALPHA.0, ALPHA.1 - 90.0);
    let fixture = page();
    let viewer = fixture.viewer();
    retype_adding_a_line(viewer, 90.0);
    lock(&fixture, &[ALPHA]);
    assert!(text_is_locked(viewer, "First"));
    assert!(!text_is_locked(viewer, "Added"));

    lock(&fixture, &[apart]);
    assert!(text_is_locked(viewer, "Added"));
    click(&fixture, apart);
    assert_eq!(chosen(viewer), ["Added"]);
    press_lock(viewer);
    assert!(!text_is_locked(viewer, "Added"), "it is unlocked");
    assert!(text_is_locked(viewer, "First"), "and nothing else is");

    force_checkpoint(&fixture);
    assert!(text_is_locked(viewer, "First"));
    assert!(!text_is_locked(viewer, "Added"));
}

/// A picture just pasted and sent to the back is the one Lock locks, and
/// stays so once both edits are written into the base.
#[gtk::test]
fn gtk_ui_a_picture_pasted_and_sent_to_the_back_can_be_locked() {
    use crate::app::content_edit::restack::restack;

    let fixture = page_of(
        b"BT /F1 24 Tf 100 700 Td (Beta) Tj ET\n\
        q 60 0 0 40 100 300 cm BI /W 1 /H 1 /CS /G /BPC 8 ID \x80 EI Q",
    );
    let viewer = fixture.viewer();
    click(&fixture, RED);
    duplicate(viewer);
    settle(viewer);
    let copy = chosen(viewer);
    restack(viewer, pdf_document::Restack::ToBack);
    settle(viewer);
    assert_eq!(chosen(viewer), copy, "still selected");

    let held = with_session(viewer, |session| clipboard::current_selection(session));
    let (_, held) = held.expect("the copy");
    assert!(
        shown(viewer).images.contains(&held.images[0]),
        "as it is now"
    );
    press_lock(viewer);
    assert_eq!(locked_count(viewer), 1);
    let selected = with_session(viewer, |session| super::super::is_locked(session, &held));
    assert!(selected, "and it is the copy");
    force_checkpoint(&fixture);
    assert_eq!(locked_count(viewer), 1);
    let_go(viewer);
    click(&fixture, (165.0, 295.0));
    assert_eq!(chosen(viewer), copy);
    let offered = with_session(viewer, |session| super::super::act::offered(session));
    assert_eq!(offered, Some(super::super::act::Act::Unlock));
}

/// Another edit's checkpoint gives a pasted picture a new id. The selection
/// follows it there, so Lock locks it.
#[gtk::test]
fn gtk_ui_a_selected_picture_is_found_again_after_a_checkpoint() {
    let fixture = page_of(
        b"BT /F1 24 Tf 100 500 Td (Beta) Tj ET\n\
        q 60 0 0 40 100 300 cm BI /W 1 /H 1 /CS /G /BPC 8 ID \x80 EI Q",
    );
    let viewer = fixture.viewer();
    let beta = Selection {
        runs: vec![line(viewer, "Beta")],
        ..Selection::default()
    };
    duplicate_by(viewer, 0, &beta, (200.0, -100.0));
    settle(viewer);
    click(&fixture, RED);
    duplicate(viewer);
    let copy = chosen(viewer);
    let before = generation(viewer);
    retype_the_copy(viewer);
    assert_eq!(generation(viewer), before + 1, "a checkpoint was taken");
    assert_eq!(chosen(viewer), copy);
    press_lock(viewer);
    assert_eq!(locked_count(viewer), 1);
}

/// Held under an id the page does not have, or has for something else, the
/// selection is not locked and nothing says it was.
#[gtk::test]
fn gtk_ui_lock_says_so_when_it_has_nothing_to_hold() {
    let fixture = page();
    let viewer = fixture.viewer();
    for id in [shown(viewer).paths[1].id, pdf_document::ContentItemId(77)] {
        click(&fixture, RED);
        with_session(viewer, |session| {
            session.selected_path.as_mut().expect("the square").item.id = id;
        });
        let said = viewer.said_log();
        press_lock(viewer);
        assert_eq!(locked_count(viewer), 0);
        assert!(!said.borrow().iter().any(|line| line.starts_with("Locked")));
        assert_eq!(viewer.last_said(), tr("lock-selection-changed"));
        let_go(viewer);
    }
}

/// Locked between an edit and the refresh that shows it.
#[gtk::test]
fn gtk_ui_an_item_just_moved_can_be_locked_at_once() {
    let fixture = page();
    let viewer = fixture.viewer();
    drag_unsettled(&fixture, RED, (RED.0 + 40.0, RED.1), false, false);
    assert_eq!(chosen(viewer), ["140,300"]);
    press_lock(viewer);
    assert_eq!(locked_count(viewer), 1);
}

/// A checkpoint taken while a locked item is copied leaves the lock on the
/// original.
#[gtk::test]
fn gtk_ui_a_copy_beside_its_original_does_not_take_the_lock() {
    let fixture = page();
    let viewer = fixture.viewer();
    lock(&fixture, &[RED]);
    let red = Selection {
        paths: vec![shown(viewer).paths[0].clone()],
        ..Selection::default()
    };
    duplicate_by(viewer, 0, &red, (200.0, 100.0));
    settle(viewer);
    force_checkpoint(&fixture);
    assert_eq!(locked_count(viewer), 1);
    let_go(viewer);
    drag(&fixture, (RED.0 + 200.0, RED.1 + 100.0), (450.0, 450.0));
    assert_eq!(shown(viewer).paths[0].bbox.x, 100.0);
    assert_eq!(locked_count(viewer), 1);
}

/// A paragraph of three lines retyped to two, and that undone.
fn three_lines_once_two() -> Fixture {
    let fixture = page_of(
        b"BT /F1 24 Tf 100 700 Td (Alpha) Tj ET\n\
        BT /F1 24 Tf 100 672 Td (Second) Tj ET\n\
        BT /F1 24 Tf 100 644 Td (Third) Tj ET",
    );
    let viewer = fixture.viewer();
    record(
        viewer,
        Command::Batch(vec![
            Command::ReplaceTextRunContent {
                item: line(viewer, "Alpha"),
                after: "First".to_string(),
            },
            Command::RemoveTextRun(line(viewer, "Third")),
        ]),
    );
    settle(viewer);
    undo(viewer);
    fixture
}

/// A line the page does not show just now cannot be selected to be
/// unlocked. It goes with the rest of its lock, or it would come back
/// locked.
#[gtk::test]
fn gtk_ui_unlocking_a_paragraph_unlocks_the_line_a_redo_removed() {
    let fixture = three_lines_once_two();
    let viewer = fixture.viewer();
    click(&fixture, ALPHA);
    assert_eq!(chosen(viewer), ["Alpha", "Second", "Third"]);
    press_lock(viewer);
    let_go(viewer);

    redo(viewer);
    click(&fixture, ALPHA);
    assert_eq!(chosen(viewer), ["First", "Second"]);
    press_lock(viewer);
    assert_eq!(viewer.last_said(), "Unlocked 1 item.");
    undo(viewer);
    for text in ["Alpha", "Second", "Third"] {
        assert!(!text_is_locked(viewer, text), "{text}");
    }
}

/// A line that is not shown but was locked on its own keeps its lock.
#[gtk::test]
fn gtk_ui_unlocking_a_paragraph_leaves_the_lock_of_a_line_not_shown() {
    let fixture = three_lines_once_two();
    let viewer = fixture.viewer();
    let of = |texts: &[&str]| Selection {
        runs: texts.iter().map(|text| line(viewer, text)).collect(),
        ..Selection::default()
    };
    let (two, third) = (of(&["Alpha", "Second"]), of(&["Third"]));
    with_session(viewer, |session| {
        lock_item(session, PageId(0), &two);
        lock_item(session, PageId(0), &third);
    });
    redo(viewer);
    click(&fixture, ALPHA);
    press_lock(viewer);
    undo(viewer);
    assert!(!text_is_locked(viewer, "Alpha") && !text_is_locked(viewer, "Second"));
    assert!(text_is_locked(viewer, "Third"));
}

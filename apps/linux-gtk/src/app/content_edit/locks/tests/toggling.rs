//! What the toggle does, and which of the two it is.

use super::super::act::{offered, Act};
use super::*;

fn offer(viewer: &Viewer) -> Option<Act> {
    with_session(viewer, |session| offered(session))
}

#[gtk::test]
fn gtk_ui_the_key_locks_and_unlocks_each_kind_of_item_and_records_nothing() {
    for (content, item, name) in [
        (PAGE, ALPHA, "Alpha"),
        (PAGE, RED, "100,300"),
        (BACKDROP, BARE, "40,60"),
    ] {
        let fixture = page_of(content);
        let viewer = fixture.viewer();
        let said = viewer.said_log();
        click(&fixture, item);
        assert_eq!(chosen(viewer), [name]);
        assert_eq!(offer(viewer), Some(Act::Lock));

        press_lock(viewer);
        assert_eq!(locked_count(viewer), 1);
        assert_eq!(chosen(viewer), [name], "still selected");
        assert_eq!(offer(viewer), Some(Act::Unlock));

        press_lock(viewer);
        assert_eq!(locked_count(viewer), 0);
        assert_eq!(offer(viewer), Some(Act::Lock));

        let said = said.borrow();
        assert!(said.iter().any(|line| line.starts_with("Locked")));
        assert!(said.iter().any(|line| line.starts_with("Unlocked")));
        assert!(entries(viewer).is_empty(), "no undo step");
        let (dirty, revision) = with_session(viewer, |session| {
            (session.unsaved_to_disk, session.edit_revision)
        });
        assert!(!dirty && revision == 0, "and nothing to save");
    }
}

/// The key is live only with something to lock, and stands down while a
/// retype box owns the page.
#[gtk::test]
fn gtk_ui_the_key_waits_for_a_selection() {
    let fixture = page();
    let viewer = fixture.viewer();
    let action = &viewer.annotation_buttons.lock_action;
    update_content_edit_controls(viewer);
    assert!(!action.is_enabled());

    click(&fixture, ALPHA);
    update_content_edit_controls(viewer);
    assert!(action.is_enabled());
    crate::app::content_edit::block::retype_selected(viewer);
    update_content_edit_controls(viewer);
    assert!(!action.is_enabled(), "the box has the page");
    assert_eq!(offer(viewer), None);
    crate::app::content_edit::editor::cancel(viewer);
}

/// Unlock is offered when anything selected is locked, and unlocks all of
/// it: what the refusals ask for is one press away.
#[gtk::test]
fn gtk_ui_a_half_locked_selection_unlocks_whole_then_locks_whole() {
    let fixture = page();
    let viewer = fixture.viewer();
    lock(&fixture, &[RED]);
    pick(&fixture, &[RED, BLUE, ALPHA]);
    assert_eq!(chosen(viewer), ["100,300", "250,300", "Alpha"]);
    assert_eq!(offer(viewer), Some(Act::Unlock));

    press_lock(viewer);
    assert_eq!(locked_count(viewer), 0);
    assert_eq!(viewer.last_said(), "Unlocked 1 item.");
    assert_eq!(offer(viewer), Some(Act::Lock));

    press_lock(viewer);
    assert_eq!(locked_count(viewer), 3);
    assert_eq!(offer(viewer), Some(Act::Unlock));
}

/// One item locked, then grouped with another by an undo: the group reads
/// as locked, and Unlock frees it.
#[gtk::test]
fn gtk_ui_a_group_with_one_locked_item_unlocks_whole() {
    let fixture = page();
    let viewer = fixture.viewer();
    pick(&fixture, &[ALPHA, RED]);
    press_group(viewer, crate::app::content_edit::groups::act::Act::Group);
    let_go(viewer);
    let red = Selection {
        paths: vec![shown(viewer).paths[0].clone()],
        ..Selection::default()
    };
    with_session(viewer, |session| lock_item(session, PageId(0), &red));
    click(&fixture, ALPHA);
    assert_eq!(chosen(viewer), ["100,300", "Alpha"]);
    assert_eq!(offer(viewer), Some(Act::Unlock));
    press_lock(viewer);
    assert_eq!(locked_count(viewer), 0);
}

/// Items locked together are not held together: one is unlocked alone.
#[gtk::test]
fn gtk_ui_items_locked_together_unlock_one_by_one() {
    let fixture = page();
    let viewer = fixture.viewer();
    lock(&fixture, &[RED, BLUE, ALPHA]);
    click(&fixture, BLUE);
    assert_eq!(chosen(viewer), ["250,300"]);
    press_lock(viewer);
    assert_eq!(locked_count(viewer), 2);
}

#[gtk::test]
fn gtk_ui_locking_a_group_locks_all_of_it_and_it_stays_a_group() {
    let fixture = page();
    let viewer = fixture.viewer();
    pick(&fixture, &[ALPHA, RED]);
    press_group(viewer, crate::app::content_edit::groups::act::Act::Group);
    let_go(viewer);
    click(&fixture, RED);
    press_lock(viewer);
    assert_eq!(locked_count(viewer), 2);

    let_go(viewer);
    click(&fixture, ALPHA);
    assert_eq!(chosen(viewer), ["100,300", "Alpha"], "picked whole");
    assert_eq!(offer(viewer), Some(Act::Unlock));
    press_lock(viewer);
    assert_eq!(locked_count(viewer), 0);
    let_go(viewer);
    click(&fixture, ALPHA);
    assert_eq!(chosen(viewer), ["100,300", "Alpha"], "still a group");
}

//! Where Group and Ungroup are offered, and what they say when they are
//! not.

use super::super::act::MESSAGE_KEYS;
use super::*;
use crate::app::content_edit::menu;
use crate::app::i18n::{has_message, tr, Language};

/// Both of the inspector's buttons: whether each is live, and its tooltip.
fn row(viewer: &Viewer) -> [(bool, String); 2] {
    update_content_edit_controls(viewer);
    let row = &viewer.edit_panel.inspector.grouping;
    assert!(row.root.is_visible());
    Act::ALL.map(|act| {
        let button = row.button(act);
        let tooltip = button.tooltip_text().unwrap_or_default().to_string();
        (button.is_sensitive(), tooltip)
    })
}

#[test]
fn every_group_message_exists_in_both_languages() {
    for key in MESSAGE_KEYS {
        for language in [Language::English, Language::Spanish] {
            assert!(has_message(language, key), "{key} in {language:?}");
        }
    }
}

#[gtk::test]
fn gtk_ui_each_is_greyed_with_its_reason() {
    let fixture = page();
    let viewer = fixture.viewer();

    click(&fixture, RED);
    let [group_row, ungroup_row] = row(viewer);
    assert!(!group_row.0 && group_row.1.contains(&tr("group-needs-items")));
    assert!(!ungroup_row.0 && ungroup_row.1.contains(&tr("group-nothing-grouped")));

    group(&fixture, &[RED, BLUE]);
    let [group_row, ungroup_row] = row(viewer);
    assert!(!group_row.0 && group_row.1.contains(&tr("group-already")));
    assert!(ungroup_row.0);

    shift_click(&fixture, GREEN);
    let [group_row, ungroup_row] = row(viewer);
    assert!(group_row.0 && ungroup_row.0, "a group and one more");

    press(viewer, Act::Ungroup);
    let [group_row, ungroup_row] = row(viewer);
    assert!(group_row.0 && !ungroup_row.0);
}

/// A key pressed with nothing to do says why, and with nothing selected it
/// is left to whatever else wants it.
#[gtk::test]
fn gtk_ui_the_keys_say_why_they_do_nothing() {
    let fixture = page();
    let viewer = fixture.viewer();
    let said = viewer.said_log();
    update_content_edit_controls(viewer);
    for action in &viewer.annotation_buttons.group_actions {
        assert!(!action.is_enabled());
    }

    click(&fixture, RED);
    press(viewer, Act::Group);
    assert!(said.borrow().contains(&tr("group-needs-items")));
    press(viewer, Act::Ungroup);
    assert!(said.borrow().contains(&tr("group-nothing-grouped")));
}

/// The menu runs the same commands, and the row's buttons too.
#[gtk::test]
fn gtk_ui_the_inspector_s_buttons_group_and_ungroup() {
    let fixture = page();
    let viewer = fixture.viewer();
    shift_click(&fixture, RED);
    shift_click(&fixture, BLUE);
    assert!(!menu::entries(viewer).is_empty());
    let inspector = &viewer.edit_panel.inspector.grouping;

    inspector.button(Act::Group).emit_clicked();
    deselect(&fixture);
    click(&fixture, RED);
    assert_eq!(picked(viewer), ["100,300", "250,300"]);

    inspector.button(Act::Ungroup).emit_clicked();
    assert_eq!(picked(viewer), ["100,300", "250,300"], "still selected");
    deselect(&fixture);
    click(&fixture, RED);
    assert!(picked(viewer).is_empty());
}

/// Match size leaves grouped items alone, so with nothing else to match the
/// menu says it is the group, not that there are too few shapes.
#[gtk::test]
fn gtk_ui_match_size_is_greyed_over_a_group_because_of_the_group() {
    use crate::app::context_menu::take_opened;

    let fixture = page();
    let viewer = fixture.viewer();
    let layer = with_session(viewer, |session| session.pages[0].highlights.clone());
    let reason = || {
        take_opened();
        let (x, y) = fixture.on_screen(RED);
        assert!(crate::app::page_menu::open_at(
            viewer,
            layer.upcast_ref(),
            0,
            x,
            y
        ));
        let menu = take_opened().expect("a menu opens");
        menu.reason(&tr("edit-inspector-match"))
    };
    group(&fixture, &[RED, BLUE]);
    assert_eq!(reason(), Some(tr("edit-menu-match-grouped")));
    shift_click(&fixture, GREEN);
    assert_eq!(reason(), Some(tr("edit-menu-match-grouped")), "one loose");

    press(viewer, Act::Ungroup);
    assert_eq!(reason(), None, "loose, they match");
    shift_click(&fixture, BLUE);
    shift_click(&fixture, GREEN);
    shift_click(&fixture, ALPHA);
    assert_eq!(reason(), Some(tr("edit-menu-match-needs")), "one shape");
}

//! What the menus, the inspector and the cards show of a locked selection.

use super::*;
use crate::app::content_edit::groups::act::Act as Grouping;
use crate::app::content_edit::inspector::{align, center, distribute, frame::Field, matching};
use crate::app::content_edit::transform::Direction as Mirror;
use crate::app::content_edit::{menu, quick_actions, ImageControls};
use crate::app::context_menu::{take_opened, Opened};
use crate::app::i18n::{has_message, speak, Language};
use pdf_document::Restack;

pub(super) fn menu_at(fixture: &Fixture, at: (f64, f64)) -> Opened {
    let viewer = fixture.viewer();
    take_opened();
    let layer = with_session(viewer, |session| session.pages[0].highlights.clone());
    let (x, y) = fixture.on_screen(at);
    let layer = layer.upcast_ref();
    assert!(crate::app::page_menu::open_at(viewer, layer, 0, x, y));
    take_opened().expect("a menu opens")
}

const CHANGES: [&str; 12] = [
    "edit-inspector-center",
    "mirror-horizontal",
    "mirror-vertical",
    "rotate-left",
    "rotate-right",
    "restack-forward",
    "restack-backward",
    "restack-to-front",
    "restack-to-back",
    "shortcuts-cut",
    "annotate-delete",
    "edit-menu-replace-image",
];

#[test]
fn every_lock_message_exists_in_both_languages() {
    for key in [
        LOCKED,
        "lock-title",
        "lock-toggle",
        "lock-lock",
        "lock-unlock",
        "lock-locked",
        "lock-unlocked",
        "group-locked",
        SEVERAL_LOCKED,
        super::super::act::CHANGED,
    ] {
        for language in [Language::English, Language::Spanish] {
            assert!(has_message(language, key), "{key} in {language:?}");
        }
    }
}

#[gtk::test]
fn gtk_ui_the_reason_reads_in_both_languages() {
    for (language, reason, label) in [
        (
            Language::English,
            "This object is locked. Unlock it to change it.",
            "Unlock",
        ),
        (
            Language::Spanish,
            "Este objeto está bloqueado. Desbloquéalo para cambiarlo.",
            "Desbloquear",
        ),
    ] {
        let _language = speak(language);
        let fixture = page();
        let viewer = fixture.viewer();
        lock(&fixture, &[RED]);
        click(&fixture, RED);
        let menu = menu_at(&fixture, RED);
        assert_eq!(menu.reason(&tr("annotate-delete")).as_deref(), Some(reason));
        assert!(menu.is_enabled(label));
        let inspector = &viewer.edit_panel.inspector;
        assert_eq!(inspector.locked_note.text(), reason);
    }
}

/// A selection only partly locked is not called locked: it includes an
/// object that is.
#[gtk::test]
fn gtk_ui_the_reason_for_several_is_true_of_a_part() {
    for (language, change, group) in [
        (
            Language::English,
            "The selection includes a locked object. Unlock it to change it.",
            "The selection includes a locked object. Unlock it first.",
        ),
        (
            Language::Spanish,
            "La selección incluye un objeto bloqueado. Desbloquéala para cambiarla.",
            "La selección incluye un objeto bloqueado. Desbloquéala primero.",
        ),
    ] {
        let _language = speak(language);
        let fixture = page();
        let viewer = fixture.viewer();
        lock(&fixture, &[RED]);
        pick(&fixture, &[RED, BLUE]);
        update_content_edit_controls(viewer);
        let menu = menu_at(&fixture, BLUE);
        assert_eq!(menu.reason(&tr("annotate-delete")).as_deref(), Some(change));
        assert_eq!(menu.reason(&tr("group-group")).as_deref(), Some(group));
        let inspector = &viewer.edit_panel.inspector;
        assert_eq!(inspector.locked_note.text(), change);
    }
}

/// A loose image, then the same one locked: what changes it is greyed with
/// the reason, what copies it is not.
#[gtk::test]
fn gtk_ui_the_menu_greys_what_a_lock_refuses() {
    let fixture = page_of(BACKDROP);
    let viewer = fixture.viewer();
    click(&fixture, BARE);
    let menu = menu_at(&fixture, BARE);
    assert!(menu.is_enabled(&tr("lock-lock")));
    assert_eq!(menu.accel(&tr("lock-lock")), Some("<Control><Shift>l"));
    assert!(!menu.labels().contains(&tr("lock-unlock")), "one entry");
    menu.choose(&tr("lock-lock"));
    drop(menu);
    assert!(crate::app::test_support::wait_until(|| locked_count(
        viewer
    ) == 1));

    let menu = menu_at(&fixture, BARE);
    for label in CHANGES {
        assert_eq!(menu.reason(&tr(label)), Some(tr(LOCKED)), "{label}");
        assert!(!menu.is_enabled(&tr(label)), "{label}");
    }
    for label in ["shortcuts-copy", "annotate-menu-duplicate", "lock-unlock"] {
        assert!(menu.is_enabled(&tr(label)), "{label}");
    }
    assert!(!menu.labels().contains(&tr("lock-lock")));
}

#[gtk::test]
fn gtk_ui_the_menu_of_several_greys_the_arranging_and_asks_to_unlock_first() {
    let fixture = page();
    let viewer = fixture.viewer();
    lock(&fixture, &[RED]);
    pick(&fixture, &[RED, BLUE, GREEN]);
    let menu = menu_at(&fixture, BLUE);
    for label in [
        "edit-inspector-align",
        "edit-inspector-distribute",
        "edit-inspector-match",
    ] {
        assert_eq!(menu.reason(&tr(label)), Some(tr(SEVERAL_LOCKED)), "{label}");
    }
    let first = Some(tr("group-locked"));
    assert_eq!(menu.reason(&tr("group-group")), first);
    assert!(
        menu.is_enabled(&tr("lock-unlock")),
        "what the reason asks for"
    );
    assert!(!menu.labels().contains(&tr("lock-lock")));
    drop(menu);

    // And the group's own way: grouped, then locked.
    press_lock(viewer);
    press_group(viewer, Grouping::Group);
    press_lock(viewer);
    let menu = menu_at(&fixture, BLUE);
    assert_eq!(menu.reason(&tr("group-ungroup")), first);
    drop(menu);
    let said = viewer.said_log();
    press_group(viewer, Grouping::Ungroup);
    assert!(said.borrow().contains(&tr("group-locked")));
    let groups = with_session(viewer, |session| session.content_tracked.has_groups());
    assert!(groups, "still a group");
}

/// Each control of the inspector is greyed and says why, and the note under
/// the title says it once in full.
#[gtk::test]
fn gtk_ui_the_inspector_greys_every_control_with_the_reason() {
    let fixture = page();
    let viewer = fixture.viewer();
    let inspector = &viewer.edit_panel.inspector;
    let controls = || {
        let mut all: Vec<gtk::Widget> = Vec::new();
        all.extend([Field::X, Field::Y].map(|field| inspector.field(field).clone().upcast()));
        all.extend(align::Edge::ALL.map(|edge| inspector.align.button(edge).clone().upcast()));
        all.extend(
            distribute::Direction::ALL.map(|way| inspector.distribute.button(way).clone().upcast()),
        );
        all.extend(
            matching::Side::ALL.map(|side| inspector.matching.button(side).clone().upcast()),
        );
        all.extend(center::Direction::ALL.map(|way| inspector.center.button(way).clone().upcast()));
        all.extend(Mirror::ALL.map(|way| inspector.mirror.button(way).clone().upcast()));
        all.push(inspector.angle.entry.clone().upcast());
        all.extend(Restack::ALL.map(|to| inspector.order.button(to).clone().upcast()));
        all
    };
    let says = |widget: &gtk::Widget| {
        let tooltip = widget.tooltip_text().unwrap_or_default();
        tooltip.contains(&tr(SEVERAL_LOCKED))
    };
    pick(&fixture, &[RED, BLUE, GREEN]);
    update_content_edit_controls(viewer);
    assert!(!inspector.locked_note.get_visible());
    assert!(controls().iter().all(|widget| !says(widget)));
    let fields = [Field::X, Field::Y].map(|field| inspector.field(field).is_sensitive());
    assert_eq!(fields, [true, true]);
    assert_eq!(inspector.locking.button.label().as_deref(), Some("Lock"));

    inspector.locking.button.emit_clicked();
    assert_eq!(locked_count(viewer), 3);
    assert_eq!(inspector.locking.button.label().as_deref(), Some("Unlock"));
    assert!(inspector.locked_note.get_visible());
    for widget in controls() {
        assert!(!widget.is_sensitive() && says(&widget), "{widget:?}");
    }

    inspector.locking.button.emit_clicked();
    assert_eq!(locked_count(viewer), 0);
    assert!(controls().iter().all(|widget| !says(widget)));
    assert!(!inspector.locked_note.get_visible());
    let_go(viewer);
    update_content_edit_controls(viewer);
    assert!(!inspector.locking.root.get_visible(), "nothing to lock");
}

/// The cards and the floating bar go off with the reason, the keys stay
/// live to say it.
#[gtk::test]
fn gtk_ui_the_cards_and_the_bar_grey_and_the_keys_say_why() {
    let fixture = page_of(BACKDROP);
    let viewer = fixture.viewer();
    // The picture first: a loose one takes the presses of what is on it.
    for item in [BARE, ALPHA, RED] {
        lock(&fixture, &[item]);
    }
    assert_eq!(locked_count(viewer), 3);

    click(&fixture, BARE);
    assert!(!viewer.delete_image_button.is_sensitive());
    assert!(!viewer.replace_image_button.is_sensitive());
    assert_eq!(viewer.edit_panel.image_hint.text(), tr(LOCKED));
    let controls = with_session(viewer, |session| {
        crate::app::content_edit::image_controls(Some(session))
    });
    assert_eq!(controls, ImageControls::Locked);
    let delete = &viewer.annotation_buttons.delete_action;
    assert!(delete.is_enabled(), "so that it can say why");
    refused(viewer, "the Delete key", || delete.activate(None));

    click(&fixture, RED);
    assert!(!viewer.delete_path_button.is_sensitive());
    assert_eq!(viewer.edit_panel.path_hint.text(), tr(LOCKED));

    click(&fixture, ALPHA);
    assert!(!viewer.delete_text_button.is_sensitive());
    assert_eq!(viewer.edit_panel.text_hint.text(), tr(LOCKED));
    let bold = &viewer.style_toggles.bold;
    assert!(!bold.is_sensitive());
    assert!(bold
        .tooltip_text()
        .is_some_and(|text| text.contains(&tr(LOCKED))));
    let window = viewer.window().expect("a window");
    let key = |name: &str| {
        let action = window.lookup_action(name).expect("the action");
        assert!(action.is_enabled(), "{name}");
        action.activate(None);
    };
    refused(viewer, "Ctrl+B", || key(crate::app::shortcuts::BOLD.action));
    refused(viewer, "F2", || key(crate::app::shortcuts::RETYPE.action));
    refused(viewer, "Ctrl+X", || key(crate::app::shortcuts::CUT.action));

    let bar = quick_actions::target(&viewer.state.borrow()).expect("a bar");
    assert_eq!(bar.retype, Some(false));
    assert!(!bar.cut && !bar.delete && bar.copy);
    let actions = &viewer.content_quick_actions;
    quick_actions::apply(actions, &bar);
    for button in [&actions.retype, &actions.cut, &actions.delete] {
        let tooltip = button.tooltip_text().unwrap_or_default();
        assert!(!button.is_sensitive() && tooltip.contains(&tr(LOCKED)));
    }
    let copy = actions.copy.tooltip_text().unwrap_or_default();
    assert!(!copy.contains(&tr(LOCKED)));

    press_lock(viewer);
    let bar = quick_actions::target(&viewer.state.borrow()).expect("a bar");
    quick_actions::apply(actions, &bar);
    let cut = actions.cut.tooltip_text().unwrap_or_default();
    assert!(actions.cut.is_sensitive() && !cut.contains(&tr(LOCKED)));
    assert!(viewer.style_toggles.bold.is_sensitive());
    assert!(!menu::entries(viewer).is_empty());
}

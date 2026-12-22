//! Whatever takes one item of a group takes the rest.

use super::*;
use crate::app::content_edit::block;
use crate::app::context_menu::take_opened;
use crate::app::i18n::tr;
use crate::app::test_support::{pump, wait_until};

#[gtk::test]
fn gtk_ui_a_click_on_any_member_selects_the_whole_group_and_records_nothing() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, RED, BLUE]);

    for member in [ALPHA, RED, BLUE] {
        deselect(&fixture);
        click(&fixture, member);
        assert_eq!(picked(viewer), ["100,300", "250,300", "Alpha"]);
    }
    deselect(&fixture);
    click(&fixture, GREEN);
    assert!(picked(viewer).is_empty(), "a loose item is picked alone");
    assert!(with_session(viewer, |session| session
        .selected_path
        .is_some()));

    assert!(entries(viewer).is_empty(), "grouping is no edit");
    let (dirty, revision) = with_session(viewer, |session| {
        (session.unsaved_to_disk, session.edit_revision)
    });
    assert!(!dirty, "and leaves nothing to save");
    assert_eq!(revision, 0);
}

#[gtk::test]
fn gtk_ui_a_shift_click_takes_a_group_in_and_out_whole() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, RED]);

    deselect(&fixture);
    shift_click(&fixture, GREEN);
    shift_click(&fixture, RED);
    assert_eq!(picked(viewer), ["100,300", "400,600", "Alpha"]);
    shift_click(&fixture, ALPHA);
    assert_eq!(picked(viewer), ["400,600"]);
}

/// The release of a Shift press is not a click on the text under it, which
/// would select that text alone.
#[gtk::test]
fn gtk_ui_shift_clicks_gather_lines_of_text() {
    let fixture = page();
    let viewer = fixture.viewer();
    shift_click(&fixture, ALPHA);
    shift_click(&fixture, BETA);
    assert_eq!(picked(viewer), ["Alpha", "Beta"]);
}

#[gtk::test]
fn gtk_ui_a_marquee_over_one_member_takes_the_rest() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, BLUE]);

    deselect(&fixture);
    drag(&fixture, (380.0, 280.0), (300.0, 330.0));

    assert_eq!(picked(viewer), ["250,300", "Alpha"]);
}

#[gtk::test]
fn gtk_ui_a_right_click_on_a_member_opens_the_menu_of_the_whole_group() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, BLUE]);
    deselect(&fixture);
    take_opened();

    let layer = with_session(viewer, |session| session.pages[0].highlights.clone());
    let (x, y) = fixture.on_screen(BLUE);
    assert!(crate::app::page_menu::open_at(
        viewer,
        layer.upcast_ref(),
        0,
        x,
        y
    ));

    let menu = take_opened().expect("a menu opens");
    assert_eq!(picked(viewer), ["250,300", "Alpha"]);
    assert!(menu.is_enabled(&tr("group-ungroup")));
    assert!(!menu.is_enabled(&tr("group-group")));

    menu.choose(&tr("group-ungroup"));
    drop(menu);
    assert!(wait_until(|| with_session(viewer, |session| session
        .content_groups
        .is_empty())));
    assert_eq!(picked(viewer), ["250,300", "Alpha"], "still selected");
}

/// A double click opens a member's text for retyping, and the group is
/// still one when it closes.
#[gtk::test]
fn gtk_ui_a_member_s_text_opens_on_a_double_click_and_stays_grouped() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, RED]);
    deselect(&fixture);

    click(&fixture, ALPHA);
    click(&fixture, ALPHA);
    block::open_editor_at(viewer, 0, ALPHA);
    pump();
    let open = with_session(viewer, |session| {
        session
            .content_editor
            .as_ref()
            .map(|editor| editor.run.text.clone())
    });
    assert_eq!(open.as_deref(), Some("Alpha"));
    crate::app::content_edit::editor::cancel(viewer);
    settle(viewer);

    click(&fixture, RED);
    assert_eq!(picked(viewer), ["100,300", "Alpha"]);
}

/// A selected image or shape outside the group keeps its corner, even where
/// the corner overhangs a member.
#[gtk::test]
fn gtk_ui_a_selected_loose_shape_keeps_its_handles_over_a_group() {
    let fixture = page_of(
        b"1 0 0 rg 100 300 50 50 re f\n0 0 1 rg 300 300 60 40 re f\n0 1 0 rg 149 349 80 80 re f",
    );
    let viewer = fixture.viewer();
    group(&fixture, &[(110.0, 310.0), (320.0, 320.0)]);
    deselect(&fixture);
    click(&fixture, (200.0, 400.0));

    drag(&fixture, (149.0, 349.0), (130.0, 330.0));

    assert!(picked(viewer).is_empty(), "the group was not taken");
    let green = shown(viewer).paths[2].bbox;
    assert!(green.width > 80.0, "the corner was dragged: {green:?}");
}

#[gtk::test]
fn gtk_ui_grouping_a_group_with_more_makes_one_flat_group() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, RED]);
    group(&fixture, &[BETA, BLUE]);
    deselect(&fixture);
    shift_click(&fixture, ALPHA);
    shift_click(&fixture, BLUE);
    press(viewer, Act::Group);

    deselect(&fixture);
    click(&fixture, BETA);
    assert_eq!(picked(viewer), ["100,300", "250,300", "Alpha", "Beta"]);

    // One Ungroup releases them all, and keeps them selected.
    press(viewer, Act::Ungroup);
    assert_eq!(picked(viewer), ["100,300", "250,300", "Alpha", "Beta"]);
    deselect(&fixture);
    click(&fixture, RED);
    assert!(picked(viewer).is_empty(), "each is on its own again");
}

/// The preview refresh every edit makes reopens the page, and the group is
/// still there.
#[gtk::test]
fn gtk_ui_a_group_survives_the_refresh_of_an_edit() {
    let fixture = Fixture::opened_page(PAGE, PageRotation::None);
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, RED]);
    drag(&fixture, RED, (155.0, 365.0));
    assert!(wait_until(|| !viewer
        .state
        .borrow()
        .preview_refresh_in_flight));

    deselect(&fixture);
    click(&fixture, (155.0, 365.0));

    let held = held(viewer);
    assert_eq!((held.runs.len(), held.paths.len()), (1, 1));
}

/// Images outrank everything under a press, and an armed insert leaves them
/// movable: a grouped one still brings its group.
#[gtk::test]
fn gtk_ui_a_press_on_a_grouped_image_takes_the_group_with_an_insert_armed_too() {
    use crate::app::state::ContentInsertKind;

    let fixture = Fixture::opened_image_page();
    let viewer = fixture.viewer();
    viewer.state.borrow_mut().preview_refresh_in_flight = true;
    let image = shown(viewer).images[0].clone();
    let middle = |index: usize| {
        let bbox = shown(viewer).images[index].bbox;
        (bbox.x + bbox.width / 2.0, bbox.y + bbox.height / 2.0)
    };
    let by = (0.0, -image.bbox.height - 40.0);
    let alone = Selection {
        images: vec![image],
        ..Selection::default()
    };
    crate::app::content_edit::duplicate::duplicate_by(viewer, 0, &alone, by);
    settle(viewer);
    group(&fixture, &[middle(0), middle(1)]);

    for armed in [None, Some(ContentInsertKind::Text)] {
        deselect(&fixture);
        viewer.state.borrow_mut().content_insert_mode = armed;
        click(&fixture, middle(0));
        viewer.state.borrow_mut().content_insert_mode = None;
        assert_eq!(held(viewer).images.len(), 2, "{armed:?}");
    }

    // The copy is a group of its own, images and all.
    duplicate(viewer);
    let copy = held(viewer);
    assert_eq!(copy.images.len(), 2);
    let groups = with_session(viewer, |session| super::super::partition(session, &copy));
    assert_eq!(groups, [copy]);
}

/// The pointer comes to rest on `at`, by way of `inside` the item there.
fn hover(fixture: &Fixture, inside: (f64, f64), at: (f64, f64)) {
    let viewer = fixture.viewer();
    let area = with_session(viewer, |session| session.pages[0].highlights.clone());
    for point in [inside, at] {
        let (x, y) = fixture.on_screen(point);
        crate::app::content_edit::hover::pointer_moved(viewer, &area, 0, x, y);
    }
    let zone = with_session(viewer, |session| {
        session.content_hover.as_ref().map(|hover| hover.zone)
    });
    assert_eq!(zone, Some(crate::app::content_edit::hover::Zone::Border));
}

/// A selected loose shape has the press over a group that lies on it, the
/// band round a hovered member included: it moves, and no member does.
#[gtk::test]
fn gtk_ui_a_press_on_a_member_s_border_never_moves_that_member_alone() {
    let fixture = page_of(
        b"0 1 0 rg 80 280 400 200 re f\n\
        1 0 0 rg 150 320 50 50 re f\n0 0 1 rg 300 320 60 40 re f\n\
        BT /F1 24 Tf 150 420 Td (Alpha) Tj ET",
    );
    let viewer = fixture.viewer();
    let (red, blue) = ((175.0, 345.0), (330.0, 340.0));
    let text = (165.0, 428.0);
    group(&fixture, &[red, blue, text]);
    let corners = |viewer: &Viewer| {
        let paths = shown(viewer).paths;
        paths
            .iter()
            .map(|path| (path.bbox.x, path.bbox.y))
            .collect::<Vec<_>>()
    };
    let before = corners(viewer);
    deselect(&fixture);
    let bare = (440.0, 300.0);
    click(&fixture, bare);
    assert!(
        with_session(viewer, |session| session.selected_path.is_some()),
        "the panel is selected alone"
    );

    let band = (150.0, 345.0);
    hover(&fixture, red, band);
    drag(&fixture, band, (band.0 + 20.0, band.1 + 90.0));

    let after = corners(viewer);
    assert_eq!(after[1..], before[1..], "no member moved");
    assert_ne!(after[0], before[0], "the selected panel did");
    assert_eq!(entries(viewer).len(), 1);
    undo(viewer);

    // With nothing selected the same press takes the whole group.
    deselect(&fixture);
    hover(&fixture, red, band);
    drag(&fixture, band, (band.0 + 20.0, band.1 + 90.0));
    let after = corners(viewer);
    assert_eq!(after[0], before[0]);
    assert_ne!(after[1], before[1]);
    assert_ne!(after[2], before[2]);
}

/// Two presses and releases through the handlers the page's gestures call,
/// then the double click the desktop counts from them.
#[gtk::test]
fn gtk_ui_a_real_double_click_on_a_member_opens_its_text() {
    use gtk::gdk::ModifierType;

    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, RED]);
    deselect(&fixture);
    let area = with_session(viewer, |session| session.pages[0].highlights.clone());
    block::connect_double_click(&area, viewer, 0);
    let clicks = area
        .observe_controllers()
        .into_iter()
        .filter_map(|controller| controller.ok()?.downcast::<gtk::GestureClick>().ok())
        .last()
        .expect("the double click's gesture");

    for n_press in [1i32, 2] {
        // The window settles between the two, and may rescale the page.
        let at = fixture.on_screen(ALPHA);
        let none = ModifierType::empty();
        crate::app::selection::press(viewer, 0, at, none);
        crate::app::selection::release(
            viewer,
            0,
            Some(area.upcast_ref()),
            Some(at),
            (0.0, 0.0),
            none,
        );
        assert_eq!(picked(viewer), ["100,300", "Alpha"], "press {n_press}");
        clicks.emit_by_name::<()>("released", &[&n_press, &at.0, &at.1]);
        pump();
        let open = with_session(viewer, |session| {
            let editor = session.content_editor.as_ref();
            editor.map(|editor| editor.run.text.clone())
        });
        let expected = (n_press == 2).then(|| "Alpha".to_string());
        assert_eq!(open, expected, "press {n_press}");
    }

    crate::app::content_edit::editor::cancel(viewer);
    settle(viewer);
    click(&fixture, RED);
    assert_eq!(picked(viewer), ["100,300", "Alpha"], "still a group");
}

/// The page is read again only once an edit's refresh lands. Until then a
/// selected shape is held where it was dropped and the page has it where it
/// was: a second drag still takes the shape, from where it is held.
#[gtk::test]
fn gtk_ui_a_second_drag_before_the_refresh_still_takes_the_selected_shape() {
    let fixture = page_of(
        b"0 1 0 rg 80 280 400 200 re f\n\
        1 0 0 rg 150 320 50 50 re f\n0 0 1 rg 300 320 60 40 re f",
    );
    let viewer = fixture.viewer();
    let red = (175.0, 345.0);
    group(&fixture, &[red, (330.0, 340.0)]);
    deselect(&fixture);
    click(&fixture, (440.0, 300.0));
    let before = shown(viewer).paths;
    let held_at = || {
        with_session(viewer, |session| {
            let bbox = session.selected_path.as_ref().expect("selected").item.bbox;
            (bbox.x, bbox.y)
        })
    };

    drag_unsettled(&fixture, red, (red.0 + 31.0, red.1 + 47.0), false, false);
    let first = held_at();
    assert_ne!(first, (before[0].bbox.x, before[0].bbox.y));
    drag_unsettled(&fixture, red, (red.0 + 31.0, red.1 + 47.0), false, false);

    let second = held_at();
    assert!(
        second.0 > first.0 && second.1 > first.1,
        "{first:?} {second:?}"
    );
    let after = shown(viewer).paths;
    assert_eq!((after[0].bbox.x, after[0].bbox.y), second);
    assert_eq!(after[1..], before[1..], "the group stayed");
}

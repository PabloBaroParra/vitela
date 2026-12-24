//! Presses, marquees and the hover over locked items.

use super::*;
use crate::app::content_edit::hover::{cursor_names, Zone};
use crate::app::content_edit::{begin_drag, block, handle_drag_end};
use crate::app::context_menu::take_opened;

#[gtk::test]
fn gtk_ui_a_click_selects_a_locked_item_and_says_it_is_locked() {
    for (content, item, name) in [
        (PAGE, ALPHA, "Alpha"),
        (PAGE, RED, "100,300"),
        (BACKDROP, BARE, "40,60"),
    ] {
        let fixture = page_of(content);
        let viewer = fixture.viewer();
        lock(&fixture, &[item]);
        let said = viewer.said_log();
        click(&fixture, item);
        assert_eq!(chosen(viewer), [name]);
        assert!(said.borrow().contains(&tr(LOCKED)));
        click(&fixture, item);
        assert_eq!(chosen(viewer), [name], "a second click keeps it");
    }
}

/// A hand that shakes a pixel or two is still clicking.
#[gtk::test]
fn gtk_ui_a_click_that_slips_a_little_is_a_click() {
    let fixture = page();
    lock(&fixture, &[RED]);
    drag(&fixture, RED, (RED.0 + 1.5, RED.1 + 1.5));
    assert_eq!(chosen(fixture.viewer()), ["100,300"]);
}

/// A drag that starts on a locked backdrop gathers what lies on it, the
/// backdrop left out.
#[gtk::test]
fn gtk_ui_a_drag_from_a_locked_item_is_a_marquee_and_moves_nothing() {
    let fixture = page_of(BACKDROP);
    let viewer = fixture.viewer();
    lock(&fixture, &[BARE]);

    for selected_first in [false, true] {
        let_go(viewer);
        if selected_first {
            click(&fixture, BARE);
        }
        drag(&fixture, BARE, (90.0, 720.0));
        assert_eq!(chosen(viewer), ["100,300", "Alpha"], "{selected_first}");
        assert!(entries(viewer).is_empty(), "nothing moved");
    }
    drag(&fixture, (250.0, 500.0), (300.0, 550.0));
    assert!(chosen(viewer).is_empty(), "bare backdrop: nothing to take");
}

/// The corners and the border of a locked item move nothing either.
#[gtk::test]
fn gtk_ui_a_locked_item_has_no_handles_and_no_moving_border() {
    let fixture = page();
    let viewer = fixture.viewer();
    lock(&fixture, &[RED]);
    // The corner, just outside the box, and the band under the lower edge.
    let corner = (98.0, 298.0);
    let band = (125.0, 297.0);
    for from in [corner, band] {
        for selected_first in [true, false] {
            let_go(viewer);
            if selected_first {
                click(&fixture, RED);
            }
            rest_on(&fixture, RED, from);
            drag(&fixture, from, (from.0 + 170.0, from.1 + 20.0));
            assert!(entries(viewer).is_empty(), "{from:?} {selected_first}");
            assert_eq!(chosen(viewer), ["250,300"], "a marquee took blue");
        }
    }
    let_go(viewer);
    rest_on(&fixture, RED, band);
    click(&fixture, band);
    assert_eq!(chosen(viewer), ["100,300"], "a click there still picks it");
}

/// A held selection with a locked item in it is not dragged.
#[gtk::test]
fn gtk_ui_a_drag_inside_a_selection_with_a_locked_item_is_a_marquee() {
    let fixture = page();
    let viewer = fixture.viewer();
    lock(&fixture, &[RED]);
    pick(&fixture, &[RED, BLUE]);
    click(&fixture, BLUE);
    assert_eq!(chosen(viewer), ["100,300", "250,300"], "a click keeps it");
    // From between the two, over blue.
    drag(&fixture, (200.0, 310.0), (300.0, 330.0));
    assert!(entries(viewer).is_empty());
    assert_eq!(chosen(viewer), ["250,300"]);
}

/// A marquee drawn over a locked item, or over one item of a locked group,
/// leaves it out.
#[gtk::test]
fn gtk_ui_a_marquee_skips_locked_items_and_locked_groups() {
    use crate::app::content_edit::groups::act::Act;

    let fixture = page();
    let viewer = fixture.viewer();
    lock(&fixture, &[RED]);
    drag(&fixture, (90.0, 280.0), (320.0, 360.0));
    assert_eq!(chosen(viewer), ["250,300"]);

    pick(&fixture, &[BLUE, ALPHA]);
    press_group(viewer, Act::Group);
    press_lock(viewer);
    let_go(viewer);
    drag(&fixture, (90.0, 280.0), (450.0, 660.0));
    assert_eq!(chosen(viewer), ["400,600", "Beta"]);
}

/// Over a locked picture the text and the shapes on it are picked, moved,
/// resized and retyped, though a picture usually outranks them.
#[gtk::test]
fn gtk_ui_items_on_a_locked_backdrop_work_as_ever() {
    let fixture = page_of(BACKDROP);
    let viewer = fixture.viewer();
    lock(&fixture, &[BARE]);

    for selected_first in [false, true] {
        let_go(viewer);
        if selected_first {
            click(&fixture, BARE);
            assert_eq!(chosen(viewer), ["40,60"]);
        }
        click(&fixture, RED);
        assert_eq!(chosen(viewer), ["100,300"]);
        click(&fixture, ALPHA);
        assert_eq!(chosen(viewer), ["Alpha"]);
    }

    let was = line(viewer, "Alpha").bbox;
    drag(&fixture, ALPHA, (ALPHA.0 + 50.0, ALPHA.1));
    assert_eq!(line(viewer, "Alpha").bbox.x, was.x + 50.0);
    drag(&fixture, RED, (RED.0 + 50.0, RED.1));
    assert_eq!(shown(viewer).paths[0].bbox.x, 150.0);
    // Its lower right corner, now that it is selected.
    drag(&fixture, (200.0, 300.0), (230.0, 280.0));
    let bbox = shown(viewer).paths[0].bbox;
    assert_eq!((bbox.width.round(), bbox.height.round()), (80.0, 70.0));
    assert_eq!(locked_count(viewer), 1);

    let_go(viewer);
    block::open_editor_at(viewer, 0, (ALPHA.0 + 50.0, ALPHA.1));
    assert!(untouched(viewer).editor, "a double click opens the text");
    crate::app::content_edit::editor::cancel(viewer);
}

/// A selected locked backdrop does not take the presses of what is on it,
/// even held in a selection of several.
#[gtk::test]
fn gtk_ui_a_held_locked_backdrop_lets_presses_through_to_what_is_on_it() {
    let fixture = page_of(BACKDROP);
    let viewer = fixture.viewer();
    lock(&fixture, &[BARE]);
    pick(&fixture, &[BARE, ALPHA]);
    assert_eq!(chosen(viewer), ["40,60", "Alpha"]);
    drag(&fixture, RED, (RED.0 + 20.0, RED.1));
    assert_eq!(shown(viewer).paths[0].bbox.x, 120.0);
    assert_eq!(chosen(viewer), ["120,300"]);
}

/// A small locked item over a large loose one is still the one clicked:
/// there would be no way to unlock it otherwise.
#[gtk::test]
fn gtk_ui_a_locked_item_on_a_loose_backdrop_is_the_one_picked() {
    let fixture = page_of(b"0.9 g 50 50 500 750 re f\n1 0 0 rg 100 300 50 50 re f");
    let viewer = fixture.viewer();
    lock(&fixture, &[RED]);
    click(&fixture, (400.0, 600.0));
    assert_eq!(chosen(viewer), ["50,50"], "the backdrop");
    let_go(viewer);
    click(&fixture, RED);
    assert_eq!(chosen(viewer), ["100,300"]);
    drag(&fixture, RED, (300.0, 400.0));
    assert!(entries(viewer).is_empty());
}

#[gtk::test]
fn gtk_ui_a_shift_click_adds_a_locked_item_and_takes_it_out() {
    let fixture = page();
    let viewer = fixture.viewer();
    lock(&fixture, &[RED]);
    click(&fixture, BLUE);
    shift_click(&fixture, RED);
    assert_eq!(chosen(viewer), ["100,300", "250,300"]);
    shift_click(&fixture, RED);
    assert_eq!(chosen(viewer), ["250,300"]);
    drag(&fixture, BLUE, (BLUE.0 + 30.0, BLUE.1));
    assert_eq!(shown(viewer).paths[1].bbox.x, 280.0, "and it moves again");
}

#[gtk::test]
fn gtk_ui_a_locked_group_is_picked_whole_and_not_dragged() {
    use crate::app::content_edit::groups::act::Act;

    let fixture = page();
    let viewer = fixture.viewer();
    pick(&fixture, &[ALPHA, RED]);
    press_group(viewer, Act::Group);
    press_lock(viewer);
    let_go(viewer);
    click(&fixture, RED);
    assert_eq!(chosen(viewer), ["100,300", "Alpha"]);
    let_go(viewer);
    drag(&fixture, RED, (300.0, 330.0));
    assert!(entries(viewer).is_empty());
    assert_eq!(chosen(viewer), ["250,300"]);

    let_go(viewer);
    take_opened();
    let layer = with_session(viewer, |session| session.pages[0].highlights.clone());
    let (x, y) = fixture.on_screen(RED);
    let layer = layer.upcast_ref();
    assert!(crate::app::page_menu::open_at(viewer, layer, 0, x, y));
    let menu = take_opened().expect("a menu opens");
    assert_eq!(chosen(viewer), ["100,300", "Alpha"], "a right click too");
    assert!(menu.is_enabled(&tr("lock-unlock")));
}

/// The outline shows what a click picks, and the move cursor only over what
/// would move.
#[gtk::test]
fn gtk_ui_the_hover_sees_past_a_locked_backdrop_and_never_offers_to_move_it() {
    let fixture = page_of(BACKDROP);
    let viewer = fixture.viewer();
    let edge = (42.0, 400.0);
    assert_eq!(rest_on(&fixture, BARE, edge), Some(Zone::Border));
    lock(&fixture, &[BARE]);

    let zone = rest_on(&fixture, BARE, edge);
    assert_eq!(zone, Some(Zone::Inside));
    assert!(cursor_names(zone).is_empty(), "no move cursor");
    rest_on(&fixture, BARE, RED);
    let over = |viewer: &Viewer| {
        with_session(viewer, |session| {
            let hover = session.content_hover.as_ref().expect("something");
            Selection::from(hover.member.clone())
        })
    };
    assert_eq!(over(viewer).paths.len(), 1, "the square on it");
    let zone = rest_on(&fixture, RED, (100.0, 325.0));
    assert_eq!(zone, Some(Zone::Border), "which still moves by its border");
}

/// With an insert armed a click on a locked picture places the new content
/// on it, and a drag moves nothing.
#[gtk::test]
fn gtk_ui_an_armed_insert_goes_over_a_locked_picture() {
    use crate::app::state::ContentInsertKind;

    let fixture = page_of(BACKDROP);
    let viewer = fixture.viewer();
    lock(&fixture, &[BARE]);
    viewer.state.borrow_mut().content_insert_mode = Some(ContentInsertKind::Text);
    drag(&fixture, BARE, (BARE.0 + 60.0, BARE.1));
    assert!(entries(viewer).is_empty());
    assert!(!begin_drag(viewer, 0, BARE, REACH, false));
    let at = fixture.on_screen(BARE);
    handle_drag_end(viewer, 0, Some(at), 0.0, 0.0);
    assert!(untouched(viewer).editor, "the box for the new text");
    viewer.state.borrow_mut().content_insert_mode = None;
    crate::app::content_edit::editor::cancel(viewer);
}

/// Escape lets go of a drag from a locked item, and nothing comes of it.
#[gtk::test]
fn gtk_ui_a_press_on_a_locked_item_can_be_cancelled() {
    let fixture = page();
    let viewer = fixture.viewer();
    lock(&fixture, &[RED]);
    crate::app::drag_copy::begin(viewer);
    begin_drag(viewer, 0, RED, REACH, false);
    assert!(with_session(viewer, |session| {
        crate::app::drag_copy::in_flight(session)
    }));
    crate::app::drag_copy::cancel(viewer);
    crate::app::drag_copy::end(viewer);
    assert!(chosen(viewer).is_empty());
}

/// Both locked, each can still be reached to be unlocked.
#[gtk::test]
fn gtk_ui_a_locked_item_on_a_locked_backdrop_can_still_be_picked() {
    let fixture = page_of(BACKDROP);
    let viewer = fixture.viewer();
    for item in [BARE, RED] {
        lock(&fixture, &[item]);
    }
    assert_eq!(locked_count(viewer), 2);

    click(&fixture, RED);
    assert_eq!(chosen(viewer), ["100,300"]);
    press_lock(viewer);
    assert_eq!(locked_count(viewer), 1, "the backdrop stays locked");
}

/// A picture, loose, with a line of text and a square on it, both locked.
fn locked_on_a_loose_picture() -> Fixture {
    let fixture = page_of(BACKDROP);
    let viewer = fixture.viewer();
    let on_it = shown(viewer);
    with_session(viewer, |session| {
        let text = Selection {
            runs: on_it.text_runs.clone(),
            ..Selection::default()
        };
        let square = Selection {
            paths: on_it.paths.clone(),
            ..Selection::default()
        };
        lock_item(session, PageId(0), &text);
        lock_item(session, PageId(0), &square);
    });
    fixture
}

/// A loose picture usually has every press on it. What is locked there can
/// still be clicked, or it could not be unlocked; a drag moves neither.
#[gtk::test]
fn gtk_ui_a_locked_item_on_a_loose_picture_can_be_picked() {
    let fixture = locked_on_a_loose_picture();
    let viewer = fixture.viewer();
    for (item, name) in [(RED, "100,300"), (ALPHA, "Alpha")] {
        for picture_first in [false, true] {
            let_go(viewer);
            if picture_first {
                click(&fixture, BARE);
                assert_eq!(chosen(viewer), ["40,60"]);
            }
            click(&fixture, item);
            assert_eq!(chosen(viewer), [name]);
            drag(&fixture, item, (item.0 + 60.0, item.1 - 60.0));
            assert!(entries(viewer).is_empty(), "nothing is moved");
        }
    }
    click(&fixture, RED);
    press_lock(viewer);
    assert_eq!(locked_count(viewer), 1, "and unlocked");

    // The picture itself still moves, by the rest of it.
    drag(&fixture, BARE, (BARE.0 + 10.0, BARE.1));
    assert_eq!(shown(viewer).images[0].bbox.x.round(), 50.0);
}

/// The handles of a selected picture outrank what lies under them, locked
/// or not.
#[gtk::test]
fn gtk_ui_a_selected_picture_keeps_its_handles_over_a_locked_item() {
    let fixture = page_of(
        b"q 200 0 0 200 100 300 cm BI /W 1 /H 1 /CS /G /BPC 8 ID \x80 EI Q\n\
        1 0 0 rg 280 300 40 40 re f",
    );
    let viewer = fixture.viewer();
    let square = Selection {
        paths: shown(viewer).paths,
        ..Selection::default()
    };
    with_session(viewer, |session| lock_item(session, PageId(0), &square));
    click(&fixture, (150.0, 450.0));
    drag(&fixture, (300.0, 300.0), (320.0, 280.0));
    let bbox = shown(viewer).images[0].bbox;
    assert_eq!((bbox.width.round(), bbox.height.round()), (220.0, 220.0));
}

/// A selected shape gives way to locked text and to a locked picture lying
/// on it, as it does to loose ones.
#[gtk::test]
fn gtk_ui_a_selected_shape_gives_way_to_what_is_locked_on_it() {
    let fixture = page_of(
        b"0.9 g 50 250 500 520 re f\nBT /F1 24 Tf 100 700 Td (Alpha) Tj ET\n\
        q 60 0 0 40 100 300 cm BI /W 1 /H 1 /CS /G /BPC 8 ID \x80 EI Q",
    );
    let viewer = fixture.viewer();
    for item in [ALPHA, RED] {
        lock(&fixture, &[item]);
    }
    assert_eq!(locked_count(viewer), 2);
    for (item, name) in [(ALPHA, "Alpha"), (RED, "100,300")] {
        click(&fixture, (400.0, 500.0));
        assert_eq!(chosen(viewer), ["50,250"]);
        drag(&fixture, item, (item.0 + 60.0, item.1 - 60.0));
        assert!(
            entries(viewer).is_empty(),
            "{name} was pressed, not the shape"
        );
        let_go(viewer);
        click(&fixture, (400.0, 500.0));
        click(&fixture, item);
        assert_eq!(chosen(viewer), [name]);
        let_go(viewer);
    }
    drag(&fixture, (400.0, 500.0), (410.0, 500.0));
    assert_eq!(shown(viewer).paths[0].bbox.x, 60.0, "the shape still moves");
}

/// A loose paragraph of two lines, with a filled box behind one word.
const HIGHLIGHTED: &[u8] = b"1 1 0 rg 168 696 46 20 re f\n0 g\n\
BT /F1 24 Tf 100 700 Td (Alpha beta gamma) Tj ET\n\
BT /F1 24 Tf 100 672 Td (Delta epsilon) Tj ET";

/// Locks the shape at `index` where a press may not reach it yet.
fn lock_shape(viewer: &Viewer, index: usize) {
    let shape = Selection {
        paths: vec![shown(viewer).paths[index].clone()],
        ..Selection::default()
    };
    with_session(viewer, |session| lock_item(session, PageId(0), &shape));
}

/// Text usually has the press over a shape. A locked box behind one word of
/// it can be reached all the same, by every way of picking, and the rest of
/// the paragraph is still the paragraph.
#[gtk::test]
fn gtk_ui_a_locked_box_behind_a_word_of_loose_text_can_be_picked() {
    const WORD: (f64, f64) = (190.0, 705.0);
    let paragraph = ["Alpha beta gamma", "Delta epsilon"];
    let fixture = page_of(HIGHLIGHTED);
    let viewer = fixture.viewer();
    click(&fixture, WORD);
    assert_eq!(chosen(viewer), paragraph, "loose, the text has the press");
    let_go(viewer);
    lock_shape(viewer, 0);

    click(&fixture, WORD);
    assert_eq!(chosen(viewer), ["168,696"], "a click");
    let_go(viewer);
    shift_click(&fixture, WORD);
    assert_eq!(chosen(viewer), ["168,696"], "a Shift+click");
    let_go(viewer);
    // A right click opens the menu of what is selected under it.
    click(&fixture, WORD);
    let menu = super::offered::menu_at(&fixture, WORD);
    assert_eq!(chosen(viewer), ["168,696"], "a right click");
    assert!(menu.is_enabled(&tr("lock-unlock")));
    drop(menu);

    for elsewhere in [(115.0, 705.0), (260.0, 705.0), (115.0, 680.0)] {
        let_go(viewer);
        click(&fixture, elsewhere);
        assert_eq!(chosen(viewer), paragraph, "{elsewhere:?}");
    }
    let_go(viewer);
    click(&fixture, WORD);
    press_lock(viewer);
    assert_eq!(locked_count(viewer), 0);
}

/// A locked rule is grabbed from some way off, but not out of the text beside
/// it: it takes only the presses that are on it.
#[gtk::test]
fn gtk_ui_a_locked_rule_under_loose_text_leaves_the_text_its_presses() {
    let fixture = page_of(b"BT /F1 12 Tf 100 700 Td (Underlined) Tj ET\n1 w 90 697 m 300 697 l S");
    let viewer = fixture.viewer();
    lock_shape(viewer, 0);
    let bbox = line(viewer, "Underlined").bbox;
    let x = bbox.x + bbox.width / 2.0;

    for y in [701.0, 704.0, 707.0] {
        let_go(viewer);
        click(&fixture, (x, y));
        assert_eq!(chosen(viewer), ["Underlined"], "at {y}");
    }
    for on_the_rule in [(x, 697.0), (280.0, 701.0)] {
        let_go(viewer);
        click(&fixture, on_the_rule);
        assert_eq!(chosen(viewer), ["90,697"], "{on_the_rule:?}");
    }
}

/// The same with a locked picture under all of it: the picture gives way to
/// the text, and the text to the box.
#[gtk::test]
fn gtk_ui_a_locked_box_behind_a_word_is_reached_over_a_locked_backdrop() {
    let mut content = b"q 500 0 0 700 40 60 cm BI /W 1 /H 1 /CS /G /BPC 8 ID \x80 EI Q\n".to_vec();
    content.extend_from_slice(HIGHLIGHTED);
    let fixture = page_of(&content);
    let viewer = fixture.viewer();
    lock(&fixture, &[BARE]);
    lock_shape(viewer, 0);
    click(&fixture, (190.0, 705.0));
    assert_eq!(chosen(viewer), ["168,696"]);
    click(&fixture, (115.0, 705.0));
    assert_eq!(chosen(viewer), ["Alpha beta gamma", "Delta epsilon"]);
}

/// A selected loose shape does not take the presses of a smaller locked one
/// on it, except by its handles.
#[gtk::test]
fn gtk_ui_a_selected_shape_gives_way_to_a_locked_shape_on_it() {
    let fixture = page_of(
        b"0.9 g 50 250 400 400 re f\n1 0 0 rg 100 300 50 50 re f\n\
        0 0 1 rg 430 630 40 40 re f",
    );
    let viewer = fixture.viewer();
    lock(&fixture, &[RED]);
    lock_shape(viewer, 2);
    let large = (300.0, 500.0);

    click(&fixture, large);
    assert_eq!(chosen(viewer), ["50,250"]);
    drag(&fixture, RED, (RED.0 + 80.0, RED.1 + 80.0));
    assert!(entries(viewer).is_empty(), "nothing is moved");

    let_go(viewer);
    click(&fixture, large);
    click(&fixture, RED);
    assert_eq!(chosen(viewer), ["100,300"]);

    let_go(viewer);
    click(&fixture, large);
    drag(&fixture, (450.0, 650.0), (470.0, 670.0));
    let bbox = shown(viewer).paths[0].bbox;
    assert_eq!((bbox.x.round(), bbox.y.round()), (50.0, 250.0), "resized");
    assert_eq!((bbox.width.round(), bbox.height.round()), (420.0, 420.0));
}

/// A picture held with other loose items gives way as one held alone does.
#[gtk::test]
fn gtk_ui_a_picture_held_with_others_gives_way_to_what_is_locked_on_it() {
    let fixture = page_of(BACKDROP);
    let viewer = fixture.viewer();
    lock_shape(viewer, 0);
    let hold_both = || {
        let content = shown(viewer);
        with_session(viewer, |session| {
            session.content_selection = Some(crate::app::state::ContentSelection {
                page_index: 0,
                members: Selection {
                    runs: content.text_runs,
                    images: content.images,
                    ..Selection::default()
                },
            });
        });
        assert_eq!(chosen(viewer), ["40,60", "Alpha"]);
    };
    hold_both();
    drag(&fixture, RED, (RED.0 + 60.0, RED.1 - 60.0));
    assert!(entries(viewer).is_empty(), "nothing is moved");

    let_go(viewer);
    hold_both();
    click(&fixture, RED);
    assert_eq!(chosen(viewer), ["100,300"]);

    let_go(viewer);
    hold_both();
    drag(&fixture, BARE, (BARE.0 + 10.0, BARE.1));
    assert_eq!(shown(viewer).images[0].bbox.x.round(), 50.0, "it moves");
}

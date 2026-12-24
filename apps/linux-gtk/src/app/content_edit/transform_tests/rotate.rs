//! Turning through the window: the inspector's angle field and the
//! selection's menu, and what a turned picture's box can be made.

use gtk::prelude::*;
use pdf_document::{Affine, Rect};

use super::mirror_tests::*;
use super::*;
use crate::app::content_edit::groups;
use crate::app::content_edit::inspector::{angle, frame::Field, matching};
use crate::app::content_edit::locks;
use crate::app::content_edit::test_support::Fixture;
use crate::app::content_edit::tracked::testing::*;
use crate::app::i18n::{speak, Language};
use crate::app::test_support::wait_until;

fn field(viewer: &Viewer) -> String {
    update_content_edit_controls(viewer);
    viewer.edit_panel.inspector.angle.entry.text().to_string()
}

fn caption(viewer: &Viewer) -> String {
    let row = &viewer.edit_panel.inspector.angle;
    assert!(row.root.get_visible());
    row.caption.text().to_string()
}

/// Types `text` and presses Enter; then the focus leaves, which commits once
/// more what the field reads by then.
fn type_angle(viewer: &Viewer, text: &str) {
    update_content_edit_controls(viewer);
    let entry = &viewer.edit_panel.inspector.angle.entry;
    assert!(entry.is_sensitive(), "{:?}", entry.tooltip_text());
    entry.set_text(text);
    entry.emit_activate();
    angle::commit(viewer);
    settle(viewer);
}

/// The one selected picture.
fn picture(viewer: &Viewer) -> ImageItem {
    let (_, members) = with_session(viewer, |session| chosen(session)).expect("a selection");
    members.images[0].clone()
}

fn held_turn(viewer: &Viewer) -> ImageTurn {
    let image = picture(viewer);
    with_session(viewer, |session| image_turn(session, &image)).expect("a turn")
}

fn near(a: Rect, b: Rect) -> bool {
    let pairs = [
        (a.x, b.x),
        (a.y, b.y),
        (a.width, b.width),
        (a.height, b.height),
    ];
    pairs.iter().all(|(a, b)| (a - b).abs() < 1e-6)
}

/// A picture's field is the angle it is at: what is typed is where it goes,
/// and it follows an undo, a checkpoint and a mirror.
#[gtk::test]
fn gtk_ui_the_field_sets_the_angle_of_a_picture_and_follows_it() {
    let fixture = page_of(MIXED);
    let viewer = fixture.viewer();
    click(&fixture, PICTURE);
    assert_eq!(field(viewer), "0");
    assert_eq!(caption(viewer), "Angle");

    type_angle(viewer, "30");
    assert_eq!((entries(viewer).len(), field(viewer).as_str()), (1, "30"));
    // Already there, however it is written.
    for same in ["30", "30.00", " 390 ", "30°"] {
        type_angle(viewer, same);
        assert_eq!((entries(viewer).len(), field(viewer).as_str()), (1, "30"));
    }
    type_angle(viewer, "-12.5");
    assert_eq!(
        (entries(viewer).len(), field(viewer).as_str()),
        (2, "-12.5")
    );
    assert!((held_turn(viewer).clockwise(0.0) + 12.5).abs() < 1e-9);

    undo(viewer);
    assert_eq!(field(viewer), "30");
    undo(viewer);
    assert_eq!(field(viewer), "0");
    assert_eq!(selected_box(viewer).width, 100.0);
    redo(viewer);
    redo(viewer);
    assert_eq!(field(viewer), "-12.5");

    // 180 has one name, and 270 is a quarter to the left.
    type_angle(viewer, "-180");
    assert_eq!(field(viewer), "180");
    type_angle(viewer, "270");
    assert_eq!(field(viewer), "-90");

    // One mirrored left to right looks upright and reads so; typing that
    // changes nothing, and an angle set is the angle read.
    type_angle(viewer, "0");
    transform(viewer, Change::Mirror(Direction::Horizontal));
    settle(viewer);
    assert_eq!(field(viewer), "0");
    let steps = entries(viewer).len();
    type_angle(viewer, "0");
    assert_eq!(entries(viewer).len(), steps);
    type_angle(viewer, "20");
    assert_eq!(field(viewer), "20");
}

/// What is saved, and read again, is at the angle shown; so is what a
/// checkpoint writes, and the picture stays selected through both ways.
#[gtk::test]
fn gtk_ui_the_angle_survives_a_checkpoint() {
    let fixture = page_of(MIXED);
    let viewer = fixture.viewer();
    click(&fixture, PICTURE);
    type_angle(viewer, "33");
    let item = picture(viewer);
    let after = a_png();
    record(viewer, Command::ReplaceImageSource { item, after });
    let before = generation(viewer);
    type_angle(viewer, "40");
    assert_eq!(generation(viewer), before + 1);
    assert_eq!(field(viewer), "40");
    let shown = selected_box(viewer);
    assert!(near(saved(viewer).images[0].bbox, shown));
    undo(viewer);
    assert_eq!(field(viewer), "33", "selected still");
    redo(viewer);
    assert_eq!(field(viewer), "40");
}

/// A shape has no angle: the field turns it by what is typed, once, and
/// goes back to 0. So for several items, together about their middle.
#[gtk::test]
fn gtk_ui_the_field_turns_shapes_and_several_items_by_what_is_typed() {
    let fixture = page_of(MIXED);
    let viewer = fixture.viewer();
    click(&fixture, BLUE_SQUARE);
    assert_eq!(field(viewer), "0");
    assert_eq!(caption(viewer), "Rotate by");
    type_angle(viewer, "10");
    assert_eq!((entries(viewer).len(), field(viewer).as_str()), (1, "0"));
    assert_eq!(matrices(viewer), [Affine::rotation(-10.0, (115.0, 515.0))]);
    // The same again is another turn; nothing and a whole one are none.
    type_angle(viewer, "10");
    assert_eq!(entries(viewer).len(), 2);
    for nothing in ["0", "360", "-720", "-0"] {
        type_angle(viewer, nothing);
        assert_eq!((entries(viewer).len(), field(viewer).as_str()), (2, "0"));
    }
    undo(viewer);
    undo(viewer);

    group(&fixture, &[BLUE_SQUARE, GREEN_SQUARE, PICTURE]);
    assert_eq!(caption(viewer), "Rotate by");
    let mut before = held(viewer);
    type_angle(viewer, "90");
    assert_eq!(entries(viewer).len(), 1, "one step for them all");
    let after = held(viewer);
    let grouped = with_session(viewer, |session| groups::partition(session, &after).len());
    assert_eq!((grouped, after.images.len(), after.paths.len()), (1, 1, 2));
    // From 100 to 400 across and 100 to 530 up: about (250, 315).
    before.paths.sort_by_key(|path| path.id.0);
    for (was, now) in before.paths.iter().zip({
        let mut paths = after.paths.clone();
        paths.sort_by_key(|path| path.id.0);
        paths
    }) {
        let (x, y) = (was.bbox.x + 15.0, was.bbox.y + 15.0);
        let to = Rect {
            x: 250.0 + (y - 315.0) - 15.0,
            y: 315.0 - (x - 250.0) - 15.0,
            ..was.bbox
        };
        assert!(near(now.bbox, to), "{:?} is not {to:?}", now.bbox);
    }
    undo(viewer);
    assert!(entries(viewer).is_empty());
}

/// A box measured from the queue and the one a checkpoint wrote differ in
/// their last digits once turned: the picture is still found by it.
#[gtk::test]
fn gtk_ui_a_turned_picture_stays_selected_through_undo_at_any_angle() {
    for angle in ["7", "33", "61.3", "101.7", "-144.4"] {
        let fixture = page_of(MIXED);
        let viewer = fixture.viewer();
        click(&fixture, PICTURE);
        type_angle(viewer, angle);
        type_angle(viewer, "11.1");
        let item = picture(viewer);
        let after = a_png();
        record(viewer, Command::ReplaceImageSource { item, after });
        let before = generation(viewer);
        type_angle(viewer, angle);
        assert_eq!(generation(viewer), before + 1);
        for (step, reads) in [
            (undo as fn(&Viewer), "11.1"),
            (undo, "11.1"),
            (undo, angle),
            (redo, "11.1"),
            (redo, "11.1"),
            (redo, angle),
        ] {
            step(viewer);
            assert_eq!(field(viewer), reads, "{angle}");
            assert_eq!(caption(viewer), "Angle", "{angle}");
        }
    }
}

/// A rectangle turned is four lines and still one item: its group and its
/// lock hold through a checkpoint, and the lock refuses a turn.
#[gtk::test]
fn gtk_ui_a_turned_rectangle_stays_in_its_group_and_locked() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[RED, BLUE]);
    type_angle(viewer, "30");
    let boxes =
        |held: &Selection| -> Vec<Rect> { held.paths.iter().map(|path| path.bbox).collect() };
    let turned = held(viewer);
    assert_eq!(turned.paths.len(), 2);
    let middle = |rect: Rect| (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    let at = middle(turned.paths[0].bbox);

    force_checkpoint(&fixture);
    assert!(generation(viewer) > 0);
    deselect(&fixture);
    click(&fixture, at);
    let found = held(viewer);
    assert_eq!(found.paths.len(), 2, "picked whole");
    let pairs = boxes(&found).into_iter().zip(boxes(&turned));
    assert!(pairs.into_iter().all(|(now, was)| near(now, was)));

    locks::act::toggle(viewer);
    let queued = entries(viewer).len();
    let locked =
        |viewer: &Viewer| with_session(viewer, |session| locks::is_locked(session, &found));
    assert!(locked(viewer));
    update_content_edit_controls(viewer);
    let entry = &viewer.edit_panel.inspector.angle.entry;
    assert!(!entry.is_sensitive());
    let refused = tr(locks::SEVERAL_LOCKED);
    assert!(entry.tooltip_text().unwrap_or_default().ends_with(&refused));
    transform(viewer, Quarter::Left.change());
    assert_eq!(viewer.last_said(), refused);
    assert_eq!(entries(viewer).len(), queued);

    locks::act::toggle(viewer);
    type_angle(viewer, "-30");
    let back = held(viewer);
    let mut sizes: Vec<_> = boxes(&back)
        .iter()
        .map(|rect| (rect.width.round(), rect.height.round()))
        .collect();
    sizes.sort_by(|a, b| a.partial_cmp(b).expect("numbers"));
    assert_eq!(sizes, [(50.0, 50.0), (60.0, 40.0)]);
}

#[gtk::test]
fn gtk_ui_what_the_page_draws_twice_is_not_rotated_and_says_so() {
    let fixture = stamped();
    let viewer = fixture.viewer();
    let stamp = (125.0, 325.0);
    click(&fixture, stamp);
    update_content_edit_controls(viewer);
    let reason = tr("rotate-drawn-again");
    let entry = &viewer.edit_panel.inspector.angle.entry;
    assert!(!entry.is_sensitive());
    assert!(entry.tooltip_text().unwrap_or_default().ends_with(&reason));
    let menu = menu_at(&fixture, stamp);
    for quarter in Quarter::ALL {
        let refused = menu.reason(&tr(quarter.name_key()));
        assert_eq!(refused.as_deref(), Some(reason.as_str()));
        viewer.info("-");
        transform(viewer, quarter.change());
        assert_eq!(viewer.last_said(), reason);
    }
    assert!(entries(viewer).is_empty());
}

/// Clockwise on screen is clockwise on every page, and a picture's angle is
/// the one the reader sees it at.
#[gtk::test]
fn gtk_ui_angles_are_the_readers_on_a_turned_page() {
    for (rotation, reads) in [
        (PageRotation::None, "0"),
        (PageRotation::Clockwise90, "90"),
        (PageRotation::Clockwise180, "180"),
        (PageRotation::Clockwise270, "-90"),
    ] {
        let fixture = Fixture::opened_page(MIXED, rotation);
        let viewer = fixture.viewer();
        viewer.state.borrow_mut().preview_refresh_in_flight = true;
        click(&fixture, PICTURE);
        assert_eq!(field(viewer), reads, "{rotation:?}");
        transform(viewer, Quarter::Right.change());
        assert_eq!(matrices(viewer), [Affine::rotation(-90.0, PICTURE)]);
        type_angle(viewer, "45");
        assert_eq!(field(viewer), "45", "{rotation:?}");
        let turn = held_turn(viewer).clockwise(rotation.degrees());
        assert!((turn - 45.0).abs() < 1e-9);
    }
}

#[gtk::test]
fn gtk_ui_the_menu_turns_a_quarter_either_way() {
    let _language = speak(Language::English);
    let fixture = Fixture::opened_page(MIXED, PageRotation::None);
    let viewer = fixture.viewer();
    let said = viewer.said_log();
    click(&fixture, TRIANGLE);
    for (name, by) in [("Rotate 90° left", 90.0), ("Rotate 90° right", -90.0)] {
        let at = entries(viewer).len();
        let menu = menu_at(&fixture, (130.0, 320.0));
        menu.choose(name);
        drop(menu);
        assert!(wait_until(|| entries(viewer).len() == at + 1));
        assert_eq!(matrices(viewer)[at], Affine::rotation(by, (130.0, 320.0)));
    }
    assert!(wait_until(|| said.borrow().contains(&tr("rotate-done"))));
    let bbox = selected_box(viewer);
    assert_eq!((bbox.x, bbox.width, bbox.height), (100.0, 60.0, 40.0));
}

/// What is not an angle puts the field back, in the reader's language and
/// with the decimal sign they write.
#[gtk::test]
fn gtk_ui_the_field_reads_commas_and_puts_back_what_is_no_angle() {
    let _language = speak(Language::Spanish);
    let fixture = page_of(MIXED);
    let viewer = fixture.viewer();
    click(&fixture, PICTURE);
    type_angle(viewer, "12,5");
    assert_eq!(field(viewer), "12,5");
    for bad in ["abc", "", "inf", "1.2,3"] {
        viewer.info("-");
        type_angle(viewer, bad);
        assert_eq!(viewer.last_said(), tr("rotate-invalid"), "{bad}");
        assert_eq!((entries(viewer).len(), field(viewer).as_str()), (1, "12,5"));
    }
    // Half typed when the selection goes to something else: dropped.
    viewer.edit_panel.inspector.angle.entry.set_text("77");
    click(&fixture, BLUE_SQUARE);
    angle::commit(viewer);
    assert_eq!((entries(viewer).len(), field(viewer).as_str()), (1, "0"));
}

/// Text is refused with the reason at the field and in the menu.
#[gtk::test]
fn gtk_ui_text_is_not_rotated_and_says_so() {
    for (language, reason) in [
        (
            Language::English,
            "Text cannot be rotated. Select only images and shapes.",
        ),
        (
            Language::Spanish,
            "El texto no se puede girar. Selecciona solo imágenes y formas.",
        ),
    ] {
        let _language = speak(language);
        let fixture = page_of(MIXED);
        let viewer = fixture.viewer();
        for (points, at) in [(&[ALPHA][..], ALPHA), (&[ALPHA, TRIANGLE], TRIANGLE)] {
            gather(&fixture, points);
            update_content_edit_controls(viewer);
            let entry = &viewer.edit_panel.inspector.angle.entry;
            assert!(!entry.is_sensitive());
            let tooltip = entry.tooltip_text().unwrap_or_default();
            assert!(tooltip.ends_with(reason), "{tooltip}");
            let menu = menu_at(&fixture, at);
            for quarter in Quarter::ALL {
                assert_eq!(
                    menu.reason(&tr(quarter.name_key())).as_deref(),
                    Some(reason)
                );
                viewer.info("-");
                transform(viewer, quarter.change());
                assert_eq!(viewer.last_said(), reason);
            }
        }
        assert!(entries(viewer).is_empty());
    }
}

/// The same picture leaning by 3-4-5 in the file: 100 by 50, its box 110 by
/// 100 with its lower left corner at (300, 100).
const LEANING: &[u8] = b"q 80 60 -30 40 330 100 cm BI /W 1 /H 1 /CS /G /BPC 8 ID \x80 EI Q\n\
q 100 0 0 50 100 400 cm BI /W 1 /H 1 /CS /G /BPC 8 ID \x20 EI Q\n\
0 0 1 rg 100 600 220 30 re f";
const LEANING_AT: (f64, f64) = (355.0, 150.0);
const UPRIGHT_AT: (f64, f64) = (150.0, 425.0);

/// A picture at an odd angle keeps its shape whatever its box is made, and
/// one that came so in the file as well: the lock is on and says why. An
/// upright one is resized as ever.
#[gtk::test]
fn gtk_ui_a_leaning_picture_is_only_resized_in_proportion() {
    let fixture = page_of(LEANING);
    let viewer = fixture.viewer();
    let inspector = &viewer.edit_panel.inspector;
    let proportion = |viewer: &Viewer| {
        let bbox = selected_box(viewer);
        bbox.width / bbox.height
    };
    click(&fixture, LEANING_AT);
    assert_eq!(field(viewer), "-36.87");
    let before = held_turn(viewer).clockwise(0.0);
    assert!(inspector.lock.is_active() && !inspector.lock.is_sensitive());
    let why = inspector.lock.tooltip_text().unwrap_or_default();
    assert!(why.contains(&tr("edit-inspector-lock-oblique")), "{why}");

    let same = |viewer: &Viewer| {
        assert!((proportion(viewer) - 1.1).abs() < 1e-6);
        assert!((held_turn(viewer).clockwise(0.0) - before).abs() < 1e-4);
    };
    // The upper right corner, pulled mostly sideways.
    drag(&fixture, (410.0, 200.0), (465.0, 210.0));
    assert_eq!(entries(viewer).len(), 1);
    same(viewer);
    let grown = selected_box(viewer);
    assert!((grown.width - 165.0).abs() < 1.0, "{grown:?}");
    assert!((grown.x - 300.0).abs() < 1e-6 && (grown.y - 100.0).abs() < 1e-6);
    // Pushed past the corner that stays: small, and not flat.
    drag(&fixture, (465.0, 250.0), (301.0, 101.0));
    same(viewer);
    undo(viewer);

    update_content_edit_controls(viewer);
    let width = inspector.field(Field::Width);
    width.set_text("40");
    width.emit_activate();
    settle(viewer);
    same(viewer);
    let turned = saved(viewer).images[0].bbox;
    assert!((turned.width / turned.height - 1.1).abs() < 1e-6);

    click(&fixture, UPRIGHT_AT);
    update_content_edit_controls(viewer);
    assert!(inspector.lock.is_sensitive());
    drag(&fixture, (200.0, 450.0), (260.0, 450.0));
    assert!((selected_box(viewer).height - 50.0).abs() < 1.0);
    assert!((selected_box(viewer).width - 160.0).abs() < 1.0);
    // Turned a quarter it still has sides along the page's.
    transform(viewer, Quarter::Left.change());
    settle(viewer);
    update_content_edit_controls(viewer);
    assert!(inspector.lock.is_sensitive());
}

/// Matching one side of a leaning picture takes the other along; an upright
/// one keeps it.
#[gtk::test]
fn gtk_ui_matching_sizes_keeps_a_leaning_picture_in_proportion() {
    let fixture = page_of(LEANING);
    let viewer = fixture.viewer();
    gather(&fixture, &[LEANING_AT, UPRIGHT_AT, (200.0, 615.0)]);
    matching::match_side(viewer, matching::Side::Width);
    settle(viewer);
    let sizes: Vec<_> = saved(viewer)
        .images
        .iter()
        .map(|image| (image.bbox.width.round(), image.bbox.height.round()))
        .collect();
    assert_eq!(sizes, [(220.0, 200.0), (220.0, 50.0)]);
    let leaning = saved(viewer).images[0].bbox;
    // The corner the reader sees at the top left stays.
    assert!((leaning.x - 300.0).abs() < 1e-6);
    assert!((leaning.y + leaning.height - 200.0).abs() < 1e-6);
    assert_eq!(entries(viewer).len(), 1);
}

/// The lock is on for a leaning picture because it has to be. That is not
/// the reader's choice: an upright one gets back what they chose.
#[gtk::test]
fn gtk_ui_a_leaning_picture_leaves_the_readers_choice_of_proportions() {
    let fixture = page_of(LEANING);
    let viewer = fixture.viewer();
    let lock = &viewer.edit_panel.inspector.lock;
    for chosen in [false, true] {
        click(&fixture, UPRIGHT_AT);
        update_content_edit_controls(viewer);
        lock.set_active(chosen);
        click(&fixture, LEANING_AT);
        update_content_edit_controls(viewer);
        update_content_edit_controls(viewer);
        assert!(lock.is_active());
        click(&fixture, UPRIGHT_AT);
        update_content_edit_controls(viewer);
        assert_eq!(lock.is_active(), chosen);
    }
}

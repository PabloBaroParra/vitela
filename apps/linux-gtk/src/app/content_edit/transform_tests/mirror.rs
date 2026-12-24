//! Mirroring through the window: the inspector's buttons and the selection's
//! menu, over a real page opened from bytes.

use gtk::prelude::*;
use lopdf::dictionary;
use pdf_document::{Affine, PageContent, PageId, Rect};

use super::*;
use crate::app::content_edit::groups::act::Act;
use crate::app::content_edit::inspector::frame::Field;
use crate::app::content_edit::test_support::Fixture;
use crate::app::content_edit::tracked::testing::*;
use crate::app::context_menu::{take_opened, Opened};
use crate::app::i18n::{speak, tr, Language};
use crate::app::state::ContentEditAccess;
use crate::app::test_support::wait_until;

/// A line of text, a picture 100 wide at (300, 100), and three shapes of
/// one paint: a triangle and two squares of one size.
pub(super) const MIXED: &[u8] = b"BT /F1 24 Tf 100 700 Td (Alpha) Tj ET\n\
q 100 0 0 50 300 100 cm BI /W 1 /H 1 /CS /G /BPC 8 ID \x80 EI Q\n\
1 0 0 rg 100 300 m 160 300 l 100 340 l f\n\
0 0 1 rg 100 500 30 30 re f\n0 1 0 rg 200 500 30 30 re f";
pub(super) const PICTURE: (f64, f64) = (350.0, 125.0);
pub(super) const TRIANGLE: (f64, f64) = (120.0, 315.0);
pub(super) const BLUE_SQUARE: (f64, f64) = (115.0, 515.0);
pub(super) const GREEN_SQUARE: (f64, f64) = (215.0, 515.0);

pub(super) fn press_button(viewer: &Viewer, direction: Direction) {
    update_content_edit_controls(viewer);
    let button = viewer.edit_panel.inspector.mirror.button(direction);
    assert!(button.is_sensitive(), "{:?}", button.tooltip_text());
    button.emit_clicked();
    settle(viewer);
}

pub(super) fn gather(fixture: &Fixture, points: &[(f64, f64)]) {
    deselect(fixture);
    for point in points {
        shift_click(fixture, *point);
    }
}

/// What the page's items are painted by in the file a save writes now.
pub(super) fn saved(viewer: &Viewer) -> PageContent {
    let bytes = with_session(viewer, |session| {
        let backing = session.save_backing.as_ref().expect("a backing");
        pdf_save::save_document(pdf_save::SaveInput {
            document: session.document_model.as_ref().expect("a model"),
            base: &backing.base,
            original_bytes: Some(&backing.original_bytes),
            intent: pdf_save::SaveIntent::Default,
            signatures: pdf_save::SignatureAcknowledgement::Unacknowledged,
            imported_sources: pdf_save::ImportedSources::none(),
        })
        .expect("the document saves")
    });
    let saved = lopdf::Document::load_mem(&bytes).expect("the save reopens");
    pdf_edit::read_page_content(&saved, PageId(0)).expect("the saved page parses")
}

pub(super) fn matrices(viewer: &Viewer) -> Vec<Affine> {
    let by = |command| match command {
        Command::TransformContent { by, .. } => by,
        other => panic!("not a mirror: {other:?}"),
    };
    entries(viewer).into_iter().map(by).collect()
}

pub(super) fn selected_box(viewer: &Viewer) -> Rect {
    with_session(viewer, |session| {
        super::super::inspector::selected(session)
            .expect("a selection")
            .rect
    })
}

pub(super) fn menu_at(fixture: &Fixture, at: (f64, f64)) -> Opened {
    let viewer = fixture.viewer();
    take_opened();
    let layer = with_session(viewer, |session| session.pages[0].highlights.clone());
    let (x, y) = fixture.on_screen(at);
    let layer = layer.upcast_ref();
    assert!(crate::app::page_menu::open_at(viewer, layer, 0, x, y));
    take_opened().expect("a menu opens")
}

/// A single shape: mirrored where it stands, twice, each its own undo step,
/// and still selected after a real refresh of the page.
#[gtk::test]
fn gtk_ui_a_shape_is_mirrored_in_place_and_back() {
    let fixture = Fixture::opened_page(MIXED, PageRotation::None);
    let viewer = fixture.viewer();
    let said = viewer.said_log();
    click(&fixture, TRIANGLE);
    let before = selected_box(viewer);

    press_button(viewer, Direction::Horizontal);
    assert!(wait_until(|| said
        .borrow()
        .contains(&tr("mirror-done-horizontal"))));
    assert_eq!(selected_box(viewer), before);
    assert_eq!(matrices(viewer), [Affine::mirror_x(130.0)]);

    press_button(viewer, Direction::Horizontal);
    press_button(viewer, Direction::Vertical);
    assert_eq!(
        matrices(viewer),
        [
            Affine::mirror_x(130.0),
            Affine::mirror_x(130.0),
            Affine::mirror_y(320.0)
        ]
    );
    for left in [2, 1, 0] {
        undo(viewer);
        assert_eq!(entries(viewer).len(), left);
        assert_eq!(selected_box(viewer), before);
    }
    redo(viewer);
    assert_eq!(matrices(viewer), [Affine::mirror_x(130.0)]);
}

/// A mirrored picture is dragged from where it is, its fields follow, and it
/// saves where it is shown.
#[gtk::test]
fn gtk_ui_a_mirrored_picture_moves_and_its_fields_follow() {
    let fixture = page_of(MIXED);
    let viewer = fixture.viewer();
    click(&fixture, PICTURE);
    press_button(viewer, Direction::Vertical);
    drag(&fixture, PICTURE, (PICTURE.0 + 20.0, PICTURE.1 + 30.0));
    press_button(viewer, Direction::Horizontal);
    assert_eq!(entries(viewer).len(), 3);
    let shown = selected_box(viewer);
    assert!((shown.x - 320.0).abs() < 1e-6 && (shown.y - 130.0).abs() < 1e-6);
    let stored = saved(viewer).images[0].bbox;
    assert!((stored.x - 320.0).abs() < 1e-6 && (stored.y - 130.0).abs() < 1e-6);

    let x = || {
        viewer
            .edit_panel
            .inspector
            .field(Field::X)
            .text()
            .to_string()
    };
    update_content_edit_controls(viewer);
    let moved = x();
    undo(viewer);
    undo(viewer);
    update_content_edit_controls(viewer);
    assert_ne!(x(), moved);
    assert_eq!(selected_box(viewer).x, 300.0);
}

/// Several items turn about the middle of them all, in one step, and the
/// selection goes with them: equal squares change places, and each is still
/// the item it was.
#[gtk::test]
fn gtk_ui_several_items_are_mirrored_about_their_common_middle() {
    let fixture = page_of(MIXED);
    let viewer = fixture.viewer();
    gather(&fixture, &[BLUE_SQUARE, GREEN_SQUARE, TRIANGLE]);
    let ids =
        |viewer: &Viewer| -> Vec<u64> { held(viewer).paths.iter().map(|path| path.id.0).collect() };
    let before = ids(viewer);

    press_button(viewer, Direction::Horizontal);

    // From 100 to 230 across: the middle is 165.
    assert_eq!(matrices(viewer), [Affine::mirror_x(165.0)]);
    assert_eq!(picked(viewer), ["100,500", "170,300", "200,500"]);
    let mut after = ids(viewer);
    let mut sorted = before.clone();
    after.sort_unstable();
    sorted.sort_unstable();
    assert_eq!(after, sorted);
    let xs: Vec<f64> = saved(viewer).paths.iter().map(|path| path.bbox.x).collect();
    assert_eq!(xs, [170.0, 200.0, 100.0], "in the order they are painted");

    // Pressed again, all of them go back.
    press_button(viewer, Direction::Horizontal);
    assert_eq!(picked(viewer), ["100,300", "100,500", "200,500"]);
    undo(viewer);
    undo(viewer);
    assert!(entries(viewer).is_empty());
}

/// "Horizontally" is the reader's: on a page turned a quarter it is the
/// file's other axis.
#[gtk::test]
fn gtk_ui_a_turned_page_is_mirrored_as_the_reader_sees_it() {
    let (x, y) = (Affine::mirror_x(130.0), Affine::mirror_y(320.0));
    for (rotation, horizontal, vertical) in [
        (PageRotation::None, x, y),
        (PageRotation::Clockwise90, y, x),
        (PageRotation::Clockwise180, x, y),
        (PageRotation::Clockwise270, y, x),
    ] {
        let fixture = Fixture::opened_page(MIXED, rotation);
        let viewer = fixture.viewer();
        viewer.state.borrow_mut().preview_refresh_in_flight = true;
        click(&fixture, TRIANGLE);
        press_button(viewer, Direction::Horizontal);
        press_button(viewer, Direction::Vertical);
        assert_eq!(matrices(viewer), [horizontal, vertical], "{rotation:?}");
    }
}

/// A group is mirrored whole and is a group after it — also when the edit
/// has to write the queue into a new base first, which a picture replaced
/// before it takes. The items have other ids then, and stay selected.
#[gtk::test]
fn gtk_ui_a_group_stays_a_selected_group_through_a_checkpoint() {
    let fixture = page_of(MIXED);
    let viewer = fixture.viewer();
    group(&fixture, &[PICTURE, TRIANGLE]);
    let grouped = |viewer: &Viewer| {
        let held = held(viewer);
        with_session(viewer, |session| {
            super::super::groups::partition(session, &held).len()
        })
    };
    press_button(viewer, Direction::Horizontal);
    assert_eq!((generation(viewer), grouped(viewer)), (0, 1));
    // From 100 to 400 across.
    assert_eq!(picked(viewer), ["340,300"]);
    assert_eq!(held(viewer).images[0].bbox.x, 100.0);
    press_button(viewer, Direction::Horizontal);

    let item = held(viewer).images[0].clone();
    let after = a_png();
    record(viewer, Command::ReplaceImageSource { item, after });
    deselect(&fixture);
    click(&fixture, TRIANGLE);
    assert_eq!(held(viewer).images.len(), 1, "the group is picked whole");
    let before = generation(viewer);

    press_button(viewer, Direction::Horizontal);

    assert_eq!(generation(viewer), before + 1);
    assert_eq!(picked(viewer), ["340,300"]);
    assert_eq!(held(viewer).images[0].bbox.x, 100.0);
    assert_eq!(grouped(viewer), 1);
    assert_eq!(saved(viewer).images[0].bbox.x, 100.0);
    // What is selected is what the page has: the next edit lands on it.
    press_button(viewer, Direction::Vertical);
    assert_eq!(grouped(viewer), 1);
}

/// Pasted and not saved: mirrored all the same.
#[gtk::test]
fn gtk_ui_a_fresh_copy_is_mirrored() {
    let fixture = page_of(MIXED);
    let viewer = fixture.viewer();
    gather(&fixture, &[PICTURE, TRIANGLE]);
    duplicate(viewer);
    let before = held(viewer);
    press_button(viewer, Direction::Horizontal);
    press_button(viewer, Direction::Horizontal);
    let after = held(viewer);
    assert_eq!((after.images.len(), after.paths.len()), (1, 1));
    assert!((after.images[0].bbox.x - before.images[0].bbox.x).abs() < 1e-6);
    let stored = saved(viewer);
    assert_eq!((stored.images.len(), stored.paths.len()), (2, 4));
}

/// Text, alone or among shapes, is refused with one reason through every
/// door; and so is a document whose content cannot change.
#[gtk::test]
fn gtk_ui_what_cannot_be_mirrored_says_why_through_every_door() {
    let refused = |fixture: &Fixture, at: (f64, f64), reason: &str| {
        let viewer = fixture.viewer();
        update_content_edit_controls(viewer);
        let row = &viewer.edit_panel.inspector.mirror;
        assert!(row.root.get_visible());
        let menu = menu_at(fixture, at);
        for direction in Direction::ALL {
            let button = row.button(direction);
            assert!(!button.is_sensitive());
            let tooltip = button.tooltip_text().unwrap_or_default();
            let name = tr(direction.name_key());
            assert_eq!(tooltip, format!("{name}\n{reason}"));
            assert_eq!(menu.reason(&name).as_deref(), Some(reason));
            viewer.info("-");
            transform(viewer, Change::Mirror(direction));
            assert_eq!(viewer.last_said(), reason);
        }
        assert!(entries(viewer).is_empty());
    };

    let fixture = page_of(MIXED);
    let viewer = fixture.viewer();
    click(&fixture, ALPHA);
    refused(&fixture, ALPHA, &tr("mirror-text"));
    gather(&fixture, &[ALPHA, TRIANGLE]);
    refused(&fixture, TRIANGLE, &tr("mirror-text"));

    click(&fixture, (550.0, 60.0));
    click(&fixture, TRIANGLE);
    with_session(viewer, |session| {
        session.content_edit_access = ContentEditAccess::Forbidden;
    });
    let reason = viewer.content_edit_refusal().expect("a refusal");
    refused(&fixture, TRIANGLE, &reason);
}

/// A form the page draws twice, at (125, 325) and 200 to the right, and a
/// square of its own.
pub(in crate::app::content_edit) fn stamped() -> Fixture {
    let mut base =
        document_of(b"/Stamp Do q 1 0 0 1 200 0 cm /Stamp Do Q 0 0 1 rg 100 500 30 30 re f");
    let form = base.add_object(lopdf::Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), 600.into(), 800.into()],
        },
        b"1 0 0 rg 100 300 50 50 re f".to_vec(),
    ));
    let page = base.get_pages()[&1];
    let page = base.get_dictionary_mut(page).expect("the page");
    page.set(
        "Resources",
        dictionary! { "XObject" => dictionary! { "Stamp" => form } },
    );
    let fixture = Fixture::opened_document(base, PageRotation::None);
    fixture
        .viewer()
        .state
        .borrow_mut()
        .preview_refresh_in_flight = true;
    fixture
}

/// A form drawn twice has one stream for both: greyed before the press, with
/// the reader's own words for it, on its own and among other shapes.
#[gtk::test]
fn gtk_ui_what_the_page_draws_twice_is_greyed_with_the_reason() {
    for (language, reason) in [
        (
            Language::English,
            "The selection includes something the page draws in more than one place, so it \
             cannot be mirrored.",
        ),
        (
            Language::Spanish,
            "La selección incluye algo que la página dibuja en más de un lugar, así que no se \
             puede reflejar.",
        ),
    ] {
        let _language = speak(language);
        let fixture = stamped();
        let viewer = fixture.viewer();
        let stamp = (125.0, 325.0);
        for points in [&[stamp][..], &[BLUE_SQUARE, stamp]] {
            gather(&fixture, points);
            update_content_edit_controls(viewer);
            let menu = menu_at(&fixture, stamp);
            for direction in Direction::ALL {
                let name = tr(direction.name_key());
                assert_eq!(menu.reason(&name).as_deref(), Some(reason));
                let button = viewer.edit_panel.inspector.mirror.button(direction);
                assert!(!button.is_sensitive());
                let tooltip = button.tooltip_text().unwrap_or_default();
                assert_eq!(tooltip, format!("{name}\n{reason}"));
                viewer.info("-");
                transform(viewer, Change::Mirror(direction));
                assert_eq!(viewer.last_said(), reason);
            }
        }
        assert!(entries(viewer).is_empty());
        // The square beside them is its own.
        deselect(&fixture);
        click(&fixture, BLUE_SQUARE);
        press_button(viewer, Direction::Horizontal);
        assert_eq!(entries(viewer).len(), 1);
    }
}

/// Where no checkpoint may be taken, what has to be saved first is not
/// called a text, nor said to be moved or deleted.
#[gtk::test]
fn gtk_ui_a_mirror_that_needs_a_save_says_so_of_what_it_is() {
    let forbid = |viewer: &Viewer| {
        with_session(viewer, crate::app::test_fixtures::forbid_checkpoints);
    };
    for (language, first, replaced) in [
        (
            Language::English,
            "There is already an unsaved edit here. Save the document before changing it again.",
            "The selection includes an image that was replaced and not yet saved — save the \
             document before changing it.",
        ),
        (
            Language::Spanish,
            "Aquí ya hay un cambio sin guardar. Guarda el documento antes de volver a cambiarlo.",
            "La selección incluye una imagen que se reemplazó y aún no se ha guardado: guarda el \
             documento antes de cambiarla.",
        ),
    ] {
        let _language = speak(language);
        // A picture with a name, which the paste writes under another one.
        let fixture = Fixture::opened_image_page();
        let viewer = fixture.viewer();
        viewer.state.borrow_mut().preview_refresh_in_flight = true;
        let bbox = items(viewer, 0).images[0].bbox;
        click(
            &fixture,
            (bbox.x + bbox.width / 2.0, bbox.y + bbox.height / 2.0),
        );
        duplicate(viewer);
        forbid(viewer);
        let queued = entries(viewer).len();
        update_content_edit_controls(viewer);
        transform(viewer, Change::Mirror(Direction::Horizontal));
        let said = viewer.last_said();
        assert!(said.starts_with(first), "{said}");
        assert_eq!(entries(viewer).len(), queued);

        let fixture = page_of(MIXED);
        let viewer = fixture.viewer();
        forbid(viewer);
        gather(&fixture, &[PICTURE, TRIANGLE]);
        let item = held(viewer).images[0].clone();
        let after = a_png();
        record(viewer, Command::ReplaceImageSource { item, after });
        transform(viewer, Change::Mirror(Direction::Horizontal));
        assert_eq!(viewer.last_said(), replaced);
        assert_eq!(entries(viewer).len(), 1);
    }
}

pub(super) fn a_png() -> Vec<u8> {
    let mut png = std::io::Cursor::new(Vec::new());
    ::image::DynamicImage::ImageRgb8(::image::RgbImage::new(2, 3))
        .write_to(&mut png, ::image::ImageFormat::Png)
        .expect("a PNG");
    png.into_inner()
}

#[gtk::test]
fn gtk_ui_with_nothing_selected_there_is_nothing_to_mirror() {
    let fixture = page_of(MIXED);
    let viewer = fixture.viewer();
    update_content_edit_controls(viewer);
    assert!(!viewer.edit_panel.inspector.mirror.root.get_visible());
    transform(viewer, Change::Mirror(Direction::Horizontal));
    assert!(entries(viewer).is_empty());
}

/// The menu's entry does what the button does, to a group picked by the
/// press that opened it.
#[gtk::test]
fn gtk_ui_the_menu_mirrors_what_it_was_opened_on() {
    let fixture = page_of(MIXED);
    let viewer = fixture.viewer();
    group(&fixture, &[BLUE_SQUARE, GREEN_SQUARE]);
    deselect(&fixture);
    let menu = menu_at(&fixture, BLUE_SQUARE);
    menu.choose(&tr("mirror-vertical"));
    drop(menu);
    assert!(wait_until(|| entries(viewer).len() == 1));
    assert_eq!(matrices(viewer), [Affine::mirror_y(515.0)]);
    press(viewer, Act::Ungroup);
}

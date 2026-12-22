//! Cropping through the panel: what is typed is what the reader sees hidden,
//! one undo step each, and an image that cannot be cropped says why.

use gtk::prelude::*;
use lopdf::dictionary;
use pdf_document::{Command, ImageCrop, ImageItem, PageContent, PageId, Rect};
use pdf_edit::SeenSide;
use pdf_render::PageRotation;

use super::*;
use crate::app::content_edit::inspector::frame;
use crate::app::content_edit::offers::queries_of;
use crate::app::content_edit::test_support::Fixture;
use crate::app::content_edit::tracked::testing::*;
use crate::app::content_edit::transform::{transform, Change, Direction};
use crate::app::content_edit::{command, locks};
use crate::app::i18n::{has_message, speak, Language};
use crate::app::state::{ContentEditAccess, DocumentSource, SelectedImage};
use crate::app::test_support::wait_until;
use crate::app::update_content_edit_controls;

/// A picture 200 wide and 100 high at (300, 100) that is an object of the
/// file, one written in the page at (100, 300), a square and a line of text.
const PICTURES: &[u8] = b"BT /F1 24 Tf 100 500 Td (Beta) Tj ET\n\
q 200 0 0 100 300 100 cm /Im1 Do Q\n\
q 100 0 0 50 100 300 cm BI /W 1 /H 1 /CS /G /BPC 8 ID \x80 EI Q\n\
0 0 1 rg 100 600 30 30 re f";
const PICTURE: (f64, f64) = (400.0, 150.0);
const INLINE: (f64, f64) = (150.0, 325.0);
const SQUARE: (f64, f64) = (115.0, 615.0);

fn picture_object() -> lopdf::Stream {
    lopdf::Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Image", "Width" => 2, "Height" => 1,
            "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8,
        },
        vec![0, 128],
    )
}

fn over(content: &[u8], rotation: PageRotation) -> Fixture {
    let mut base = document_of(content);
    let page = base.get_pages()[&1];
    let picture = base.add_object(picture_object());
    base.add_xobject(page, "Im1", picture).expect("a resource");
    let fixture = Fixture::opened_document(base, rotation);
    let viewer = fixture.viewer();
    viewer.state.borrow_mut().preview_refresh_in_flight = true;
    viewer.page_grid.set_unit(MeasureUnit::Pt);
    fixture
}

fn pictures() -> Fixture {
    over(PICTURES, PageRotation::None)
}

fn card(viewer: &Viewer) -> &CropCard {
    &viewer.edit_panel.inspector.crop
}

fn reads(viewer: &Viewer) -> [String; 4] {
    update_content_edit_controls(viewer);
    assert!(card(viewer).root.get_visible());
    SeenSide::ALL.map(|side| card(viewer).entry(side).text().to_string())
}

/// Types `text` and presses Enter; then the focus leaves, which commits once
/// more what the field reads by then.
fn type_into(viewer: &Viewer, side: SeenSide, text: &str) {
    update_content_edit_controls(viewer);
    let entry = card(viewer).entry(side);
    assert!(entry.is_sensitive(), "{:?}", entry.tooltip_text());
    entry.set_text(text);
    entry.emit_activate();
    commit(viewer, side);
    settle(viewer);
}

fn press_reset(viewer: &Viewer) {
    update_content_edit_controls(viewer);
    assert!(card(viewer).reset.is_sensitive());
    card(viewer).reset.emit_clicked();
    settle(viewer);
}

fn selected_image(viewer: &Viewer) -> ImageItem {
    with_session(viewer, |session| {
        let selected = session.selected_image.as_ref().expect("an image");
        selected.item.clone()
    })
}

fn assert_box(viewer: &Viewer, [x, y, width, height]: [f64; 4]) {
    let bbox = selected_image(viewer).bbox;
    let apart = [
        bbox.x - x,
        bbox.y - y,
        bbox.width - width,
        bbox.height - height,
    ];
    assert!(apart.iter().all(|by| by.abs() < 1e-6), "{bbox:?}");
}

fn queued_crops(viewer: &Viewer) -> Vec<ImageCrop> {
    let crop = |entry| match entry {
        Command::CropImage { crop, .. } => Some(crop),
        _ => None,
    };
    entries(viewer).into_iter().filter_map(crop).collect()
}

/// The page in the file a save writes now.
fn saved(viewer: &Viewer) -> PageContent {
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

#[gtk::test]
fn gtk_ui_each_side_hides_what_is_typed_and_undoes_alone() {
    let fixture = pictures();
    let viewer = fixture.viewer();
    click(&fixture, PICTURE);
    assert_eq!(reads(viewer), ["0.0", "0.0", "0.0", "0.0"]);
    assert_eq!(card(viewer).title.text(), "Crop (pt)");
    assert!(!card(viewer).reset.is_sensitive());

    for (at, side, text, shows) in [
        (1, SeenSide::Left, "50", [350.0, 100.0, 150.0, 100.0]),
        (2, SeenSide::Top, "10", [350.0, 100.0, 150.0, 90.0]),
        (3, SeenSide::Right, "20,5", [350.0, 100.0, 129.5, 90.0]),
        (4, SeenSide::Bottom, " 30 ", [350.0, 130.0, 129.5, 60.0]),
    ] {
        type_into(viewer, side, text);
        assert_eq!(entries(viewer).len(), at, "{side:?}");
        assert_box(viewer, shows);
    }
    assert_eq!(reads(viewer), ["50.0", "10.0", "20.5", "30.0"]);
    let written = saved(viewer).images[0].bbox;
    assert!((written.x - 350.0).abs() < 1e-6 && (written.width - 129.5).abs() < 1e-6);
    // Of the whole picture, not of what was left.
    type_into(viewer, SeenSide::Left, "60");
    assert_box(viewer, [360.0, 130.0, 119.5, 60.0]);

    undo(viewer);
    undo(viewer);
    assert_eq!(reads(viewer), ["50.0", "10.0", "20.5", "0.0"]);
    assert_box(viewer, [350.0, 100.0, 129.5, 90.0]);
    redo(viewer);
    assert_eq!(reads(viewer), ["50.0", "10.0", "20.5", "30.0"]);
}

#[gtk::test]
fn gtk_ui_reset_shows_the_whole_picture_in_one_step() {
    let fixture = pictures();
    let viewer = fixture.viewer();
    click(&fixture, PICTURE);
    type_into(viewer, SeenSide::Left, "50");
    type_into(viewer, SeenSide::Bottom, "50");
    press_reset(viewer);
    assert_eq!(entries(viewer).len(), 3);
    assert_box(viewer, [300.0, 100.0, 200.0, 100.0]);
    assert_eq!(reads(viewer), ["0.0", "0.0", "0.0", "0.0"]);
    assert!(!card(viewer).reset.is_sensitive());
    undo(viewer);
    assert_eq!(reads(viewer), ["50.0", "0.0", "0.0", "50.0"]);
}

/// Said when the page shows it, as every edit is.
#[gtk::test]
fn gtk_ui_a_crop_and_a_reset_say_what_was_done() {
    let _language = speak(Language::English);
    let fixture = pictures();
    let viewer = fixture.viewer();
    viewer.state.borrow_mut().preview_refresh_in_flight = false;
    let said = viewer.said_log();
    let is_said = |text: &str| wait_until(|| said.borrow().iter().any(|said| said == text));
    click(&fixture, PICTURE);
    type_into(viewer, SeenSide::Left, "50");
    assert!(is_said("Image cropped."));
    press_reset(viewer);
    assert!(is_said("The whole image is visible again."));
}

/// The window's focus does not fall off the card with the button it was on.
#[gtk::test]
fn gtk_ui_reset_from_the_keyboard_leaves_the_focus_on_the_card() {
    let fixture = pictures();
    let viewer = fixture.viewer();
    click(&fixture, PICTURE);
    type_into(viewer, SeenSide::Left, "50");
    update_content_edit_controls(viewer);
    assert!(card(viewer).reset.grab_focus());
    press_reset(viewer);
    let focused = card(viewer).root.root().and_then(|root| root.focus());
    let first = card(viewer).entry(SeenSide::Left);
    assert!(focused.is_some_and(|focused| focused.is_ancestor(first)));
}

/// Left hides what is seen on the left, by as much as is typed, whichever way
/// the page and the picture on it are turned; and what stays does not move.
#[gtk::test]
fn gtk_ui_a_side_is_the_one_seen_there() {
    let changes = [
        None,
        Some(Change::Mirror(Direction::Horizontal)),
        Some(Change::Mirror(Direction::Vertical)),
        Some(Change::Rotate(90.0)),
        Some(Change::Rotate(180.0)),
    ];
    for rotation in [
        PageRotation::None,
        PageRotation::Clockwise90,
        PageRotation::Clockwise180,
        PageRotation::Clockwise270,
    ] {
        for change in changes {
            let fixture = over(PICTURES, rotation);
            let viewer = fixture.viewer();
            click(&fixture, PICTURE);
            if let Some(change) = change {
                transform(viewer, change);
                settle(viewer);
            }
            let edges = || {
                let bbox = selected_image(viewer).bbox;
                let page = with_session(viewer, |session| session.pages[0].placement());
                let shown = frame::shown(bbox, page);
                [
                    shown.left,
                    shown.top,
                    shown.left + shown.width,
                    shown.top + shown.height,
                ]
            };
            for (at, side) in SeenSide::ALL.into_iter().enumerate() {
                let mut expected = edges();
                expected[at] += if at < 2 { 20.0 } else { -20.0 };
                type_into(viewer, side, "20");
                let now = edges();
                let same = now.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-3);
                let case = format!("{side:?}, {change:?} on {rotation:?}");
                assert!(same, "{case}: {now:?} is not {expected:?}");
                assert_eq!(reads(viewer)[at], "20.0", "{case}");
            }
        }
    }
}

#[gtk::test]
fn gtk_ui_what_hides_too_much_or_is_no_length_puts_the_field_back() {
    let fixture = pictures();
    let viewer = fixture.viewer();
    click(&fixture, PICTURE);
    type_into(viewer, SeenSide::Left, "150");
    for (side, text, reason) in [
        (SeenSide::Right, "50", "crop-too-much"),
        (SeenSide::Right, "49", "crop-too-much"),
        (SeenSide::Left, "300", "crop-too-much"),
        (SeenSide::Top, "-1", "crop-invalid"),
        (SeenSide::Top, "a", "crop-invalid"),
        (SeenSide::Top, "", "crop-invalid"),
    ] {
        viewer.info("-");
        type_into(viewer, side, text);
        assert_eq!(viewer.last_said(), tr(reason), "{text:?}");
        assert_eq!(reads(viewer), ["150.0", "0.0", "0.0", "0.0"], "{text:?}");
        assert_eq!(entries(viewer).len(), 1);
    }
    // As it reads already.
    viewer.info("-");
    for same in ["150", "150,0", "150.04"] {
        type_into(viewer, SeenSide::Left, same);
        assert_eq!(reads(viewer)[0], "150.0");
    }
    assert_eq!(
        (entries(viewer).len(), viewer.last_said().as_str()),
        (1, "-")
    );
}

/// Greyed, with the reason in sight and on every control, and refused again
/// by what does the work.
fn assert_refused(viewer: &Viewer, reason: &str) {
    update_content_edit_controls(viewer);
    let card = card(viewer);
    assert!(card.root.get_visible());
    let controls = (SeenSide::ALL.iter()).map(|side| card.entry(*side).upcast_ref());
    for control in controls.chain([card.reset.upcast_ref::<gtk::Widget>()]) {
        assert!(!control.is_sensitive());
        let tooltip = control.tooltip_text().unwrap_or_default();
        assert!(tooltip.ends_with(reason), "{tooltip}");
    }
    let before = entries(viewer).len();
    viewer.info("-");
    let half = ImageCrop {
        left: 0.5,
        ..ImageCrop::NONE
    };
    crop::crop(viewer, half);
    assert_eq!(viewer.last_said(), reason);
    assert_eq!(entries(viewer).len(), before);
}

#[gtk::test]
fn gtk_ui_an_image_written_in_the_page_is_refused_until_it_is_replaced() {
    let fixture = pictures();
    let viewer = fixture.viewer();
    click(&fixture, INLINE);
    assert_refused(viewer, &tr("crop-inline"));
    assert_eq!(card(viewer).note.text(), tr("crop-inline"));

    // Replaced, it is an object of the file once that is written.
    let item = selected_image(viewer);
    let mut png = std::io::Cursor::new(Vec::new());
    ::image::DynamicImage::ImageRgb8(::image::RgbImage::new(2, 3))
        .write_to(&mut png, ::image::ImageFormat::Png)
        .expect("a PNG");
    let after = png.into_inner();
    record(viewer, Command::ReplaceImageSource { item, after });
    let before = generation(viewer);
    type_into(viewer, SeenSide::Left, "50");
    assert_eq!(generation(viewer), before + 1);
    assert_box(viewer, [150.0, 300.0, 50.0, 50.0]);
    assert_eq!(reads(viewer), ["50.0", "0.0", "0.0", "0.0"]);
}

#[gtk::test]
fn gtk_ui_an_image_inside_a_form_is_refused() {
    let mut base = document_of(b"/Stamp Do");
    let picture = base.add_object(picture_object());
    let form = base.add_object(lopdf::Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), 600.into(), 800.into()],
            "Resources" => dictionary! { "XObject" => dictionary! { "Im1" => picture } },
        },
        b"q 200 0 0 100 300 100 cm /Im1 Do Q".to_vec(),
    ));
    let page = base.get_pages()[&1];
    base.add_xobject(page, "Stamp", form).expect("a resource");
    let fixture = Fixture::opened_document(base, PageRotation::None);
    click(&fixture, PICTURE);
    assert_refused(fixture.viewer(), &tr("crop-in-form"));
}

#[gtk::test]
fn gtk_ui_a_locked_image_and_a_document_not_to_be_edited_are_refused() {
    let fixture = pictures();
    let viewer = fixture.viewer();
    click(&fixture, PICTURE);
    locks::act::toggle(viewer);
    let locked = with_session(viewer, |session| locks::selected_refusal(session));
    assert_refused(viewer, &locked.expect("locked"));
    // The lock has a note of its own, and this one is as true as before.
    assert_eq!(card(viewer).note.text(), tr("crop-note"));
    let (item, crop) = (selected_image(viewer), ImageCrop::NONE);
    let recorded = with_session(viewer, |session| {
        command::record_crop(session, Command::CropImage { item, crop })
    });
    assert!(recorded.is_err(), "whoever asks");
    locks::act::toggle(viewer);
    type_into(viewer, SeenSide::Left, "50");

    with_session(viewer, |session| {
        session.content_edit_access = ContentEditAccess::Forbidden;
    });
    let refusal = viewer.content_edit_refusal().expect("a refusal");
    assert_refused(viewer, &refusal);
}

#[gtk::test]
fn gtk_ui_the_card_is_for_one_image_only() {
    let fixture = pictures();
    let viewer = fixture.viewer();
    let shows = || {
        update_content_edit_controls(viewer);
        card(viewer).root.get_visible()
    };
    assert!(!shows(), "nothing selected");
    click(&fixture, SQUARE);
    assert!(!shows(), "a shape");
    deselect(&fixture);
    shift_click(&fixture, PICTURE);
    shift_click(&fixture, INLINE);
    assert!(!shows(), "two images");
    let half = ImageCrop {
        left: 0.5,
        ..ImageCrop::NONE
    };
    crop::crop(viewer, half);
    assert!(entries(viewer).is_empty());
    deselect(&fixture);
    click(&fixture, PICTURE);
    assert!(shows());
}

/// What was typed for one image is not done to the next.
#[gtk::test]
fn gtk_ui_a_length_typed_for_another_selection_is_dropped() {
    let fixture = pictures();
    let viewer = fixture.viewer();
    click(&fixture, PICTURE);
    assert_eq!(reads(viewer)[0], "0.0");
    card(viewer).entry(SeenSide::Left).set_text("50");
    with_session(viewer, |session| session.selected_image = None);
    commit(viewer, SeenSide::Left);
    assert!(entries(viewer).is_empty());
    assert_eq!(card(viewer).entry(SeenSide::Left).text(), "0.0");
}

/// Typing in one field outlives a refresh, and what it would hide is asked of
/// nothing but what is known.
#[gtk::test]
fn gtk_ui_a_refresh_keeps_what_is_typed_and_reads_no_page() {
    let fixture = pictures();
    let viewer = fixture.viewer();
    click(&fixture, PICTURE);
    assert_eq!(reads(viewer)[0], "0.0");
    let asked = queries_of(|| {
        card(viewer).entry(SeenSide::Top).set_text("1");
        update_content_edit_controls(viewer);
        card(viewer).entry(SeenSide::Top).set_text("12");
        update_content_edit_controls(viewer);
    });
    assert_eq!(asked, 0);
    assert_eq!(card(viewer).entry(SeenSide::Top).text(), "12");
    // One for the refusals and one for the image, as after any edit.
    let asked = queries_of(|| card(viewer).entry(SeenSide::Top).emit_activate());
    assert_eq!(asked, 2);
    assert_eq!(queries_of(|| drop(reads(viewer))), 0);
    assert_eq!(queued_crops(viewer).len(), 1);
}

/// The crop is there after the queue is written, and can still be undone.
#[gtk::test]
fn gtk_ui_a_crop_goes_through_a_checkpoint() {
    let fixture = pictures();
    let viewer = fixture.viewer();
    click(&fixture, PICTURE);
    type_into(viewer, SeenSide::Left, "50");
    force_checkpoint(&fixture);
    deselect(&fixture);
    click(&fixture, PICTURE);
    assert_eq!(reads(viewer), ["50.0", "0.0", "0.0", "0.0"]);
    assert_box(viewer, [350.0, 100.0, 150.0, 100.0]);
    press_reset(viewer);
    assert_box(viewer, [300.0, 100.0, 200.0, 100.0]);
    undo(viewer);
    assert_eq!(reads(viewer)[0], "50.0");
}

/// A copy keeps what it hides, and is cropped on its own.
#[gtk::test]
fn gtk_ui_a_duplicate_is_cropped_on_its_own() {
    let fixture = pictures();
    let viewer = fixture.viewer();
    click(&fixture, PICTURE);
    type_into(viewer, SeenSide::Left, "50");
    let original = selected_image(viewer).bbox;
    duplicate(viewer);
    let copy = selected_image(viewer).bbox;
    assert!((copy.x - original.x).abs() > 1.0, "the copy is selected");
    assert_eq!(reads(viewer), ["50.0", "0.0", "0.0", "0.0"]);
    type_into(viewer, SeenSide::Left, "80");
    assert_box(viewer, [copy.x + 30.0, copy.y, 120.0, 100.0]);
    let boxes = || {
        let images = shown(viewer).images.into_iter();
        let mut boxes: Vec<Rect> = images.map(|image| image.bbox).collect();
        boxes.retain(|bbox| bbox.height > 60.0);
        boxes
    };
    let is_there = |bbox: Rect| boxes().iter().any(|other| near(*other, bbox));
    assert_eq!(boxes().len(), 2);
    assert!(is_there(original), "{:?}", boxes());
    undo(viewer);
    assert!(is_there(original) && is_there(copy), "{:?}", boxes());
}

fn near(a: Rect, b: Rect) -> bool {
    [a.x - b.x, a.y - b.y, a.width - b.width, a.height - b.height]
        .iter()
        .all(|by| by.abs() < 1e-3)
}

/// A length runs along the picture's own edge, whatever the angle of that,
/// and between edges that are not square to each other.
#[gtk::test]
fn gtk_ui_a_length_runs_along_the_edge_of_a_leaning_picture() {
    // Both 200 by 100: one turned 30 degrees, one with its sides aslant.
    for (matrix, middle, expected) in [
        (
            "173.205081 100 -50 86.602540 300 100",
            (361.6, 193.3),
            rect(305.80127, 125.0, 167.403811, 139.951905),
        ),
        (
            "200 0 60 80 300 100",
            (430.0, 140.0),
            rect(350.0, 100.0, 195.0, 60.0),
        ),
    ] {
        let content = format!("q {matrix} cm /Im1 Do Q");
        let fixture = over(content.as_bytes(), PageRotation::None);
        let viewer = fixture.viewer();
        click(&fixture, middle);
        assert_eq!(reads(viewer), ["0.0", "0.0", "0.0", "0.0"], "{matrix}");
        type_into(viewer, SeenSide::Left, "50");
        type_into(viewer, SeenSide::Top, "25");
        assert_eq!(reads(viewer), ["50.0", "25.0", "0.0", "0.0"], "{matrix}");
        let bbox = selected_image(viewer).bbox;
        assert!(near(bbox, expected), "{matrix}: {bbox:?}");
        assert!(near(saved(viewer).images[0].bbox, bbox), "{matrix}");
        let crop = queued_crops(viewer).pop().expect("a crop");
        let hidden = [crop.left - 0.25, crop.top - 0.25, crop.right, crop.bottom];
        assert!(hidden.iter().all(|by| by.abs() < 1e-6), "{crop:?}");
    }
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

/// Two files alike to the last box: what was being typed for one is not done
/// to the other.
#[gtk::test]
fn gtk_ui_a_length_typed_in_one_tab_is_not_done_in_another() {
    let mut document = document_of(PICTURES);
    let page = document.get_pages()[&1];
    let picture = document.add_object(picture_object());
    let added = document.add_xobject(page, "Im1", picture);
    added.expect("a resource");
    let files = open("crop-tabs", &mut document);
    let viewer = &files.built.viewer;
    let path = files.folder.join("second.pdf");
    document.save(&path).expect("the file is written");
    viewer.page_grid.set_unit(MeasureUnit::Pt);
    let pick = || {
        crate::app::content_edit::open_edit_pdf(viewer);
        let item = shown(viewer).images.into_iter();
        let item = item.max_by(|a, b| a.bbox.width.total_cmp(&b.bbox.width));
        with_session(viewer, |session| {
            session.selected_image = item.map(|item| SelectedImage {
                page_index: 0,
                item,
            });
        });
        assert_eq!(reads(viewer)[0], "0.0");
    };
    pick();
    files.open(DocumentSource::File(path));
    pick();
    let first = card(viewer).entry(SeenSide::Left);
    first.set_text("50");
    crate::app::tabs::switch_to(viewer, 0);
    assert_eq!(first.text(), "0.0");
    first.emit_activate();
    assert!(entries(viewer).is_empty());
    crate::app::tabs::switch_to(viewer, 1);
    assert!(entries(viewer).is_empty());
}

/// The field may commit before the panel is refreshed for the document that
/// came to the front.
#[gtk::test]
fn gtk_ui_a_length_committed_before_a_refresh_is_not_done_in_another_document() {
    let fixture = pictures();
    let viewer = fixture.viewer();
    click(&fixture, PICTURE);
    assert_eq!(reads(viewer)[0], "0.0");
    let left = card(viewer).entry(SeenSide::Left);
    left.set_text("50");
    viewer.state.borrow_mut().session_id += 1;
    left.emit_activate();
    assert!(entries(viewer).is_empty());
    assert_eq!(left.text(), "0.0");
}

/// The focus is in a field then, which has an undo of its own: the keys are
/// the window's all the same.
#[gtk::test]
fn gtk_ui_undo_after_a_reset_from_the_keyboard_undoes_the_reset() {
    let fixture = pictures();
    let viewer = fixture.viewer();
    let window = &fixture.built.window;
    click(&fixture, PICTURE);
    type_into(viewer, SeenSide::Left, "50");
    update_content_edit_controls(viewer);
    assert!(card(viewer).reset.grab_focus());
    press_reset(viewer);
    let focused = gtk::prelude::GtkWindowExt::focus(window).expect("a focus");
    assert!(focused.is_ancestor(card(viewer).entry(SeenSide::Left)));

    let application = window.application().expect("an application");
    let keys = application.accels_for_action("win.undo");
    assert!(keys.iter().any(|key| key == "<Control>z"), "{keys:?}");
    let undo = window.lookup_action("undo").expect("the action");
    assert!(undo.is_enabled(), "else the key goes on to the field");
    undo.activate(None);
    settle(viewer);
    assert_eq!(reads(viewer)[0], "50.0");
    assert_eq!(entries(viewer).len(), 1);
}

/// Who hears a field hears that what it hides stays in the file.
#[gtk::test]
fn gtk_ui_every_field_is_described_by_the_note() {
    let fixture = pictures();
    for side in SeenSide::ALL {
        let entry = card(fixture.viewer()).entry(side);
        assert!(
            gtk::test_accessible_has_relation(entry, gtk::AccessibleRelation::DescribedBy),
            "{side:?}"
        );
    }
}

#[gtk::test]
fn gtk_ui_the_card_speaks_the_units_and_the_language() {
    for (language, title, note, name) in [
        (
            Language::English,
            "Crop (mm)",
            "The hidden part stays in the file",
            "Hidden on the left of the image, in mm",
        ),
        (
            Language::Spanish,
            "Recortar (mm)",
            "La parte oculta sigue en el archivo",
            "Parte oculta a la izquierda de la imagen, en mm",
        ),
    ] {
        let _language = speak(language);
        let fixture = pictures();
        let viewer = fixture.viewer();
        click(&fixture, PICTURE);
        type_into(viewer, SeenSide::Left, "72");
        viewer.page_grid.set_unit(MeasureUnit::Mm);
        let decimal = if language == Language::Spanish {
            ','
        } else {
            '.'
        };
        assert_eq!(reads(viewer)[0], format!("25{decimal}4"));
        assert_eq!(card(viewer).title.text(), title);
        assert!(card(viewer).note.text().starts_with(note));
        assert!(card(viewer).note.get_visible());
        let entry = card(viewer).entry(SeenSide::Left);
        assert_eq!(entry.tooltip_text().unwrap_or_default(), name);
        type_into(viewer, SeenSide::Left, "50,8");
        assert_box(viewer, [444.0, 100.0, 56.0, 100.0]);
    }
}

#[gtk::test]
fn gtk_ui_the_card_does_not_widen_the_panel() {
    for language in [Language::English, Language::Spanish] {
        let _language = speak(language);
        let fixture = pictures();
        let viewer = fixture.viewer();
        let panel = &viewer.edit_panel.inspector.root;
        let least = || {
            update_content_edit_controls(viewer);
            panel.measure(gtk::Orientation::Horizontal, -1).0
        };
        click(&fixture, PICTURE);
        let with = least();
        assert!(card(viewer).root.get_visible());
        card(viewer).root.set_visible(false);
        let without = panel.measure(gtk::Orientation::Horizontal, -1).0;
        assert!(with <= without, "{language:?}: {with} > {without}");
    }
}

#[test]
fn every_crop_message_exists_in_both_languages() {
    let own = [TITLE, NOTE, RESET, NOT_CROPPED, INVALID].into_iter();
    let sides = SeenSide::ALL.map(|side| [caption_key(side), name_key(side)]);
    let keys = own
        .chain(sides.into_iter().flatten())
        .chain(crop::message_keys());
    for key in keys {
        for language in [Language::English, Language::Spanish] {
            assert!(has_message(language, key), "{key} in {language:?}");
        }
    }
}

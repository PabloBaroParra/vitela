//! The image entries of the Edit PDF selection's menu (issue #924): Replace
//! image… and Extract image… for a single selected image, ahead of the
//! entries every selection gets.

use std::path::PathBuf;

use gtk::prelude::*;
use pdf_compress::ImageFormat;
use pdf_document::{Command, ImageItem, ImageSource, Rect};
use pdf_render::PageRotation;

use super::selection_menu::{entries, labels, menu_at, shown, with_session};
use crate::app::content_edit::image_extract::{extractable, write_extracted};
use crate::app::content_edit::offers::queries_of;
use crate::app::content_edit::test_support::{self, Fixture};
use crate::app::i18n::{speak, tr, Language};
use crate::app::state::{ContentEditAccess, ContentSelection, SelectedImage, TextAccess, Viewer};
use crate::app::test_support::{status_log, wait_until};

const REPLACE: &str = "edit-menu-replace-image";
const EXTRACT: &str = "edit-menu-extract-image";
const CENTER: &str = "edit-inspector-center";
const MIRROR_H: &str = "mirror-horizontal";
const MIRROR_V: &str = "mirror-vertical";
const ROTATE_L: &str = "rotate-left";
const ROTATE_R: &str = "rotate-right";
const FORWARD: &str = "restack-forward";
const BACKWARD: &str = "restack-backward";
const TO_FRONT: &str = "restack-to-front";
const TO_BACK: &str = "restack-to-back";
const GROUP: &str = "group-group";
const UNGROUP: &str = "group-ungroup";
const LOCK: &str = "lock-lock";
const CUT: &str = "shortcuts-cut";
const COPY: &str = "shortcuts-copy";
const DUPLICATE: &str = "annotate-menu-duplicate";
const REPEAT: &str = "edit-menu-repeat";
const DELETE: &str = "annotate-delete";
const ALIGN: &str = "edit-inspector-align";

/// `build_image_page_document`'s image: 80x40 at (100, 600).
const IMAGE_MIDDLE: (f64, f64) = (140.0, 620.0);
/// Beside it, on nothing.
const BESIDE: (f64, f64) = (400.0, 200.0);

fn select(viewer: &Viewer, item: ImageItem) {
    with_session(viewer, |session| {
        session.selected_image = Some(SelectedImage {
            page_index: 0,
            item,
        });
    });
}

/// The fixture's image, selected.
fn select_the_image(viewer: &Viewer) -> ImageItem {
    let image = shown(viewer).images[0].clone();
    select(viewer, image.clone());
    image
}

/// A folder of this case's own under the system's temporary one.
fn folder(name: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("vitela-image-menu-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("create the test folder");
    folder
}

/// A single selected image gets Replace image… and Extract image… first,
/// both enabled, then what every single item gets — on an upright page and
/// on a turned one, where the press is read where the image is drawn.
#[gtk::test]
fn gtk_ui_a_single_image_gets_replace_and_extract_first() {
    for rotation in [PageRotation::None, PageRotation::Clockwise90] {
        let fixture = Fixture::opened_image_page_at(rotation);
        let viewer = fixture.viewer();
        let image = select_the_image(viewer);

        let menu = menu_at(&fixture, IMAGE_MIDDLE);
        assert_eq!(
            menu.labels(),
            labels(&[
                REPLACE, EXTRACT, CENTER, MIRROR_H, MIRROR_V, ROTATE_L, ROTATE_R, FORWARD,
                BACKWARD, TO_FRONT, TO_BACK, GROUP, UNGROUP, LOCK, CUT, COPY, DUPLICATE, REPEAT,
                DELETE
            ]),
            "{rotation:?}"
        );
        for label in [REPLACE, EXTRACT] {
            assert!(menu.is_enabled(&tr(label)), "{label} at {rotation:?}");
        }
        drop(menu);
        let selected = viewer
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.selected_image.as_ref().map(|s| s.item.clone()));
        assert_eq!(selected, Some(image), "the selection is kept");

        let menu = menu_at(&fixture, BESIDE);
        assert!(
            menu.labels().contains(&tr("page-menu-organize")),
            "beside the image is the page's menu at {rotation:?}"
        );
    }
}

/// Extract image… writes the image's own samples: the fixture's 4x4
/// checkerboard, not a render of the page, and says where it went.
#[gtk::test]
fn gtk_ui_extract_writes_the_image_s_own_pixels() {
    let fixture = Fixture::opened_image_page_at(PageRotation::Clockwise90);
    let viewer = fixture.viewer();
    select_the_image(viewer);
    let said = status_log(viewer);

    let target = extractable(viewer).expect("the image extracts");
    assert_eq!(target.native, ImageFormat::Png);
    let folder = folder("pixels");
    let path = folder.join("picture.png");
    write_extracted(viewer, &target, &path, ImageFormat::Png);

    let written = image::open(&path).expect("a PNG was written").into_rgb8();
    assert_eq!(written.dimensions(), (4, 4));
    assert_eq!(
        written.into_raw(),
        gen_fixtures::content_edit::target_image_pixels()
    );
    let did =
        crate::app::i18n::tr_args("edit-extract-image-did", &[("file", "picture.png".into())]);
    assert!(said.borrow().contains(&did), "{:?}", said.borrow());
    assert!(entries(viewer).is_empty(), "extracting records nothing");

    let jpeg = folder.join("picture.jpg");
    write_extracted(viewer, &target, &jpeg, ImageFormat::Jpeg);
    let written = std::fs::read(&jpeg).expect("a JPEG was written");
    assert_eq!(
        image::guess_format(&written).ok(),
        Some(image::ImageFormat::Jpeg)
    );
    let _ = std::fs::remove_dir_all(folder);
}

/// What is extracted of a cropped image is all of it, and that is said: the
/// reader sees less. The panel knows of the crop, so no page is read for it.
#[gtk::test]
fn gtk_ui_extracting_a_cropped_image_says_that_all_of_it_was_written() {
    let _language = speak(Language::English);
    let folder = folder("cropped");
    for (is_cropped, said) in [
        (
            true,
            "Whole image extracted to picture.png, including the part hidden by the crop.",
        ),
        (false, "Image extracted to picture.png."),
    ] {
        let mut base = gen_fixtures::content_edit::build_image_page_document();
        if is_cropped {
            let page = base.get_pages()[&1];
            let content = String::from_utf8(base.get_page_content(page)).expect("plain operators");
            let paint = content.find(" Do").expect("the image is painted");
            let start = content[..paint].rfind('/').expect("by its name");
            let (before, after) = (&content[..start], &content[paint + 3..]);
            let name = &content[start..paint];
            let crop = format!("/VCrop BMC q 0.5 0 0.5 1 re W n {name} Do Q EMC");
            base.change_page_content(page, format!("{before}{crop}{after}").into_bytes())
                .expect("the page takes it");
        }
        let fixture = Fixture::opened_document(base, PageRotation::None);
        let viewer = fixture.viewer();
        let width = select_the_image(viewer).bbox.width;
        assert!((width - if is_cropped { 40.0 } else { 80.0 }).abs() < 1e-6);
        crate::app::update_content_edit_controls(viewer);
        let target = extractable(viewer).expect("the image extracts");
        let path = folder.join("picture.png");
        let asked = queries_of(|| write_extracted(viewer, &target, &path, ImageFormat::Png));
        assert_eq!(asked, 0);
        let written = image::open(&path).expect("a PNG was written").into_rgb8();
        assert_eq!(
            written.into_raw(),
            gen_fixtures::content_edit::target_image_pixels()
        );
        assert_eq!(viewer.last_said(), said);
    }
    let _ = std::fs::remove_dir_all(folder);
}

/// An extraction whose selection moved on while the dialog was open
/// refuses and writes nothing.
#[gtk::test]
fn gtk_ui_an_extraction_after_the_selection_changed_writes_nothing() {
    let fixture = Fixture::opened_image_page_at(PageRotation::None);
    let viewer = fixture.viewer();
    select_the_image(viewer);
    let target = extractable(viewer).expect("the image extracts");
    let said = status_log(viewer);
    with_session(viewer, |session| session.selected_image = None);

    let folder = folder("changed");
    let path = folder.join("picture.png");
    write_extracted(viewer, &target, &path, ImageFormat::Png);

    assert!(!path.exists());
    assert!(
        said.borrow()
            .contains(&tr(crate::app::content_edit::panel::NO_IMAGE_SELECTED)),
        "{:?}",
        said.borrow()
    );
    let _ = std::fs::remove_dir_all(folder);
}

/// A document that forbids extracting text and graphics greys Extract with
/// that reason; Replace stays on. One that forbids content edits greys
/// Replace with its reason; Extract stays on.
#[gtk::test]
fn gtk_ui_each_permission_greys_its_own_entry() {
    let fixture = Fixture::opened_image_page_at(PageRotation::None);
    let viewer = fixture.viewer();
    select_the_image(viewer);

    with_session(viewer, |session| {
        session.text_access = TextAccess::Forbidden
    });
    let refusal = viewer.text_extraction_refusal();
    assert!(refusal.is_some());
    let menu = menu_at(&fixture, IMAGE_MIDDLE);
    assert!(!menu.is_enabled(&tr(EXTRACT)));
    assert_eq!(menu.reason(&tr(EXTRACT)), refusal);
    assert_eq!(menu.tooltip(&tr(EXTRACT)), refusal);
    assert!(menu.is_enabled(&tr(REPLACE)));
    drop(menu);

    with_session(viewer, |session| {
        session.text_access = TextAccess::Allowed;
        session.content_edit_access = ContentEditAccess::Forbidden;
    });
    let refusal = viewer.content_edit_refusal();
    assert!(refusal.is_some());
    let menu = menu_at(&fixture, IMAGE_MIDDLE);
    assert!(!menu.is_enabled(&tr(REPLACE)));
    assert_eq!(menu.reason(&tr(REPLACE)), refusal);
    assert!(menu.is_enabled(&tr(EXTRACT)));
}

/// An image with an unsaved edit: the file does not hold what the page
/// shows yet, so Extract is greyed and says to save; Replace follows the
/// card's own rule.
#[gtk::test]
fn gtk_ui_an_image_with_an_unsaved_edit_is_not_extracted() {
    let fixture = Fixture::opened_image_page_at(PageRotation::None);
    let viewer = fixture.viewer();
    let image = select_the_image(viewer);
    let to = Rect {
        x: image.bbox.x + 10.0,
        ..image.bbox
    };
    with_session(viewer, |session| {
        test_support::record(session, Command::MoveImage { item: image, to })
            .expect("the move records");
    });
    select_the_image(viewer);

    let menu = menu_at(&fixture, (IMAGE_MIDDLE.0 + 10.0, IMAGE_MIDDLE.1));
    assert!(!menu.is_enabled(&tr(EXTRACT)));
    assert_eq!(
        menu.reason(&tr(EXTRACT)),
        Some(tr("edit-menu-extract-image-unsaved"))
    );
    let controls = crate::app::content_edit::image_controls(viewer.state.borrow().session.as_ref());
    assert_eq!(menu.is_enabled(&tr(REPLACE)), controls.replace_enabled());
}

/// An inline image has no object of its own to read: Extract is greyed with
/// that reason, while Replace (which never reads the old picture) stays on.
#[gtk::test]
fn gtk_ui_an_inline_image_is_greyed_with_its_reason() {
    let fixture = Fixture::opened_document(
        gen_fixtures::content_edit::build_inline_image_page_document(),
        PageRotation::None,
    );
    let viewer = fixture.viewer();
    let inline = shown(viewer)
        .images
        .into_iter()
        .find(|image| image.source == ImageSource::Inline)
        .expect("an inline image");
    let middle = (
        inline.bbox.x + inline.bbox.width / 2.0,
        inline.bbox.y + inline.bbox.height / 2.0,
    );
    select(viewer, inline);

    let menu = menu_at(&fixture, middle);
    assert!(!menu.is_enabled(&tr(EXTRACT)));
    assert_eq!(
        menu.reason(&tr(EXTRACT)),
        Some(tr("edit-menu-extract-image-inline"))
    );
    assert!(menu.is_enabled(&tr(REPLACE)));
}

/// Delete and Duplicate act on the image as one step each, undone in one.
#[gtk::test]
fn gtk_ui_an_image_is_deleted_and_duplicated_one_step_at_a_time() {
    let fixture = Fixture::opened_image_page_at(PageRotation::Clockwise90);
    let viewer = fixture.viewer();
    viewer.state.borrow_mut().preview_refresh_in_flight = true;
    select_the_image(viewer);

    let menu = menu_at(&fixture, IMAGE_MIDDLE);
    menu.choose(&tr(DELETE));
    drop(menu);
    assert!(wait_until(|| entries(viewer).len() == 1));
    assert!(shown(viewer).images.is_empty());
    crate::app::annotations::update_annotation_controls(viewer);
    viewer.undo_action.activate(None);
    assert!(wait_until(|| shown(viewer).images.len() == 1));

    select_the_image(viewer);
    let menu = menu_at(&fixture, IMAGE_MIDDLE);
    menu.choose(&tr(DUPLICATE));
    drop(menu);
    assert!(wait_until(|| entries(viewer).len() == 1));
    assert!(matches!(entries(viewer)[0], Command::PasteContent { .. }));
    assert_eq!(shown(viewer).images.len(), 2);
}

/// Several selected items, an image among them, get no image entries.
#[gtk::test]
fn gtk_ui_a_multi_selection_with_an_image_gets_no_image_entries() {
    let fixture = Fixture::opened_image_page_at(PageRotation::None);
    let viewer = fixture.viewer();
    let content = shown(viewer);
    with_session(viewer, |session| {
        session.content_selection = Some(ContentSelection {
            page_index: 0,
            members: pdf_edit::Selection {
                images: content.images.clone(),
                ..pdf_edit::Selection::default()
            },
        });
    });

    let menu = menu_at(&fixture, IMAGE_MIDDLE);
    assert_eq!(menu.labels()[0], tr(ALIGN));
    assert!(!menu.labels().contains(&tr(REPLACE)));
    assert!(!menu.labels().contains(&tr(EXTRACT)));
}

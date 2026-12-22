//! The page menu's blank-area entries (issue #920): Paste, Insert text,
//! Insert image and Add note, each acting at the point that was pressed.

use gtk::prelude::*;
use gtk::{gdk, glib};
use pdf_document::{AnnotationKind, Command, Rect};
use pdf_render::PageRotation;

use super::{note_dialog, type_into, Canvas, ADD_NOTE, ON_BARE_PAGE};
use crate::app::content_edit::test_support::{copy, Fixture};
use crate::app::context_menu::{press_menu_key, take_opened, Opened};
use crate::app::dialog::test_support::button_labelled;
use crate::app::i18n::{has_message, tr, Language};
use crate::app::state::{AnnotationAccess, ContentEditAccess, Viewer};
use crate::app::test_support::{pump, wait_until};

const PASTE: &str = "shortcuts-paste";
const INSERT_TEXT: &str = "page-menu-insert-text";
const INSERT_IMAGE: &str = "page-menu-insert-image";
const PASTE_EMPTY: &str = "page-menu-paste-empty";

/// A 4×2 opaque red picture, the clipboard's when a test puts one there.
fn a_picture() -> gdk::Texture {
    let pixels: Vec<u8> = [255u8, 0, 0, 255].repeat(8);
    gdk::MemoryTexture::new(
        4,
        2,
        gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from_owned(pixels),
        16,
    )
    .upcast()
}

/// Leaves only text on the clipboard: nothing a picture can be read from.
fn clipboard_holds_text(viewer: &Viewer) {
    viewer.scroll.clipboard().set_text("not a picture");
    pump();
}

/// The page menu of the fixture's only page, as a right-click at `point`
/// (PDF page space) opens it.
fn menu_at(fixture: &Fixture, point: (f64, f64)) -> Opened {
    let (x, y) = fixture.on_screen(point);
    let layer = fixture
        .viewer()
        .state
        .borrow()
        .session
        .as_ref()
        .expect("a session")
        .pages[0]
        .highlights
        .clone();
    assert!(super::super::open_at(
        fixture.viewer(),
        layer.upcast_ref(),
        0,
        x,
        y
    ));
    take_opened().expect("a menu opens")
}

fn annotations(viewer: &Viewer) -> Vec<pdf_document::Annotation> {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.document_model.as_ref())
        .map(|model| model.annotations.iter().cloned().collect())
        .unwrap_or_default()
}

/// Adds the note the open note dialog asks for, and returns its rect.
fn add_the_note(viewer: &Viewer) -> Rect {
    let dialog = note_dialog();
    type_into(&dialog, "Look here");
    button_labelled(&dialog, &tr("annotate-dialog-add")).emit_clicked();
    pump();
    annotations(viewer)
        .into_iter()
        .find_map(|annotation| match annotation.kind {
            AnnotationKind::TextNote { rect, .. } => Some(rect),
            _ => None,
        })
        .expect("a sticky note was recorded")
}

#[test]
fn blank_area_strings_exist_in_both_locales() {
    for key in [INSERT_TEXT, INSERT_IMAGE, PASTE_EMPTY] {
        assert!(has_message(Language::English, key), "{key}");
        assert!(has_message(Language::Spanish, key), "{key}");
    }
}

/// Paste sits beside Copy with Ctrl+V's hint; the inserts follow in a
/// group of their own.
#[gtk::test]
fn gtk_ui_paste_and_inserts_follow_copy_with_paste_s_hint() {
    let canvas = Canvas::new(900);
    let menu = canvas.right_click(ON_BARE_PAGE);
    let labels = menu.labels();
    assert_eq!(
        labels[..5],
        [
            tr("shortcuts-copy"),
            tr(PASTE),
            tr(INSERT_TEXT),
            tr(INSERT_IMAGE),
            tr(ADD_NOTE)
        ]
    );
    assert_eq!(
        menu.accel(&tr(PASTE)),
        Some(crate::app::shortcuts::PASTE.accel)
    );
    for label in [INSERT_TEXT, INSERT_IMAGE, ADD_NOTE] {
        assert_eq!(menu.accel(&tr(label)), None, "{label} has no key");
    }
}

/// With nothing on the clipboard to paste, Paste is greyed and says why.
#[gtk::test]
fn gtk_ui_paste_is_greyed_while_the_clipboard_holds_no_picture() {
    let canvas = Canvas::new(900);
    clipboard_holds_text(canvas.viewer());
    let menu = canvas.right_click(ON_BARE_PAGE);
    assert!(!menu.is_enabled(&tr(PASTE)));
    assert_eq!(menu.reason(&tr(PASTE)), Some(tr(PASTE_EMPTY)));
    assert_eq!(menu.tooltip(&tr(PASTE)), Some(tr(PASTE_EMPTY)));
}

/// A picture on the clipboard is pasted as a stamp where the page was
/// pressed, not in the middle of the page as Ctrl+V puts it.
#[gtk::test]
fn gtk_ui_paste_puts_the_clipboard_s_picture_where_the_page_was_pressed() {
    let canvas = Canvas::new(900);
    let picture = a_picture();
    canvas.viewer().scroll.clipboard().set_texture(&picture);
    pump();
    let menu = canvas.right_click(ON_BARE_PAGE);
    assert!(menu.is_enabled(&tr(PASTE)));
    assert_eq!(menu.tooltip(&tr(PASTE)), None);
    menu.choose(&tr(PASTE));

    let viewer = canvas.viewer();
    assert!(
        wait_until(|| canvas.annotation_count() == 2),
        "no stamp: {:?}",
        viewer.last_said()
    );
    let stamp = annotations(viewer)
        .into_iter()
        .find_map(|annotation| match annotation.kind {
            AnnotationKind::Stamp { rect, .. } => Some(rect),
            _ => None,
        })
        .expect("a stamp");
    let expected = pdf_annotate::stamp_placement(
        picture.save_to_png_bytes().as_ref(),
        ON_BARE_PAGE,
        pdf_annotate::DEFAULT_STAMP_MAX_SIDE_PT,
    )
    .expect("the picture places");
    assert_eq!(stamp, expected);
}

/// A document that withholds annotation edits greys Paste (a stamp is an
/// annotation) and Add note with its refusal; one that withholds content
/// edits greys the inserts with its own.
#[gtk::test]
fn gtk_ui_the_document_s_refusals_grey_the_entries_with_their_reasons() {
    let canvas = Canvas::new(900);
    canvas.viewer().scroll.clipboard().set_texture(&a_picture());
    pump();
    {
        let mut state = canvas.viewer().state.borrow_mut();
        let session = state.session.as_mut().expect("a session");
        session.annotation_access = AnnotationAccess::Forbidden;
        session.content_edit_access = ContentEditAccess::Forbidden;
    }
    let annotation_refusal = canvas.viewer().annotation_editing_refusal();
    let content_refusal = canvas.viewer().content_edit_refusal();
    assert!(annotation_refusal.is_some() && content_refusal.is_some());

    let menu = canvas.right_click(ON_BARE_PAGE);
    for (label, reason) in [
        (PASTE, &annotation_refusal),
        (ADD_NOTE, &annotation_refusal),
        (INSERT_TEXT, &content_refusal),
        (INSERT_IMAGE, &content_refusal),
    ] {
        assert!(!menu.is_enabled(&tr(label)), "{label}");
        assert_eq!(menu.reason(&tr(label)), reason.clone(), "{label}");
    }
}

/// With text selected, the selection's Add note is the menu's only one.
#[gtk::test]
fn gtk_ui_a_text_selection_keeps_one_add_note() {
    let canvas = Canvas::new(900);
    canvas.select_text();
    let menu = canvas.right_click(ON_BARE_PAGE);
    let labels = menu.labels();
    assert_eq!(
        labels
            .iter()
            .filter(|label| **label == tr(ADD_NOTE))
            .count(),
        1
    );
    assert!(labels.contains(&tr(INSERT_TEXT)));
}

/// Add note opens the Note tool's dialog for a sticky note at the pressed
/// point — on a page shown turned a quarter, so the point is read through
/// the turn — and Add records it there as one undo step.
#[gtk::test]
fn gtk_ui_add_note_places_a_sticky_note_at_the_point_on_a_turned_page() {
    let fixture = Fixture::new(PageRotation::Clockwise90);
    let viewer = fixture.viewer();
    viewer.state.borrow_mut().content_edit_mode = false;
    let point = (200.0, 300.0);

    menu_at(&fixture, point).choose(&tr(ADD_NOTE));
    pump();
    let rect = add_the_note(viewer);

    assert_eq!(
        rect,
        Rect {
            x: point.0,
            y: point.1 - 20.0,
            width: 20.0,
            height: 20.0
        },
        "where a Note tool click there puts it"
    );
    viewer.undo_action.activate(None);
    assert!(annotations(viewer).is_empty(), "one undo step");
}

/// With the page grid snapping, the note snaps as a Note tool click does.
#[gtk::test]
fn gtk_ui_add_note_snaps_to_the_page_grid() {
    let fixture = Fixture::new(PageRotation::None);
    let viewer = fixture.viewer();
    viewer.state.borrow_mut().content_edit_mode = false;
    viewer.page_grid.show.set_active(true);
    viewer.page_grid.snap.set_active(true);
    let step = viewer.page_grid.snap_interval().expect("snapping is on");
    let point = (201.3, 303.7);
    let placement = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .expect("a session")
        .pages[0]
        .placement();
    let snapped = crate::app::page_grid::snap_point(placement, point, step);
    assert_ne!(snapped, point, "the point is off the grid");

    menu_at(&fixture, point).choose(&tr(ADD_NOTE));
    pump();
    let rect = add_the_note(viewer);
    viewer.page_grid.snap.set_active(false);
    viewer.page_grid.show.set_active(false);

    assert!(
        (rect.x - snapped.0).abs() < 1e-6 && (rect.y + rect.height - snapped.1).abs() < 1e-6,
        "{rect:?} is not at {snapped:?}"
    );
}

/// Insert text opens Edit PDF with a blank text box at the pressed point.
#[gtk::test]
fn gtk_ui_insert_text_opens_a_new_text_box_in_edit_pdf() {
    let fixture = Fixture::new(PageRotation::None);
    let viewer = fixture.viewer();
    viewer.state.borrow_mut().content_edit_mode = false;

    menu_at(&fixture, (300.0, 200.0)).choose(&tr(INSERT_TEXT));
    pump();

    assert!(crate::app::content_edit::mode_is_active(viewer));
    assert_eq!(
        viewer.tools_stack.visible_child_name().as_deref(),
        Some(crate::app::tools_panel::EDIT_PAGE)
    );
    let field = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.content_editor.as_ref())
        .map(|editor| editor.field.clone())
        .unwrap_or_else(|| panic!("no box opened: {:?}", viewer.last_said()));
    assert_eq!(field.text(), "", "a new, blank box");
    crate::app::content_edit::editor::commit(viewer);
}

/// Insert image opens Edit PDF and the picture chooser.
#[gtk::test]
fn gtk_ui_insert_image_opens_edit_pdf_and_the_picture_chooser() {
    let fixture = Fixture::new(PageRotation::None);
    let viewer = fixture.viewer();
    viewer.state.borrow_mut().content_edit_mode = false;

    menu_at(&fixture, (300.0, 200.0)).choose(&tr(INSERT_IMAGE));
    let title = tr("edit-insert-image-title");
    let chooser = || {
        gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|window| window.downcast::<gtk::Window>().ok())
            .find(|window| window.title().as_deref() == Some(title.as_str()))
    };
    assert!(wait_until(|| chooser().is_some()), "no picture chooser");
    assert!(crate::app::content_edit::mode_is_active(viewer));

    // Cancelled rather than destroyed: it opens on Recent, with no folder
    // for `wait_for_path_bar` to wait on, and a destroy mid-query raises a
    // critical (see there).
    crate::app::test_support::pump_for(std::time::Duration::from_millis(300));
    #[allow(deprecated)] // GtkFileChooserDialog is a GtkDialog.
    if let Some(dialog) = chooser().and_then(|window| window.downcast::<gtk::Dialog>().ok()) {
        dialog.response(gtk::ResponseType::Cancel);
    }
    assert!(
        wait_until(|| chooser().is_none_or(|window| !window.is_visible())),
        "the chooser closed"
    );
    crate::app::test_support::pump_for(std::time::Duration::from_millis(200));
    let pending = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.document_model.as_ref())
        .map_or(0, |model| model.pending_edits.entries().len());
    assert_eq!(pending, 0, "a cancelled chooser inserts nothing");
}

/// In content-edit mode with content copied, Paste pastes it with its
/// top-left corner at the pressed point, whatever the clipboard holds.
#[gtk::test]
fn gtk_ui_paste_puts_copied_content_where_the_page_was_pressed() {
    let fixture = Fixture::new(PageRotation::None);
    let viewer = fixture.viewer();
    clipboard_holds_text(viewer);
    {
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut().expect("a session");
        let members = pdf_edit::Selection {
            runs: fixture.runs.clone(),
            ..pdf_edit::Selection::default()
        };
        let clip = copy(session, &members).expect("the lines copy");
        state.content_clip = Some(clip.into());
    }
    let point = (300.0, 200.0);

    let menu = menu_at(&fixture, point);
    assert!(menu.is_enabled(&tr(PASTE)), "{:?}", menu.reason(&tr(PASTE)));
    menu.choose(&tr(PASTE));
    pump();

    let to = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.document_model.as_ref())
        .and_then(|model| match model.pending_edits.entries() {
            [Command::PasteContent { to, .. }] => Some(*to),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no paste: {:?}", viewer.last_said()));
    assert!((to.x - point.0).abs() < 1e-6, "{to:?}");
    assert!((to.y + to.height - point.1).abs() < 1e-6, "{to:?}");
}

/// The keyboard's way, with nothing selected: the same entries, acting at
/// the centre of the first page in view.
#[gtk::test]
fn gtk_ui_the_menu_key_offers_the_entries_at_the_page_s_centre() {
    let fixture = Fixture::new(PageRotation::Clockwise90);
    let viewer = fixture.viewer();
    viewer.state.borrow_mut().content_edit_mode = false;

    assert!(press_menu_key(&viewer.scroll));
    let menu = take_opened().expect("the page's menu");
    assert!(menu.labels().contains(&tr(INSERT_TEXT)));
    menu.choose(&tr(ADD_NOTE));
    pump();
    let rect = add_the_note(viewer);

    // Drawn turned a quarter, so the page's own width is the drawn height.
    let (width, height) = {
        let state = viewer.state.borrow();
        let page = &state.session.as_ref().expect("a session").pages[0];
        (f64::from(page.height_pt), f64::from(page.width_pt))
    };
    let corner = (rect.x, rect.y + rect.height);
    assert!(
        (corner.0 - width / 2.0).abs() < 1.0 && (corner.1 - height / 2.0).abs() < 1.0,
        "{corner:?}"
    );
}

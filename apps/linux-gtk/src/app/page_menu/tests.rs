//! The canvas's right-click menus against a real window over one page
//! holding one highlight. No pdfium: nothing here needs a raster.

use gtk::prelude::*;
use gtk::{Overlay, Picture};
use pdf_document::{
    AnnotationId, AnnotationKind, Document, Page, PageId, PageSize, Rect, Rotation,
};
use pdf_render::{place_rect, PageCharacters, TextRect, TextRun};

use crate::app::context_menu::{press_menu_key, right_click, take_opened, Opened};
use crate::app::dialog::test_support::{button_labelled, dialog_titled, is_open};
use crate::app::i18n::{has_message, tr, tr_args, Language};
use crate::app::state::{AnnotationAccess, Selection, Tool, Viewer};
use crate::app::test_fixtures::{a_highlight, model_session, page_slot};
use crate::app::test_support::pump;
use crate::app::ui_tests::built_ui;
use crate::app::BuiltUi;

/// Inside [`a_highlight`]'s rect, in PDF page space.
const ON_THE_HIGHLIGHT: (f64, f64) = (50.0, 10.0);
/// Well away from it.
const ON_BARE_PAGE: (f64, f64) = (300.0, 500.0);

struct Canvas {
    built: BuiltUi,
    layer: gtk::DrawingArea,
}

impl Canvas {
    /// One A4 page, shown in a page overlay `height` px tall, with its real
    /// highlight layer and one highlight on it.
    fn new(height: i32) -> Self {
        let built = built_ui();
        built.window.set_default_size(1000, 720);
        built.viewer.view_stack.set_visible_child_name("editor");
        built.window.present();

        let mut document = Document::with_pages(vec![Page::base(
            PageId(0),
            0,
            PageSize::A4,
            pdf_document::Orientation::Portrait,
            Rotation::None,
        )]);
        document.annotations.insert(a_highlight(1, PageId(0)));
        let mut session = model_session(document);
        let overlay = Overlay::new();
        overlay.set_child(Some(&Picture::new()));
        overlay.set_size_request(900, height);
        built.viewer.pages.append(&overlay);
        let layer = crate::app::selection::build_highlight_layer(&built.viewer, 0);
        overlay.add_overlay(&layer);
        let mut slot = page_slot(overlay);
        slot.highlights = layer.clone();
        session.pages.push(slot);
        session.page_stack.push(height);
        built.viewer.state.borrow_mut().session = Some(session);
        crate::app::annotations::update_annotation_controls(&built.viewer);
        pump();
        take_opened();
        Self { built, layer }
    }

    fn viewer(&self) -> &Viewer {
        &self.built.viewer
    }

    fn select_text(&self) {
        let mut state = self.viewer().state.borrow_mut();
        let session = state.session.as_mut().expect("a session");
        session.pages[0].characters = Some(PageCharacters::from_runs(&[TextRun {
            text: "A".into(),
            font_name: "Test".into(),
            font_size_pt: 10.0,
            character_bounds: vec![TextRect {
                x_pt: 295.0,
                y_pt: 495.0,
                width_pt: 10.0,
                height_pt: 10.0,
            }],
        }]));
        session.selection = Some(Selection {
            page_index: 0,
            anchor: (296.0, 500.0),
            focus: (304.0, 500.0),
        });
    }

    fn finish_text_drag(&self) {
        let drag = self
            .layer
            .observe_controllers()
            .into_iter()
            .find_map(|controller| controller.ok()?.downcast::<gtk::GestureDrag>().ok())
            .expect("selection gesture");
        let (x, y) = self.on_screen((296.0, 500.0));
        drag.emit_by_name::<()>("drag-begin", &[&x, &y]);
        // A synthetic drag has no GTK start_point for the update handler.
        self.viewer()
            .state
            .borrow_mut()
            .session
            .as_mut()
            .expect("session")
            .selection
            .as_mut()
            .expect("drag started")
            .focus = (304.0, 500.0);
        pump();
        assert!(!self.viewer().selection_toolbar.root.is_visible());
        drag.emit_by_name::<()>("drag-end", &[&8.0, &0.0]);
        pump();
    }

    /// Where `point` (PDF page space) is drawn on the layer.
    fn on_screen(&self, point: (f64, f64)) -> (f64, f64) {
        let state = self.viewer().state.borrow();
        let page = &state.session.as_ref().expect("a session").pages[0];
        let placed = place_rect(
            TextRect {
                x_pt: point.0 as f32,
                y_pt: point.1 as f32,
                width_pt: 0.0,
                height_pt: 0.0,
            },
            page.placement(),
        );
        (placed.left, placed.top)
    }

    /// Right-clicks `point` (PDF page space) and returns the menu.
    fn right_click(&self, point: (f64, f64)) -> Opened {
        let (x, y) = self.on_screen(point);
        right_click(&self.layer, x, y);
        take_opened().expect("a menu opens")
    }

    fn selected(&self) -> Option<AnnotationId> {
        self.viewer()
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.selected_annotation)
    }

    fn annotation_count(&self) -> usize {
        self.viewer()
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.document_model.as_ref())
            .map_or(0, |model| model.annotations.iter().count())
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        take_opened();
        // A dialog a test left up (also on panic): the cases share one thread.
        let main: &gtk::Window = self.built.window.upcast_ref();
        for window in gtk::Window::list_toplevels() {
            if let Ok(window) = window.downcast::<gtk::Window>() {
                if window.transient_for().as_ref() == Some(main) {
                    window.destroy();
                }
            }
        }
        let mut state = self.built.viewer.state.borrow_mut();
        state.session = None;
        state.active_tool = None;
        state.content_edit_mode = false;
        drop(state);
        self.built.window.close();
    }
}

/// A right-click on an annotation selects it first, then offers its edits:
/// here a plain highlight, which has no text to edit, no thread to reply
/// to and no lock, each greyed with its reason (issue #918).
#[gtk::test]
fn gtk_ui_a_right_click_on_an_annotation_selects_it_and_offers_its_edits() {
    let canvas = Canvas::new(900);
    assert_eq!(canvas.selected(), None);

    let menu = canvas.right_click(ON_THE_HIGHLIGHT);

    assert_eq!(canvas.selected(), Some(AnnotationId(1)), "selected first");
    assert_eq!(
        menu.labels(),
        [
            tr("annotate-menu-edit"),
            tr("annotate-menu-recolor"),
            tr("comments-reply"),
            tr("annotate-menu-duplicate"),
            tr("comments-lock"),
            tr("restack-forward"),
            tr("restack-backward"),
            tr("restack-to-front"),
            tr("restack-to-back"),
            tr("annotate-delete"),
        ]
    );
    for (label, reason) in [
        ("annotate-menu-edit", "annotate-menu-no-text"),
        ("comments-reply", "annotate-menu-no-thread"),
        ("comments-lock", "annotate-menu-lock-comments-only"),
    ] {
        assert!(!menu.is_enabled(&tr(label)), "{label}");
        assert_eq!(menu.reason(&tr(label)), Some(tr(reason)), "{label}");
        assert_eq!(
            menu.tooltip(&tr(label)),
            Some(tr(reason)),
            "{label}: the reason is the row's tooltip"
        );
    }
    assert!(menu.opens_submenu(&tr("annotate-menu-recolor")));
    assert!(menu.is_enabled(&tr("annotate-menu-duplicate")));
    assert_eq!(
        menu.accel(&tr("annotate-menu-duplicate")),
        Some(crate::app::shortcuts::DUPLICATE.accel)
    );
    assert_eq!(
        menu.accel(&tr("annotate-delete")),
        Some(crate::app::shortcuts::DELETE.accel)
    );
    assert_eq!(menu.tooltip(&tr("annotate-delete")), None, "enabled");
    menu.choose(&tr("annotate-delete"));
    pump();
    assert_eq!(
        canvas.annotation_count(),
        0,
        "Delete ran the toolbar's delete"
    );
}

#[gtk::test]
fn gtk_ui_selected_text_can_be_marked_without_arming_a_tool() {
    let canvas = Canvas::new(900);
    canvas.select_text();
    let menu = canvas.right_click(ON_BARE_PAGE);
    assert!(menu.is_enabled(&tr("shortcuts-copy")));
    for tool in [Tool::Highlight, Tool::Underline, Tool::Strikeout] {
        assert!(menu.is_enabled(&tool.label()));
    }
    menu.choose(&Tool::Underline.label());
    pump();
    assert_eq!(canvas.annotation_count(), 2);
    assert!(canvas.viewer().state.borrow().active_tool.is_none());
    assert!(super::selected_page(canvas.viewer()).is_none());
}

#[gtk::test]
fn gtk_ui_keyboard_menu_respects_annotation_restrictions_independently_of_copy() {
    let canvas = Canvas::new(900);
    canvas.select_text();
    let viewer = canvas.viewer();
    viewer
        .state
        .borrow_mut()
        .session
        .as_mut()
        .expect("a session")
        .annotation_access = AnnotationAccess::Forbidden;
    assert!(press_menu_key(&viewer.scroll));
    let menu = take_opened().expect("selection menu");
    assert!(menu.is_enabled(&tr("shortcuts-copy")));
    assert!(!menu.is_enabled(&Tool::Highlight.label()));
    assert!(!menu.is_enabled(&tr(ADD_NOTE)), "the markup items' gate");
}

#[gtk::test]
fn gtk_ui_reading_toolbar_marks_a_finished_selection_and_rejects_stale_clicks() {
    let canvas = Canvas::new(900);
    canvas.select_text();
    canvas.finish_text_drag();
    let viewer = canvas.viewer();
    let bar = &viewer.selection_toolbar;
    assert!(bar.root.is_visible());
    let highlight = &bar.markup[0].1;
    viewer
        .state
        .borrow_mut()
        .session
        .as_mut()
        .expect("session")
        .selection = None;
    highlight.emit_clicked();
    assert_eq!(canvas.annotation_count(), 1);
    canvas.select_text();
    canvas.finish_text_drag();
    assert!(bar.root.is_visible());
    highlight.emit_clicked();
    assert_eq!(canvas.annotation_count(), 2);
    assert!(!bar.root.is_visible());
    assert!(viewer.state.borrow().active_tool.is_none());
}

#[gtk::test]
fn gtk_ui_reading_toolbar_waits_for_text_and_escape_keeps_it_closed() {
    let canvas = Canvas::new(900);
    canvas.select_text();
    let viewer = canvas.viewer();
    let bar = &viewer.selection_toolbar;
    let characters = {
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut().expect("session");
        session.annotation_access = AnnotationAccess::Forbidden;
        session.pages[0].characters_requested = true;
        session.pages[0].characters.take()
    };
    canvas.finish_text_drag();
    assert!(!bar.root.is_visible());
    viewer
        .state
        .borrow_mut()
        .session
        .as_mut()
        .expect("session")
        .pages[0]
        .characters = characters;
    crate::app::selection::redraw(viewer);
    pump();
    assert!(bar.root.is_visible());
    assert!(bar.copy.is_sensitive());
    assert!(bar.markup.iter().all(|(_, button)| !button.is_sensitive()));
    canvas
        .built
        .window
        .lookup_action("escape")
        .expect("Escape")
        .activate(None);
    crate::app::selection::redraw(viewer);
    pump();
    assert!(!bar.root.is_visible());
    assert_eq!(super::selected_page(viewer), Some(0));
}

/// Anywhere else on the page, the page's own menu: Copy greyed out with no
/// text selected, what can be put at the point (issue #920), the turns and
/// Organize offered.
#[gtk::test]
fn gtk_ui_a_right_click_on_bare_page_opens_the_page_menu() {
    let canvas = Canvas::new(900);

    let menu = canvas.right_click(ON_BARE_PAGE);

    assert_eq!(canvas.selected(), None, "nothing was picked");
    assert_eq!(
        menu.labels(),
        [
            tr("shortcuts-copy"),
            tr("shortcuts-paste"),
            tr("page-menu-insert-text"),
            tr("page-menu-insert-image"),
            tr(ADD_NOTE),
            tr("page-menu-insert-blank"),
            tr("page-menu-duplicate-page"),
            tr("page-menu-extract-page"),
            tr("organize-page-rotate-left"),
            tr("organize-page-rotate-right"),
            tr("page-menu-delete-page"),
            tr("page-menu-export-images"),
            tr("page-menu-organize"),
        ]
    );
    assert!(!menu.is_enabled(&tr("shortcuts-copy")), "no text selected");
    assert_eq!(
        menu.accel(&tr("shortcuts-copy")),
        Some(crate::app::shortcuts::COPY.accel)
    );
    assert!(menu.is_enabled(&tr("organize-page-rotate-right")));
    menu.choose(&tr("organize-page-rotate-right"));
    pump();
    let turned = canvas
        .viewer()
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| Some(session.document_model.as_ref()?.pages[0].rotation));
    assert_eq!(turned, Some(Rotation::Clockwise90), "this page turned");
}

/// An armed tool is not fired by a right-click, stays armed, and the menu
/// still opens; content-edit mode is left on, and owns the page, so the
/// annotation under the pointer is not picked there.
#[gtk::test]
fn gtk_ui_a_right_click_leaves_armed_tools_and_modes_alone() {
    let canvas = Canvas::new(900);
    canvas.viewer().state.borrow_mut().active_tool = Some(Tool::Highlight);

    let menu = canvas.right_click(ON_BARE_PAGE);
    assert!(menu.labels().contains(&tr("page-menu-organize")));
    let state = canvas.viewer().state.borrow();
    assert_eq!(state.active_tool, Some(Tool::Highlight), "still armed");
    assert!(
        state
            .session
            .as_ref()
            .is_some_and(|session| session.placement.is_none()),
        "and nothing was drawn"
    );
    drop(state);
    drop(menu);

    canvas.viewer().state.borrow_mut().active_tool = None;
    canvas.viewer().state.borrow_mut().content_edit_mode = true;
    let menu = canvas.right_click(ON_THE_HIGHLIGHT);
    assert_eq!(canvas.selected(), None, "content-edit mode owns the page");
    assert!(menu.labels().contains(&tr("page-menu-organize")));
    assert!(canvas.viewer().state.borrow().content_edit_mode, "still on");
}

/// The keyboard's way: Menu on the canvas opens the selected annotation's
/// menu, and the page's once nothing is selected.
#[gtk::test]
fn gtk_ui_the_menu_key_on_the_canvas_opens_the_selection_s_menu() {
    let canvas = Canvas::new(900);
    let scroll = canvas.viewer().scroll.clone();

    assert!(press_menu_key(&scroll));
    let menu = take_opened().expect("the page's menu");
    assert!(menu.labels().contains(&tr("page-menu-organize")));
    drop(menu);

    if let Some(session) = canvas.viewer().state.borrow_mut().session.as_mut() {
        session.selected_annotation = Some(AnnotationId(1));
    }
    crate::app::annotations::update_annotation_controls(canvas.viewer());
    assert!(press_menu_key(&scroll));
    let menu = take_opened().expect("the annotation's menu");
    assert!(menu.labels().contains(&tr("annotate-delete")));
}

const ADD_NOTE: &str = "page-menu-add-note";

/// A comment on selected text highlights the text it is about (comments
/// panel spec §3.2): the selected glyph, exactly.
const THE_SELECTED_TEXT: Rect = Rect {
    x: 295.0,
    y: 495.0,
    width: 10.0,
    height: 10.0,
};

fn note_dialog() -> gtk::Window {
    dialog_titled(&tr_args("annotate-note-title", &[("page", 1.into())]))
}

fn type_into(window: &gtk::Window, text: &str) {
    fn find(widget: &gtk::Widget) -> Option<gtk::TextView> {
        if let Some(view) = widget.downcast_ref::<gtk::TextView>() {
            return Some(view.clone());
        }
        let mut child = widget.first_child();
        while let Some(current) = child {
            if let Some(found) = find(&current) {
                return Some(found);
            }
            child = current.next_sibling();
        }
        None
    }
    find(window.upcast_ref())
        .expect("the note dialog has a text field")
        .buffer()
        .set_text(text);
}

#[test]
fn add_note_strings_exist_in_both_locales() {
    assert!(has_message(Language::English, ADD_NOTE));
    assert!(has_message(Language::Spanish, ADD_NOTE));
}

/// Issue #861: "Add note" sits with the markup items, opens the note tool's
/// own dialog empty, and Add records one comment highlighting the selection
/// as one undo step.
#[gtk::test]
fn gtk_ui_add_note_on_selected_text_records_one_comment_highlighting_it() {
    let canvas = Canvas::new(900);
    canvas.select_text();
    let menu = canvas.right_click(ON_BARE_PAGE);
    let labels = menu.labels();
    let markup = labels
        .iter()
        .position(|label| *label == Tool::Strikeout.label());
    assert_eq!(
        labels.iter().position(|label| *label == tr(ADD_NOTE)),
        markup.map(|index| index + 1),
        "right after the markup items"
    );
    assert!(menu.is_enabled(&tr(ADD_NOTE)));
    menu.choose(&tr(ADD_NOTE));
    pump();
    assert_eq!(canvas.annotation_count(), 1, "nothing before Add");

    let dialog = note_dialog();
    let add = button_labelled(&dialog, &tr("annotate-dialog-add"));
    assert!(!add.is_sensitive(), "opened empty");
    type_into(&dialog, "Check this");
    add.emit_clicked();
    pump();

    let viewer = canvas.viewer();
    let note = {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().expect("a session");
        let id = session.selected_annotation.expect("the note is selected");
        let model = session.document_model.as_ref().expect("a model");
        let note = model.annotations.iter().find(|a| a.id == id).cloned();
        note.expect("the new note")
    };
    assert_eq!(note.page, PageId(0));
    match note.kind {
        AnnotationKind::Highlight {
            rect,
            comment: Some(comment),
            ..
        } => {
            assert_eq!(comment.contents, "Check this");
            assert_eq!(rect, THE_SELECTED_TEXT);
        }
        other => panic!("a highlight carrying the comment, not {other:?}"),
    }
    assert_eq!(canvas.annotation_count(), 2);
    viewer.undo_action.activate(None);
    assert_eq!(canvas.annotation_count(), 1, "one undo step");
    assert!(!viewer.undo_action.is_enabled(), "and only one");
}

#[gtk::test]
fn gtk_ui_add_note_canceled_leaves_the_document_alone() {
    let canvas = Canvas::new(900);
    canvas.select_text();
    let menu = canvas.right_click(ON_BARE_PAGE);
    menu.choose(&tr(ADD_NOTE));
    pump();
    let dialog = note_dialog();
    type_into(&dialog, "Never mind");
    button_labelled(&dialog, &tr("annotate-dialog-cancel")).emit_clicked();
    pump();

    assert!(!is_open(&dialog.title().unwrap_or_default()));
    assert_eq!(canvas.annotation_count(), 1);
    assert!(!canvas.viewer().undo_action.is_enabled(), "no undo entry");
}

const EDIT_TEXT: &str = "page-menu-edit-text";

/// Issue #863: a page opened from real bytes with two lines far enough
/// apart to be two text blocks, its content not yet parsed, and the second
/// line selected from its first character the way a reading drag leaves it.
struct TextPage {
    built: BuiltUi,
}

impl TextPage {
    const SELECTED: &'static str = "Bottom line";

    fn new() -> Self {
        use crate::app::test_fixtures::{opened_session, shown_runs};

        let built = built_ui();
        built.viewer.view_stack.set_visible_child_name("editor");
        built.window.present();

        let mut base = gen_fixtures::build_multi_line_page_document(&["Top line"]);
        let page = *base.get_pages().get(&1).expect("the fixture's page");
        base.change_page_content(
            page,
            b"BT /F1 24 Tf 100 700 Td (Top line) Tj ET\nBT /F1 24 Tf 100 400 Td (Bottom line) Tj ET"
                .to_vec(),
        )
        .expect("the page takes the new content");
        let mut session = opened_session(base);
        let run = shown_runs(&session)
            .into_iter()
            .find(|run| run.text == Self::SELECTED)
            .expect("the fixture shows its second line");
        let overlay = Overlay::new();
        overlay.set_child(Some(&Picture::new()));
        built.viewer.pages.append(&overlay);
        let mut slot = page_slot(overlay);
        let count = Self::SELECTED.chars().count();
        let width = run.bbox.width / count as f64;
        slot.characters = Some(PageCharacters::from_runs(&[TextRun {
            text: Self::SELECTED.into(),
            font_name: "Helvetica".into(),
            font_size_pt: 24.0,
            character_bounds: (0..count)
                .map(|index| TextRect {
                    x_pt: (run.bbox.x + width * index as f64) as f32,
                    y_pt: run.bbox.y as f32,
                    width_pt: width as f32,
                    height_pt: run.bbox.height as f32,
                })
                .collect(),
        }]));
        let middle = (run.bbox.y + run.bbox.height / 2.0) as f32;
        session.selection = Some(Selection {
            page_index: 0,
            anchor: ((run.bbox.x + run.bbox.width - 1.0) as f32, middle),
            focus: ((run.bbox.x + 1.0) as f32, middle),
        });
        session.pages.push(slot);
        session.page_stack.push(842);
        built.viewer.state.borrow_mut().session = Some(session);
        pump();
        take_opened();
        Self { built }
    }

    fn viewer(&self) -> &Viewer {
        &self.built.viewer
    }

    fn menu(&self) -> Opened {
        assert!(press_menu_key(&self.viewer().scroll));
        take_opened().expect("the selection's menu")
    }

    fn editor_field(&self) -> Option<crate::app::state::EditorField> {
        self.viewer()
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.content_editor.as_ref())
            .map(|editor| editor.field.clone())
    }

    fn pending_edits(&self) -> usize {
        self.viewer()
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.document_model.as_ref())
            .map_or(0, |model| model.pending_edits.entries().len())
    }
}

impl Drop for TextPage {
    fn drop(&mut self) {
        take_opened();
        let mut state = self.built.viewer.state.borrow_mut();
        state.session = None;
        state.content_edit_mode = false;
        drop(state);
        self.built.viewer.content_edit_button.set_active(false);
        self.built.window.close();
    }
}

#[test]
fn edit_text_strings_exist_in_both_locales() {
    assert!(has_message(Language::English, EDIT_TEXT));
    assert!(has_message(Language::Spanish, EDIT_TEXT));
}

#[gtk::test]
fn gtk_ui_edit_text_is_offered_on_selected_text_with_text_under_it() {
    let page = TextPage::new();
    let menu = page.menu();
    let labels = menu.labels();
    assert_eq!(
        labels.iter().position(|label| *label == tr(EDIT_TEXT)),
        labels
            .iter()
            .position(|label| *label == tr(ADD_NOTE))
            .map(|index| index + 1),
        "right after Add note"
    );
    assert!(menu.is_enabled(&tr(EDIT_TEXT)));
    assert!(
        !crate::app::content_edit::mode_is_active(page.viewer()),
        "opening the menu changes no mode"
    );
}

#[gtk::test]
fn gtk_ui_edit_text_is_disabled_when_content_editing_is_forbidden() {
    let page = TextPage::new();
    page.viewer()
        .state
        .borrow_mut()
        .session
        .as_mut()
        .expect("a session")
        .content_edit_access = crate::app::state::ContentEditAccess::Forbidden;
    let menu = page.menu();
    assert!(!menu.is_enabled(&tr(EDIT_TEXT)));
    assert!(menu.is_enabled(&Tool::Highlight.label()), "its own gate");
}

/// Asking whether the text is locked does not read the page when nothing is,
/// or when it could not be retyped anyway.
#[gtk::test]
fn gtk_ui_the_lock_of_edit_text_does_not_read_the_page_for_nothing() {
    let page = TextPage::new();
    let viewer = page.viewer();
    let read = |viewer: &Viewer| {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().expect("a session");
        session.pages[0].content.is_some()
    };
    assert_eq!(super::selected_text_lock(viewer, 0), None);
    assert!(!read(viewer));
    {
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut().expect("a session");
        let page = session.document_model.as_ref().expect("a model").pages[0].id;
        let some = std::collections::HashSet::from([(
            crate::app::content_edit::tracked::Kind::Path,
            pdf_document::ContentItemId(0),
        )]);
        session.content_tracked.lock(page, &[some]);
    }
    let access = |to| {
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut().expect("a session");
        std::mem::replace(&mut session.content_edit_access, to)
    };
    let allowed = access(crate::app::state::ContentEditAccess::Forbidden);
    assert_eq!(super::selected_text_lock(viewer, 0), None);
    assert!(!read(viewer));

    access(allowed);
    assert_eq!(super::selected_text_lock(viewer, 0), None);
    assert!(
        read(viewer),
        "something is locked, so the text is looked up"
    );
}

/// Locked in Edit PDF, the text is not retyped from reading mode either:
/// both menus grey it with the reason.
#[gtk::test]
fn gtk_ui_edit_text_is_disabled_on_locked_text() {
    use crate::app::content_edit::{locks, tracked};

    let page = TextPage::new();
    let viewer = page.viewer();
    {
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut().expect("a session");
        let runs = crate::app::test_fixtures::shown_runs(session);
        let held = pdf_edit::Selection {
            runs: runs
                .into_iter()
                .filter(|run| run.text == TextPage::SELECTED)
                .collect(),
            ..pdf_edit::Selection::default()
        };
        let on = held.runs[0].page;
        let made = session.content_tracked.lock(on, &[tracked::keys(&held)]);
        assert_eq!(made, 1);
    }
    let menu = page.menu();
    assert!(!menu.is_enabled(&tr(EDIT_TEXT)));
    assert_eq!(menu.reason(&tr(EDIT_TEXT)), Some(tr(locks::LOCKED)));
    drop(menu);

    selection_more::show_toolbar(&page);
    selection_more::open_more(viewer);
    let entry = &viewer.selection_toolbar.edit_text;
    assert!(!entry.is_sensitive());
    assert_eq!(entry.tooltip_text().as_deref(), Some(&*tr(locks::LOCKED)));
}

/// A selection over text the page's content cannot be read from (no
/// backing here) has nothing to retype.
#[gtk::test]
fn gtk_ui_edit_text_is_disabled_without_retypeable_text_there() {
    let canvas = Canvas::new(900);
    canvas.select_text();
    let menu = canvas.right_click(ON_BARE_PAGE);
    assert!(!menu.is_enabled(&tr(EDIT_TEXT)));
}

#[gtk::test]
fn gtk_ui_edit_text_opens_the_retype_box_on_the_selection_start_and_escape_cancels() {
    let page = TextPage::new();
    page.menu().choose(&tr(EDIT_TEXT));
    pump();

    let viewer = page.viewer();
    assert!(crate::app::content_edit::mode_is_active(viewer));
    assert_eq!(
        viewer.tools_stack.visible_child_name().as_deref(),
        Some(crate::app::tools_panel::EDIT_PAGE)
    );
    let field = page
        .editor_field()
        .unwrap_or_else(|| panic!("no box opened: {:?}", viewer.last_said()));
    assert_eq!(field.text(), TextPage::SELECTED);

    let crate::app::state::EditorField::Line(entry) = field else {
        panic!("a one-line block retypes in an entry");
    };
    let escape = entry
        .observe_controllers()
        .into_iter()
        .filter_map(|controller| controller.ok()?.downcast::<gtk::EventControllerKey>().ok())
        .find(|keys| keys.propagation_phase() == gtk::PropagationPhase::Capture)
        .expect("the box's Escape controller");
    {
        use gtk::glib::translate::IntoGlib;
        escape.emit_by_name::<bool>(
            "key-pressed",
            &[
                &gtk::gdk::Key::Escape.into_glib(),
                &0u32,
                &gtk::gdk::ModifierType::empty(),
            ],
        );
    }
    pump();

    assert!(page.editor_field().is_none(), "Escape closed the box");
    assert_eq!(page.pending_edits(), 0, "nothing was recorded");
    assert!(!viewer.undo_action.is_enabled(), "no undo entry");
}
/// Issue #865: the reading toolbar's colour button and the marks it paints.
mod annotation_menu;
mod blank_area;
mod image_menu;
mod page_refusals;
mod page_section;
mod selection_menu;

mod markup_color {
    use super::*;
    use crate::app::annotations::recent_colors::color_hex;
    use crate::app::annotations::{DEFAULT_MARKUP_COLOR, MARKUP_PRESETS};
    use pdf_document::annotation::Opacity;
    use pdf_document::Color;

    /// Every mark but the fixture's highlight, as (kind, colour, opacity).
    fn marks(canvas: &Canvas) -> Vec<(&'static str, Color, Opacity)> {
        let state = canvas.viewer().state.borrow();
        let model = state
            .session
            .as_ref()
            .and_then(|session| session.document_model.as_ref())
            .expect("a model");
        model
            .annotations
            .iter()
            .filter(|annotation| annotation.id != AnnotationId(1))
            .map(|annotation| match annotation.kind {
                AnnotationKind::Highlight { color, opacity, .. } => ("highlight", color, opacity),
                AnnotationKind::Underline { color, opacity, .. } => ("underline", color, opacity),
                AnnotationKind::Strikeout { color, opacity, .. } => ("strikeout", color, opacity),
                _ => panic!("only text markup is added here"),
            })
            .collect()
    }

    fn markup_button(viewer: &Viewer, tool: Tool) -> gtk::Button {
        viewer
            .selection_toolbar
            .markup
            .iter()
            .find(|(candidate, _)| *candidate == tool)
            .map(|(_, button)| button.clone())
            .expect("a markup button")
    }

    /// The swatch buttons in the colour popover, in widget order.
    fn swatches(viewer: &Viewer) -> Vec<gtk::Button> {
        fn walk(widget: &gtk::Widget, found: &mut Vec<gtk::Button>) {
            if let Some(button) = widget.downcast_ref::<gtk::Button>() {
                if button
                    .tooltip_text()
                    .is_some_and(|tip| tip.starts_with('#'))
                {
                    found.push(button.clone());
                    return;
                }
            }
            let mut child = widget.first_child();
            while let Some(next) = child {
                walk(&next, found);
                child = next.next_sibling();
            }
        }
        let popover = viewer.selection_toolbar.color.popover().expect("a popover");
        let mut found = Vec::new();
        walk(popover.upcast_ref(), &mut found);
        found
    }

    fn swatch_names(viewer: &Viewer) -> Vec<String> {
        swatches(viewer)
            .iter()
            .map(|swatch| swatch.tooltip_text().unwrap().to_string())
            .collect()
    }

    /// Opens the colour popover and clicks the `color` swatch in it.
    fn pick(viewer: &Viewer, color: Color) {
        viewer.selection_toolbar.color.popup();
        pump();
        let hex = color_hex(color);
        swatches(viewer)
            .into_iter()
            .find(|swatch| swatch.tooltip_text().as_deref() == Some(hex.as_str()))
            .unwrap_or_else(|| panic!("a {hex} swatch"))
            .emit_clicked();
        pump();
    }

    fn button_says(color: Color) -> String {
        tr_args(
            "selection-markup-color",
            &[("color", color_hex(color).into())],
        )
    }

    #[test]
    fn the_presets_start_with_the_unchanged_default() {
        assert_eq!(MARKUP_PRESETS.len(), 5);
        assert_eq!(MARKUP_PRESETS[0], DEFAULT_MARKUP_COLOR);
        assert_eq!(color_hex(DEFAULT_MARKUP_COLOR), "#FFDC00");
    }

    #[gtk::test]
    fn gtk_ui_reading_toolbar_marks_in_the_default_colour_until_one_is_picked() {
        let canvas = Canvas::new(900);
        let viewer = canvas.viewer();
        let color = &viewer.selection_toolbar.color;
        assert_eq!(viewer.state.borrow().markup_color, DEFAULT_MARKUP_COLOR);
        assert_eq!(
            color.tooltip_text().as_deref(),
            Some(button_says(DEFAULT_MARKUP_COLOR).as_str())
        );
        canvas.select_text();
        canvas.finish_text_drag();
        markup_button(viewer, Tool::Highlight).emit_clicked();
        assert_eq!(
            marks(&canvas),
            [("highlight", DEFAULT_MARKUP_COLOR, Opacity::HALF)]
        );
        assert!(viewer.state.borrow().recent_colors.is_empty());
    }

    #[gtk::test]
    fn gtk_ui_a_picked_markup_colour_keeps_the_toolbar_and_paints_the_next_marks() {
        let canvas = Canvas::new(900);
        let viewer = canvas.viewer();
        let bar = &viewer.selection_toolbar;
        let green = MARKUP_PRESETS[1];
        canvas.select_text();
        canvas.finish_text_drag();
        assert!(bar.root.is_visible());
        assert!(
            !bar.color.gets_focus_on_click(),
            "the canvas keeps its focus"
        );
        bar.color.popup();
        pump();
        let names = swatch_names(viewer);
        for preset in MARKUP_PRESETS {
            assert!(names.contains(&color_hex(preset)), "{names:?}");
        }
        bar.color.popdown();
        pump();

        pick(viewer, green);

        assert!(
            bar.root.is_visible(),
            "the toolbar stays for the markup click"
        );
        assert!(
            super::super::selected_page(viewer).is_some(),
            "the selection too"
        );
        assert_eq!(viewer.state.borrow().markup_color, green);
        assert_eq!(viewer.state.borrow().recent_colors.colors(), [green]);
        assert_eq!(
            bar.color.tooltip_text().as_deref(),
            Some(button_says(green).as_str())
        );
        markup_button(viewer, Tool::Highlight).emit_clicked();
        assert_eq!(marks(&canvas), [("highlight", green, Opacity::HALF)]);
    }

    #[gtk::test]
    fn gtk_ui_a_picked_markup_colour_paints_an_underline_opaque() {
        let canvas = Canvas::new(900);
        let viewer = canvas.viewer();
        let red = MARKUP_PRESETS[4];
        canvas.select_text();
        canvas.finish_text_drag();

        pick(viewer, red);
        markup_button(viewer, Tool::Underline).emit_clicked();

        assert_eq!(marks(&canvas), [("underline", red, Opacity::OPAQUE)]);
    }

    #[gtk::test]
    fn gtk_ui_the_markup_colour_popover_offers_recent_colours() {
        let canvas = Canvas::new(900);
        let viewer = canvas.viewer();
        let orange = Color {
            r: 0xFF,
            g: 0x88,
            b: 0x00,
        };
        viewer.state.borrow_mut().recent_colors.remember(orange);
        canvas.select_text();
        canvas.finish_text_drag();

        pick(viewer, orange);

        assert_eq!(viewer.state.borrow().markup_color, orange);
        assert!(viewer.selection_toolbar.root.is_visible());
    }

    #[gtk::test]
    fn gtk_ui_the_markup_colour_button_follows_the_annotation_refusal() {
        let canvas = Canvas::new(900);
        let viewer = canvas.viewer();
        canvas.select_text();
        canvas.finish_text_drag();
        assert!(viewer.selection_toolbar.color.is_sensitive());

        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .expect("a session")
            .annotation_access = AnnotationAccess::Forbidden;
        crate::app::selection_toolbar::refresh(viewer);

        assert!(viewer.selection_toolbar.root.is_visible());
        assert!(!viewer.selection_toolbar.color.is_sensitive());
    }
}

/// Issue #867: the reading toolbar's Note button opens the page menu's
/// "Add note…" dialog for the selection, then gets out of the way.
mod selection_note {
    use super::*;

    fn note_button(viewer: &Viewer) -> gtk::Button {
        viewer.selection_toolbar.note.clone()
    }

    #[gtk::test]
    fn gtk_ui_the_note_button_sits_after_the_markup_buttons() {
        let canvas = Canvas::new(900);
        let bar = &canvas.viewer().selection_toolbar;
        assert_eq!(
            bar.note.label().as_deref(),
            Some(Tool::TextNote.label().as_str())
        );
        let last_markup = bar.markup.last().expect("markup buttons").1.clone();
        assert_eq!(
            last_markup.next_sibling().as_ref(),
            Some(bar.note.upcast_ref::<gtk::Widget>()),
            "right after the markup buttons"
        );
        assert!(
            !bar.note.gets_focus_on_click(),
            "the canvas keeps its focus"
        );
    }

    #[gtk::test]
    fn gtk_ui_the_note_button_adds_one_comment_highlighting_the_selection() {
        let canvas = Canvas::new(900);
        let viewer = canvas.viewer();
        canvas.select_text();
        canvas.finish_text_drag();
        assert!(viewer.selection_toolbar.root.is_visible());

        note_button(viewer).emit_clicked();
        pump();

        assert!(
            !viewer.selection_toolbar.root.is_visible(),
            "the toolbar is dismissed"
        );
        assert_eq!(canvas.annotation_count(), 1, "nothing before Add");
        let dialog = note_dialog();
        let add = button_labelled(&dialog, &tr("annotate-dialog-add"));
        assert!(!add.is_sensitive(), "opened empty");
        type_into(&dialog, "Check this");
        add.emit_clicked();
        pump();

        let note = {
            let state = viewer.state.borrow();
            let session = state.session.as_ref().expect("a session");
            let id = session.selected_annotation.expect("the note is selected");
            let model = session.document_model.as_ref().expect("a model");
            let note = model.annotations.iter().find(|a| a.id == id).cloned();
            note.expect("the new note")
        };
        assert_eq!(note.page, PageId(0));
        match note.kind {
            AnnotationKind::Highlight {
                rect,
                comment: Some(comment),
                ..
            } => {
                assert_eq!(comment.contents, "Check this");
                assert_eq!(rect, THE_SELECTED_TEXT);
            }
            other => panic!("a highlight carrying the comment, not {other:?}"),
        }
        assert_eq!(canvas.annotation_count(), 2);
        viewer.undo_action.activate(None);
        assert_eq!(canvas.annotation_count(), 1, "one undo step");
        assert!(!viewer.undo_action.is_enabled(), "and only one");
    }

    #[gtk::test]
    fn gtk_ui_the_note_button_follows_the_annotation_refusal() {
        let canvas = Canvas::new(900);
        let viewer = canvas.viewer();
        canvas.select_text();
        canvas.finish_text_drag();
        assert!(note_button(viewer).is_sensitive());

        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .expect("a session")
            .annotation_access = AnnotationAccess::Forbidden;
        crate::app::selection_toolbar::refresh(viewer);

        assert!(viewer.selection_toolbar.root.is_visible());
        assert!(!note_button(viewer).is_sensitive());
        note_button(viewer).emit_clicked();
        pump();
        assert!(!is_open(&note_dialog_title()), "no dialog");
        assert!(!viewer.selection_toolbar.root.is_visible());
    }

    #[gtk::test]
    fn gtk_ui_a_stale_note_click_opens_nothing() {
        let canvas = Canvas::new(900);
        let viewer = canvas.viewer();
        canvas.select_text();
        canvas.finish_text_drag();
        assert!(viewer.selection_toolbar.root.is_visible());
        // The selection moved on since the toolbar appeared.
        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .expect("session")
            .selection
            .as_mut()
            .expect("a selection")
            .focus = (303.0, 500.0);

        note_button(viewer).emit_clicked();
        pump();

        assert!(!is_open(&note_dialog_title()), "no dialog");
        assert!(!viewer.selection_toolbar.root.is_visible());
        assert_eq!(canvas.annotation_count(), 1);
    }

    fn note_dialog_title() -> String {
        tr_args("annotate-note-title", &[("page", 1.into())])
    }
}

/// Issue #869: the reading toolbar's More (⋯) menu — Find in document and
/// Edit text.
mod selection_more {
    use super::*;
    use crate::app::state::TextAccess;
    use crate::app::test_support::wait_until;

    const MORE: &str = "selection-more";
    const FIND: &str = "selection-find-in-document";

    /// Opens the More popover, the way a click on the button does.
    pub(super) fn open_more(viewer: &Viewer) {
        viewer.selection_toolbar.more.popup();
        pump();
    }

    /// Shows the toolbar for `TextPage`'s selection, as a finished drag
    /// over it would.
    pub(super) fn show_toolbar(page: &TextPage) {
        let viewer = page.viewer();
        viewer.selection_toolbar.dragging.set(Some(0));
        crate::app::selection_toolbar::finish(viewer, 0);
        pump();
        assert!(viewer.selection_toolbar.pending.get().is_some());
    }

    fn search_query(viewer: &Viewer) -> Option<String> {
        let state = viewer.state.borrow();
        let search = state.session.as_ref()?.search.as_ref()?;
        Some(search.query.clone())
    }

    #[test]
    fn more_strings_exist_in_both_locales() {
        for key in [MORE, FIND] {
            assert!(has_message(Language::English, key), "{key}");
            assert!(has_message(Language::Spanish, key), "{key}");
        }
    }

    #[gtk::test]
    fn gtk_ui_the_more_button_is_the_toolbar_s_last() {
        let canvas = Canvas::new(900);
        let bar = &canvas.viewer().selection_toolbar;
        assert_eq!(
            bar.color.next_sibling().as_ref(),
            Some(bar.more.upcast_ref::<gtk::Widget>()),
            "right after the colour button"
        );
        assert!(bar.more.next_sibling().is_none(), "and last");
        assert_eq!(bar.more.tooltip_text().as_deref(), Some(tr(MORE).as_str()));
        assert!(
            !bar.more.gets_focus_on_click(),
            "the canvas keeps its focus"
        );
        open_more(canvas.viewer());
        let popover = bar.more.popover().expect("a popover");
        let labels = [&bar.find, &bar.edit_text].map(|button| {
            assert!(
                button.is_ancestor(&popover),
                "the entries live in the popover"
            );
            button.label().map(|label| label.to_string())
        });
        assert_eq!(labels, [Some(tr(FIND)), Some(tr(EDIT_TEXT))]);
        bar.more.popdown();
    }

    #[gtk::test]
    fn gtk_ui_opening_the_more_menu_keeps_the_toolbar_and_selection() {
        let canvas = Canvas::new(900);
        let viewer = canvas.viewer();
        canvas.select_text();
        canvas.finish_text_drag();
        assert!(viewer.selection_toolbar.root.is_visible());

        open_more(viewer);

        let bar = &viewer.selection_toolbar;
        assert!(bar.more.popover().expect("a popover").is_visible());
        assert!(bar.root.is_visible(), "the toolbar stays");
        assert!(bar.pending.get().is_some());
        assert_eq!(super::super::selected_page(viewer), Some(0));
        bar.more.popdown();
        pump();
        assert!(bar.root.is_visible(), "closing the menu keeps it too");
    }

    #[gtk::test]
    fn gtk_ui_find_in_document_searches_for_the_selected_text() {
        let canvas = Canvas::new(900);
        let viewer = canvas.viewer();
        canvas.select_text();
        canvas.finish_text_drag();
        open_more(viewer);
        let bar = &viewer.selection_toolbar;
        assert!(bar.find.is_sensitive());
        let said = viewer.said_log();

        bar.find.emit_clicked();

        assert_eq!(viewer.search_entry.text(), "A");
        assert_eq!(search_query(viewer).as_deref(), Some("A"), "a search ran");
        assert!(
            said.borrow()
                .contains(&tr_args("search-running", &[("query", "A".into())])),
            "{:?}",
            said.borrow()
        );
        assert!(!bar.root.is_visible(), "the toolbar is dismissed");
        assert!(bar.pending.get().is_none());
        assert!(!bar.more.popover().expect("a popover").is_visible());
        let find = viewer
            .search_entry
            .ancestor(gtk::Popover::static_type())
            .expect("the Find entry lives in a popover");
        assert!(wait_until(|| find.is_visible()), "the Find bar is open");
        find.downcast_ref::<gtk::Popover>()
            .expect("a popover")
            .popdown();
        pump();
    }

    #[gtk::test]
    fn gtk_ui_find_in_document_follows_the_extraction_refusal() {
        let canvas = Canvas::new(900);
        let viewer = canvas.viewer();
        canvas.select_text();
        canvas.finish_text_drag();
        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .expect("a session")
            .text_access = TextAccess::Forbidden;

        open_more(viewer);

        let bar = &viewer.selection_toolbar;
        assert!(!bar.find.is_sensitive());
        bar.find.emit_clicked();
        assert!(search_query(viewer).is_none(), "nothing searched");
        assert!(viewer.search_entry.text().is_empty());
        assert!(bar.pending.get().is_none(), "still dismissed");
    }

    #[gtk::test]
    fn gtk_ui_edit_text_from_more_opens_the_retype_box() {
        let page = TextPage::new();
        show_toolbar(&page);
        let viewer = page.viewer();
        open_more(viewer);
        let bar = &viewer.selection_toolbar;
        assert!(bar.edit_text.is_sensitive());

        bar.edit_text.emit_clicked();
        pump();

        assert!(crate::app::content_edit::mode_is_active(viewer));
        let field = page
            .editor_field()
            .unwrap_or_else(|| panic!("no box opened: {:?}", viewer.last_said()));
        assert_eq!(field.text(), TextPage::SELECTED);
        assert!(bar.pending.get().is_none(), "the toolbar is dismissed");
        assert!(!bar.root.is_visible());
    }

    #[gtk::test]
    fn gtk_ui_edit_text_from_more_is_greyed_where_the_context_menu_s_is() {
        let page = TextPage::new();
        page.viewer()
            .state
            .borrow_mut()
            .session
            .as_mut()
            .expect("a session")
            .content_edit_access = crate::app::state::ContentEditAccess::Forbidden;
        show_toolbar(&page);
        let viewer = page.viewer();
        open_more(viewer);
        let bar = &viewer.selection_toolbar;
        assert!(!bar.edit_text.is_sensitive());
        assert!(!page.menu().is_enabled(&tr(EDIT_TEXT)), "the same rule");
        assert!(bar.find.is_sensitive(), "its own gate");
    }

    /// No backing to read the page's content from: nothing to retype.
    #[gtk::test]
    fn gtk_ui_edit_text_from_more_is_greyed_without_retypeable_text() {
        let canvas = Canvas::new(900);
        let viewer = canvas.viewer();
        canvas.select_text();
        canvas.finish_text_drag();

        open_more(viewer);

        let bar = &viewer.selection_toolbar;
        assert!(!bar.edit_text.is_sensitive());
        bar.edit_text.emit_clicked();
        pump();
        assert!(!crate::app::content_edit::mode_is_active(viewer));
        assert!(bar.pending.get().is_none(), "still dismissed");
    }
}

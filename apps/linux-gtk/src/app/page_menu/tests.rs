//! The canvas's right-click menus against a real window over one page
//! holding one highlight. No pdfium: nothing here needs a raster.

use gtk::prelude::*;
use gtk::{Overlay, Picture};
use pdf_document::{AnnotationId, Document, Page, PageId, PageSize, Rotation};
use pdf_render::{place_rect, PageCharacters, TextRect, TextRun};

use crate::app::context_menu::{press_menu_key, right_click, take_opened, Opened};
use crate::app::i18n::tr;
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
        let mut state = self.built.viewer.state.borrow_mut();
        state.session = None;
        state.active_tool = None;
        state.content_edit_mode = false;
        drop(state);
        self.built.window.close();
    }
}

/// A right-click on an annotation selects it first, then offers what the
/// toolbar offers for it: here a highlight, which has no text to edit.
#[gtk::test]
fn gtk_ui_a_right_click_on_an_annotation_selects_it_and_offers_its_edits() {
    let canvas = Canvas::new(900);
    assert_eq!(canvas.selected(), None);

    let menu = canvas.right_click(ON_THE_HIGHLIGHT);

    assert_eq!(canvas.selected(), Some(AnnotationId(1)), "selected first");
    assert_eq!(
        menu.labels(),
        [
            tr("annotate-edit-text"),
            tr("annotate-restyle"),
            tr("annotate-delete"),
        ]
    );
    assert!(
        !menu.is_enabled(&tr("annotate-edit-text")),
        "not a text box"
    );
    assert!(menu.is_enabled(&tr("annotate-restyle")));
    assert_eq!(
        menu.accel(&tr("annotate-delete")),
        Some(crate::app::shortcuts::DELETE.accel)
    );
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
/// text selected, the turns and Organize offered.
#[gtk::test]
fn gtk_ui_a_right_click_on_bare_page_opens_the_page_menu() {
    let canvas = Canvas::new(900);

    let menu = canvas.right_click(ON_BARE_PAGE);

    assert_eq!(canvas.selected(), None, "nothing was picked");
    assert_eq!(
        menu.labels(),
        [
            tr("shortcuts-copy"),
            tr("organize-page-rotate-left"),
            tr("organize-page-rotate-right"),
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

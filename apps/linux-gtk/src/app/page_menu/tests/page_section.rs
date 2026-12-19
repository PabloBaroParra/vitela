//! The page menu's own section (issue #926): Insert blank page ▸, Duplicate
//! page, Extract page…, the turns and Delete page, acting on the page that
//! was pressed.

use pdf_document::{
    AnnotationKind, Command, Document, Orientation, Page, PageId, PageOrigin, PageSize, Rotation,
};

use super::{Canvas, ON_BARE_PAGE};
use crate::app::context_menu::{press_menu_key, take_opened};
use crate::app::i18n::{has_message, tr, tr_args, Language};
use crate::app::test_fixtures::a_highlight;
use crate::app::test_support::{status_log, wait_until};

pub(super) const INSERT_BLANK: &str = "page-menu-insert-blank";
const BEFORE: &str = "page-menu-insert-blank-before";
const AFTER: &str = "page-menu-insert-blank-after";
pub(super) const DUPLICATE: &str = "page-menu-duplicate-page";
pub(super) const EXTRACT: &str = "page-menu-extract-page";
pub(super) const DELETE: &str = "page-menu-delete-page";
pub(super) const ROTATE_LEFT: &str = "organize-page-rotate-left";
pub(super) const ROTATE_RIGHT: &str = "organize-page-rotate-right";

/// The canvas's one page, now the first of `count` A4 base pages the model
/// and the open handle both list in order. Page 0 keeps its highlight.
pub(super) fn with_pages(canvas: &Canvas, count: u32) {
    let mut document = Document::with_pages(
        (0..count)
            .map(|id| {
                Page::base(
                    PageId(id),
                    id,
                    PageSize::A4,
                    Orientation::Portrait,
                    Rotation::None,
                )
            })
            .collect(),
    );
    document.annotations.insert(a_highlight(1, PageId(0)));
    let mut state = canvas.viewer().state.borrow_mut();
    let session = state.session.as_mut().expect("a session");
    session.document_model = Some(document);
    session.backend_pages = (0..count).map(PageId).collect();
}

fn model_pages(canvas: &Canvas) -> Vec<Page> {
    canvas
        .viewer()
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.document_model.as_ref())
        .map(|model| model.pages.clone())
        .unwrap_or_default()
}

fn undo_depth(canvas: &Canvas) -> usize {
    canvas
        .viewer()
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.document_model.as_ref())
        .map_or(0, |model| model.pending_edits.undo_depth())
}

/// Runs `edit` on the session's model, recorded as an edit would be.
fn record(canvas: &Canvas, command: Command) {
    let mut state = canvas.viewer().state.borrow_mut();
    let model = state
        .session
        .as_mut()
        .and_then(|session| session.document_model.as_mut())
        .expect("a model");
    let mut log = std::mem::take(&mut model.pending_edits);
    assert!(log.apply(model, command));
    model.pending_edits = log;
}

#[test]
fn page_section_strings_exist_in_both_locales() {
    for key in [
        INSERT_BLANK,
        BEFORE,
        AFTER,
        DUPLICATE,
        EXTRACT,
        DELETE,
        "page-menu-delete-last-page",
        "page-menu-duplicate-unsaved",
        "page-menu-duplicate-no-source",
        "page-menu-duplicate-refused",
        "page-menu-duplicate-failed",
        "page-menu-insert-blank-failed",
        "page-menu-page-ids-exhausted",
        "page-menu-inserted-blank-before",
        "page-menu-inserted-blank-after",
        "page-menu-duplicated-page",
    ] {
        assert!(has_message(Language::English, key), "{key}");
        assert!(has_message(Language::Spanish, key), "{key}");
    }
}

/// One section for the page: Insert blank page opens Before / After, the
/// turns sit between Extract and Delete, and Delete is greyed on the
/// document's only page.
#[gtk::test]
fn gtk_ui_the_page_s_section_groups_its_edits_and_keeps_the_only_page() {
    let canvas = Canvas::new(900);

    let menu = canvas.right_click(ON_BARE_PAGE);

    let labels = menu.labels();
    let start = labels
        .iter()
        .position(|label| *label == tr(INSERT_BLANK))
        .expect("the page's section");
    assert_eq!(
        labels[start..start + 6],
        [
            tr(INSERT_BLANK),
            tr(DUPLICATE),
            tr(EXTRACT),
            tr(ROTATE_LEFT),
            tr(ROTATE_RIGHT),
            tr(DELETE),
        ]
    );
    assert!(menu.opens_submenu(&tr(INSERT_BLANK)));
    assert_eq!(
        menu.submenu_labels(&tr(INSERT_BLANK)),
        [tr(BEFORE), tr(AFTER)]
    );
    for label in [BEFORE, AFTER, DUPLICATE, EXTRACT, ROTATE_LEFT, ROTATE_RIGHT] {
        assert!(menu.is_enabled(&tr(label)), "{label}");
    }
    assert!(!menu.is_enabled(&tr(DELETE)));
    assert_eq!(
        menu.reason(&tr(DELETE)),
        Some(tr("page-menu-delete-last-page"))
    );
}

/// A blank page lands on the chosen side of the pressed page, with its size,
/// orientation and turn, one undo step each, and says so.
#[gtk::test]
fn gtk_ui_insert_blank_page_lands_beside_the_pressed_page() {
    let canvas = Canvas::new(900);
    with_pages(&canvas, 3);
    record(
        &canvas,
        Command::RotatePage {
            page: PageId(0),
            delta_degrees: 90,
        },
    );
    let log = status_log(canvas.viewer());

    canvas.right_click(ON_BARE_PAGE).choose(&tr(AFTER));
    assert!(wait_until(|| model_pages(&canvas).len() == 4));
    let pages = model_pages(&canvas);
    assert_eq!(pages[0].id, PageId(0));
    assert_eq!(pages[1].origin, PageOrigin::Blank);
    assert_eq!(pages[1].size, PageSize::A4);
    assert_eq!(pages[1].rotation, Rotation::Clockwise90, "the page's turn");
    assert_eq!(undo_depth(&canvas), 2);
    assert!(log.borrow().contains(&tr_args(
        "page-menu-inserted-blank-after",
        &[("page", 1usize.into())]
    )));

    canvas.right_click(ON_BARE_PAGE).choose(&tr(BEFORE));
    assert!(wait_until(|| model_pages(&canvas).len() == 5));
    let pages = model_pages(&canvas);
    assert_eq!(pages[0].origin, PageOrigin::Blank);
    assert_eq!(pages[1].id, PageId(0), "the pressed page moved down one");
    assert_eq!(undo_depth(&canvas), 3);
    assert!(log.borrow().contains(&tr_args(
        "page-menu-inserted-blank-before",
        &[("page", 2usize.into())]
    )));
}

/// Duplicate puts the copy right after the pressed page as one undo step.
/// A blank page is copied with no source; a base page's copy is grafted
/// from the document, which `organize::shown_page`'s own tests save.
#[gtk::test]
fn gtk_ui_duplicate_page_puts_a_copy_right_after_it() {
    let canvas = Canvas::new(900);
    with_pages(&canvas, 2);
    {
        let mut state = canvas.viewer().state.borrow_mut();
        let model = state
            .session
            .as_mut()
            .and_then(|session| session.document_model.as_mut())
            .expect("a model");
        model.pages[0] = Page::blank(PageId(0), PageSize::Letter, Orientation::Landscape);
    }
    let log = status_log(canvas.viewer());

    canvas.right_click(ON_BARE_PAGE).choose(&tr(DUPLICATE));

    assert!(wait_until(|| model_pages(&canvas).len() == 3));
    let pages = model_pages(&canvas);
    assert_eq!(pages[0].id, PageId(0));
    assert_eq!(pages[1].origin, PageOrigin::Blank);
    assert_eq!(pages[1].size, PageSize::Letter);
    assert_eq!(pages[1].orientation, Orientation::Landscape);
    assert_ne!(pages[1].id, PageId(0));
    assert_ne!(pages[1].id, PageId(1));
    assert_eq!(pages[2].id, PageId(1));
    assert_eq!(undo_depth(&canvas), 1);
    assert!(log.borrow().contains(&tr_args(
        "page-menu-duplicated-page",
        &[("page", 1usize.into())]
    )));
}

/// A copy is made from the document as last written, so an edit still in
/// the queue greys Duplicate with the reason — and nothing else.
#[gtk::test]
fn gtk_ui_duplicate_waits_for_a_save_while_edits_are_unsaved() {
    let canvas = Canvas::new(900);
    with_pages(&canvas, 2);
    record(&canvas, Command::AddAnnotation(a_highlight(2, PageId(1))));

    let menu = canvas.right_click(ON_BARE_PAGE);

    assert!(!menu.is_enabled(&tr(DUPLICATE)));
    assert_eq!(
        menu.reason(&tr(DUPLICATE)),
        Some(tr("page-menu-duplicate-unsaved"))
    );
    for label in [BEFORE, AFTER, DELETE, EXTRACT] {
        assert!(menu.is_enabled(&tr(label)), "{label}");
    }
}

/// Delete removes the pressed page with what was drawn on it, as one step.
#[gtk::test]
fn gtk_ui_delete_page_removes_it_with_its_annotations() {
    let canvas = Canvas::new(900);
    with_pages(&canvas, 3);
    let log = status_log(canvas.viewer());

    let menu = canvas.right_click(ON_BARE_PAGE);
    assert!(menu.is_enabled(&tr(DELETE)));
    menu.choose(&tr(DELETE));

    assert!(wait_until(|| model_pages(&canvas).len() == 2));
    let pages = model_pages(&canvas);
    assert_eq!(
        pages.iter().map(|page| page.id).collect::<Vec<_>>(),
        [PageId(1), PageId(2)]
    );
    let highlights = canvas
        .viewer()
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.document_model.as_ref())
        .map_or(0, |model| {
            model
                .annotations
                .iter()
                .filter(|annotation| matches!(annotation.kind, AnnotationKind::Highlight { .. }))
                .count()
        });
    assert_eq!(highlights, 0, "the page's highlight went with it");
    assert_eq!(undo_depth(&canvas), 1);
    assert!(log.borrow().contains(&tr_args(
        "organize-deleted-page",
        &[("page", 1usize.into())]
    )));
}

/// The Menu key opens the same section for the page in view.
#[gtk::test]
fn gtk_ui_the_menu_key_offers_the_page_s_section() {
    let canvas = Canvas::new(900);
    with_pages(&canvas, 2);
    let scroll = canvas.viewer().scroll.clone();

    assert!(press_menu_key(&scroll));
    let menu = take_opened().expect("the page's menu");

    assert_eq!(
        menu.submenu_labels(&tr(INSERT_BLANK)),
        [tr(BEFORE), tr(AFTER)]
    );
    menu.choose(&tr(DELETE));
    assert!(wait_until(|| model_pages(&canvas).len() == 1));
    assert_eq!(model_pages(&canvas)[0].id, PageId(1));
}

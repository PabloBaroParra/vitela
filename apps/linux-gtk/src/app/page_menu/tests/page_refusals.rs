//! The page section's refusals (issue #926): each entry greyed with the
//! reason Organize or Extract would refuse it with.

use super::page_section::{
    with_pages, DELETE, DUPLICATE, EXTRACT, INSERT_BLANK, ROTATE_LEFT, ROTATE_RIGHT,
};
use super::{Canvas, ON_BARE_PAGE};
use crate::app::i18n::tr;
use crate::app::state::{PageAssemblyAccess, TextAccess};
use crate::app::test_fixtures::one_password_security;

/// Without the assembly permission the page-list edits and the turns are
/// greyed with Organize's reason; Extract asks a different permission.
#[gtk::test]
fn gtk_ui_a_document_that_forbids_assembly_greys_the_page_edits() {
    let canvas = Canvas::new(900);
    with_pages(&canvas, 2);
    canvas
        .viewer()
        .state
        .borrow_mut()
        .session
        .as_mut()
        .expect("a session")
        .page_assembly_access = PageAssemblyAccess::Forbidden;
    let reason = canvas
        .viewer()
        .page_assembly_refusal()
        .expect("assembly is refused");

    let menu = canvas.right_click(ON_BARE_PAGE);

    for label in [INSERT_BLANK, DUPLICATE, DELETE, ROTATE_LEFT, ROTATE_RIGHT] {
        assert!(!menu.is_enabled(&tr(label)), "{label}");
        assert_eq!(menu.reason(&tr(label)), Some(reason.clone()), "{label}");
    }
    assert!(menu.is_enabled(&tr(EXTRACT)));
}

/// An encrypted document opened with one of its two passwords cannot be
/// rewritten: the page-list edits and Extract say so, the turns (which stay
/// on the incremental writer) do not.
#[gtk::test]
fn gtk_ui_a_document_that_cannot_be_rewritten_keeps_only_the_turns() {
    let canvas = Canvas::new(900);
    with_pages(&canvas, 2);
    canvas
        .viewer()
        .state
        .borrow_mut()
        .session
        .as_mut()
        .and_then(|session| session.document_model.as_mut())
        .expect("a model")
        .security = Some(one_password_security());
    let reason = canvas
        .viewer()
        .full_rewrite_refusal()
        .expect("a one-password document cannot be rewritten");

    let menu = canvas.right_click(ON_BARE_PAGE);

    for label in [INSERT_BLANK, DUPLICATE, EXTRACT, DELETE] {
        assert_eq!(menu.reason(&tr(label)), Some(reason.clone()), "{label}");
    }
    assert!(menu.is_enabled(&tr(ROTATE_LEFT)));
    assert!(menu.is_enabled(&tr(ROTATE_RIGHT)));
}

/// `/P` bit 5 withheld greys Extract page… with Extract's own reason.
#[gtk::test]
fn gtk_ui_a_document_that_forbids_extraction_greys_extract_page() {
    let canvas = Canvas::new(900);
    canvas
        .viewer()
        .state
        .borrow_mut()
        .session
        .as_mut()
        .expect("a session")
        .text_access = TextAccess::Forbidden;

    let menu = canvas.right_click(ON_BARE_PAGE);

    assert_eq!(menu.reason(&tr(EXTRACT)), TextAccess::Forbidden.refusal());
}

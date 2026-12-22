//! The Edit PDF selection's right-click menu (issue #922): Align, Center
//! on page, Distribute and Match size, Group and Ungroup, Cut, Copy, Duplicate and Delete on
//! what is selected, each through the inspector's or the key's own door.

use gtk::prelude::*;
use pdf_document::{Command, PageContent, PageId, Rect};
use pdf_render::PageRotation;

use crate::app::content_edit::inspector::{align::Edge, center, distribute, matching};
use crate::app::content_edit::test_support::Fixture;
use crate::app::context_menu::{press_menu_key, take_opened, Opened};
use crate::app::i18n::tr;
use crate::app::state::{ContentEditAccess, ContentSelection, DocumentSession, Viewer};
use crate::app::test_support::{pump, wait_until};
use crate::app::update_content_edit_controls;

/// A line of text and two rectangles, no two sharing an edge or a center:
/// the inspector's align fixture.
const PAGE: &[u8] = b"BT /F1 24 Tf 100 700 Td (Hello world) Tj ET\n\
0 0 1 rg 250 300 80 40 re f\n\
1 0 0 rg 150 500 30 60 re f";

const ALIGN: &str = "edit-inspector-align";
const CENTER: &str = "edit-inspector-center";
const DISTRIBUTE: &str = "edit-inspector-distribute";
const MATCH: &str = "edit-inspector-match";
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
/// Inside the dashed box round the whole page's content, on no item.
const INSIDE_THE_GROUP: (f64, f64) = (200.0, 420.0);
/// Outside every item and the group's box.
const OUTSIDE: (f64, f64) = (500.0, 100.0);

/// Refreshes are held, so every edit lands in the model and none reopens
/// the page through pdfium.
fn page(rotation: PageRotation) -> Fixture {
    let fixture = Fixture::opened_page(PAGE, rotation);
    fixture
        .viewer()
        .state
        .borrow_mut()
        .preview_refresh_in_flight = true;
    fixture
}

/// The page as the canvas shows it, pending edits layered on.
pub(super) fn shown(viewer: &Viewer) -> PageContent {
    let state = viewer.state.borrow();
    let session = state.session.as_ref().expect("a session");
    let backing = session.save_backing.as_ref().expect("a backing");
    pdf_save::read_pending_page_content_of(
        session.document_model.as_ref().expect("a model"),
        PageId(0),
        &backing.base,
        pdf_save::ImportedSources::none(),
    )
    .expect("the page reads")
}

fn boxes(viewer: &Viewer) -> Vec<Rect> {
    let content = shown(viewer);
    content
        .text_runs
        .iter()
        .map(|run| run.bbox)
        .chain(content.paths.iter().map(|path| path.bbox))
        .collect()
}

pub(super) fn entries(viewer: &Viewer) -> Vec<Command> {
    let state = viewer.state.borrow();
    state
        .session
        .as_ref()
        .expect("a session")
        .document_model
        .as_ref()
        .expect("a model")
        .pending_edits
        .entries()
        .to_vec()
}

pub(super) fn with_session(viewer: &Viewer, edit: impl FnOnce(&mut DocumentSession)) {
    {
        let mut state = viewer.state.borrow_mut();
        edit(state.session.as_mut().expect("a session"));
    }
    update_content_edit_controls(viewer);
}

/// Selects `members` on page 0, the way a marquee leaves them.
fn hold(viewer: &Viewer, members: pdf_edit::Selection) {
    with_session(viewer, |session| {
        session.content_selection = Some(ContentSelection {
            page_index: 0,
            members,
        });
    });
}

/// Everything on the page, selected.
fn select_all(viewer: &Viewer) {
    let content = shown(viewer);
    hold(
        viewer,
        pdf_edit::Selection {
            runs: content.text_runs,
            images: content.images,
            paths: content.paths,
        },
    );
}

fn held(viewer: &Viewer) -> Option<pdf_edit::Selection> {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.content_selection.as_ref())
        .map(|held| held.members.clone())
}

/// The menu a right-click at `point` (PDF page space) on page 0 opens.
pub(super) fn menu_at(fixture: &Fixture, point: (f64, f64)) -> Opened {
    take_opened();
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

/// Chooses `label` and waits for the step it records.
fn choose(viewer: &Viewer, menu: Opened, label: &str) {
    let before = entries(viewer).len();
    menu.choose(&tr(label));
    drop(menu);
    assert!(
        wait_until(|| entries(viewer).len() != before),
        "{label} recorded nothing: {:?}",
        viewer.last_said()
    );
}

fn undo(viewer: &Viewer) {
    crate::app::annotations::update_annotation_controls(viewer);
    assert!(viewer.undo_action.is_enabled(), "there is a step to undo");
    viewer.undo_action.activate(None);
}

pub(super) fn labels(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|key| tr(key)).collect()
}

/// A right-click inside a several-item selection opens its menu, in this
/// order, with the keys beside Cut, Copy, Duplicate and Delete, and the
/// selection is still there.
#[gtk::test]
fn gtk_ui_a_right_click_inside_a_multi_selection_opens_its_menu_and_keeps_it() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    select_all(viewer);
    let before = held(viewer);

    let menu = menu_at(&fixture, INSIDE_THE_GROUP);

    assert_eq!(
        menu.labels(),
        labels(&[
            ALIGN, CENTER, DISTRIBUTE, MATCH, MIRROR_H, MIRROR_V, ROTATE_L, ROTATE_R, FORWARD,
            BACKWARD, TO_FRONT, TO_BACK, GROUP, UNGROUP, LOCK, CUT, COPY, DUPLICATE, REPEAT,
            DELETE
        ])
    );
    for submenu in [ALIGN, CENTER, DISTRIBUTE, MATCH] {
        assert!(menu.opens_submenu(&tr(submenu)), "{submenu}");
    }
    assert_eq!(
        menu.submenu_labels(&tr(ALIGN)),
        labels(&[
            "edit-menu-align-left",
            "edit-menu-align-center",
            "edit-menu-align-right",
            "edit-menu-align-top",
            "edit-menu-align-middle",
            "edit-menu-align-bottom",
        ])
    );
    assert_eq!(
        menu.submenu_labels(&tr(CENTER)),
        labels(&["edit-menu-center-horizontal", "edit-menu-center-vertical"])
    );
    assert_eq!(
        menu.submenu_labels(&tr(DISTRIBUTE)),
        labels(&[
            "edit-menu-distribute-horizontal",
            "edit-menu-distribute-vertical"
        ])
    );
    assert_eq!(
        menu.submenu_labels(&tr(MATCH)),
        labels(&["edit-menu-match-width", "edit-menu-match-height"])
    );
    assert_eq!(menu.accel(&tr(CUT)), Some("<Control>x"));
    assert_eq!(menu.accel(&tr(COPY)), Some("<Control>c"));
    assert_eq!(menu.accel(&tr(DUPLICATE)), Some("<Control>d"));
    assert_eq!(menu.accel(&tr(DELETE)), Some("Delete"));
    for label in [CUT, COPY, DUPLICATE, DELETE] {
        assert!(menu.is_enabled(&tr(label)), "{label}");
    }
    assert_eq!(held(viewer), before, "the selection is kept");
}

/// A right-click outside the selection opens the page's menu, as before.
#[gtk::test]
fn gtk_ui_a_right_click_outside_the_selection_opens_the_page_menu() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    select_all(viewer);

    let menu = menu_at(&fixture, OUTSIDE);

    assert!(menu.labels().contains(&tr("page-menu-organize")));
    assert!(!menu.labels().contains(&tr(ALIGN)));
}

/// Each arranging entry runs what its inspector button runs: the same
/// boxes, one batch, one undo step. Compared against the button itself.
#[gtk::test]
fn gtk_ui_each_arranging_entry_lands_where_its_inspector_button_does() {
    for rotation in [PageRotation::None, PageRotation::Clockwise90] {
        let fixture = page(rotation);
        let viewer = fixture.viewer();
        let original = boxes(viewer);
        let inspector = viewer.edit_panel.inspector.clone();
        let cases: Vec<(&str, &str, gtk::Button)> = vec![
            (
                ALIGN,
                "edit-menu-align-left",
                inspector.align.button(Edge::Left).clone(),
            ),
            (
                ALIGN,
                "edit-menu-align-middle",
                inspector.align.button(Edge::Middle).clone(),
            ),
            (
                CENTER,
                "edit-menu-center-horizontal",
                inspector
                    .center
                    .button(center::Direction::Horizontal)
                    .clone(),
            ),
            (
                DISTRIBUTE,
                "edit-menu-distribute-vertical",
                inspector
                    .distribute
                    .button(distribute::Direction::Vertical)
                    .clone(),
            ),
            (
                MATCH,
                "edit-menu-match-width",
                inspector.matching.button(matching::Side::Width).clone(),
            ),
        ];
        for (parent, label, button) in cases {
            select_all(viewer);
            let menu = menu_at(&fixture, INSIDE_THE_GROUP);
            assert!(
                menu.submenu_labels(&tr(parent)).contains(&tr(label)),
                "{label} under {parent}"
            );
            choose(viewer, menu, label);
            let queued = entries(viewer);
            assert_eq!(queued.len(), 1, "{rotation:?} {label}: one step");
            assert!(matches!(queued[0], Command::Batch(_)), "{label}: a batch");
            let by_menu = boxes(viewer);
            assert_ne!(by_menu, original, "{rotation:?} {label} moved something");
            undo(viewer);
            assert!(entries(viewer).is_empty(), "{label}: one undo took it back");
            assert_eq!(boxes(viewer), original);

            select_all(viewer);
            assert!(button.is_sensitive(), "{label}'s button is offered");
            button.emit_clicked();
            assert_eq!(
                boxes(viewer),
                by_menu,
                "{rotation:?} {label}: the button lands the same"
            );
            undo(viewer);
        }
    }
}

/// On a page turned a quarter, the press is read where the selection is
/// drawn: inside it opens its menu, beside it the page's.
#[gtk::test]
fn gtk_ui_a_turned_page_hits_the_selection_where_it_is_drawn() {
    let fixture = page(PageRotation::Clockwise90);
    let viewer = fixture.viewer();
    select_all(viewer);

    let inside = menu_at(&fixture, INSIDE_THE_GROUP);
    assert!(inside.labels().contains(&tr(ALIGN)));
    drop(inside);
    let outside = menu_at(&fixture, OUTSIDE);
    assert!(!outside.labels().contains(&tr(ALIGN)));
}

/// Fewer than three items cannot be spread and one shape has no size to
/// match: those entries are greyed with the reason as their tooltip, and
/// a single side that cannot be matched is greyed inside the submenu.
#[gtk::test]
fn gtk_ui_what_the_selection_cannot_take_is_greyed_with_its_reason() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let content = shown(viewer);
    hold(
        viewer,
        pdf_edit::Selection {
            runs: content.text_runs.clone(),
            paths: vec![content.paths[0].clone()],
            ..pdf_edit::Selection::default()
        },
    );

    let menu = menu_at(&fixture, (200.0, 500.0));
    assert!(menu.opens_submenu(&tr(ALIGN)), "two items align");
    for (label, reason) in [
        (DISTRIBUTE, "edit-menu-distribute-needs"),
        (MATCH, "edit-menu-match-needs"),
    ] {
        assert!(!menu.is_enabled(&tr(label)), "{label}");
        assert_eq!(menu.reason(&tr(label)), Some(tr(reason)), "{label}");
        assert_eq!(menu.tooltip(&tr(label)), Some(tr(reason)), "{label}");
    }
    drop(menu);

    // One item held as a group: nothing to align it with.
    hold(
        viewer,
        pdf_edit::Selection {
            paths: vec![content.paths[0].clone()],
            ..pdf_edit::Selection::default()
        },
    );
    let menu = menu_at(&fixture, (290.0, 320.0));
    assert_eq!(menu.reason(&tr(ALIGN)), Some(tr("edit-menu-align-needs")));
    assert!(menu.opens_submenu(&tr(CENTER)), "one item still centers");
}

/// A document that refuses content edits greys every entry that edits,
/// with its refusal; Copy, which only reads, stays.
#[gtk::test]
fn gtk_ui_a_document_that_refuses_edits_greys_every_editing_entry() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    select_all(viewer);
    with_session(viewer, |session| {
        session.content_edit_access = ContentEditAccess::Forbidden;
    });
    let refusal = viewer.content_edit_refusal();
    assert!(refusal.is_some());

    let menu = menu_at(&fixture, INSIDE_THE_GROUP);

    for label in [ALIGN, CENTER, DISTRIBUTE, MATCH, CUT, DUPLICATE, DELETE] {
        assert!(!menu.is_enabled(&tr(label)), "{label}");
        assert_eq!(menu.reason(&tr(label)), refusal, "{label}");
        assert_eq!(menu.tooltip(&tr(label)), refusal, "{label}");
    }
    assert!(menu.is_enabled(&tr(COPY)));
}

/// Duplicate is Ctrl+D's paste of a copy, one step; Delete removes the
/// whole selection, one step, and one undo puts it back.
#[gtk::test]
fn gtk_ui_duplicate_and_delete_are_each_one_undo_step() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let original = boxes(viewer);
    select_all(viewer);

    choose(viewer, menu_at(&fixture, INSIDE_THE_GROUP), DUPLICATE);
    let queued = entries(viewer);
    assert_eq!(queued.len(), 1);
    assert!(
        matches!(queued[0], Command::PasteContent { .. }),
        "{queued:?}"
    );
    undo(viewer);
    assert!(entries(viewer).is_empty());

    select_all(viewer);
    choose(viewer, menu_at(&fixture, INSIDE_THE_GROUP), DELETE);
    assert_eq!(entries(viewer).len(), 1, "one removal step");
    assert!(held(viewer).is_none(), "the selection went with it");
    assert!(boxes(viewer).is_empty(), "{:?}", boxes(viewer));
    undo(viewer);
    assert_eq!(boxes(viewer), original);
}

/// Copy fills the content clip; Cut fills it and removes the selection.
#[gtk::test]
fn gtk_ui_cut_and_copy_take_the_whole_selection() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    select_all(viewer);

    menu_at(&fixture, INSIDE_THE_GROUP).choose(&tr(COPY));
    assert!(wait_until(|| viewer.state.borrow().content_clip.is_some()));
    assert!(entries(viewer).is_empty(), "a copy records nothing");

    viewer.state.borrow_mut().content_clip = None;
    choose(viewer, menu_at(&fixture, INSIDE_THE_GROUP), CUT);
    assert!(viewer.state.borrow().content_clip.is_some());
    assert_eq!(entries(viewer).len(), 1, "one removal step");
    assert!(held(viewer).is_none());
}

/// An entry chosen after the selection changed refuses rather than act on
/// the new one.
#[gtk::test]
fn gtk_ui_an_entry_run_after_the_selection_changed_does_nothing() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    select_all(viewer);
    let menu = menu_at(&fixture, INSIDE_THE_GROUP);
    let content = shown(viewer);
    hold(
        viewer,
        pdf_edit::Selection {
            paths: content.paths.clone(),
            ..pdf_edit::Selection::default()
        },
    );

    // Read from the log: a render notice of the raster-less fixture can
    // land on the status line after the refusal.
    let said = viewer.said_log();
    menu.choose(&tr(DELETE));
    drop(menu);
    let gone = tr("edit-menu-selection-gone");
    assert!(
        wait_until(|| said.borrow().contains(&gone)),
        "said {:?}, queued {:?}",
        said.borrow(),
        entries(viewer)
    );
    assert!(entries(viewer).is_empty());
    assert!(held(viewer).is_some());
}

/// One selected shape gets the same menu without the entries that need
/// several items, and its Center and Delete work on it.
#[gtk::test]
fn gtk_ui_a_single_selected_shape_gets_center_duplicate_and_delete() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    let content = shown(viewer);
    let shape = content.paths[0].clone();
    with_session(viewer, |session| {
        session.selected_path = Some(crate::app::state::SelectedPath {
            page_index: 0,
            item: shape.clone(),
        });
    });

    let menu = menu_at(&fixture, (290.0, 320.0));
    assert_eq!(
        menu.labels(),
        labels(&[
            CENTER, MIRROR_H, MIRROR_V, ROTATE_L, ROTATE_R, FORWARD, BACKWARD, TO_FRONT, TO_BACK,
            GROUP, UNGROUP, LOCK, CUT, COPY, DUPLICATE, REPEAT, DELETE
        ])
    );
    menu.choose(&tr("edit-menu-center-vertical"));
    drop(menu);
    assert!(wait_until(|| entries(viewer).len() == 1));
    let moved = shown(viewer).paths[0].bbox;
    assert!(
        (moved.y + moved.height / 2.0 - 842.0 / 2.0).abs() < 0.05,
        "{moved:?}"
    );
    assert_eq!(moved.x, shape.bbox.x, "only the vertical moved");
}

/// The Menu key with a selection opens the selection's menu; without one,
/// the page's.
#[gtk::test]
fn gtk_ui_the_menu_key_opens_the_selection_s_menu() {
    let fixture = page(PageRotation::None);
    let viewer = fixture.viewer();
    pump();
    take_opened();
    assert!(press_menu_key(&viewer.scroll));
    let menu = take_opened().expect("the page's menu");
    assert!(menu.labels().contains(&tr("page-menu-organize")));
    drop(menu);

    select_all(viewer);
    assert!(press_menu_key(&viewer.scroll));
    let menu = take_opened().expect("the selection's menu");
    assert_eq!(menu.labels()[0], tr(ALIGN));
}

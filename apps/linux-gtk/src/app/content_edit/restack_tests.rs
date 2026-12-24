//! Restacking Edit PDF content through the window: the keys' actions, the
//! inspector's Order row and the selection's menu.

use super::*;
use crate::app::content_edit::test_support::Fixture;
use crate::app::i18n::tr;
use crate::app::state::{ContentSelection, SelectedPath};
use crate::app::test_support::wait_until;
use gtk::prelude::*;
use pdf_document::{PageContent, PageId, PathItem};
use pdf_render::PageRotation;

/// A red square under a blue one, overlapping, and a green one apart.
const SQUARES: &[u8] =
    b"1 0 0 rg 100 300 100 100 re f\n0 0 1 rg 150 350 100 100 re f\n0 1 0 rg 400 600 50 50 re f";

/// The page `content` paints, opened, in content-edit mode. Refreshes are
/// held, so every edit lands in the model and none reopens the page through
/// pdfium.
fn page(content: &[u8]) -> Fixture {
    let fixture = Fixture::opened_page(content, PageRotation::None);
    fixture
        .viewer()
        .state
        .borrow_mut()
        .preview_refresh_in_flight = true;
    fixture
}

/// The page as the canvas shows it, pending edits layered on.
fn shown(viewer: &Viewer) -> PageContent {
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

fn entries(viewer: &Viewer) -> Vec<Command> {
    let state = viewer.state.borrow();
    let session = state.session.as_ref().expect("a session");
    session
        .document_model
        .as_ref()
        .expect("a model")
        .pending_edits
        .entries()
        .to_vec()
}

/// The square whose left edge is at `x`.
fn square(viewer: &Viewer, x: f64) -> PathItem {
    shown(viewer)
        .paths
        .into_iter()
        .find(|path| (path.bbox.x - x).abs() < 1e-6)
        .expect("the square is on the page")
}

fn select_square(viewer: &Viewer, x: f64) {
    let item = square(viewer, x);
    {
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut().expect("a session");
        session.selected_path = Some(SelectedPath {
            page_index: 0,
            item,
        });
    }
    update_content_edit_controls(viewer);
}

/// The page's squares by left edge, in the order the saved file paints them.
fn saved_order(viewer: &Viewer) -> Vec<f64> {
    let bytes = {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().expect("a session");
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
    };
    let saved = lopdf::Document::load_mem(&bytes).expect("the save reopens");
    pdf_edit::read_page_content(&saved, PageId(0))
        .expect("the saved page parses")
        .paths
        .into_iter()
        .map(|path| path.bbox.x)
        .collect()
}

fn action(viewer: &Viewer, to: Restack) -> &gtk::gio::SimpleAction {
    let index = Restack::ALL.iter().position(|it| *it == to).unwrap();
    &viewer.annotation_buttons.restack_actions[index]
}

/// A key, as the window delivers it: through its action, which must be live
/// for the accelerator to fire.
fn press(viewer: &Viewer, to: Restack) {
    let action = action(viewer, to);
    assert!(action.is_enabled(), "{to:?} is live");
    action.activate(None);
}

#[gtk::test]
fn gtk_ui_ctrl_bracket_brings_a_shape_forward_as_one_undo_step() {
    // Refreshes are not held here: the reopen a real edit makes must keep
    // the selection, so the key can be pressed again.
    let fixture = Fixture::opened_page(SQUARES, PageRotation::None);
    let viewer = fixture.viewer();
    let said = viewer.said_log();
    select_square(viewer, 100.0);
    assert_eq!(saved_order(viewer), [100.0, 150.0, 400.0]);

    press(viewer, Restack::Forward);

    assert!(
        matches!(
            entries(viewer).as_slice(),
            [Command::RestackContent {
                to: Restack::Forward,
                ..
            }]
        ),
        "{said:?}"
    );
    assert!(
        wait_until(|| said.borrow().contains(&tr("restack-done-forward"))),
        "{said:?}"
    );
    assert!(wait_until(|| !viewer
        .state
        .borrow()
        .preview_refresh_in_flight));
    // Past the blue square it overlaps, not past the green one apart.
    assert_eq!(saved_order(viewer), [150.0, 100.0, 400.0]);
    // Still selected, so the key can go on.
    let still = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .unwrap()
        .selected_path
        .is_some();
    assert!(still, "the selection is kept");
    // Pressed again, it is on top of everything it overlaps.
    press(viewer, Restack::Forward);
    assert_eq!(entries(viewer).len(), 1);
    assert!(
        said.borrow().contains(&tr("restack-nothing-above")),
        "{said:?}"
    );

    viewer.undo_action.activate(None);

    assert!(entries(viewer).is_empty());
    assert_eq!(saved_order(viewer), [100.0, 150.0, 400.0]);
}

#[gtk::test]
fn gtk_ui_send_to_back_and_bring_to_front_reach_the_ends_of_the_page() {
    let fixture = page(SQUARES);
    let viewer = fixture.viewer();
    select_square(viewer, 400.0);

    press(viewer, Restack::ToBack);
    assert_eq!(saved_order(viewer), [400.0, 100.0, 150.0]);

    select_square(viewer, 100.0);
    press(viewer, Restack::ToFront);
    assert_eq!(saved_order(viewer), [400.0, 150.0, 100.0]);
    assert_eq!(entries(viewer).len(), 2, "one step each");
}

#[gtk::test]
fn gtk_ui_the_order_row_greys_what_would_change_nothing_and_says_why() {
    let fixture = page(SQUARES);
    let viewer = fixture.viewer();
    select_square(viewer, 150.0);
    super::super::inspector::refresh(viewer);
    let row = &viewer.edit_panel.inspector.order;
    assert!(wait_until(|| row.root.is_visible()));

    for (to, live) in [
        (Restack::Forward, false),
        (Restack::Backward, true),
        (Restack::ToFront, true),
        (Restack::ToBack, true),
    ] {
        assert_eq!(row.button(to).is_sensitive(), live, "{to:?}");
    }
    let tooltip = row.button(Restack::Forward).tooltip_text().unwrap();
    assert!(tooltip.contains(&tr("restack-nothing-above")), "{tooltip}");
    assert!(tooltip.contains("Ctrl+]"), "{tooltip}");

    // Pressing the key anyway refuses with the same reason and records
    // nothing.
    let said = viewer.said_log();
    press(viewer, Restack::Forward);
    assert!(entries(viewer).is_empty());
    assert!(
        said.borrow().contains(&tr("restack-nothing-above")),
        "{said:?}"
    );

    // The row's own button does what the key does.
    row.button(Restack::ToBack).emit_clicked();
    assert_eq!(saved_order(viewer), [150.0, 100.0, 400.0]);
}

#[gtk::test]
fn gtk_ui_a_multi_selection_restacks_keeping_its_order() {
    let fixture = page(
        b"1 0 0 rg 100 300 100 100 re f\n0 1 0 rg 120 320 100 100 re f\n0 0 1 rg 150 350 100 100 re f",
    );
    let viewer = fixture.viewer();
    let members = Selection {
        paths: vec![square(viewer, 100.0), square(viewer, 120.0)],
        ..Selection::default()
    };
    {
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut().unwrap();
        session.content_selection = Some(ContentSelection {
            page_index: 0,
            members,
        });
    }
    update_content_edit_controls(viewer);

    press(viewer, Restack::ToFront);

    assert_eq!(saved_order(viewer), [150.0, 100.0, 120.0]);
}

#[gtk::test]
fn gtk_ui_marked_content_is_refused_with_its_reason() {
    let fixture =
        page(b"/Span <<>> BDC 1 0 0 rg 100 300 100 100 re f EMC\n0 0 1 rg 150 350 100 100 re f");
    let viewer = fixture.viewer();
    let said = viewer.said_log();
    select_square(viewer, 100.0);

    let reasons = super::super::offers::refusals(viewer)
        .expect("a selection")
        .order;
    assert!(
        reasons
            .iter()
            .all(|reason| reason.as_deref() == Some(tr("restack-marked-content").as_str())),
        "{reasons:?}"
    );
    press(viewer, Restack::ToFront);

    assert!(entries(viewer).is_empty());
    assert!(
        said.borrow().contains(&tr("restack-marked-content")),
        "{said:?}"
    );
}

#[gtk::test]
fn gtk_ui_the_menu_offers_the_four_with_their_keys_and_reasons() {
    let fixture = page(SQUARES);
    let viewer = fixture.viewer();
    select_square(viewer, 100.0);

    crate::app::context_menu::take_opened();
    assert!(crate::app::context_menu::press_menu_key(&viewer.scroll));
    let menu = crate::app::context_menu::take_opened().expect("the selection's menu");
    for (to, reason) in [
        (Restack::Forward, None),
        (Restack::Backward, Some(tr("restack-nothing-below"))),
        (Restack::ToFront, None),
        (Restack::ToBack, Some(tr("restack-already-back"))),
    ] {
        let label = tr(z_order::label_key(to));
        assert_eq!(
            menu.accel(&label),
            Some(z_order::shortcut(to).accel),
            "{to:?}"
        );
        assert_eq!(menu.is_enabled(&label), reason.is_none(), "{to:?}");
        assert_eq!(menu.reason(&label), reason, "{to:?}");
    }

    menu.choose(&tr(z_order::label_key(Restack::ToFront)));
    drop(menu);
    assert!(wait_until(|| entries(viewer).len() == 1));
    assert_eq!(saved_order(viewer), [150.0, 400.0, 100.0]);
}

/// Moved, restacked and moved again, then deleted: each edit is recorded, the
/// document saves after every one, and undo walks all the way back.
#[gtk::test]
fn gtk_ui_a_restacked_shape_can_be_edited_again_before_saving() {
    let fixture = page(SQUARES);
    let viewer = fixture.viewer();
    let edit = |command: Command| {
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut().expect("a session");
        command::record(session, command).expect("the edit is recorded");
    };
    let moved = |from: f64, to: f64| {
        let item = square(viewer, from);
        let to = pdf_document::Rect { x: to, ..item.bbox };
        Command::MovePath { item, to }
    };
    edit(moved(100.0, 110.0));
    select_square(viewer, 110.0);
    press(viewer, Restack::ToFront);
    assert_eq!(saved_order(viewer), [150.0, 400.0, 110.0]);
    edit(moved(110.0, 120.0));
    assert_eq!(saved_order(viewer), [150.0, 400.0, 120.0]);
    edit(Command::RemovePath(square(viewer, 120.0)));
    assert_eq!(saved_order(viewer), [150.0, 400.0]);
    for order in [
        &[150.0, 400.0, 120.0],
        &[150.0, 400.0, 110.0],
        &[110.0, 150.0, 400.0],
        &[100.0, 150.0, 400.0],
    ] {
        viewer.undo_action.activate(None);
        assert_eq!(saved_order(viewer), order);
    }
}

/// A paste not saved yet, sent to the back and then dragged.
#[gtk::test]
fn gtk_ui_a_restacked_paste_can_still_be_moved() {
    let fixture = page(SQUARES);
    let viewer = fixture.viewer();
    let green = Selection {
        paths: vec![square(viewer, 400.0)],
        ..Selection::default()
    };
    {
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut().expect("a session");
        let clip = command::copy(session, &green).expect("copied");
        command::paste(session, PageId(0), clip, 300.0, 500.0).expect("pasted");
    }
    select_square(viewer, 300.0);
    press(viewer, Restack::ToBack);
    assert_eq!(saved_order(viewer), [300.0, 100.0, 150.0, 400.0]);
    let pasted = Selection {
        paths: vec![square(viewer, 300.0)],
        ..Selection::default()
    };
    {
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut().expect("a session");
        command::record_selection_move(session, &pasted, 20.0, 0.0).expect("moved");
    }
    assert_eq!(saved_order(viewer), [320.0, 100.0, 150.0, 400.0]);
}

/// Brought past a scaled image and given another picture, the image still
/// saves.
#[gtk::test]
fn gtk_ui_a_restacked_image_can_be_replaced() {
    let mut base = gen_fixtures::content_edit::build_image_page_document();
    let first = base.get_pages()[&1];
    let name = pdf_edit::read_page_content(&base, PageId(0))
        .unwrap()
        .images[0]
        .source
        .clone();
    let pdf_document::ImageSource::Resource(name) = name else {
        panic!("a named image");
    };
    let content =
        format!("q 200 0 0 150 50 150 cm /{name} Do Q q 300 0 0 170 100 100 cm /{name} Do Q");
    base.change_page_content(first, content.into_bytes())
        .unwrap();
    let fixture = Fixture::opened_document(base, PageRotation::None);
    let viewer = fixture.viewer();
    viewer.state.borrow_mut().preview_refresh_in_flight = true;
    let item = shown(viewer).images[0].clone();
    viewer
        .state
        .borrow_mut()
        .session
        .as_mut()
        .unwrap()
        .selected_image = Some(crate::app::state::SelectedImage {
        page_index: 0,
        item,
    });
    update_content_edit_controls(viewer);
    press(viewer, Restack::Forward);
    let mut png = std::io::Cursor::new(Vec::new());
    ::image::RgbImage::new(2, 3)
        .write_to(&mut png, ::image::ImageFormat::Png)
        .unwrap();
    crate::app::content_edit::image::apply_replacement(viewer, png.into_inner());
    assert_eq!(entries(viewer).len(), 2);
    saved_order(viewer);
}

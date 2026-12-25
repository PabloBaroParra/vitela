//! Renders that lose a race with an edit: a render pass that runs between a
//! quarter-turn and the reopen that holds the turned page, and a render that
//! never lands at all. Both used to leave a card wrong for good — the first
//! painted at the angle its page no longer has, the second blank — because
//! the card remembered it had been asked for.

use std::time::Duration;

use crate::app::test_support::{pump_for, wait_until, FileDocument};

use super::grid::viewport::dispatch;
use crate::app::write::PreviewChange;

use super::*;

/// The render pass runs on every scroll and relayout, so it can run between
/// a turn and the reopen that holds the turned page. Whatever it painted then
/// came from the handle with the page at its old angle, and the reopen must
/// ask for that card again.
#[gtk::test]
fn gtk_ui_a_pass_before_the_reopen_cannot_leave_a_turned_card_at_its_old_angle() {
    with_organize(|viewer| {
        let turned = viewer.organize.cards.snapshot()[1].clone();
        rotate_right_button(viewer, 1).emit_clicked();
        // Where the turn's own refresh starts: right after the click.
        let started = turn_mark(viewer);

        dispatch(viewer);
        let from_the_old_handle = turned.picture.paintable();
        assert!(from_the_old_handle.is_some(), "the pass painted it");
        let rendered_before_the_reopen = render_count();

        refresh_after_reopen(viewer, PreviewChange::PagesOnly, started);

        assert_eq!(
            render_count(),
            rendered_before_the_reopen + 1,
            "the turned card is rendered again from the reopened handle"
        );
        assert_ne!(turned.picture.paintable(), from_the_old_handle);
    });
}

#[gtk::test]
fn gtk_ui_a_pass_before_the_reopen_cannot_leave_a_turned_document_at_its_old_angle() {
    with_organize(|viewer| {
        assert!(rotate_all_pages(viewer, 90));
        let started = turn_mark(viewer);

        dispatch(viewer);
        let from_the_old_handle: Vec<_> = viewer
            .organize
            .cards
            .snapshot()
            .iter()
            .map(|card| card.picture.paintable())
            .collect();
        let rendered_before_the_reopen = render_count();

        refresh_after_reopen(viewer, PreviewChange::PagesOnly, started);

        assert_eq!(render_count(), rendered_before_the_reopen + 3);
        for (card, old) in viewer
            .organize
            .cards
            .snapshot()
            .iter()
            .zip(from_the_old_handle)
        {
            assert_ne!(card.picture.paintable(), old, "card {:?}", card.id);
        }
    });
}

/// A page turned while another preview refresh is in flight: that refresh's
/// bytes were written before the turn, so its reopen still shows the old
/// angle and must not count the turn as landed. The turn's own refresh,
/// replayed after it, is the one that must render the card again.
#[gtk::test]
fn gtk_ui_a_turn_made_during_another_refresh_is_rendered_from_its_own_reopen() {
    with_organize(|viewer| {
        let turned = viewer.organize.cards.snapshot()[1].clone();
        // A refresh starts before the turn; its bytes hold the old angle.
        let in_flight = turn_mark(viewer);
        rotate_right_button(viewer, 1).emit_clicked();
        dispatch(viewer);

        // That refresh lands: whatever the grid paints from it is the old
        // angle.
        refresh_after_reopen(viewer, PreviewChange::PagesOnly, in_flight);
        let from_the_earlier_reopen = turned.picture.paintable();
        let rendered = render_count();

        // The turn's own refresh lands.
        refresh_after_reopen(viewer, PreviewChange::PagesOnly, turn_mark(viewer));

        assert_eq!(
            render_count(),
            rendered + 1,
            "rendered from the turn's own reopen"
        );
        assert_ne!(turned.picture.paintable(), from_the_earlier_reopen);
    });
}

/// A page that cannot be rendered is not asked for again on every scroll:
/// the failure is remembered until the next reopen. Made to fail by pointing
/// the card's page at a pdfium page the document does not have.
#[gtk::test]
fn gtk_ui_a_card_whose_render_failed_waits_for_the_next_reopen() {
    let window = FileDocument::new("organize-failed-render");
    window.open_file();
    let viewer = &window.built.viewer;
    show(viewer);
    viewer.organize.pages_toggle.set_active(true);
    let card = viewer.organize.cards.snapshot()[0].clone();
    assert!(wait_until(|| card.picture.paintable().is_some()));
    pump_for(Duration::from_millis(300));

    let real_order = {
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut().unwrap();
        let real = session.backend_pages.clone();
        let mut broken: Vec<PageId> = (0..1000).map(|n| PageId(10_000 + n)).collect();
        broken[999] = card.id;
        session.backend_pages = broken;
        real
    };
    super::grid::forget_picture(&card);
    dispatch(viewer);
    assert!(card.thumbnail_request.get().is_asked(), "asked for");
    assert!(
        wait_until(|| card.thumbnail_request.get().failed()),
        "the render failed"
    );

    let failed = card.thumbnail_request.get();
    dispatch(viewer);
    assert_eq!(
        card.thumbnail_request.get(),
        failed,
        "a scroll does not ask again"
    );

    viewer
        .state
        .borrow_mut()
        .session
        .as_mut()
        .unwrap()
        .backend_pages = real_order;
    refresh_after_reopen(viewer, PreviewChange::PagesOnly, turn_mark(viewer));
    assert!(
        wait_until(|| card.picture.paintable().is_some()),
        "the next reopen asks again, and paints it"
    );
}

/// The real path from a card's rotate button, on a document from a file: the
/// refresh the turn starts must count the turn as part of its bytes, so its
/// reopen repaints the card at the new angle and leaves no turn waiting for a
/// reopen that is not coming.
#[gtk::test]
fn gtk_ui_a_turn_from_the_rotate_button_lands_with_its_own_refresh() {
    let window = FileDocument::new("organize-turn-lands");
    window.open_file();
    let viewer = &window.built.viewer;
    show(viewer);
    viewer.organize.pages_toggle.set_active(true);
    let card = viewer.organize.cards.snapshot()[0].clone();
    assert!(wait_until(|| card.picture.paintable().is_some()));
    pump_for(Duration::from_millis(300));

    rotate_right_button(viewer, 0).emit_clicked();
    assert!(wait_until(|| !viewer
        .state
        .borrow()
        .preview_refresh_in_flight
        && card.picture.paintable().is_some()));
    pump_for(Duration::from_millis(300));

    assert_landscape(&card);
    assert!(no_turn_waiting(viewer), "the turn landed with its refresh");
}

/// The same for a block — here the whole document, through the command the
/// Documents view's buttons and the palette share.
#[gtk::test]
fn gtk_ui_a_block_turn_lands_with_its_own_refresh() {
    let window = FileDocument::new("organize-block-turn-lands");
    window.open_file();
    let viewer = &window.built.viewer;
    show(viewer);
    viewer.organize.pages_toggle.set_active(true);
    let cards = viewer.organize.cards.snapshot();
    let painted = || cards.iter().all(|card| card.picture.paintable().is_some());
    assert!(wait_until(painted));
    pump_for(Duration::from_millis(300));

    assert!(rotate_all_pages(viewer, 90));
    assert!(wait_until(|| !viewer
        .state
        .borrow()
        .preview_refresh_in_flight
        && painted()));
    pump_for(Duration::from_millis(300));

    for card in &cards {
        assert_landscape(card);
    }
    assert!(
        no_turn_waiting(viewer),
        "the turns landed with their refresh"
    );
}

/// A quarter turn changes one page's shape and nothing else, so its reopen
/// lays that page out again in place rather than rebuilding the document:
/// the session on screen is kept, and the view stack never leaves Organize —
/// the trip to the editor and back that a rebuild makes cost most of a
/// turn's install on a long document.
#[gtk::test]
fn gtk_ui_a_turn_is_laid_out_in_place_without_leaving_organize() {
    let window = FileDocument::new("organize-turn-in-place");
    window.open_file();
    let viewer = &window.built.viewer;
    show(viewer);
    viewer.organize.pages_toggle.set_active(true);
    let card = viewer.organize.cards.snapshot()[0].clone();
    assert!(wait_until(|| card.picture.paintable().is_some()));
    pump_for(Duration::from_millis(300));
    let (session_id, upright) = {
        let state = viewer.state.borrow();
        let page = &state.session.as_ref().unwrap().pages[0];
        (state.session_id, (page.width_pt, page.height_pt))
    };
    let switches = std::rc::Rc::new(std::cell::Cell::new(0));
    let handler = viewer.view_stack.connect_visible_child_name_notify({
        let switches = switches.clone();
        move |_| switches.set(switches.get() + 1)
    });

    rotate_right_button(viewer, 0).emit_clicked();
    assert!(wait_until(|| !viewer
        .state
        .borrow()
        .preview_refresh_in_flight));
    viewer.view_stack.disconnect(handler);

    assert_eq!(switches.get(), 0, "the stack never left Organize");
    let state = viewer.state.borrow();
    assert_eq!(state.session_id, session_id, "the session was kept");
    let session = state.session.as_ref().unwrap();
    let page = &session.pages[0];
    assert_eq!((page.height_pt, page.width_pt), upright, "laid out turned");
    assert!(page.rotation() == pdf_render::PageRotation::Clockwise90);
    assert_eq!(
        session.page_stack.height(0),
        Some(page.picture.height_request()),
        "the stack holds the turned page's height"
    );
}

/// While the background read of an open has not reached them, the slots'
/// turns are unread. A turn landing then must not read them all on the main
/// thread to compare the layout: the reopened handle knows every turn, and
/// every slot ends up holding it.
#[gtk::test]
fn gtk_ui_a_turn_over_unread_turns_reads_none_of_them() {
    use crate::app::document::rotations_tests::on_demand_reads;
    use crate::app::state::PageTurn;
    use pdf_render::PageRotation;
    let window = FileDocument::new("organize-turn-unread");
    window.open_file();
    let viewer = &window.built.viewer;
    show(viewer);
    viewer.organize.pages_toggle.set_active(true);
    let card = viewer.organize.cards.snapshot()[0].clone();
    assert!(wait_until(|| card.picture.paintable().is_some()));
    pump_for(Duration::from_millis(300));
    {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().unwrap();
        for (page, page_index) in session.pages.iter().zip(0..) {
            page.turn.set(PageTurn::Unread {
                document: session.document,
                page_index,
            });
        }
    }
    let reads = on_demand_reads();

    rotate_right_button(viewer, 0).emit_clicked();
    assert!(wait_until(|| !viewer
        .state
        .borrow()
        .preview_refresh_in_flight));

    assert_eq!(on_demand_reads(), reads, "no turn read on the main thread");
    let turns: Vec<PageTurn> = session(viewer)
        .pages
        .iter()
        .map(|page| page.turn.get())
        .collect();
    assert_eq!(
        turns,
        [
            PageTurn::at_zero(PageRotation::Clockwise90),
            PageTurn::at_zero(PageRotation::None),
            PageTurn::at_zero(PageRotation::None),
        ]
    );
}

/// A half turn keeps the page's size, so nothing about its slot's box
/// changes — but every outline its highlight layer paints is placed by the
/// turn, and must be painted again at the new one.
#[gtk::test]
fn gtk_ui_a_half_turn_repaints_the_pages_outlines() {
    use crate::app::selection::highlight_draws;
    let window = FileDocument::new("half-turn-outlines");
    window.open_file();
    let viewer = &window.built.viewer;
    let page = {
        let mut session = session(viewer);
        let document = session.document_model.as_mut().unwrap();
        let page = document.pages[0].id;
        document
            .annotations
            .insert(crate::app::test_fixtures::a_highlight(1, page));
        page
    };
    crate::app::selection::redraw(viewer);
    assert!(wait_until(|| highlight_draws(0) > 0), "the page is on show");
    pump_for(Duration::from_millis(200));
    let drawn = highlight_draws(0);

    assert!(super::command::rotate_page(viewer, page, 180));
    assert!(wait_until(|| !viewer
        .state
        .borrow()
        .preview_refresh_in_flight));

    assert!(
        wait_until(|| highlight_draws(0) > drawn),
        "the outlines were painted again"
    );
}

/// An annotation drag in flight when a turn of its page lands in place was
/// measured against the old turn: finishing it would move the annotation by
/// a distance read off two different frames. It is dropped, as a rebuild
/// drops it.
#[gtk::test]
fn gtk_ui_a_drag_in_flight_is_dropped_by_a_turn_of_its_page() {
    use crate::app::annotations::{
        begin_annotation_drag, extend_annotation_drag, finish_annotation_drag,
    };
    let window = FileDocument::new("drag-across-turn");
    window.open_file();
    let viewer = &window.built.viewer;
    let page = {
        let mut session = session(viewer);
        let document = session.document_model.as_mut().unwrap();
        let page = document.pages[0].id;
        document
            .annotations
            .insert(crate::app::test_fixtures::a_highlight(1, page));
        page
    };
    let before = session(viewer)
        .document_model
        .as_ref()
        .unwrap()
        .annotations
        .get(pdf_document::AnnotationId(1))
        .cloned();
    assert!(begin_annotation_drag(viewer, 0, (10.0, 10.0), 4.0));
    assert!(extend_annotation_drag(viewer, (60.0, 80.0), false));

    assert!(super::command::rotate_page(viewer, page, 90));
    assert!(wait_until(|| !viewer
        .state
        .borrow()
        .preview_refresh_in_flight));
    finish_annotation_drag(viewer);

    let after = session(viewer)
        .document_model
        .as_ref()
        .unwrap()
        .annotations
        .get(pdf_document::AnnotationId(1))
        .cloned();
    assert!(after == before, "the annotation did not move");
}

/// The sample's pages are portrait; a quarter-turn shows them landscape.
fn assert_landscape(card: &crate::app::state::Card) {
    let picture = card.picture.paintable().expect("painted");
    assert!(
        picture.intrinsic_width() > picture.intrinsic_height(),
        "card {:?} shows the turned page, {}x{}",
        card.id,
        picture.intrinsic_width(),
        picture.intrinsic_height()
    );
}

fn no_turn_waiting(viewer: &Viewer) -> bool {
    !viewer.organize.turns.any_waiting()
}

/// A render that fails because the handle it was asked against went away (or
/// the cache moved on) is stale, not failed: the card must be asked again by
/// the next pass, not marked as a page that cannot render.
#[gtk::test]
fn gtk_ui_a_render_that_errors_after_going_stale_is_not_remembered_as_failed() {
    let window = FileDocument::new("organize-stale-error");
    window.open_file();
    let viewer = &window.built.viewer;
    show(viewer);
    viewer.organize.pages_toggle.set_active(true);
    let card = viewer.organize.cards.snapshot()[0].clone();
    assert!(wait_until(|| card.picture.paintable().is_some()));

    let handle = viewer.state.borrow().session.as_ref().unwrap().document;
    let request = crate::app::organize::ThumbnailRequest::new(180);
    card.thumbnail_request.set(request);
    super::grid::thumbnail::spawn_thumbnail(
        viewer,
        handle,
        PageId(9_999),
        999,
        gtk::Picture::new(),
        super::grid::thumbnail::ThumbnailJob {
            logical: (CARD_WIDTH_PX, CARD_HEIGHT_PX),
            display_width: 180,
            request: Some(card.thumbnail_request.clone()),
        },
    );
    // The cache moves on while the render runs.
    viewer.thumbnails.invalidate();

    assert!(
        wait_until(|| card.thumbnail_request.get() != request),
        "the render settles"
    );
    assert!(!card.thumbnail_request.get().failed(), "settled as stale");
    // And the card is not left waiting for the next scroll: a pass asks for
    // it again.
    assert!(
        wait_until(|| card.thumbnail_request.get().is_asked()),
        "a pass is scheduled for the card the stale render gave back"
    );
}

/// A failed render remembered on a card that still shows a picture (a wider
/// re-render that failed) is forgotten at the next reopen, like a blank
/// card's: one retry per reopen, so the picture can still be sharpened.
#[gtk::test]
fn gtk_ui_a_reopen_forgets_a_failure_on_a_card_that_shows_a_picture() {
    with_organize(|viewer| {
        let card = viewer.organize.cards.snapshot()[0].clone();
        assert!(card.picture.paintable().is_some());
        card.thumbnail_request
            .set(crate::app::organize::ThumbnailRequest::failed_at(400));

        refresh_after_reopen(viewer, PreviewChange::PagesOnly, turn_mark(viewer));

        assert!(!card.thumbnail_request.get().failed());
    });
}

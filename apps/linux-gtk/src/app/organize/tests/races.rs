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
    viewer.organize.thumbnails.invalidate();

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

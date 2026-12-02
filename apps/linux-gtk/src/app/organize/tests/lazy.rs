//! What the Pages grid costs on a large document, stated as counts: how many
//! cards exist before the main loop runs again, how many thumbnails are asked
//! for, and which widgets survive an edit.
//!
//! On the 1600-page reference the grid used to build every card and ask
//! pdfium for every thumbnail before the view could paint, and every page op
//! and undo rebuilt it all again. The cases here pin the three answers: the
//! cards past the first screen are built on idle, only the cards near the
//! viewport are rendered, and an edit reuses the cards it can.

use std::time::Duration;

use crate::app::test_support::{pump_for, wait_until, FileDocument};

use super::*;

/// More pages than the first batch builds, so the background build has work
/// to do, and more than any test window shows, so a full render is obvious.
const PAGES: u32 = 200;

/// The grid's order checked without asking about thumbnails: on a grid this
/// large most cards are, correctly, never rendered.
fn assert_order(viewer: &Viewer, expected: &[u32]) {
    let cards = viewer.organize.cards.snapshot();
    let ids: Vec<u32> = cards.iter().map(|card| card.id.0).collect();
    assert_eq!(ids, expected);
    assert_eq!(page_ids_of(viewer), expected, "the grid follows the model");
    for (index, card) in cards.iter().enumerate() {
        assert_eq!(card.number.text(), (index + 1).to_string());
        let child = viewer
            .organize
            .grid
            .child_at_index(index as i32)
            .and_then(|child| child.child())
            .expect("every card is in the grid");
        assert_eq!(&child, card.root.upcast_ref::<gtk::Widget>());
    }
}

/// How many renders were asked for a page card's picture — leaving out the
/// Documents view's block covers, which a switch rebuilds whole.
fn card_renders(viewer: &Viewer) -> usize {
    let pictures: Vec<Picture> = viewer
        .organize
        .cards
        .snapshot()
        .into_iter()
        .map(|card| card.picture)
        .collect();
    THUMBNAILS.with_borrow(|requests| {
        requests
            .as_ref()
            .unwrap()
            .iter()
            .filter(|(_, picture)| pictures.contains(picture))
            .count()
    })
}

fn switch_away_and_back(viewer: &Viewer) {
    viewer.organize.documents_toggle.set_active(true);
    viewer.organize.pages_toggle.set_active(true);
}

#[gtk::test]
fn gtk_ui_a_large_grid_builds_its_first_screen_now_and_the_rest_on_idle() {
    with_organize_of(PAGES, |viewer| {
        let built_now = viewer.organize.cards.len();
        assert!(
            built_now > 0 && built_now < PAGES as usize,
            "the view must show before every card exists, built {built_now}"
        );

        assert!(
            wait_until(|| viewer.organize.cards.len() == PAGES as usize),
            "the rest arrives on idle"
        );
        assert_order(viewer, &(0..PAGES).collect::<Vec<_>>());
    });
}

#[gtk::test]
fn gtk_ui_a_large_grid_renders_only_the_cards_near_the_viewport() {
    with_organize_of(PAGES, |viewer| {
        assert!(wait_until(|| viewer.organize.cards.len() == PAGES as usize));
        crate::app::test_support::pump();

        let rendered = render_count();
        assert!(
            rendered > 1 && rendered < PAGES as usize / 2,
            "{rendered} renders for a {PAGES}-page grid"
        );
    });
}

/// A long scroll does not keep every card's texture alive: once the grid
/// is laid out, cards far behind the viewport go back to their placeholder,
/// and come back painted when the user returns to them.
#[gtk::test]
fn gtk_ui_cards_far_from_the_viewport_give_their_pictures_back() {
    with_organize_of(PAGES, |viewer| {
        assert!(wait_until(|| viewer.organize.cards.len() == PAGES as usize));
        let cards = viewer.organize.cards.snapshot();
        let first = cards[0].clone();
        let last = cards[cards.len() - 1].clone();
        assert!(wait_until(|| first.picture.paintable().is_some()));

        let adjustment = viewer.organize.pages_scroll.vadjustment();
        assert!(
            wait_until(|| adjustment.upper() > adjustment.page_size() * 4.0),
            "the grid is laid out taller than a few screens"
        );
        // Held at the bottom, not scrolled there once: the grid can still be
        // reflowing to the width of its first textures, and rows that grow
        // after a single scroll leave the view screens above the last card.
        assert!(
            wait_until(|| {
                adjustment.set_value(adjustment.upper());
                last.picture.paintable().is_some()
            }),
            "the bottom of the grid is painted"
        );
        assert!(
            wait_until(|| first.picture.paintable().is_none()),
            "the top of the grid is emptied"
        );
        assert!(
            !first.thumbnail_request.get().is_asked(),
            "and asked for again on the way back"
        );

        adjustment.set_value(0.0);
        assert!(wait_until(|| first.picture.paintable().is_some()));
    });
}

#[gtk::test]
fn gtk_ui_a_drop_during_the_background_build_lands_on_the_whole_grid() {
    with_organize_of(PAGES, |viewer| {
        assert!(viewer.organize.cards.len() < PAGES as usize);

        assert!(drop_at_slot(viewer, 0, 2), "the drop is taken, not refused");

        let mut expected: Vec<u32> = (0..PAGES).collect();
        expected.swap(0, 1);
        assert_order(viewer, &expected);
    });
}

/// An undo that moves a page reaches the grid as a model that no longer
/// matches its cards. The cards are still pictures of the right pages; only
/// their order is wrong.
#[gtk::test]
fn gtk_ui_a_model_that_moved_behind_the_grids_back_reorders_the_same_cards() {
    with_organize_of(12, |viewer| {
        let built_on_open = viewer.organize.cards.snapshot();
        let rendered_on_open = card_renders(viewer);

        assert!(move_page(viewer, 0, 2));
        switch_away_and_back(viewer);

        let mut expected = built_on_open.clone();
        let moved = expected.remove(0);
        expected.insert(2, moved);
        assert_eq!(viewer.organize.cards.snapshot(), expected);
        assert_eq!(
            card_renders(viewer),
            rendered_on_open,
            "no card re-rendered"
        );
        let mut order: Vec<u32> = (0..12).collect();
        order.remove(0);
        order.insert(2, 0);
        assert_order(viewer, &order);
    });
}

/// A content edit repaints pages without changing which pages are on the
/// grid, so the cards stay and only their pictures are asked for again.
#[gtk::test]
fn gtk_ui_a_repainted_grid_keeps_its_cards_and_renders_their_pictures_again() {
    with_organize_of(12, |viewer| {
        let built_on_open = viewer.organize.cards.snapshot();
        let rendered_on_open = render_count();

        invalidate_thumbnails(viewer);
        switch_away_and_back(viewer);

        assert_eq!(viewer.organize.cards.snapshot(), built_on_open);
        assert_eq!(
            render_count(),
            rendered_on_open + 1 + 12,
            "the block cover and every page card render from the new pixels"
        );
    });
}

#[gtk::test]
fn gtk_ui_importing_pages_keeps_the_cards_already_on_the_grid() {
    with_organize_of(12, |viewer| {
        let built_on_open = viewer.organize.cards.snapshot();
        let token = {
            let state = viewer.state.borrow();
            let session = state.session.as_ref().unwrap();
            crate::app::state::SessionToken {
                generation: state.generation,
                edit_revision: session.edit_revision,
            }
        };
        let sources = vec![crate::app::state::ImportedSource {
            id: ImportedDocumentId(7),
            document: pdf_manip::LopdfDocument::from_lopdf(lopdf::Document::new()),
            name: "source-7.pdf".to_owned(),
        }];
        let pages = vec![Page::imported(
            PageId(12),
            ImportedDocumentId(7),
            0,
            PageSize::A4,
            PageOrientation::Portrait,
            pdf_document::Rotation::None,
        )];

        super::import::apply_prepared(viewer, token, sources, pages);

        let cards = viewer.organize.cards.snapshot();
        assert_eq!(cards.len(), 13);
        assert_eq!(&cards[..12], &built_on_open[..]);
        assert_order(viewer, &(0..13).collect::<Vec<_>>());
    });
}

/// The real preview refresh behind a page op, on a document opened from a
/// file: the reopen lands, and the grid keeps every card and every picture
/// that the op did not change.
#[gtk::test]
fn gtk_ui_a_page_op_preview_keeps_the_grid_and_the_pictures_it_did_not_touch() {
    let window = FileDocument::new("organize-keeps-grid");
    window.open_file();
    let viewer = &window.built.viewer;
    show(viewer);
    viewer.organize.pages_toggle.set_active(true);
    let painted = || {
        viewer
            .organize
            .cards
            .snapshot()
            .iter()
            .all(|card| card.picture.paintable().is_some())
    };
    assert!(wait_until(painted), "every card gets its thumbnail");
    // Long enough for the pass after the first layout to have sharpened any
    // card the grid drew wider than its first render.
    pump_for(Duration::from_millis(500));
    let before = viewer.organize.cards.snapshot();
    assert!(before.len() > 1, "the sample has more than one page");
    let pictures: Vec<_> = before
        .iter()
        .map(|card| card.picture.paintable().unwrap())
        .collect();

    rotate_right_button(viewer, 0).emit_clicked();
    assert!(
        wait_until(|| !viewer.state.borrow().preview_refresh_in_flight && painted()),
        "the rotated page is rendered again once the reopen lands"
    );
    pump_for(Duration::from_millis(500));

    assert_eq!(viewer.organize.cards.snapshot(), before, "the same cards");
    for (card, picture) in before.iter().zip(&pictures).skip(1) {
        assert_eq!(
            card.picture.paintable().as_ref(),
            Some(picture),
            "a page the op did not turn keeps its picture"
        );
    }
}

/// A drag picked up before the background build finished builds the rest
/// first, so the empty space under the last row is the end of the document
/// by the time the page is dropped there.
#[gtk::test]
fn gtk_ui_a_drop_under_the_last_row_after_an_early_pick_up_lands_at_the_end() {
    with_organize_of(PAGES, |viewer| {
        assert!(viewer.organize.cards.len() < PAGES as usize);

        super::grid::drop::drag_started(viewer);
        assert!(drop_at_slot(viewer, 0, PAGES as usize), "the drop is taken");

        let mut expected: Vec<u32> = (1..PAGES).collect();
        expected.push(0);
        assert_order(viewer, &expected);
    });
}

/// A drop on the right half of the last card laid out, while cards built
/// after it have no place on screen yet, lands right after that card — where
/// the drop accent showed — not after cards the user has never seen.
#[gtk::test]
fn gtk_ui_a_drop_on_the_last_card_laid_out_lands_beside_it() {
    with_organize_of(PAGES, |viewer| {
        let grid = &viewer.organize.grid;
        lay_out(grid);
        let on_screen = viewer.organize.cards.len();
        // Cards built since the layout above: in the grid, not laid out.
        super::grid::complete_build(viewer);
        assert!(viewer.organize.cards.len() > on_screen);

        let last = grid
            .child_at_index(on_screen as i32 - 1)
            .unwrap()
            .allocation();
        let x = last.x() + last.width() * 3 / 4;
        let y = last.y() + last.height() / 2;
        assert!(handle_drop(
            viewer,
            &0u32.to_value(),
            f64::from(x),
            f64::from(y)
        ));

        let mut expected: Vec<u32> = (1..PAGES).collect();
        expected.insert(on_screen - 1, 0);
        assert_order(viewer, &expected);
    });
}

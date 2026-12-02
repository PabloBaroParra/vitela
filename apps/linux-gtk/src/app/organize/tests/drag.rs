//! A drag over the Pages grid as the user sees it: the accent the grid draws
//! while the page hovers, and where the page lands when it is dropped. The
//! two must agree wherever the pointer is — the accent is the only promise
//! the grid makes about the drop.
//!
//! The drag starts with the card's own `GtkDragSource` `prepare` signal,
//! emitted for real ([`pick_up`]); the rest goes through the two functions
//! the grid's `GtkDropTarget` calls — `highlight_slot` on `motion`,
//! `handle_drop` on `drop`. Emitting the target's signals needs a live
//! `GdkDrop`, which a `#[gtk::test]` cannot stage without a pointer grab.

use std::cell::RefCell;
use std::rc::Rc;

use super::grid::drop::highlight_slot;
use super::*;

/// More pages than the first batch builds, and a count no column count from
/// two to five divides, so the last row is part-filled.
const PAGES: u32 = 203;

/// A card is picked up, and the grid gets the layout a frame would give it.
fn drag_in(viewer: &Viewer) {
    pick_up(viewer, 0);
    lay_out(&viewer.organize.grid);
}

/// The insertion slot the accent shows after the pointer moves to `(x, y)`.
fn accent_at(viewer: &Viewer, x: f64, y: f64) -> usize {
    highlight_slot(viewer, &Rc::new(RefCell::new(None)), x, y);
    let cards = viewer.organize.cards.snapshot();
    cards
        .iter()
        .enumerate()
        .find_map(|(index, card)| {
            if card.root.has_css_class("organize-card-drop-before") {
                Some(index)
            } else if card.root.has_css_class("organize-card-drop-after") {
                Some(index + 1)
            } else {
                None
            }
        })
        .expect("the accent is on a card")
}

/// Drops page 0 at `(x, y)` and checks it landed in the slot the accent
/// showed there.
fn assert_lands_where_the_accent_showed(viewer: &Viewer, x: f64, y: f64) {
    let slot = accent_at(viewer, x, y);
    assert!(handle_drop(viewer, &0u32.to_value(), x, y));

    let mut expected: Vec<u32> = (1..PAGES).collect();
    // Page 0 leaves slot 0, so the slot the accent named is one place
    // earlier in the shortened list.
    expected.insert(slot - 1, 0);
    assert_eq!(page_ids_of(viewer), expected, "accent showed slot {slot}");
}

fn last_cell(viewer: &Viewer) -> gtk::Allocation {
    let grid = &viewer.organize.grid;
    grid.child_at_index(viewer.organize.cards.len() as i32 - 1)
        .expect("a last card")
        .allocation()
}

#[gtk::test]
fn gtk_ui_a_drop_on_the_last_cards_trailing_half_lands_where_the_accent_showed() {
    with_organize_of(PAGES, |viewer| {
        drag_in(viewer);
        let last = last_cell(viewer);
        let x = f64::from(last.x() + last.width() * 3 / 4);
        let y = f64::from(last.y() + last.height() / 2);

        assert_lands_where_the_accent_showed(viewer, x, y);
    });
}

#[gtk::test]
fn gtk_ui_a_drop_beside_the_last_card_lands_where_the_accent_showed() {
    with_organize_of(PAGES, |viewer| {
        drag_in(viewer);
        let last = last_cell(viewer);
        let x = f64::from(last.x() + last.width() + 10);
        let y = f64::from(last.y() + last.height() / 2);

        assert_lands_where_the_accent_showed(viewer, x, y);
    });
}

#[gtk::test]
fn gtk_ui_a_drop_below_every_row_lands_where_the_accent_showed() {
    with_organize_of(PAGES, |viewer| {
        drag_in(viewer);
        let last = last_cell(viewer);
        let y = f64::from(last.y() + last.height() + 10);

        assert_lands_where_the_accent_showed(viewer, 10.0, y);
    });
}

/// The drag itself finishes the build: picking a card up runs the card's
/// drag source `prepare`, which is wired to build the rest of the grid. Fails
/// if that wiring is removed, whatever the functions it calls do.
#[gtk::test]
fn gtk_ui_picking_a_card_up_mid_build_builds_every_card() {
    with_organize_of(PAGES, |viewer| {
        assert!(viewer.organize.cards.len() < PAGES as usize);

        pick_up(viewer, 0);

        assert_eq!(viewer.organize.cards.len(), PAGES as usize);
    });
}

/// Emits the drag source `prepare` of the card at `index`, as GTK does when
/// the user starts dragging it.
fn pick_up(viewer: &Viewer, index: usize) {
    let card = viewer.organize.cards.snapshot()[index].clone();
    let controllers = card.root.observe_controllers();
    let source = (0..controllers.n_items())
        .filter_map(|position| controllers.item(position))
        .find_map(|controller| controller.downcast::<gtk::DragSource>().ok())
        .expect("a card has a drag source");
    let _content: Option<gtk::gdk::ContentProvider> =
        source.emit_by_name("prepare", &[&0.0f64, &0.0f64]);
}

/// A card added mid-grid and not laid out yet — an undo that puts a deleted
/// page back, in the frame before the grid lays it out. The grid is read up
/// to that card, and wherever the pointer is, the page lands where the
/// accent showed.
#[gtk::test]
fn gtk_ui_a_card_not_laid_out_yet_keeps_the_accent_and_the_landing_together() {
    with_organize_of(12, |viewer| {
        delete_button(viewer, 5).emit_clicked();
        lay_out(&viewer.organize.grid);
        history_button(viewer, "Undo").emit_clicked();
        assert_eq!(page_ids_of(viewer), (0..12).collect::<Vec<_>>());

        // Over a card past the one not laid out: the grid is read only up to
        // that one, so this is "past the last card on screen".
        let later = viewer.organize.grid.child_at_index(9).unwrap().allocation();
        let (x, y) = (
            f64::from(later.x() + 1),
            f64::from(later.y() + later.height() / 2),
        );
        let slot = accent_at(viewer, x, y);
        assert!(handle_drop(viewer, &0u32.to_value(), x, y));

        let mut expected: Vec<u32> = (1..12).collect();
        expected.insert(slot - 1, 0);
        assert_eq!(page_ids_of(viewer), expected, "accent showed slot {slot}");
    });
}

/// A grid width the column count does not divide: GTK hands the leftover
/// pixels to the first cells of each row, so the cells of one homogeneous
/// grid are not all the same width. A drop below every row must still be
/// "after the last page", not after whichever card first came out a pixel
/// narrower.
#[gtk::test]
fn gtk_ui_a_drop_past_the_end_lands_last_whatever_the_grid_width() {
    for width in 801..=806 {
        with_organize_of(PAGES, |viewer| {
            pick_up(viewer, 0);
            let grid = &viewer.organize.grid;
            let (_, natural, _, _) = grid.measure(gtk::Orientation::Vertical, width);
            grid.allocate(width, natural.max(600), -1, None);
            let last = last_cell(viewer);
            let y = f64::from(last.y() + last.height() + 10);

            assert!(
                handle_drop(viewer, &0u32.to_value(), 10.0, y),
                "width {width}"
            );

            let mut expected: Vec<u32> = (1..PAGES).collect();
            expected.push(0);
            assert_eq!(page_ids_of(viewer), expected, "width {width}");
        });
    }
}

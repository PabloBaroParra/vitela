//! Where on the grid a drop lands: each card's cell as the pointer sees it,
//! the insertion slot under the pointer, and the move that slot asks for.
//! Pure geometry over [`CardRect`]s apart from [`card_rects`], which reads
//! them off the grid, so the slot rules are tested without a window.

use gtk::prelude::*;
use gtk::FlowBox;

/// One grid cell's place in the `FlowBox`, in the same coordinates a drop
/// reports its pointer in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CardRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// The cell of every card the grid has laid out, in `cards` order — which is
/// also the order the grid lays them out in, since
/// [`super::super::sort_position`] is what sorts it.
///
/// Stops at the first card not laid out yet: a card just added is on the
/// grid but not on screen until the next frame. Usually those are the last
/// cards (a background batch), but `build::reconcile` can add one mid-grid
/// (an undo that puts a deleted page back), and then for that frame the grid
/// is read only up to it. A slot read past it would be a place the user
/// cannot see — and the drop accent is drawn from these same cells, so
/// either way the drop lands where the accent showed.
///
/// "Not laid out" is read off the cell's size, not off a zero allocation: a
/// child GTK has never allocated reports a small placeholder box (a few
/// pixels at a negative offset), not an empty one. The grid is homogeneous,
/// so every laid-out cell has the first one's size — give or take the one
/// pixel GTK adds to the first cells of a row when the width does not divide
/// by the column count. Demanding an exact match there cut the read short at
/// the first narrower cell, and a drop past the end landed after it instead
/// (page moved "to the last position" landing third).
pub(super) fn card_rects(grid: &FlowBox) -> Vec<CardRect> {
    let mut rects = Vec::new();
    let mut index = 0;
    let mut cell_size = None;
    while let Some(child) = grid.child_at_index(index) {
        let allocation = child.allocation();
        let size = (allocation.width(), allocation.height());
        let (width, height) = *cell_size.get_or_insert(size);
        if size.0 <= 0 || size.1 <= 0 || (size.0 - width).abs() > 1 || (size.1 - height).abs() > 1 {
            break;
        }
        rects.push(CardRect {
            x: f64::from(allocation.x()),
            y: f64::from(allocation.y()),
            width: f64::from(allocation.width()),
            height: f64::from(allocation.height()),
        });
        index += 1;
    }
    rects
}

/// The insertion slot the pointer is over: `k` means "before the page at
/// `k`", `cells.len()` means "after the last page".
///
/// Rows are walked in layout order, so the first cell whose bottom edge is
/// below the pointer identifies the pointer's row, and the walk stops at the
/// end of that row — without that stop, a pointer resting in the right half
/// of a row's last card would be claimed again by the left half of the card
/// below it. The two readings are the same slot anyway ("after this row's
/// last" and "before the next row's first" are one position), which is what
/// makes the column gaps and the row gaps resolve without a special case.
///
/// A pointer below every row — the empty space under a part-filled last row —
/// is the "after the last card" slot, and is the reason a drop past the final
/// card is not simply dropped on the floor.
pub(super) fn slot_at(cells: &[CardRect], x: f64, y: f64) -> usize {
    let Some(first) = cells.iter().position(|cell| y < cell.y + cell.height) else {
        return cells.len();
    };
    let row = cells[first].y;
    let mut slot = first;
    for (index, cell) in cells.iter().enumerate().skip(first) {
        if cell.y > row {
            break;
        }
        if x < cell.x + cell.width / 2.0 {
            return index;
        }
        slot = index + 1;
    }
    slot
}

/// Where the page at `from` must be re-inserted for it to land in `slot` —
/// the `to` of `Command::MovePage`, which re-inserts into a page list one
/// shorter than the one the slot was read against.
///
/// `None` for the two slots that would not move it: its own, and the one
/// immediately after it.
pub(super) fn destination(from: usize, slot: usize, len: usize) -> Option<usize> {
    if from >= len || slot > len || slot == from || slot == from + 1 {
        return None;
    }
    Some(if slot > from { slot - 1 } else { slot })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three cards per row, 100 wide and 50 tall, with 10px of spacing —
    /// close enough to the real `FlowBox` layout that the gaps between
    /// columns and between rows are both real gaps.
    fn cells(count: usize) -> Vec<CardRect> {
        (0..count)
            .map(|index| CardRect {
                x: (index % 3) as f64 * 110.0,
                y: (index / 3) as f64 * 60.0,
                width: 100.0,
                height: 50.0,
            })
            .collect()
    }

    #[test]
    fn the_half_of_a_card_the_pointer_is_over_picks_the_side_it_lands_on() {
        let cells = cells(3);

        assert_eq!(slot_at(&cells, 10.0, 25.0), 0, "left half of the first");
        assert_eq!(slot_at(&cells, 90.0, 25.0), 1, "right half of the first");
        assert_eq!(slot_at(&cells, 120.0, 25.0), 1, "left half of the second");
        assert_eq!(slot_at(&cells, 200.0, 25.0), 2, "right half of the second");
    }

    #[test]
    fn the_space_between_two_columns_resolves_to_the_slot_between_them() {
        let cells = cells(3);

        // x = 105 is in neither card: it is the column spacing. Both
        // neighbours agree on what that position means.
        assert_eq!(slot_at(&cells, 105.0, 25.0), 1);
    }

    #[test]
    fn a_row_s_trailing_edge_and_the_next_row_s_leading_edge_are_one_slot() {
        let cells = cells(6);

        assert_eq!(slot_at(&cells, 290.0, 25.0), 3, "after the first row");
        assert_eq!(slot_at(&cells, 10.0, 85.0), 3, "before the second row");
        // The row spacing itself belongs to the row below it, which is the
        // same slot again.
        assert_eq!(slot_at(&cells, 10.0, 55.0), 3);
    }

    #[test]
    fn the_empty_space_past_the_last_card_is_the_end_of_the_list() {
        let cells = cells(4);

        assert_eq!(slot_at(&cells, 200.0, 85.0), 4, "beside the last card");
        assert_eq!(slot_at(&cells, 10.0, 400.0), 4, "well below every row");
        assert_eq!(slot_at(&[], 10.0, 10.0), 0, "an empty grid");
    }

    #[test]
    fn a_slot_becomes_the_move_s_destination_in_the_shortened_page_list() {
        assert_eq!(destination(0, 3, 3), Some(2), "to the very end");
        assert_eq!(destination(2, 0, 3), Some(0), "to the very front");
        assert_eq!(destination(0, 2, 3), Some(1));
        assert_eq!(destination(2, 1, 3), Some(1));
    }

    #[test]
    fn the_two_slots_that_would_not_move_a_page_are_refused() {
        assert_eq!(destination(1, 1, 3), None, "its own slot");
        assert_eq!(destination(1, 2, 3), None, "the slot just after it");
    }

    #[test]
    fn a_slot_or_page_outside_the_list_is_refused() {
        assert_eq!(destination(0, 4, 3), None);
        assert_eq!(destination(3, 0, 3), None);
    }
}

//! The arithmetic behind [`super::dispatch`]: which cards of a homogeneous
//! grid sit near the part of it on screen, nearest first. Pure, so the
//! order a pass asks in is tested without a window.

/// Cards rendered before the grid has any layout: four full rows.
pub(super) const FIRST_SCREEN_CARDS: usize = 4 * crate::app::organize::CARDS_PER_ROW as usize;

/// The part of the grid on screen, in rows of cards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::app::organize::grid) struct Window {
    /// Cards per row.
    pub(in crate::app::organize::grid) columns: usize,
    /// One row's height, spacing included.
    pub(in crate::app::organize::grid) row_height: f64,
    /// The visible stretch of the grid, in the grid's own coordinates.
    pub(in crate::app::organize::grid) top: f64,
    pub(in crate::app::organize::grid) bottom: f64,
}

/// The cards a pass should look at, in the order it should ask for them:
/// the rows on screen top to bottom, then one screen of rows below, then one
/// above, nearest first. Without a `window` (no layout yet) the first
/// [`FIRST_SCREEN_CARDS`].
pub(in crate::app::organize::grid) fn wanted(len: usize, window: Option<Window>) -> Vec<usize> {
    let Some(window) = window else {
        return (0..len.min(FIRST_SCREEN_CARDS)).collect();
    };
    let columns = window.columns.max(1);
    let rows = len.div_ceil(columns);
    if rows == 0 || window.row_height <= 0.0 {
        return Vec::new();
    }
    let row_at = |y: f64| ((y / window.row_height).floor().max(0.0) as usize).min(rows - 1);
    let first = row_at(window.top);
    let last = row_at((window.bottom - 1.0).max(window.top));
    let screen = last - first + 1;
    let below = (last + 1)..(last + 1 + screen).min(rows);
    let above = first.saturating_sub(screen)..first;
    (first..=last)
        .chain(below)
        .chain(above.rev())
        .flat_map(|row| row * columns..((row + 1) * columns).min(len))
        .collect()
}

/// How many screens of rows above and below the viewport keep their
/// pictures: past the screen [`wanted`] renders ahead on each side, so a
/// card is never emptied just before the pass would ask for it again.
const KEPT_SCREENS: usize = 3;

/// The cards whose pictures stay painted: the rows on screen and
/// [`KEPT_SCREENS`] screens of rows on each side. Everything outside is far
/// enough away to be emptied (`super::super::renders`). Without a `window`,
/// nothing is far: there is no viewport to measure from yet.
pub(in crate::app::organize::grid) fn kept(
    len: usize,
    window: Option<Window>,
) -> std::ops::Range<usize> {
    let Some(window) = window else {
        return 0..len;
    };
    let columns = window.columns.max(1);
    let rows = len.div_ceil(columns);
    if rows == 0 || window.row_height <= 0.0 {
        return 0..len;
    }
    let row_at = |y: f64| ((y / window.row_height).floor().max(0.0) as usize).min(rows - 1);
    let first = row_at(window.top);
    let last = row_at((window.bottom - 1.0).max(window.top));
    let margin = (last - first + 1) * KEPT_SCREENS;
    let from = first.saturating_sub(margin) * columns;
    let to = ((last + margin + 1) * columns).min(len);
    from..to
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Five cards a row, rows 100 tall, a 250-tall screen scrolled to `top`.
    fn at(top: f64) -> Option<Window> {
        Some(Window {
            columns: 5,
            row_height: 100.0,
            top,
            bottom: top + 250.0,
        })
    }

    fn rows(indices: &[usize]) -> Vec<usize> {
        let mut rows: Vec<usize> = Vec::new();
        for index in indices {
            let row = index / 5;
            if rows.last() != Some(&row) {
                rows.push(row);
            }
        }
        rows
    }

    #[test]
    fn before_any_layout_the_top_of_the_grid_is_wanted() {
        assert_eq!(
            wanted(1600, None),
            (0..FIRST_SCREEN_CARDS).collect::<Vec<_>>()
        );
        assert_eq!(wanted(3, None), vec![0, 1, 2]);
    }

    #[test]
    fn the_rows_on_screen_come_first_then_a_screen_below_then_a_screen_above() {
        // Rows 10, 11 and 12 are on screen (1000..1250).
        assert_eq!(
            rows(&wanted(1600, at(1000.0))),
            vec![10, 11, 12, 13, 14, 15, 9, 8, 7]
        );
    }

    #[test]
    fn nothing_far_from_the_viewport_is_wanted() {
        let indices = wanted(1600, at(1000.0));
        assert_eq!(indices.len(), 9 * 5);
        assert!(indices.iter().all(|&index| (35..80).contains(&index)));
    }

    #[test]
    fn the_top_of_the_grid_has_nothing_above_it() {
        assert_eq!(rows(&wanted(1600, at(0.0))), vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn a_part_filled_last_row_wants_only_the_cards_it_has() {
        // 12 cards: rows 0, 1 and the two-card row 2.
        let indices = wanted(12, at(0.0));
        assert_eq!(indices, (0..12).collect::<Vec<_>>());
    }

    #[test]
    fn pictures_are_kept_three_screens_either_side_of_the_viewport() {
        // Rows 10, 11 and 12 on screen: rows 1..=21 are kept.
        assert_eq!(kept(1600, at(1000.0)), 5..110);
    }

    #[test]
    fn everything_wanted_is_kept() {
        let kept = kept(1600, at(1000.0));
        assert!(wanted(1600, at(1000.0))
            .iter()
            .all(|index| kept.contains(index)));
    }

    #[test]
    fn the_kept_band_stops_at_both_ends_of_the_grid() {
        assert_eq!(kept(1600, at(0.0)), 0..60);
        assert_eq!(kept(12, at(5000.0)), 0..12);
    }

    #[test]
    fn without_a_layout_nothing_is_far() {
        assert_eq!(kept(1600, None), 0..1600);
    }

    #[test]
    fn a_window_scrolled_past_the_end_still_wants_the_last_rows() {
        let indices = wanted(12, at(5000.0));
        assert_eq!(rows(&indices), vec![2, 1]);
    }
}

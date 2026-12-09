//! Which rows of the page rail get a thumbnail: the rows on screen first,
//! then a few below and above, and nothing further away.
//!
//! Pure arithmetic over row indices and row bounds, apart from the widgets,
//! so the decisions a 1600-page rail lives on can be tested without GTK.

use std::ops::Range;

/// Rows rendered before the rail has been laid out: a rail opens at its top.
pub(super) const FIRST_ROWS: usize = 6;

/// Rows rendered beyond each end of the visible ones, so a short scroll finds
/// them painted.
pub(super) const MARGIN_ROWS: usize = 3;

/// Rows beyond each end of the visible ones whose thumbnail stays on screen.
/// Further than this a row goes back to its placeholder, so a long scroll
/// does not keep every page's pixels alive.
pub(super) const KEPT_ROWS: usize = 12;

/// The rows to render, nearest first: the visible ones top to bottom, then
/// the margin, alternating below and above. Before the rail has a layout
/// (`visible` is `None`), the first [`FIRST_ROWS`].
pub(super) fn wanted(count: usize, visible: Option<(usize, usize)>) -> Vec<usize> {
    let Some((first, last)) = clamp(count, visible) else {
        return (0..count.min(FIRST_ROWS)).collect();
    };
    let mut rows: Vec<usize> = (first..=last).collect();
    for step in 1..=MARGIN_ROWS {
        if last + step < count {
            rows.push(last + step);
        }
        if let Some(above) = first.checked_sub(step) {
            rows.push(above);
        }
    }
    rows
}

/// The rows whose thumbnail may stay on screen.
pub(super) fn kept(count: usize, visible: Option<(usize, usize)>) -> Range<usize> {
    match clamp(count, visible) {
        None => 0..count.min(FIRST_ROWS + KEPT_ROWS),
        Some((first, last)) => first.saturating_sub(KEPT_ROWS)..(last + KEPT_ROWS + 1).min(count),
    }
}

/// The first and last of `count` rows that overlap `[top, bottom)`, where
/// `bounds(i)` is row `i`'s `(top, bottom)` and rows stack downwards. Two
/// binary searches: the rail asks on every scroll tick, and a long document
/// has thousands of rows.
///
/// Past the last row (a window below every row laid out so far), the last
/// row.
pub(super) fn visible(
    count: usize,
    bounds: impl Fn(usize) -> (f64, f64),
    top: f64,
    bottom: f64,
) -> Option<(usize, usize)> {
    if count == 0 {
        return None;
    }
    let first = partition_point(count, |row| bounds(row).1 <= top).min(count - 1);
    let last = partition_point(count, |row| bounds(row).0 < bottom)
        .saturating_sub(1)
        .max(first);
    Some((first, last))
}

/// `visible` inside `count` rows: a range reported for a longer rail (the
/// document shrank since) is cut down rather than trusted.
fn clamp(count: usize, visible: Option<(usize, usize)>) -> Option<(usize, usize)> {
    let (first, last) = visible?;
    let last = last.min(count.checked_sub(1)?);
    Some((first.min(last), last))
}

/// The first index in `0..count` for which `before` is false, `before` being
/// true for a prefix and false after it.
fn partition_point(count: usize, before: impl Fn(usize) -> bool) -> usize {
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = low + (high - low) / 2;
        if before(middle) {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rows 100 tall with 10 between them.
    fn bounds(row: usize) -> (f64, f64) {
        let top = row as f64 * 110.0;
        (top, top + 100.0)
    }

    #[test]
    fn the_rows_in_the_window_are_the_visible_ones() {
        assert_eq!(visible(1600, bounds, 0.0, 300.0), Some((0, 2)));
        // A window starting in the gap below row 0 starts at row 1.
        assert_eq!(visible(1600, bounds, 105.0, 300.0), Some((1, 2)));
        assert_eq!(
            visible(1600, bounds, 110_000.0, 110_200.0),
            Some((1000, 1001))
        );
    }

    #[test]
    fn a_window_past_every_row_is_the_last_row() {
        assert_eq!(visible(3, bounds, 5000.0, 5300.0), Some((2, 2)));
        assert_eq!(visible(0, bounds, 0.0, 300.0), None);
    }

    #[test]
    fn a_long_rail_renders_only_the_visible_rows_and_a_small_margin() {
        let rows = wanted(1600, Some((800, 803)));

        assert_eq!(&rows[..4], &[800, 801, 802, 803], "on screen first");
        assert_eq!(rows.len(), 4 + 2 * MARGIN_ROWS);
        assert!(rows.iter().all(|&row| (797..=806).contains(&row)));
    }

    #[test]
    fn the_margin_stops_at_the_ends_of_the_rail() {
        assert_eq!(wanted(5, Some((0, 1))), vec![0, 1, 2, 3, 4]);
        assert_eq!(wanted(3, Some((2, 2))), vec![2, 1, 0]);
    }

    #[test]
    fn before_a_layout_the_top_rows_are_rendered() {
        assert_eq!(wanted(1600, None), (0..FIRST_ROWS).collect::<Vec<_>>());
        assert_eq!(wanted(2, None), vec![0, 1]);
    }

    #[test]
    fn a_range_from_a_longer_rail_is_cut_down() {
        assert_eq!(wanted(2, Some((5, 9))), vec![1, 0]);
        assert_eq!(kept(2, Some((5, 9))), 0..2);
        assert_eq!(wanted(0, Some((0, 0))), Vec::<usize>::new());
    }

    #[test]
    fn the_kept_rows_reach_further_than_the_rendered_ones() {
        assert_eq!(kept(1600, Some((800, 803))), 788..816);
        assert_eq!(kept(1600, Some((0, 3))), 0..16);
        assert_eq!(kept(1600, None), 0..FIRST_ROWS + KEPT_ROWS);
    }
}

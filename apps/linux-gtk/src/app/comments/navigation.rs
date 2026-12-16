//! ‹ › through the comments (comments panel spec §3.4a): which thread a
//! step lands on. Kept free of widgets so the rules can be tested alone.

/// Which way a step goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Next,
    Previous,
}

/// The index a step from `focused` lands on among threads whose anchors
/// (canvas content y, in column order) are `anchors`; `None` when there are
/// none.
///
/// From a focused thread the step is to its neighbour in column order,
/// wrapping at both ends. With none focused it starts from where the reader
/// is: › goes to the first thread anchored at or below `viewport_top`, ‹ to
/// the last one above it — wrapping when there is no such thread.
pub(crate) fn step(
    anchors: &[f64],
    focused: Option<usize>,
    viewport_top: f64,
    direction: Direction,
) -> Option<usize> {
    let count = anchors.len();
    if count == 0 {
        return None;
    }
    if let Some(index) = focused.filter(|&index| index < count) {
        return Some(match direction {
            Direction::Next => (index + 1) % count,
            Direction::Previous => (index + count - 1) % count,
        });
    }
    match direction {
        Direction::Next => anchors
            .iter()
            .position(|&anchor| anchor >= viewport_top)
            .or(Some(0)),
        Direction::Previous => anchors
            .iter()
            .rposition(|&anchor| anchor < viewport_top)
            .or(Some(count - 1)),
    }
}

/// "Comment X of N": the 1-based position shown for `focused`, if any.
pub(crate) fn position(focused: Option<usize>, count: usize) -> Option<(usize, usize)> {
    focused
        .filter(|&index| index < count)
        .map(|index| (index + 1, count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::{Next, Previous};

    const ANCHORS: [f64; 4] = [100.0, 900.0, 1500.0, 2400.0];

    #[test]
    fn no_threads_go_nowhere() {
        assert_eq!(step(&[], None, 0.0, Next), None);
        assert_eq!(step(&[], Some(0), 0.0, Previous), None);
    }

    #[test]
    fn a_focused_thread_steps_to_its_neighbour() {
        assert_eq!(step(&ANCHORS, Some(1), 0.0, Next), Some(2));
        assert_eq!(step(&ANCHORS, Some(1), 0.0, Previous), Some(0));
    }

    #[test]
    fn steps_wrap_at_both_ends() {
        assert_eq!(step(&ANCHORS, Some(3), 0.0, Next), Some(0));
        assert_eq!(step(&ANCHORS, Some(0), 0.0, Previous), Some(3));
    }

    #[test]
    fn a_focus_past_the_end_counts_as_none() {
        assert_eq!(step(&ANCHORS, Some(7), 1000.0, Next), Some(2));
    }

    #[test]
    fn with_nothing_focused_next_goes_to_the_first_thread_from_the_viewport() {
        assert_eq!(step(&ANCHORS, None, 1000.0, Next), Some(2));
        assert_eq!(
            step(&ANCHORS, None, 900.0, Next),
            Some(1),
            "at the top edge"
        );
        assert_eq!(step(&ANCHORS, None, 0.0, Next), Some(0));
    }

    #[test]
    fn with_nothing_focused_previous_goes_to_the_last_thread_above_it() {
        assert_eq!(step(&ANCHORS, None, 1000.0, Previous), Some(1));
        assert_eq!(step(&ANCHORS, None, 900.0, Previous), Some(0));
    }

    #[test]
    fn with_nothing_focused_a_step_past_every_thread_wraps() {
        assert_eq!(step(&ANCHORS, None, 5000.0, Next), Some(0));
        assert_eq!(step(&ANCHORS, None, 50.0, Previous), Some(3));
    }

    /// The step follows the column, not the anchors' heights: where a card
    /// sits can disagree with its order (an anchor off the canvas takes the
    /// one before it).
    #[test]
    fn steps_follow_column_order_not_height() {
        let anchors = [500.0, 200.0, 800.0];
        assert_eq!(step(&anchors, Some(0), 0.0, Next), Some(1));
        assert_eq!(step(&anchors, None, 300.0, Next), Some(0));
    }

    #[test]
    fn the_position_is_one_based() {
        assert_eq!(position(Some(0), 4), Some((1, 4)));
        assert_eq!(position(Some(3), 4), Some((4, 4)));
        assert_eq!(position(None, 4), None);
        assert_eq!(position(Some(4), 4), None);
    }
}

//! Where each card goes in the column: beside its anchor, never on top of
//! another card (comments panel spec §3.1). Kept free of widgets so the
//! rules can be tested on their own.

/// The top of every card, in the same coordinates as `anchors`.
///
/// `anchors[i]` is where card `i` would like its top to be and `heights[i]`
/// how tall it is; the cards keep their order (the column's page order),
/// and each one sits at least `gap` below the one before it.
///
/// With nothing focused, each card is pushed down just far enough to clear
/// the card above it. With a card focused, that card sits exactly at its
/// anchor — the cards below it are pushed down from it, and the cards above
/// it are pushed *up* as far as they must to clear it (Google Docs).
pub(crate) fn place(
    anchors: &[f64],
    heights: &[f64],
    focused: Option<usize>,
    gap: f64,
) -> Vec<f64> {
    let count = anchors.len().min(heights.len());
    let focused = focused.filter(|&index| index < count);
    let mut tops: Vec<f64> = Vec::with_capacity(count);
    // The bottom of the card above, gap included.
    let mut floor = f64::NEG_INFINITY;
    for (index, (&anchor, &height)) in anchors.iter().zip(heights).enumerate() {
        // The focused card is placed by its anchor alone.
        let top = if Some(index) == focused {
            anchor
        } else {
            anchor.max(floor)
        };
        tops.push(top);
        floor = top + height + gap;
    }
    if let Some(focus) = focused {
        // Above the focus: up from it, each card no lower than the room the
        // one below it leaves.
        for index in (0..focus).rev() {
            let limit = tops[index + 1] - heights[index] - gap;
            tops[index] = tops[index].min(limit);
        }
    }
    tops
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAP: f64 = 8.0;

    /// No two cards share a pixel, and each keeps `gap` from the next.
    fn assert_apart(tops: &[f64], heights: &[f64]) {
        for index in 1..tops.len() {
            assert!(
                tops[index] >= tops[index - 1] + heights[index - 1] + GAP - 1e-9,
                "card {index} overlaps the one above: {tops:?}"
            );
        }
    }

    #[test]
    fn cards_far_apart_sit_at_their_anchors() {
        let tops = place(&[0.0, 200.0, 500.0], &[50.0, 50.0, 50.0], None, GAP);
        assert_eq!(tops, vec![0.0, 200.0, 500.0]);
    }

    #[test]
    fn a_card_that_would_overlap_is_pushed_down() {
        let heights = [100.0, 60.0, 60.0];
        let tops = place(&[0.0, 40.0, 50.0], &heights, None, GAP);
        assert_eq!(tops, vec![0.0, 108.0, 176.0]);
        assert_apart(&tops, &heights);
    }

    #[test]
    fn order_is_kept_even_when_an_anchor_is_higher_than_the_one_before() {
        // Anchors out of order (one off the canvas takes the one before it).
        let heights = [40.0, 40.0];
        let tops = place(&[300.0, 100.0], &heights, None, GAP);
        assert_eq!(tops, vec![300.0, 348.0]);
    }

    #[test]
    fn the_focused_card_sits_exactly_at_its_anchor() {
        let heights = [100.0, 60.0, 60.0];
        let tops = place(&[0.0, 40.0, 50.0], &heights, Some(1), GAP);
        assert_eq!(tops[1], 40.0);
        assert_apart(&tops, &heights);
    }

    #[test]
    fn cards_above_the_focus_are_pushed_up_to_clear_it() {
        let heights = [100.0, 60.0, 60.0];
        let tops = place(&[0.0, 40.0, 50.0], &heights, Some(1), GAP);
        assert_eq!(tops, vec![-68.0, 40.0, 108.0]);
    }

    #[test]
    fn a_push_up_cascades_through_every_card_above() {
        let heights = [30.0, 30.0, 30.0];
        let tops = place(&[0.0, 10.0, 20.0], &heights, Some(2), GAP);
        assert_eq!(tops, vec![-56.0, -18.0, 20.0]);
        assert_apart(&tops, &heights);
    }

    #[test]
    fn cards_above_with_room_to_spare_stay_where_they_were() {
        let heights = [30.0, 30.0];
        let tops = place(&[0.0, 500.0], &heights, Some(1), GAP);
        assert_eq!(tops, vec![0.0, 500.0]);
    }

    #[test]
    fn focusing_the_first_or_last_card_is_like_no_focus_below_it() {
        let heights = [50.0, 50.0, 50.0];
        let anchors = [10.0, 20.0, 30.0];
        assert_eq!(
            place(&anchors, &heights, Some(0), GAP),
            place(&anchors, &heights, None, GAP)
        );
        let last = place(&anchors, &heights, Some(2), GAP);
        assert_eq!(last[2], 30.0);
        assert_apart(&last, &heights);
    }

    #[test]
    fn a_focus_out_of_range_counts_as_none() {
        let heights = [50.0, 50.0];
        assert_eq!(
            place(&[0.0, 0.0], &heights, Some(9), GAP),
            place(&[0.0, 0.0], &heights, None, GAP)
        );
    }

    #[test]
    fn nothing_to_place_places_nothing() {
        assert!(place(&[], &[], Some(0), GAP).is_empty());
    }

    /// A deterministic sweep of crowded layouts: whatever the anchors,
    /// heights and focus, no two cards overlap and the focus is aligned.
    #[test]
    fn no_layout_ever_overlaps() {
        let mut seed = 0x2545_f491_u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..500 {
            let count = (next() % 12) as usize + 1;
            let anchors: Vec<f64> = (0..count).map(|_| (next() % 900) as f64).collect();
            let heights: Vec<f64> = (0..count).map(|_| (next() % 150 + 20) as f64).collect();
            let focus = (next() % (count as u64 + 1)) as usize;
            let focused = (focus < count).then_some(focus);
            let tops = place(&anchors, &heights, focused, GAP);
            assert_eq!(tops.len(), count);
            assert_apart(&tops, &heights);
            if let Some(focus) = focused {
                assert_eq!(tops[focus], anchors[focus]);
            }
        }
    }
}

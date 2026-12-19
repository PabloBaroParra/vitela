//! Where each card goes in the column: beside its anchor, never on top of
//! another card (comments panel spec §3.1), each page's cards under a
//! heading of their own (issue #914). Kept free of widgets so the rules
//! can be tested on their own.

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

/// One thing the column places: a page's heading, or a shown card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    /// The heading over `count` shown cards of `page` (issue #914).
    Heading { page: usize, count: usize },
    /// The shown card at this position among the shown cards.
    Card(usize),
}

/// The column's items for shown cards on `pages` (each card's page, in
/// column order): a heading before the first card of each page, counting
/// that page's cards. A page with no shown card has no heading.
pub(crate) fn items(pages: &[usize]) -> Vec<Item> {
    let mut items = Vec::with_capacity(pages.len() * 2);
    let mut index = 0;
    while index < pages.len() {
        let page = pages[index];
        let count = pages[index..].iter().take_while(|&&p| p == page).count();
        items.push(Item::Heading { page, count });
        items.extend((index..index + count).map(Item::Card));
        index += count;
    }
    items
}

/// The top of every item in `items`, as [`place`] puts them.
///
/// A card wants its anchor (`anchors[i]`, `heights[i]` for shown card `i`);
/// a heading `heading_height` tall wants the room just above the card it
/// heads, so that card is not pushed off its anchor by it. Where that room
/// is taken (a crowded stretch), the heading is pushed down as a card
/// would be. `focused` is the focused card's position among the shown
/// ones: that card sits exactly at its anchor, and the items above it —
/// its heading too — are pushed up to clear it.
pub(crate) fn place_items(
    items: &[Item],
    anchors: &[f64],
    heights: &[f64],
    heading_height: f64,
    focused: Option<usize>,
    gap: f64,
) -> Vec<f64> {
    let mut wanted = Vec::with_capacity(items.len());
    let mut tall = Vec::with_capacity(items.len());
    for (at, item) in items.iter().enumerate() {
        match *item {
            Item::Card(card) => {
                wanted.push(anchors.get(card).copied().unwrap_or(0.0));
                tall.push(heights.get(card).copied().unwrap_or(0.0));
            }
            Item::Heading { .. } => {
                let below = items[at + 1..].iter().find_map(|item| match item {
                    Item::Card(card) => anchors.get(*card).copied(),
                    Item::Heading { .. } => None,
                });
                wanted.push(below.unwrap_or(0.0) - heading_height - gap);
                tall.push(heading_height);
            }
        }
    }
    let focused = focused.and_then(|card| items.iter().position(|item| *item == Item::Card(card)));
    place(&wanted, &tall, focused, gap)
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

    const HEADING: f64 = 24.0;

    #[test]
    fn each_page_gets_one_heading_counting_its_cards() {
        use Item::{Card, Heading};
        assert_eq!(
            items(&[0, 0, 2, 5, 5, 5]),
            vec![
                Heading { page: 0, count: 2 },
                Card(0),
                Card(1),
                Heading { page: 2, count: 1 },
                Card(2),
                Heading { page: 5, count: 3 },
                Card(3),
                Card(4),
                Card(5),
            ]
        );
    }

    #[test]
    fn no_shown_card_no_heading() {
        assert!(items(&[]).is_empty());
    }

    #[test]
    fn a_heading_takes_the_room_above_its_card_and_leaves_the_card_at_its_anchor() {
        let items = items(&[0, 1]);
        let tops = place_items(&items, &[100.0, 900.0], &[50.0, 50.0], HEADING, None, GAP);
        // Heading, card, heading, card.
        assert_eq!(tops, vec![68.0, 100.0, 868.0, 900.0]);
    }

    #[test]
    fn cards_with_room_to_spare_sit_where_they_would_without_headings() {
        let pages = [0, 0, 1, 2];
        let anchors = [100.0, 300.0, 900.0, 1700.0];
        let heights = [60.0, 60.0, 60.0, 60.0];
        let items = items(&pages);
        let tops = place_items(&items, &anchors, &heights, HEADING, None, GAP);
        let cards: Vec<f64> = items
            .iter()
            .zip(&tops)
            .filter(|(item, _)| matches!(item, Item::Card(_)))
            .map(|(_, &top)| top)
            .collect();
        assert_eq!(cards, place(&anchors, &heights, None, GAP));
    }

    #[test]
    fn a_crowded_heading_is_pushed_down_and_the_cards_below_with_it() {
        // Page 0's card ends at 150 + GAP; page 1's heading wants 112.
        let items = items(&[0, 1]);
        let tops = place_items(&items, &[100.0, 144.0], &[50.0, 50.0], HEADING, None, GAP);
        assert_eq!(tops, vec![68.0, 100.0, 158.0, 190.0]);
    }

    #[test]
    fn the_focused_card_keeps_its_anchor_and_pushes_its_heading_up() {
        let items = items(&[0, 1]);
        let heights = [50.0, 50.0];
        let tops = place_items(&items, &[100.0, 144.0], &heights, HEADING, Some(1), GAP);
        assert_eq!(tops[3], 144.0, "the focused card is at its anchor");
        assert_eq!(tops[2], 144.0 - GAP - HEADING, "its heading right above");
        assert_eq!(tops[1], tops[2] - GAP - 50.0, "and the card above that");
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

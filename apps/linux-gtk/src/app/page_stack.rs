//! The vertical stacking of a document's pages: each page's logical height
//! and where its top edge sits in the page column, and the scroll-offset
//! queries the viewport runs against them on every tick.
//!
//! Pages stack top to bottom with [`PAGE_GAP`] between neighbours, so page
//! `i` occupies `[top(i), top(i) + height(i)]`. The tops are prefix sums kept
//! beside the heights, which makes [`PageStack::top`] O(1) and lets
//! [`PageStack::visible_range`] and [`PageStack::reading_position`] binary
//! search instead of walking every page — the difference between a scroll
//! tick that costs the same on a 3-page and a 3000-page document, and one
//! that does not.
//!
//! Heights are logical pixels and never negative (a page box is at least one
//! pixel tall), so both page tops and page bottoms are non-decreasing down
//! the stack. The binary searches rely on that.

use super::PAGE_GAP;

/// Page heights plus their cumulative tops, owned together so they can never
/// drift: there is deliberately no `&mut` access to either vector, and every
/// mutation recomputes the tops it invalidates.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PageStack {
    heights: Vec<i32>,
    /// `tops[i]` is the top edge of page `i`; one entry longer than
    /// `heights`, the last being the top a page appended next would get.
    /// `tops[0]` is always `0.0`, so `tops` is never empty.
    tops: Vec<f64>,
}

impl Default for PageStack {
    fn default() -> Self {
        Self::from_heights(Vec::new())
    }
}

impl PageStack {
    pub(crate) fn from_heights(heights: Vec<i32>) -> Self {
        let mut stack = Self {
            heights,
            tops: Vec::new(),
        };
        stack.recompute_tops_from(0);
        stack
    }

    pub(crate) fn push(&mut self, height: i32) {
        let top = self.tops[self.heights.len()];
        self.heights.push(height);
        self.tops.push(next_top(top, height));
    }

    /// Changes the height of each `(index, height)` page — a later entry for
    /// the same page wins — and re-stacks once, from the highest page
    /// changed: a turn of a few pages laid out in place, without rebuilding
    /// the whole stack or re-stacking once per page.
    ///
    /// # Panics
    ///
    /// If an index is out of bounds, like slice indexing.
    pub(crate) fn set_heights(&mut self, changes: impl IntoIterator<Item = (usize, i32)>) {
        let mut first = None::<usize>;
        for (index, height) in changes {
            self.heights[index] = height;
            first = Some(first.map_or(index, |first| first.min(index)));
        }
        if let Some(first) = first {
            self.recompute_tops_from(first);
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.heights.len()
    }

    pub(crate) fn height(&self, index: usize) -> Option<i32> {
        self.heights.get(index).copied()
    }

    /// Distance from the top of the page column to the top of `page_index`:
    /// each page above contributes its height plus the inter-page gap. An
    /// index past the end yields the top a page appended next would get.
    pub(crate) fn top(&self, page_index: usize) -> f64 {
        self.tops[page_index.min(self.heights.len())]
    }

    /// The first and last page intersecting the viewport
    /// `[viewport_top, viewport_top + viewport_height]`, edges inclusive, or
    /// `None` when no page does. The height is clamped to at least one pixel.
    pub(crate) fn visible_range(
        &self,
        viewport_top: f64,
        viewport_height: f64,
    ) -> Option<(usize, usize)> {
        let viewport_bottom = viewport_top + viewport_height.max(1.0);
        let bottom = |index: usize| self.tops[index] + f64::from(self.heights[index]);
        // A page is visible when `bottom >= viewport_top && top <= viewport_bottom`.
        // Bottoms are non-decreasing, so the pages failing the first test are
        // a prefix; tops are non-decreasing, so the pages passing the second
        // are a prefix too. The visible pages are what lies between.
        //
        // A NaN viewport intersects nothing on either path: `bottom < NaN`
        // fails everywhere (first = 0) but so does `top <= NaN` (none left).
        let first = partition_index(self.heights.len(), |index| bottom(index) < viewport_top);
        let past_last =
            self.tops[..self.heights.len()].partition_point(|top| *top <= viewport_bottom);
        (first < past_last).then(|| (first, past_last - 1))
    }

    /// The page-relative reading position `offset` corresponds to.
    pub(crate) fn reading_position(&self, offset: f64) -> ReadingPosition {
        let Some(last) = self.heights.len().checked_sub(1) else {
            // A document with no pages has nowhere to be.
            return ReadingPosition {
                page_index: 0,
                fraction: 0.0,
            };
        };
        // The first page whose *next* top lies past `offset`. A NaN offset
        // counts as past every top, so it falls through to the last page
        // exactly as a linear walk testing `offset < next_top` would.
        //
        // The last page absorbs anything past its own top: an offset can sit
        // below the final page when the viewport is taller than what is left
        // to scroll, and there is no later page to attribute it to.
        let page_index = self.tops[1..]
            .partition_point(|next_top| *next_top <= offset || offset.is_nan())
            .min(last);
        let top = self.tops[page_index];
        let height = f64::from(self.heights[page_index]);
        let fraction = if height > 0.0 {
            ((offset - top) / height).clamp(0.0, 1.0)
        } else {
            0.0
        };
        ReadingPosition {
            page_index,
            fraction,
        }
    }

    /// The scroll offset that puts `position` back under the viewport's top
    /// edge against this stacking — the inverse of [`Self::reading_position`].
    ///
    /// A `page_index` past the end resolves to the top of the document rather
    /// than to the last page: it means the rebuild produced *fewer* pages than
    /// the position was taken against, and guessing at a substitute page would
    /// silently land the user somewhere they never were.
    pub(crate) fn position_offset(&self, position: ReadingPosition) -> f64 {
        let Some(height) = self.height(position.page_index) else {
            return 0.0;
        };
        self.top(position.page_index) + position.fraction * f64::from(height)
    }

    fn recompute_tops_from(&mut self, index: usize) {
        self.tops.truncate(index + 1);
        if self.tops.is_empty() {
            self.tops.push(0.0);
        }
        debug_assert_eq!(self.tops.len(), index + 1);
        self.tops.reserve(self.heights.len() + 1 - self.tops.len());
        for height in &self.heights[index..] {
            let top = self.tops[self.tops.len() - 1];
            self.tops.push(next_top(top, *height));
        }
    }
}

/// The top of the page below one at `top` that is `height` tall, associated
/// as `(top + height) + gap` — the same order a linear walk adds them in.
fn next_top(top: f64, height: i32) -> f64 {
    top + f64::from(height) + f64::from(PAGE_GAP)
}

/// `partition_point` over `0..len` for a predicate that holds on a prefix.
fn partition_index(len: usize, mut pred: impl FnMut(usize) -> bool) -> usize {
    let (mut low, mut high) = (0, len);
    while low < high {
        let middle = low + (high - low) / 2;
        if pred(middle) {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low
}

/// Where the user is reading, as a page plus how far into that page the
/// viewport's top edge sits.
///
/// Deliberately *not* a raw scroll offset. An offset only means something
/// against one particular [`PageStack`], and the two moments that need to
/// survive a rebuild — `write::refresh_preview` re-showing the same document —
/// are exactly the moments those heights are recomputed. Expressed this way
/// the position stays meaningful across a zoom change too, which a pixel
/// offset does not.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct ReadingPosition {
    pub(crate) page_index: usize,
    /// How far down that page the viewport's top edge sits, `0.0` at its top
    /// edge and `1.0` at its bottom. Clamped, so an offset that landed in the
    /// gap *between* two pages reads as the bottom of the earlier one.
    pub(crate) fraction: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- reference: the linear walks this type replaced ---------------------

    fn linear_visible_range(
        page_heights: &[i32],
        viewport_top: f64,
        viewport_height: f64,
    ) -> Option<(usize, usize)> {
        let viewport_bottom = viewport_top + viewport_height.max(1.0);
        let mut page_top = 0.0;
        let mut first = None;
        let mut last = 0;
        for (index, height) in page_heights.iter().enumerate() {
            let page_bottom = page_top + f64::from(*height);
            if page_bottom >= viewport_top && page_top <= viewport_bottom {
                first.get_or_insert(index);
                last = index;
            }
            page_top = page_bottom + f64::from(PAGE_GAP);
        }
        first.map(|first| (first, last))
    }

    fn linear_page_top(page_heights: &[i32], page_index: usize) -> f64 {
        page_heights
            .iter()
            .take(page_index)
            .map(|height| f64::from(*height) + f64::from(PAGE_GAP))
            .sum()
    }

    fn linear_reading_position(page_heights: &[i32], offset: f64) -> ReadingPosition {
        let mut top = 0.0;
        for (page_index, height) in page_heights.iter().enumerate() {
            let height = f64::from(*height);
            let next_top = top + height + f64::from(PAGE_GAP);
            if offset < next_top || page_index + 1 == page_heights.len() {
                let fraction = if height > 0.0 {
                    ((offset - top) / height).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                return ReadingPosition {
                    page_index,
                    fraction,
                };
            }
            top = next_top;
        }
        ReadingPosition {
            page_index: 0,
            fraction: 0.0,
        }
    }

    /// A small deterministic generator, so the "randomized" cases are the
    /// same on every run and a failure reproduces.
    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            self.0 >> 33
        }

        fn below(&mut self, bound: u64) -> u64 {
            self.next() % bound
        }
    }

    /// Height sets covering the shapes that matter: empty, single, uniform,
    /// zero-height pages, and mixed sizes.
    fn height_sets() -> Vec<Vec<i32>> {
        let mut sets = vec![
            vec![],
            vec![100],
            vec![0],
            vec![0, 0, 0],
            vec![100, 100, 100],
            vec![100, 0, 100, 0, 0, 50],
            vec![1, 1, 1, 1, 1, 1, 1],
            vec![842; 40],
        ];
        let mut rng = Lcg(0x5eed);
        for _ in 0..40 {
            let len = rng.below(30) as usize;
            sets.push(
                (0..len)
                    .map(|_| match rng.below(5) {
                        0 => 0,
                        1 => 1 + rng.below(3) as i32,
                        _ => rng.below(2_000) as i32,
                    })
                    .collect(),
            );
        }
        sets
    }

    /// Offsets probing every page edge, the middle of every gap, just either
    /// side of each, plus negative, past-the-end and non-finite values.
    fn probe_offsets(heights: &[i32], rng: &mut Lcg) -> Vec<f64> {
        let mut offsets = vec![
            0.0,
            -0.5,
            -1.0,
            -1_000.0,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
        ];
        let total = linear_page_top(heights, heights.len());
        offsets.extend([total, total + 1.0, total + 10_000.0]);
        let mut top = 0.0;
        for height in heights {
            let bottom = top + f64::from(*height);
            let gap_middle = bottom + f64::from(PAGE_GAP) / 2.0;
            for edge in [top, bottom, gap_middle] {
                offsets.extend([edge - 0.5, edge, edge + 0.5]);
            }
            top = bottom + f64::from(PAGE_GAP);
        }
        for _ in 0..20 {
            offsets.push(rng.below(total as u64 + 200) as f64 - 100.0 + 0.25);
        }
        offsets
    }

    // --- equivalence with the linear reference ------------------------------

    #[test]
    fn visible_range_matches_the_linear_walk_everywhere() {
        let mut rng = Lcg(7);
        let viewport_heights = [
            0.0,
            -5.0,
            0.5,
            1.0,
            f64::from(PAGE_GAP) / 2.0,
            20.0,
            600.0,
            50_000.0,
            f64::INFINITY,
            f64::NAN,
        ];
        for heights in height_sets() {
            let stack = PageStack::from_heights(heights.clone());
            for top in probe_offsets(&heights, &mut rng) {
                for height in viewport_heights {
                    assert_eq!(
                        stack.visible_range(top, height),
                        linear_visible_range(&heights, top, height),
                        "heights {heights:?}, viewport top {top}, height {height}"
                    );
                }
            }
        }
    }

    #[test]
    fn reading_position_matches_the_linear_walk_everywhere() {
        let mut rng = Lcg(11);
        for heights in height_sets() {
            let stack = PageStack::from_heights(heights.clone());
            for offset in probe_offsets(&heights, &mut rng) {
                let expected = linear_reading_position(&heights, offset);
                let actual = stack.reading_position(offset);
                assert_eq!(
                    actual.page_index, expected.page_index,
                    "heights {heights:?}, offset {offset}"
                );
                // NaN fractions compare unequal; compare bit patterns.
                assert_eq!(
                    actual.fraction.to_bits(),
                    expected.fraction.to_bits(),
                    "heights {heights:?}, offset {offset}"
                );
            }
        }
    }

    #[test]
    fn top_matches_the_linear_sum_including_past_the_end() {
        for heights in height_sets() {
            let stack = PageStack::from_heights(heights.clone());
            for index in 0..=heights.len() + 2 {
                assert_eq!(
                    stack.top(index),
                    linear_page_top(&heights, index),
                    "heights {heights:?}, index {index}"
                );
            }
        }
    }

    #[test]
    fn push_builds_the_same_stack_as_from_heights() {
        for heights in height_sets() {
            let mut pushed = PageStack::default();
            for height in &heights {
                pushed.push(*height);
            }
            assert_eq!(pushed, PageStack::from_heights(heights));
        }
    }

    #[test]
    fn set_heights_of_one_page_keeps_every_top_consistent_with_a_full_rebuild() {
        let mut rng = Lcg(23);
        for heights in height_sets() {
            if heights.is_empty() {
                continue;
            }
            let mut stack = PageStack::from_heights(heights.clone());
            let mut expected = heights;
            for _ in 0..10 {
                let index = rng.below(expected.len() as u64) as usize;
                let height = rng.below(1_500) as i32;
                stack.set_heights([(index, height)]);
                expected[index] = height;
                assert_eq!(stack, PageStack::from_heights(expected.clone()));
                assert_eq!(stack.height(index), Some(height));
            }
        }
    }

    /// Several pages re-fitted at once — a turn of a few pages laid out in
    /// place — re-stack as one full rebuild would, whatever order they come in.
    #[test]
    fn set_heights_of_several_pages_matches_a_full_rebuild() {
        let mut rng = Lcg(31);
        for heights in height_sets() {
            if heights.is_empty() {
                continue;
            }
            let mut stack = PageStack::from_heights(heights.clone());
            let mut expected = heights;
            let changes: Vec<(usize, i32)> = (0..5)
                .map(|_| {
                    let index = rng.below(expected.len() as u64) as usize;
                    (index, rng.below(1_500) as i32)
                })
                .collect();
            for (index, height) in &changes {
                expected[*index] = *height;
            }
            stack.set_heights(changes);
            assert_eq!(stack, PageStack::from_heights(expected));
        }
    }

    #[test]
    fn an_empty_stack_has_no_pages_and_starts_at_zero() {
        let stack = PageStack::default();
        assert_eq!(stack.len(), 0);
        assert_eq!(stack.height(0), None);
        assert_eq!(stack.top(0), 0.0);
        assert_eq!(stack.top(5), 0.0);
    }

    // --- behaviour carried over from `layout` -------------------------------

    fn stack(heights: &[i32]) -> PageStack {
        PageStack::from_heights(heights.to_vec())
    }

    #[test]
    fn visible_range_includes_pages_intersecting_the_viewport_edges() {
        // Viewport [95, 115): page 0 spans [0, 100), page 1 [112, 212)
        // after the 12pt gap — both touch the viewport, page 2 does not.
        assert_eq!(
            stack(&[100, 100, 100]).visible_range(95.0, 20.0),
            Some((0, 1))
        );
    }

    #[test]
    fn visible_range_is_empty_without_pages() {
        assert_eq!(stack(&[]).visible_range(0.0, 20.0), None);
    }

    #[test]
    fn page_top_stacks_heights_and_gaps_like_visible_range() {
        // Page 0 starts at 0; page 2 sits below two pages and two gaps.
        assert_eq!(stack(&[100, 100, 100]).top(0), 0.0);
        assert_eq!(
            stack(&[100, 100, 100]).top(2),
            2.0 * (100.0 + f64::from(PAGE_GAP))
        );
    }

    #[test]
    fn an_offset_inside_a_page_reports_that_page_and_how_far_into_it() {
        let heights = stack(&[100, 100, 100]);
        let quarter_into_page_1 = heights.top(1) + 25.0;

        let position = heights.reading_position(quarter_into_page_1);
        assert_eq!(position.page_index, 1);
        assert!((position.fraction - 0.25).abs() < 1e-9);
    }

    #[test]
    fn the_top_of_the_document_is_the_top_of_page_zero() {
        let position = stack(&[100, 100]).reading_position(0.0);
        assert_eq!(
            position,
            ReadingPosition {
                page_index: 0,
                fraction: 0.0
            }
        );
    }

    /// An offset landing in the gap between two pages belongs to the earlier
    /// one — there is no page there to be a fraction of.
    #[test]
    fn an_offset_in_the_inter_page_gap_clamps_to_the_bottom_of_the_page_above() {
        let inside_the_gap = 100.0 + f64::from(PAGE_GAP) / 2.0;

        let position = stack(&[100, 100]).reading_position(inside_the_gap);
        assert_eq!(position.page_index, 0);
        assert!((position.fraction - 1.0).abs() < 1e-9);
    }

    /// Scrolled to the very bottom, the viewport's top edge can sit past the
    /// last page's top with nothing below to attribute it to.
    #[test]
    fn an_offset_past_the_last_page_stays_on_the_last_page() {
        let position = stack(&[100, 100]).reading_position(10_000.0);
        assert_eq!(position.page_index, 1);
        assert!((position.fraction - 1.0).abs() < 1e-9);
    }

    #[test]
    fn an_empty_document_reads_as_the_top() {
        assert_eq!(
            stack(&[]).reading_position(500.0),
            ReadingPosition {
                page_index: 0,
                fraction: 0.0
            }
        );
    }

    /// The round trip that matters: same heights in and out, same offset.
    #[test]
    fn a_position_round_trips_back_to_the_offset_it_came_from() {
        let heights = stack(&[120, 90, 300]);
        let offset = heights.top(2) + 150.0;

        let restored = heights.position_offset(heights.reading_position(offset));
        assert!((restored - offset).abs() < 1e-9);
    }

    /// The whole reason this is a page+fraction and not a pixel offset: after
    /// a zoom change the pages are taller, and the same reading position has
    /// to resolve against the *new* stacking.
    #[test]
    fn a_position_survives_pages_being_resized_under_it() {
        let before = stack(&[100, 100, 100]);
        let after = stack(&[200, 200, 200]);
        let position = before.reading_position(before.top(1) + 50.0);

        // Halfway into page 1 stays halfway into page 1, now 100pt in.
        assert!((after.position_offset(position) - (after.top(1) + 100.0)).abs() < 1e-9);
    }

    /// A rebuild that produced fewer pages than the position was taken
    /// against goes to the top rather than to an invented substitute page.
    #[test]
    fn a_position_past_the_new_page_count_falls_back_to_the_top() {
        let position = ReadingPosition {
            page_index: 7,
            fraction: 0.5,
        };

        assert_eq!(stack(&[100, 100]).position_offset(position), 0.0);
    }
}

//! Which pages may be holding render resources, so the per-scroll eviction
//! in `render::update_viewport` visits those pages instead of every page of
//! the document.
//!
//! A page "holds resources" when evicting it would change anything: it has
//! a bitmap up, deep-zoom tiles in its overlay, a tile DPI it settled on or
//! failed at, or is marked `Rendered` (see [`holds_resources`]). Every place
//! that can put a page into that condition marks it here; eviction takes the
//! marked pages outside the cache window and resets them. A page that was
//! marked but has since let go of everything (a refit, a preview swap) is
//! harmless to visit — evicting a clean page changes nothing.

use std::collections::BTreeSet;
use std::ops::Range;

#[cfg(test)]
use super::state::{PageSlot, PageState};

/// Page indices that may hold resources. Over-approximates — never misses a
/// page that does — which is the one property eviction relies on.
#[derive(Debug, Default)]
pub(crate) struct ResidentPages(BTreeSet<usize>);

impl ResidentPages {
    /// Records that `page_index` was just given a bitmap, a tile, or a tile
    /// DPI. Idempotent.
    pub(crate) fn mark(&mut self, page_index: usize) {
        self.0.insert(page_index);
    }

    /// Forgets every page: for when every page has let go of its resources
    /// (a parked tab) or the pages themselves were replaced, which makes the
    /// old indices meaningless.
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    /// Removes and returns, in ascending order, every marked page outside
    /// `keep`. Pages inside `keep` stay marked.
    pub(crate) fn take_outside(&mut self, keep: Range<usize>) -> Vec<usize> {
        // `split_off` leaves `[.., at)` behind and returns `[at, ..)`, so two
        // splits cut the set into below / inside / above in O(k log n).
        let mut inside = self.0.split_off(&keep.start);
        let above = inside.split_off(&keep.end.max(keep.start));
        let below = std::mem::replace(&mut self.0, inside);
        below.into_iter().chain(above).collect()
    }
}

/// Whether evicting `page` would change it — the condition under which the
/// full-scan eviction this set replaced had any effect on a page.
#[cfg(test)]
pub(crate) fn holds_resources(page: &PageSlot) -> bool {
    page.state == PageState::Rendered
        || page.picture.paintable().is_some()
        || !page.tiles.is_empty()
        || page.tile_dpi != 0
        || page.tile_failed_dpi != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rule the old loop applied, over a model where each page either
    /// holds resources or does not: every holding page outside the window.
    fn full_scan(holding: &[bool], keep: &Range<usize>) -> Vec<usize> {
        holding
            .iter()
            .enumerate()
            .filter(|(index, holds)| **holds && !keep.contains(index))
            .map(|(index, _)| index)
            .collect()
    }

    /// Deterministic, so a failure reproduces.
    struct Lcg(u64);

    impl Lcg {
        fn below(&mut self, bound: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) % bound
        }
    }

    /// Drives the set and the full-scan model through the same history —
    /// pages gaining resources anywhere (a late render landing outside the
    /// window included), the window moving, refits that clean pages without
    /// unmarking them — and checks every eviction picks the same pages.
    #[test]
    fn eviction_through_the_set_matches_the_full_scan() {
        let mut rng = Lcg(0xe71c7);
        for page_count in [0usize, 1, 2, 7, 8, 30, 200] {
            let mut holding = vec![false; page_count];
            let mut resident = ResidentPages::default();
            for _ in 0..300 {
                match rng.below(4) {
                    // A page gains a bitmap, a tile or a tile DPI.
                    0 | 1 if page_count > 0 => {
                        let index = rng.below(page_count as u64) as usize;
                        holding[index] = true;
                        resident.mark(index);
                    }
                    // A refit or a preview swap: some pages let go of their
                    // tiles and state without going through eviction; the
                    // set is not told.
                    2 if page_count > 0 => {
                        let index = rng.below(page_count as u64) as usize;
                        holding[index] = false;
                    }
                    _ => {}
                }
                let start = rng.below(page_count as u64 + 1) as usize;
                let end = (start + rng.below(8) as usize).min(page_count);
                let keep = start..end;

                let expected = full_scan(&holding, &keep);
                let visited = resident.take_outside(keep.clone());
                let evicted: Vec<usize> = visited
                    .iter()
                    .copied()
                    .filter(|index| holding[*index])
                    .collect();
                assert_eq!(evicted, expected, "pages {page_count}, window {keep:?}");
                assert!(
                    visited.iter().all(|index| !keep.contains(index)),
                    "a page inside the window was visited"
                );
                for index in visited {
                    holding[index] = false;
                }
            }
        }
    }

    #[test]
    fn pages_inside_the_window_stay_marked() {
        let mut resident = ResidentPages::default();
        for index in [0, 3, 4, 5, 9] {
            resident.mark(index);
        }

        assert_eq!(resident.take_outside(3..6), vec![0, 9]);
        assert_eq!(resident.take_outside(3..6), Vec::<usize>::new());
        assert_eq!(resident.take_outside(5..5), vec![3, 4, 5]);
    }

    #[test]
    fn a_cleared_set_evicts_nothing() {
        let mut resident = ResidentPages::default();
        resident.mark(4);
        resident.clear();

        assert!(resident.take_outside(0..0).is_empty());
    }
}

//! Which page turns the open pdfium handle does not show yet.
//!
//! A quarter-turn invalidates its pages' thumbnails at once, but their new
//! angle only exists once the preview refresh behind the turn reopens the
//! document. Until then the render pass — which runs on every scroll — may
//! paint those cards again from the older handle, at the old angle. So each
//! turn is remembered here, numbered, and the reopen whose bytes include it
//! forgets the page once more (`refresh::refresh_after_reopen`).
//!
//! The number matters because the reopen landing next is not always the
//! turn's own: a refresh already in flight when the page was turned wrote its
//! bytes before the turn. A refresh takes a [`TurnMark`] when it starts and
//! hands it back when it lands, and only turns numbered up to that mark count
//! as shown.
//!
//! Only a change of document forgets turns wholesale ([`Turns::clear`]).
//! Emptying the thumbnail cache for a content edit does not touch them: the
//! pixels it throws away are no newer than the handle.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use pdf_document::PageId;

/// The turns a preview refresh's bytes include: every page turned before it
/// started.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TurnMark(u64);

/// Pages turned whose new angle no reopen has shown yet, each with its
/// turn's number — `OrganizePanel::turns`.
#[derive(Clone, Default)]
pub(crate) struct Turns {
    waiting: Rc<RefCell<HashMap<PageId, u64>>>,
    /// How many turns have been numbered, ever.
    numbered: Rc<Cell<u64>>,
}

impl Turns {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Remembers that `page` was turned. Call it before the refresh that
    /// carries the turn starts, so that refresh's [`TurnMark`] includes it.
    pub(crate) fn record(&self, page: PageId) {
        let number = self.numbered.get() + 1;
        self.numbered.set(number);
        self.waiting.borrow_mut().insert(page, number);
    }

    /// The mark for a refresh starting now.
    pub(crate) fn mark_now(&self) -> TurnMark {
        TurnMark(self.numbered.get())
    }

    /// The pages whose last turn a reopen taken at `mark` shows, forgotten as
    /// they are handed out. Later turns wait for the reopen that holds them.
    pub(crate) fn landed(&self, mark: TurnMark) -> Vec<PageId> {
        let mut waiting = self.waiting.borrow_mut();
        let landed: Vec<PageId> = waiting
            .iter()
            .filter(|(_, &number)| number <= mark.0)
            .map(|(&page, _)| page)
            .collect();
        for page in &landed {
            waiting.remove(page);
        }
        landed
    }

    /// Whether any turn is still waiting for its reopen.
    #[cfg(test)]
    pub(crate) fn any_waiting(&self) -> bool {
        !self.waiting.borrow().is_empty()
    }

    /// Forgets every turn: the session is another document now.
    pub(crate) fn clear(&self) {
        self.waiting.borrow_mut().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reopen_shows_only_the_turns_made_before_its_refresh_started() {
        let turns = Turns::new();
        turns.record(PageId(1));
        let started = turns.mark_now();
        turns.record(PageId(2));

        assert_eq!(turns.landed(started), vec![PageId(1)]);
        assert_eq!(turns.landed(turns.mark_now()), vec![PageId(2)]);
        assert!(!turns.any_waiting());
    }

    #[test]
    fn a_page_turned_again_waits_for_the_later_turn() {
        let turns = Turns::new();
        turns.record(PageId(1));
        let started = turns.mark_now();
        turns.record(PageId(1));

        assert!(turns.landed(started).is_empty());
        assert_eq!(turns.landed(turns.mark_now()), vec![PageId(1)]);
    }
}

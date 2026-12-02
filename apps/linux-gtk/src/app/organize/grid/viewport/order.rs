//! In what order a pass sends its renders, given what is already queued.
//! Pure, like [`super::rows`], so the rule is tested without an actor.
//!
//! The actor serves thumbnails oldest first (`pdf_render::actor`), which is
//! right for a pass on its own: [`super::rows::wanted`] lists the cards
//! nearest first, and they render in that order. Across passes it is not. A
//! render an earlier pass queued for a card the user has since scrolled past
//! the nearest cards of — say, a card that was on screen and is now a row
//! above it — would be served before every card this pass newly asks for.
//! So a pass takes such a render back and sends it again, in its place.
//!
//! Renders queued *before* the first card this pass asks for stay where
//! they are: they are ahead of everything this pass sends, and the pass
//! ranks them ahead too. Taking them back would only spend queue work.
//! Renders for cards the pass no longer wants at all are not this module's
//! business — [`super::super::renders`] takes them back.

/// Where one card the pass wants stands, in the pass's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slot {
    /// It needs a render: none asked, or none wide enough.
    Missing,
    /// A render for it is queued (or running) from an earlier pass.
    Queued,
    /// Painted, or remembered as failed: nothing to send.
    Done,
}

/// What the pass does for one card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// Ask for a render.
    Ask(usize),
    /// Take the queued render back and, if that worked, ask again.
    Requeue(usize),
}

/// The steps for `slots`, which are in the pass's order: every missing card
/// asked for, and every queued card that comes after the first missing one
/// sent again behind it.
pub(super) fn steps(slots: &[Slot]) -> Vec<Step> {
    let mut asked = false;
    slots
        .iter()
        .enumerate()
        .filter_map(|(position, slot)| match slot {
            Slot::Missing => {
                asked = true;
                Some(Step::Ask(position))
            }
            Slot::Queued if asked => Some(Step::Requeue(position)),
            Slot::Queued | Slot::Done => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::Slot::{Done, Missing, Queued};
    use super::*;

    #[test]
    fn a_pass_with_nothing_queued_asks_in_its_own_order() {
        assert_eq!(
            steps(&[Missing, Done, Missing]),
            vec![Step::Ask(0), Step::Ask(2)]
        );
    }

    #[test]
    fn renders_queued_ahead_of_every_new_ask_stay_put() {
        assert_eq!(steps(&[Queued, Queued, Missing]), vec![Step::Ask(2)]);
    }

    #[test]
    fn a_queued_render_ranked_after_a_new_ask_is_sent_again_behind_it() {
        // On screen: a new card, then one queued by the last pass; then the
        // row above, queued too.
        assert_eq!(
            steps(&[Missing, Queued, Done, Queued]),
            vec![Step::Ask(0), Step::Requeue(1), Step::Requeue(3)]
        );
    }

    #[test]
    fn a_pass_with_nothing_missing_sends_nothing() {
        assert!(steps(&[Queued, Done, Queued]).is_empty());
    }
}

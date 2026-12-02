//! A card's record of the thumbnail it asked for: how wide, which request,
//! and whether that request failed.
//!
//! The render pass runs on every scroll and relayout, and this record is
//! what keeps it from asking twice: a card whose request is in flight, or
//! painted wide enough, is left alone. When a render does not paint, it
//! settles only its own request ([`ThumbnailRequest::settle`]) — never a
//! newer one the card made since, against a newer handle.
//!
//! The record is reset here too: by a reopen ([`forget_dropped_requests`])
//! and by every path that empties a card's picture ([`forget_picture`]).

use std::cell::Cell;

use crate::app::state::{Card, Viewer};

/// One card's thumbnail request — `Card::thumbnail_request`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ThumbnailRequest {
    /// The width, in device pixels, the picture was asked for at; 0 when
    /// nothing is asked.
    width: i32,
    /// Which request this is; 0 for none.
    id: u64,
    /// The render failed. The card is not asked for again by the pass until
    /// a reopen or an invalidation starts it over ([`Self::NONE`]): a page
    /// that cannot render would otherwise be asked for on every scroll frame.
    failed: bool,
}

/// How a render that did not paint ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app::organize) enum Unpainted {
    /// pdfium could not render it: remembered until the next reopen.
    Failed,
    /// Dropped because the handle or the cache generation moved while it
    /// ran: the next pass asks again.
    Stale,
}

thread_local! {
    static LAST_ID: Cell<u64> = const { Cell::new(0) };
}

impl ThumbnailRequest {
    /// Nothing asked.
    pub(crate) const NONE: Self = Self {
        width: 0,
        id: 0,
        failed: false,
    };

    /// A new request at `width`, distinct from every earlier one.
    pub(in crate::app::organize) fn new(width: i32) -> Self {
        let id = LAST_ID.with(|last| {
            last.set(last.get() + 1);
            last.get()
        });
        Self {
            width,
            id,
            failed: false,
        }
    }

    /// Whether anything is asked or remembered — a card the pass has dealt
    /// with since its picture was last emptied.
    #[cfg(test)]
    pub(in crate::app::organize) fn is_asked(self) -> bool {
        self != Self::NONE
    }

    /// Whether the render failed and the failure is still remembered.
    #[cfg(test)]
    pub(in crate::app::organize) fn failed(self) -> bool {
        self.failed
    }

    /// A request at `width` whose render failed — for the tests that need a
    /// remembered failure without a page that cannot render.
    #[cfg(test)]
    pub(in crate::app::organize) fn failed_at(width: i32) -> Self {
        let request = Self::new(width);
        request.settle(request, Unpainted::Failed)
    }

    /// Whether the pass should ask for this card at `target` device pixels:
    /// not while a failure is remembered, nor while what it asked for covers
    /// the target.
    pub(in crate::app::organize) fn wants(self, target: i32) -> bool {
        !self.failed && !super::thumbnail::covers(self.width, target)
    }

    /// The record after the request `of` did not paint. A newer request the
    /// card made meanwhile is left as it is.
    pub(in crate::app::organize) fn settle(self, of: Self, how: Unpainted) -> Self {
        if self.id != of.id {
            return self;
        }
        match how {
            Unpainted::Failed => Self {
                failed: true,
                ..self
            },
            Unpainted::Stale => Self::NONE,
        }
    }
}

/// Forgets the requests a reopen threw away: a render in flight against the
/// handle a preview refresh replaced is dropped when it lands
/// (`thumbnail::render_is_current`), and a card still showing nothing must be
/// asked again. So is a card whose render failed against the old handle,
/// picture or not: a failed wider re-render would otherwise keep a card at
/// its first, narrower picture for good. One retry per reopen. A card that
/// shows a picture and has no failure keeps the width it was asked at, not
/// the picture's own width, which the DPI's rounding leaves a few pixels
/// short of it and which would read as "too small" to the next pass.
pub(in crate::app::organize) fn forget_dropped_requests(viewer: &Viewer) {
    for card in viewer.organize.cards.snapshot() {
        if card.picture.paintable().is_none() || card.thumbnail_request.get().failed {
            card.thumbnail_request.set(ThumbnailRequest::NONE);
        }
    }
}

/// Empties every card's picture, for a grid whose pages were repainted: the
/// cards are still the right pages, their pixels are not.
pub(in crate::app::organize) fn clear_pictures(viewer: &Viewer) {
    viewer.organize.card_renders.clear();
    for card in viewer.organize.cards.snapshot() {
        forget_picture(&card);
    }
}

/// Empties one card's picture, so the next pass renders it again.
pub(in crate::app::organize) fn forget_picture(card: &Card) {
    card.picture.set_paintable(gtk::gdk::Paintable::NONE);
    card.thumbnail_request.set(ThumbnailRequest::NONE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_render_that_did_not_paint_settles_only_its_own_request() {
        let old = ThumbnailRequest::new(180);
        let newer = ThumbnailRequest::new(180);

        assert_eq!(newer.settle(old, Unpainted::Stale), newer);
        assert_eq!(newer.settle(old, Unpainted::Failed), newer);
    }

    #[test]
    fn a_stale_render_leaves_its_card_to_the_next_pass() {
        let request = ThumbnailRequest::new(180);

        let after = request.settle(request, Unpainted::Stale);

        assert_eq!(after, ThumbnailRequest::NONE);
        assert!(after.wants(180));
    }

    #[test]
    fn a_failed_render_is_not_asked_for_again_until_the_record_is_reset() {
        let request = ThumbnailRequest::new(180);

        let after = request.settle(request, Unpainted::Failed);

        assert!(!after.wants(180));
        assert!(ThumbnailRequest::NONE.wants(180));
    }

    #[test]
    fn a_request_that_covers_its_cell_is_not_repeated() {
        let request = ThumbnailRequest::new(180);

        assert!(!request.wants(185));
        assert!(request.wants(240), "the cell grew past it");
    }
}

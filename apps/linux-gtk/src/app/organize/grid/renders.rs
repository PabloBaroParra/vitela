//! The Pages grid's thumbnails between asking and forgetting: the renders
//! still queued on the pdfium actor, and the cards whose picture holds one.
//!
//! ## Why queued renders are taken back
//!
//! The render pass ([`super::viewport`]) asks for the cards near the
//! viewport on every scroll. A fast scroll used to leave every card it
//! passed in the actor's queue, and the cards the user stopped on waited
//! behind all of them. A render this records can be taken back while the
//! actor has not started it ([`pdf_render::CancellationHandle::try_cancel`]);
//! the card's request is then settled as stale, so the next pass asks for it
//! again if it scrolls back into view. One that has started is left to land:
//! its pixels are the card's anyway, and asking again would pay for them
//! twice.
//!
//! ## Why painted cards are forgotten again
//!
//! A card's `Picture` holds its texture for as long as it shows it, and the
//! thumbnail cache's byte budget (`organize::cache`) only bounds the cache's
//! own copies. Scrolled from top to bottom, the 1600-page reference kept
//! every card's texture: the process grew by ~400 KB per page, ~640 MB in
//! all, and never gave it back (`docs/perf-baseline.md`). Pictures far from
//! the viewport are emptied back to the placeholder instead, which the
//! pass refills — from the cache when it still holds them.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gtk::Picture;
use pdf_document::PageId;
use pdf_render::CancellationHandle;

use super::request::{ThumbnailRequest, Unpainted};

/// One card's render, recorded where the pass can find it by page.
struct Queued {
    request: ThumbnailRequest,
    record: Rc<Cell<ThumbnailRequest>>,
    cancellation: CancellationHandle,
}

/// A card whose picture shows a rendered page.
struct Painted {
    picture: Picture,
    record: Rc<Cell<ThumbnailRequest>>,
}

/// The renders queued for, and the pictures painted on, the Pages grid's
/// cards — `OrganizePanel::card_renders`.
#[derive(Clone, Default)]
pub(crate) struct CardRenders {
    queued: Rc<RefCell<HashMap<PageId, Queued>>>,
    painted: Rc<RefCell<HashMap<PageId, Painted>>>,
}

impl CardRenders {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Records `request`, just sent for `page`'s card. A render the card had
    /// queued before it is taken back: the new one supersedes it.
    pub(in crate::app::organize) fn queued(
        &self,
        page: PageId,
        request: ThumbnailRequest,
        record: Rc<Cell<ThumbnailRequest>>,
        cancellation: CancellationHandle,
    ) {
        let previous = self.queued.borrow_mut().insert(
            page,
            Queued {
                request,
                record,
                cancellation,
            },
        );
        if let Some(previous) = previous {
            previous.cancellation.cancel();
        }
    }

    /// The render `request` for `page` is back, whichever way it ended.
    pub(in crate::app::organize) fn returned(&self, page: PageId, request: ThumbnailRequest) {
        let mut queued = self.queued.borrow_mut();
        if queued
            .get(&page)
            .is_some_and(|entry| entry.request == request)
        {
            queued.remove(&page);
        }
    }

    /// Whether `page`'s card has a render queued or running.
    pub(in crate::app::organize) fn is_queued(&self, page: PageId) -> bool {
        self.queued.borrow().contains_key(&page)
    }

    /// Takes `page`'s queued render back if the actor has not started it,
    /// settling the card's request as stale. Says whether it did; a render
    /// already running is left to land.
    pub(in crate::app::organize) fn take_back(&self, page: PageId) -> bool {
        let mut queued = self.queued.borrow_mut();
        let Some(entry) = queued.get(&page) else {
            return false;
        };
        if !entry.cancellation.try_cancel() {
            return false;
        }
        let entry = queued.remove(&page).expect("looked up above");
        drop(queued);
        settle_stale(&entry.record, entry.request);
        true
    }

    /// Takes back every queued render whose page `keep` does not name — the
    /// cards a pass no longer wants. Returns how many it took back.
    pub(in crate::app::organize) fn take_back_all_but(&self, keep: &HashSet<PageId>) -> usize {
        let stale: Vec<PageId> = self
            .queued
            .borrow()
            .keys()
            .filter(|page| !keep.contains(page))
            .copied()
            .collect();
        stale
            .into_iter()
            .filter(|&page| self.take_back(page))
            .count()
    }

    /// Takes back everything queued and forgets every painted card, for a
    /// grid whose cards are being replaced.
    pub(in crate::app::organize) fn clear(&self) {
        let queued: Vec<PageId> = self.queued.borrow().keys().copied().collect();
        for page in queued {
            self.take_back(page);
        }
        self.queued.borrow_mut().clear();
        self.painted.borrow_mut().clear();
    }

    /// Records that `page`'s card now shows `picture`'s rendered page.
    pub(in crate::app::organize) fn painted(
        &self,
        page: PageId,
        picture: &Picture,
        record: Rc<Cell<ThumbnailRequest>>,
    ) {
        self.painted.borrow_mut().insert(
            page,
            Painted {
                picture: picture.clone(),
                record,
            },
        );
    }

    /// Empties the picture of every painted card whose page `keep` does not
    /// name, and resets its request so the pass asks for it again when it
    /// comes back. Returns how many it emptied.
    pub(in crate::app::organize) fn forget_all_but(&self, keep: &HashSet<PageId>) -> usize {
        let far: Vec<Painted> = {
            let mut painted = self.painted.borrow_mut();
            let pages: Vec<PageId> = painted
                .keys()
                .filter(|page| !keep.contains(page))
                .copied()
                .collect();
            pages
                .into_iter()
                .filter_map(|page| painted.remove(&page))
                .collect()
        };
        for card in &far {
            card.picture.set_paintable(gtk::gdk::Paintable::NONE);
            card.record.set(ThumbnailRequest::NONE);
        }
        far.len()
    }
}

fn settle_stale(record: &Cell<ThumbnailRequest>, request: ThumbnailRequest) {
    record.set(record.get().settle(request, Unpainted::Stale));
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Condvar, Mutex};

    use pdf_render::actor::Actor;
    use pdf_render::{Priority, RenderError};

    use super::*;

    /// An actor held busy until `release`, so every job submitted meanwhile
    /// is provably still queued.
    struct Busy {
        actor: Actor<()>,
        gate: Arc<(Mutex<bool>, Condvar)>,
    }

    impl Busy {
        fn new() -> Self {
            let actor = Actor::spawn(());
            let gate = Arc::new((Mutex::new(false), Condvar::new()));
            let held = Arc::clone(&gate);
            let _ = actor.submit(Priority::Visible, move |_: &mut ()| {
                let (lock, cvar) = &*held;
                let mut released = lock.lock().unwrap();
                while !*released {
                    released = cvar.wait(released).unwrap();
                }
                Ok::<_, RenderError>(())
            });
            Self { actor, gate }
        }

        fn job(&self) -> CancellationHandle {
            self.actor
                .submit_then(Priority::Thumbnail, |_: &mut ()| Ok(()), |_| {})
        }

        fn release(&self) {
            *self.gate.0.lock().unwrap() = true;
            self.gate.1.notify_all();
        }
    }

    impl Drop for Busy {
        fn drop(&mut self) {
            self.release();
        }
    }

    fn asked(renders: &CardRenders, busy: &Busy, page: u32) -> Rc<Cell<ThumbnailRequest>> {
        let request = ThumbnailRequest::new(180);
        let record = Rc::new(Cell::new(request));
        renders.queued(PageId(page), request, Rc::clone(&record), busy.job());
        record
    }

    #[test]
    fn a_queued_render_is_taken_back_and_its_card_asked_again() {
        let busy = Busy::new();
        let renders = CardRenders::new();
        let record = asked(&renders, &busy, 3);

        assert!(renders.take_back(PageId(3)));

        assert!(!renders.is_queued(PageId(3)));
        assert_eq!(record.get(), ThumbnailRequest::NONE, "settled as stale");
        assert!(record.get().wants(180));
    }

    #[test]
    fn a_render_already_running_is_left_to_land() {
        let renders = CardRenders::new();
        let request = ThumbnailRequest::new(180);
        let record = Rc::new(Cell::new(request));
        let actor = Actor::spawn(());
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let held = Arc::clone(&gate);
        let cancellation = actor.submit_then(
            Priority::Thumbnail,
            move |_: &mut ()| {
                started_tx.send(()).unwrap();
                let (lock, cvar) = &*held;
                let mut released = lock.lock().unwrap();
                while !*released {
                    released = cvar.wait(released).unwrap();
                }
                Ok::<_, RenderError>(())
            },
            |_| {},
        );
        renders.queued(PageId(1), request, Rc::clone(&record), cancellation);
        started_rx.recv().unwrap();

        assert!(!renders.take_back(PageId(1)));

        assert!(renders.is_queued(PageId(1)));
        assert_eq!(record.get(), request, "the card still waits for it");
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
    }

    #[test]
    fn a_pass_takes_back_only_the_cards_it_no_longer_wants() {
        let busy = Busy::new();
        let renders = CardRenders::new();
        let near = asked(&renders, &busy, 1);
        let far = asked(&renders, &busy, 2);

        let taken = renders.take_back_all_but(&HashSet::from([PageId(1)]));

        assert_eq!(taken, 1);
        assert!(renders.is_queued(PageId(1)));
        assert!(near.get().is_asked());
        assert!(!renders.is_queued(PageId(2)));
        assert!(!far.get().is_asked());
    }

    #[test]
    fn a_render_that_returns_clears_only_its_own_record() {
        let busy = Busy::new();
        let renders = CardRenders::new();
        let first = ThumbnailRequest::new(180);
        renders.queued(PageId(5), first, Rc::new(Cell::new(first)), busy.job());
        let second = ThumbnailRequest::new(240);
        renders.queued(PageId(5), second, Rc::new(Cell::new(second)), busy.job());

        renders.returned(PageId(5), first);
        assert!(
            renders.is_queued(PageId(5)),
            "the newer render is still out"
        );

        renders.returned(PageId(5), second);
        assert!(!renders.is_queued(PageId(5)));
    }

    #[gtk::test]
    fn gtk_ui_far_pictures_are_emptied_and_near_ones_kept() {
        let renders = CardRenders::new();
        let painted = |page: u32| {
            let picture = Picture::new();
            let pixbuf =
                gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, true, 8, 4, 4)
                    .expect("a pixbuf");
            picture.set_pixbuf(Some(&pixbuf));
            let record = Rc::new(Cell::new(ThumbnailRequest::new(4)));
            renders.painted(PageId(page), &picture, Rc::clone(&record));
            (picture, record)
        };
        let (near, near_record) = painted(1);
        let (far, far_record) = painted(2);

        assert_eq!(renders.forget_all_but(&HashSet::from([PageId(1)])), 1);

        assert!(near.paintable().is_some());
        assert!(near_record.get().is_asked());
        assert!(far.paintable().is_none());
        assert!(far_record.get().wants(4), "asked for again on return");
        assert_eq!(
            renders.forget_all_but(&HashSet::new()),
            1,
            "a forgotten card is not forgotten twice"
        );
    }
}

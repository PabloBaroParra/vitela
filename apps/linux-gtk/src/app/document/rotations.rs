//! Reading every page's turn behind an open.
//!
//! An open reads only the page sizes (`PdfiumRenderer::page_sizes`): they
//! arrive already turned, so they are all the layout and the first paint
//! need, and they cost about 10 ms at 1600 pages where loading every page to
//! learn its `/Rotate` costs a few hundred. The turns are read here instead,
//! once the session is installed, [`CHUNK_PAGES`] pages per actor job at
//! [`Priority::Thumbnail`] — so a page scrolled into view waits for at most
//! one chunk, never for the whole document — and each chunk's turns go on
//! the slots as it lands.
//!
//! Until a page's turn lands its slot holds where to read it
//! ([`PageTurn::Unread`]), and [`read_page_rotation`] reads that one page on
//! the spot the moment anything needs it. What lands here only spares those
//! one-page reads; nothing ever drew, placed or hit-tested against a guess,
//! so nothing has to be redrawn when it lands. A page pdfium cannot load
//! stays unread.
//!
//! What lands is matched to its session by pdfium handle, which pdfium never
//! reuses: a tab closed, a document reopened or a preview swapped in all
//! retire the handle, and the answer for it finds no session — which stops
//! the read and cancels the chunks still queued.

use std::ops::Range;

use futures_channel::oneshot;
use gtk::glib;
use pdf_render::actor::JobHandle;
use pdf_render::{
    CancellationHandle, DocumentHandle, PageGeometry, PageRotation, PdfiumRenderer, Priority,
    RenderError,
};

use super::PageShape;
use crate::app::perf;
use crate::app::state::{DocumentSession, OpenedDocument, PageSlot, PageTurn, Viewer};

/// Pages per actor job: about 15 ms of page loading on the 1600-page
/// reference under WSL, the longest a render waits behind this.
pub(crate) const CHUNK_PAGES: u32 = 64;

/// Below the pages on screen and the pages rendered ahead of them.
const PRIORITY: Priority = Priority::Thumbnail;

/// One chunk's pages, each read or failed on its own.
type ChunkPages = Vec<Result<PageGeometry, RenderError>>;

#[cfg(test)]
thread_local! {
    /// How many turns [`read_page_rotation`] read — so a test can tell the
    /// background read's work from the on-demand fallback's.
    static ON_DEMAND_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Page `page_index`'s `/Rotate`, read from `document` now — one page loaded,
/// ahead of everything queued but what is already running. `None` when
/// pdfium cannot load the page or `document` is no longer open: there is no
/// answer, and the caller must not keep one.
pub(crate) fn read_page_rotation(
    document: DocumentHandle,
    page_index: u32,
) -> Option<PageRotation> {
    #[cfg(test)]
    ON_DEMAND_READS.with(|reads| reads.set(reads.get() + 1));
    let read = PdfiumRenderer::new()
        .page_geometry_pages(document, page_index..page_index + 1, Priority::Visible)
        .wait();
    match read.ok()?.pop()? {
        Ok(page) => Some(page.rotation),
        Err(_) => None,
    }
}

/// Reads every turn among `pages` not read yet, in one actor job rather than
/// one per page — for a caller about to need them all at once. A page that
/// cannot be read stays unread.
pub(crate) fn read_unread_turns(pages: &[PageSlot]) {
    let unread = |page: &PageSlot| match page.turn.get() {
        PageTurn::Unread {
            document,
            page_index,
        } => Some((document, page_index)),
        PageTurn::Known(_) => None,
    };
    // A session's slots are all one handle's; the first unread one names it.
    let Some((document, _)) = pages.iter().find_map(unread) else {
        return;
    };
    let indices = || {
        pages
            .iter()
            .filter_map(unread)
            .filter(move |&(of, _)| of == document)
            .map(|(_, page_index)| page_index)
    };
    let (first, last) = (indices().min().unwrap_or(0), indices().max().unwrap_or(0));
    let Ok(read) = PdfiumRenderer::new()
        .page_geometry_pages(document, first..last + 1, Priority::Visible)
        .wait()
    else {
        return;
    };
    for page in pages {
        if let Some((of, page_index)) = unread(page) {
            if let (true, Some(Ok(geometry))) =
                (of == document, read.get((page_index - first) as usize))
            {
                page.set_rotation(geometry.rotation);
            }
        }
    }
}

/// Reads every turn of `document` behind the session just installed over
/// it, when its open left them unread, and puts each chunk's on the session
/// as it lands ([`land`]).
pub(super) fn read_in_background(viewer: &Viewer, document: &OpenedDocument) {
    let page_count = document.page_geometry.len() as u32;
    if document.rotations_read || page_count == 0 {
        return;
    }
    let document = document.document;
    let started = perf::now();
    let renderer = PdfiumRenderer::new();
    let chunks: Vec<(Range<u32>, JobHandle<ChunkPages>)> = (0..page_count)
        .step_by(CHUNK_PAGES as usize)
        .map(|start| {
            let pages = start..page_count.min(start + CHUNK_PAGES);
            let handle = renderer.page_geometry_pages(document, pages.clone(), PRIORITY);
            (pages, handle)
        })
        .collect();
    let cancellations: Vec<CancellationHandle> = chunks
        .iter()
        .map(|(_, handle)| handle.cancellation_handle())
        .collect();
    let mut ranges = Vec::with_capacity(chunks.len());
    let mut answers = Vec::with_capacity(chunks.len());
    let mut waits = Vec::with_capacity(chunks.len());
    for (pages, handle) in chunks {
        let (sender, receiver) = oneshot::channel();
        ranges.push(pages);
        answers.push(receiver);
        waits.push((handle, sender));
    }
    // A thread of its own rather than GIO's blocking pool, for the reason
    // `search::job` gives: a pool held by other waiters grows only slowly.
    let spawned = std::thread::Builder::new()
        .name("rotation-reader".into())
        .spawn(move || {
            for (handle, sender) in waits {
                // A receiver gone only means nobody reads this answer.
                let _ = sender.send(handle.wait());
            }
        });
    if spawned.is_err() {
        // Nothing lost but time: every turn is still read when it is needed.
        for cancellation in &cancellations {
            cancellation.cancel();
        }
        return;
    }
    let viewer = viewer.clone();
    glib::spawn_future_local(async move {
        for (landed, (pages, answer)) in ranges.into_iter().zip(answers).enumerate() {
            let kept = match answer.await {
                Ok(Ok(read)) => land(&viewer, document, page_count, pages.start, &read),
                // The handle closed under the read, or the waiter is gone.
                _ => false,
            };
            if !kept {
                for queued in &cancellations[landed + 1..] {
                    queued.cancel();
                }
                return;
            }
        }
        perf::finish("open.rotations", started, &[("pages", page_count.into())]);
    });
}

/// Puts one chunk's turns, read for `document`'s pages from `start` on, on
/// whichever session holds it — the one on screen or a parked tab's. `false`
/// when none does, and nothing more should be read for it.
///
/// Sizes that disagree with the ones the open laid the pages out at (pdfium
/// reports both from the same page boxes, so this is a safeguard, not a
/// path) are adopted with the turns, and the pages laid out again.
fn land(
    viewer: &Viewer,
    document: DocumentHandle,
    page_count: u32,
    start: u32,
    read: &[Result<PageGeometry, RenderError>],
) -> bool {
    let on_screen = {
        let mut state = viewer.state.borrow_mut();
        match state.session.as_mut() {
            Some(session) if session.document == document => {
                Some(adopt(session, page_count, start, read))
            }
            _ => None,
        }
    };
    match on_screen {
        Some(resized) => {
            if resized {
                crate::app::layout::refresh_layout(viewer);
            }
            true
        }
        None => crate::app::tabs::with_parked_document(viewer, document, |session, shapes| {
            adopt_on_shapes(shapes, page_count, start, read);
            adopt(session, page_count, start, read);
        }),
    }
}

/// [`land`] on one session. `true` when a page changed size, and the
/// session's pages need laying out again.
fn adopt(
    session: &mut DocumentSession,
    page_count: u32,
    start: u32,
    read: &[Result<PageGeometry, RenderError>],
) -> bool {
    let resized = adopt_on_slots(&mut session.pages, page_count, start, read);
    if resized {
        // No window measures a zero scale, so `refresh_layout` — run now
        // for the session on screen, on return for a parked one — cannot
        // take the pages for laid out already.
        session.scale_factor = 0;
    }
    resized
}

/// [`land`] on one session's slots: every page read takes its turn (and its
/// size, when that differs), every page that failed stays unread. `true`
/// when a size changed, and with it the layout.
///
/// Slots that are not one per page of the document — none at all, for a
/// parked tab never shown — are left as they are: every unread turn among
/// them is still read when it is needed.
fn adopt_on_slots(
    pages: &mut [PageSlot],
    page_count: u32,
    start: u32,
    read: &[Result<PageGeometry, RenderError>],
) -> bool {
    if pages.len() != page_count as usize {
        return false;
    }
    let mut resized = false;
    for (slot, outcome) in pages.iter_mut().skip(start as usize).zip(read) {
        let Ok(page) = outcome else {
            continue;
        };
        slot.set_rotation(page.rotation);
        if (slot.width_pt, slot.height_pt) != (page.width_pt, page.height_pt) {
            (slot.width_pt, slot.height_pt) = (page.width_pt, page.height_pt);
            resized = true;
        }
    }
    resized
}

/// [`land`] on a parked tab's page shapes, which its page widgets are built
/// from when it is shown again.
fn adopt_on_shapes(
    shapes: &mut [PageShape],
    page_count: u32,
    start: u32,
    read: &[Result<PageGeometry, RenderError>],
) {
    if shapes.len() != page_count as usize {
        return;
    }
    for (shape, outcome) in shapes.iter_mut().skip(start as usize).zip(read) {
        if let Ok(page) = outcome {
            *shape = PageShape {
                width_pt: page.width_pt,
                height_pt: page.height_pt,
                turn: PageTurn::Known(page.rotation),
            };
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{
        adopt_on_shapes, adopt_on_slots, land, read_page_rotation, read_unread_turns,
        ON_DEMAND_READS,
    };
    use crate::app::document::{open_document, PageShape};
    use crate::app::state::{DocumentSource, PageTurn, Viewer};
    use crate::app::test_fixtures::page_slot;
    use crate::app::test_support::wait_until;
    use crate::app::ui_tests::built_ui;
    use crate::app::BuiltUi;
    use gtk::prelude::*;
    use pdf_render::{
        DocumentHandle, PageGeometry, PageRotation, PdfiumRenderer, Priority, RenderError,
    };

    pub(crate) const TURNS: [PageRotation; 4] = [
        PageRotation::None,
        PageRotation::Clockwise90,
        PageRotation::Clockwise180,
        PageRotation::Clockwise270,
    ];

    fn serialized(mut doc: lopdf::Document) -> Vec<u8> {
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).expect("serialize fixture");
        bytes
    }

    /// Four Letter pages turned as [`TURNS`] says: the page tree's root
    /// carries `/Rotate 270`, which page 3 inherits, and pages 0–2 override
    /// it with an explicit 0, 90 and 180.
    pub(crate) fn turned_pdf() -> Vec<u8> {
        let mut doc = gen_fixtures::build_multi_page_document(4, "linux-gtk-turned");
        let pages: Vec<_> = doc.get_pages().into_values().collect();
        let root = doc
            .get_dictionary(pages[0])
            .and_then(|page| page.get(b"Parent"))
            .and_then(|parent| parent.as_reference())
            .expect("page tree root");
        doc.get_dictionary_mut(root)
            .expect("page tree root")
            .set("Rotate", 270);
        for (page, degrees) in pages.iter().zip([0, 90, 180]) {
            doc.get_dictionary_mut(*page)
                .expect("page")
                .set("Rotate", degrees);
        }
        serialized(doc)
    }

    /// Three pages whose middle `/Kids` entry is no page at all: pdfium
    /// counts it and cannot load it.
    fn broken_middle_page_pdf() -> Vec<u8> {
        let mut doc = gen_fixtures::build_multi_page_document(3, "linux-gtk-broken");
        let pages: Vec<_> = doc.get_pages().into_values().collect();
        doc.objects.insert(pages[1], 7.into());
        serialized(doc)
    }

    /// A handle pdfium holds open until the value is dropped.
    struct Handle(DocumentHandle);

    impl Handle {
        fn open(bytes: Vec<u8>) -> Self {
            Self(
                PdfiumRenderer::new()
                    .open_document_from_bytes(bytes, None)
                    .expect("the fixture opens"),
            )
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            let _ = PdfiumRenderer::new().close_document(self.0);
        }
    }

    /// A window with the turned fixture opened the way a user opens it.
    /// Dropping it closes the document and the window, even when a test
    /// fails.
    struct Opened(BuiltUi);

    impl Opened {
        fn new() -> Self {
            let built = built_ui();
            crate::app::tabs::open_and_wait(
                &built.window,
                &built.viewer,
                DocumentSource::Bytes(turned_pdf()),
            );
            Self(built)
        }

        fn viewer(&self) -> &Viewer {
            &self.0.viewer
        }

        fn document(&self) -> DocumentHandle {
            self.viewer()
                .state
                .borrow()
                .session
                .as_ref()
                .expect("a session")
                .document
        }
    }

    impl Drop for Opened {
        fn drop(&mut self) {
            let session = self.0.viewer.state.borrow_mut().session.take();
            if let Some(session) = session {
                let _ = PdfiumRenderer::new().close_document(session.document);
            }
            self.0.viewer.tabs.borrow_mut().clear_for_test();
            self.0.window.close();
        }
    }

    fn turns(viewer: &Viewer) -> Vec<PageTurn> {
        viewer
            .state
            .borrow()
            .session
            .as_ref()
            .map(|session| session.pages.iter().map(|page| page.turn.get()).collect())
            .unwrap_or_default()
    }

    fn known(rotations: &[PageRotation]) -> Vec<PageTurn> {
        rotations.iter().copied().map(PageTurn::Known).collect()
    }

    fn geometry(rotation: PageRotation, width_pt: f32, height_pt: f32) -> PageGeometry {
        PageGeometry {
            width_pt,
            height_pt,
            rotation,
        }
    }

    fn unread(document: DocumentHandle, page_index: u32) -> PageTurn {
        PageTurn::Unread {
            document,
            page_index,
        }
    }

    #[test]
    fn an_open_reads_every_size_and_leaves_the_turns_unread() {
        let opened =
            open_document(&DocumentSource::Bytes(turned_pdf()), None).expect("the fixture opens");
        let handle = Handle(opened.document);
        let full = PdfiumRenderer::new()
            .page_geometry(handle.0, Priority::Visible)
            .wait()
            .expect("full geometry");

        assert!(!opened.rotations_read);
        let sizes = |geometry: &[PageGeometry]| -> Vec<(f32, f32)> {
            geometry
                .iter()
                .map(|page| (page.width_pt, page.height_pt))
                .collect()
        };
        assert_eq!(sizes(&opened.page_geometry), sizes(&full));
        assert_eq!(
            (full[1].width_pt, full[1].height_pt),
            (792.0, 612.0),
            "the fixture's quarter-turned page is laid out on its side"
        );
        assert_eq!(opened.turn(1), unread(handle.0, 1));
    }

    #[test]
    fn one_page_is_read_for_its_own_turn() {
        let handle = Handle::open(turned_pdf());

        let read: Vec<_> = (0..4)
            .map(|page| read_page_rotation(handle.0, page))
            .collect();

        assert_eq!(read, TURNS.map(Some));
    }

    #[test]
    fn a_page_pdfium_cannot_load_has_no_turn_to_read() {
        let handle = Handle::open(broken_middle_page_pdf());

        assert_eq!(read_page_rotation(handle.0, 1), None);
        assert_eq!(read_page_rotation(handle.0, 2), Some(PageRotation::None));
    }

    /// The invariant: a turn nobody read yet is read before it is used, and
    /// the transform every overlay and hit-test goes through carries it.
    #[gtk::test]
    fn gtk_ui_an_unread_turn_is_read_before_the_page_is_placed() {
        let handle = Handle::open(turned_pdf());
        let mut slot = page_slot(gtk::Overlay::new());
        (slot.width_pt, slot.height_pt) = (792.0, 612.0);
        slot.turn.set(unread(handle.0, 1));

        let placed = slot.placement();

        assert_eq!(placed.rotation, PageRotation::Clockwise90);
        assert_eq!(slot.turn.get(), PageTurn::Known(PageRotation::Clockwise90));
    }

    #[gtk::test]
    fn gtk_ui_a_turn_that_cannot_be_read_is_not_kept() {
        let handle = Handle::open(broken_middle_page_pdf());
        let slot = page_slot(gtk::Overlay::new());
        slot.turn.set(unread(handle.0, 1));

        assert_eq!(slot.rotation(), PageRotation::None);
        assert_eq!(
            slot.turn.get(),
            unread(handle.0, 1),
            "asked again next time"
        );
    }

    #[gtk::test]
    fn gtk_ui_unread_turns_are_read_together_and_failures_stay_unread() {
        let handle = Handle::open(broken_middle_page_pdf());
        let pages: Vec<_> = (0..3)
            .map(|page_index| {
                let slot = page_slot(gtk::Overlay::new());
                slot.turn.set(unread(handle.0, page_index));
                slot
            })
            .collect();
        pages[2].set_rotation(PageRotation::Clockwise180);

        read_unread_turns(&pages);

        let after: Vec<_> = pages.iter().map(|page| page.turn.get()).collect();
        assert_eq!(
            after,
            [
                PageTurn::Known(PageRotation::None),
                unread(handle.0, 1),
                PageTurn::Known(PageRotation::Clockwise180),
            ]
        );
    }

    /// Every turn lands with nothing on screen asking for one: the fixture
    /// draws no overlay, so the only reads are the background's.
    #[gtk::test]
    fn gtk_ui_an_open_reads_every_turn_behind_it() {
        ON_DEMAND_READS.with(|reads| reads.set(0));
        let opened = Opened::new();
        let viewer = opened.viewer();

        assert!(
            wait_until(|| turns(viewer) == known(&TURNS)),
            "every turn lands: {:?}",
            turns(viewer)
        );
        assert_eq!(
            ON_DEMAND_READS.with(|reads| reads.get()),
            0,
            "no turn was read on demand"
        );
    }

    #[gtk::test]
    fn gtk_ui_turns_read_for_a_retired_handle_are_dropped() {
        let opened = Opened::new();
        let viewer = opened.viewer();
        assert!(wait_until(|| turns(viewer) == known(&TURNS)));
        // A handle no session holds: opened and closed again.
        let retired = Handle::open(turned_pdf()).0;

        let kept = land(
            viewer,
            retired,
            4,
            0,
            &[0, 1, 2, 3].map(|_| Ok(geometry(PageRotation::Clockwise180, 1.0, 1.0))),
        );

        assert!(!kept, "the read stops");
        assert_eq!(turns(viewer), known(&TURNS));
        let state = viewer.state.borrow();
        let page = &state.session.as_ref().expect("a session").pages[0];
        assert_eq!((page.width_pt, page.height_pt), (612.0, 792.0));
    }

    #[gtk::test]
    fn gtk_ui_sizes_that_disagree_are_adopted_and_laid_out_again() {
        let opened = Opened::new();
        let viewer = opened.viewer();
        assert!(wait_until(|| turns(viewer) == known(&TURNS)));
        let first_height = viewer
            .state
            .borrow()
            .session
            .as_ref()
            .expect("a session")
            .page_stack
            .height(0);

        let kept = land(
            viewer,
            opened.document(),
            4,
            0,
            &[Ok(geometry(TURNS[0], 1224.0, 1584.0))],
        );

        assert!(kept);
        let state = viewer.state.borrow();
        let session = state.session.as_ref().expect("a session");
        assert_eq!(
            (session.pages[0].width_pt, session.pages[0].height_pt),
            (1224.0, 1584.0)
        );
        assert_ne!(
            session.page_stack.height(0),
            first_height,
            "the page is laid out at the size it took"
        );
    }

    #[gtk::test]
    fn gtk_ui_a_chunk_lands_on_its_own_pages_and_failures_stay_unread() {
        let handle = Handle::open(turned_pdf());
        let mut pages: Vec<_> = (0..4)
            .map(|page_index| {
                let slot = page_slot(gtk::Overlay::new());
                slot.turn.set(unread(handle.0, page_index));
                slot
            })
            .collect();

        let resized = adopt_on_slots(
            &mut pages,
            4,
            2,
            &[
                Ok(geometry(PageRotation::Clockwise180, 595.0, 842.0)),
                Err(RenderError::PageIndexOutOfBounds(3)),
            ],
        );

        assert!(!resized);
        let after: Vec<_> = pages.iter().map(|page| page.turn.get()).collect();
        assert_eq!(
            after,
            [
                unread(handle.0, 0),
                unread(handle.0, 1),
                PageTurn::Known(PageRotation::Clockwise180),
                unread(handle.0, 3),
            ]
        );
    }

    #[gtk::test]
    fn gtk_ui_a_page_count_that_disagrees_leaves_every_turn_to_be_read() {
        let handle = Handle::open(turned_pdf());
        let mut pages = [page_slot(gtk::Overlay::new())];
        pages[0].turn.set(unread(handle.0, 0));

        let resized = adopt_on_slots(
            &mut pages,
            2,
            0,
            &[
                Ok(geometry(PageRotation::Clockwise90, 1.0, 1.0)),
                Ok(geometry(PageRotation::Clockwise90, 1.0, 1.0)),
            ],
        );

        assert!(!resized);
        assert_eq!(pages[0].turn.get(), unread(handle.0, 0));
    }

    #[test]
    fn a_parked_tabs_shapes_take_the_turns_and_sizes_read() {
        let mut shapes = [PageShape {
            width_pt: 612.0,
            height_pt: 792.0,
            turn: PageTurn::Known(PageRotation::None),
        }; 3];

        adopt_on_shapes(
            &mut shapes,
            3,
            1,
            &[
                Ok(geometry(PageRotation::Clockwise90, 792.0, 612.0)),
                Err(RenderError::PageIndexOutOfBounds(2)),
            ],
        );

        assert_eq!(
            shapes,
            [
                PageShape {
                    width_pt: 612.0,
                    height_pt: 792.0,
                    turn: PageTurn::Known(PageRotation::None),
                },
                PageShape {
                    width_pt: 792.0,
                    height_pt: 612.0,
                    turn: PageTurn::Known(PageRotation::Clockwise90),
                },
                PageShape {
                    width_pt: 612.0,
                    height_pt: 792.0,
                    turn: PageTurn::Known(PageRotation::None),
                },
            ]
        );
    }
}

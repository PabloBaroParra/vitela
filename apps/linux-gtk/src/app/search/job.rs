//! Running a search a chunk of pages at a time.
//!
//! Every pdfium call goes through one actor thread, one job at a time. A
//! search used to be a single job over every page — about 1.3 s on the 1600-page
//! reference, during which no page could render. Now each chunk of
//! [`CHUNK_PAGES`] pages is its own job at [`Priority::Thumbnail`], so a
//! page scrolled into view (`Visible`) or rendered ahead (`Prefetch`) waits
//! for at most the chunk already running. The matches of each chunk land as
//! it ends.
//!
//! Every chunk is queued when the search starts, and one thread of the
//! search's own waits for them in order and hands each answer to the main
//! loop. Neither the actor nor the waiting depends on the main loop getting
//! round to the last answer, nor on GIO's shared blocking pool: a pool held
//! by other waiters gains threads only slowly, and a search waiting on it
//! chunk by chunk stalled for seconds at a time (seen in the full test
//! suite). The cost is that other `Thumbnail` work queued during a search
//! (Organize thumbnails, Home previews) waits for it — under a second at
//! 1600 pages. Stopping cancels every chunk still queued; only the one
//! running finishes.

use std::cell::Cell;
use std::collections::{BTreeSet, VecDeque};
use std::ops::Range;
use std::rc::Rc;
use std::time::Instant;

use futures_channel::oneshot;
use gtk::glib;
use gtk::prelude::*;
use pdf_render::actor::JobHandle;
use pdf_render::{
    CancellationHandle, DocumentHandle, MatchCase, PdfiumRenderer, Priority, RenderError, TextMatch,
};

use super::{
    count_text, scroll_to_current_match, search_status, update_search_controls, update_search_count,
};
use crate::app::feedback::Notice;
use crate::app::i18n::tr_args;
use crate::app::perf;
use crate::app::state::{SearchProgress, SearchState, Viewer, ViewerState};

/// Pages per actor job: about 15 ms of pdfium text work on the reference
/// machine, which is the longest a page render waits behind a search.
pub(crate) const CHUNK_PAGES: u32 = 16;

/// Below the pages on screen and the pages rendered ahead of them.
pub(crate) const PRIORITY: Priority = Priority::Thumbnail;

/// The search that is still running: its chunks, all queued when it starts
/// ([`start`]), and how many have landed. Lives in
/// [`SearchProgress::Running`], so whatever drops the search state cancels
/// its queued chunks.
pub(crate) struct RunningSearch {
    id: u64,
    page_count: u32,
    /// Where [`start`] queues the next chunk from; the page count once it
    /// returns.
    next_page: u32,
    /// Pages whose matches have landed: every page before this one.
    searched: u32,
    in_flight: VecDeque<CancellationHandle>,
    /// When the search was stopped, for `search.cancel`.
    stopped: Rc<Cell<Option<Instant>>>,
}

impl RunningSearch {
    fn new(id: u64, page_count: u32) -> Self {
        Self {
            id,
            page_count,
            next_page: 0,
            searched: 0,
            in_flight: VecDeque::new(),
            stopped: Rc::default(),
        }
    }

    /// Every chunk landed. All were queued before the first could land, so
    /// none left in flight means none left at all.
    fn finished(&self) -> bool {
        self.in_flight.is_empty()
    }

    /// How many pages have been searched so far, of how many.
    pub(crate) fn pages_searched(&self) -> (u32, u32) {
        (self.searched, self.page_count)
    }
}

impl Drop for RunningSearch {
    fn drop(&mut self) {
        if self.in_flight.is_empty() {
            return;
        }
        for chunk in &self.in_flight {
            chunk.cancel();
        }
        self.stopped.set(perf::now());
    }
}

/// The chunk starting at `next_page`, if any page is left.
pub(crate) fn next_chunk(next_page: u32, page_count: u32) -> Option<Range<u32>> {
    (next_page < page_count).then(|| next_page..page_count.min(next_page + CHUNK_PAGES))
}

/// Starts searching the open document for `query`, matched as `case` says,
/// replacing — and so cancelling — any search already running. `None`
/// without a document.
pub(super) fn start(viewer: &Viewer, query: String, case: MatchCase) -> Option<()> {
    let (document, id, stopped) = {
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut()?;
        session.next_search_id += 1;
        let id = session.next_search_id;
        let running = RunningSearch::new(id, session.pages.len() as u32);
        let stopped = Rc::clone(&running.stopped);
        session.search = Some(SearchState {
            query: query.clone(),
            case,
            matches: Vec::new(),
            current: 0,
            progress: SearchProgress::Running(running),
        });
        (session.document, id, stopped)
    };
    // The previous query's highlights went with its state.
    update_search_controls(viewer);
    crate::app::selection::redraw(viewer);
    viewer.info(&tr_args(
        "search-running",
        &[("query", query.as_str().into())],
    ));

    let job = Job {
        viewer: viewer.clone(),
        document,
        id,
        query,
        case,
        started: perf::now(),
        stopped,
    };
    let chunks: Vec<_> = std::iter::from_fn(|| job.submit_next()).collect();
    if chunks.is_empty() {
        // Nothing to search: a document without pages.
        job.land(0..0, Ok(Vec::new()));
        return Some(());
    }
    let (pages, answers) = match wait_in_order(chunks) {
        Ok(waiting) => waiting,
        Err(error) => {
            // Reported like a failed chunk: the state goes, and with it the
            // chunks already queued.
            job.land(0..0, Err(RenderError::RenderFailed(error.to_string())));
            return Some(());
        }
    };
    glib::spawn_future_local(async move {
        for (landed, (pages, answer)) in pages.into_iter().zip(answers).enumerate() {
            #[cfg(test)]
            while super::test_seam::holds(landed) {
                glib::timeout_future(std::time::Duration::from_millis(5)).await;
            }
            #[cfg(not(test))]
            let _ = landed;
            // The waiter never drops a sender unanswered; if it did, the
            // search is over all the same.
            let result = answer.await.unwrap_or(Err(RenderError::Cancelled));
            if !job.land(pages, result) {
                break;
            }
        }
    });
    Some(())
}

pub(crate) type ChunkAnswer = Result<Vec<TextMatch>, RenderError>;

/// Waits for `chunks` in order on a thread of their own, answering each
/// through the receiver at the same position.
fn wait_in_order(chunks: Vec<Chunk>) -> std::io::Result<Waiting> {
    wait_in_order_on(chunks, |wait| {
        std::thread::Builder::new()
            .name("search-waiter".into())
            .spawn(wait)
            .map(drop)
    })
}

type Chunk = (Range<u32>, JobHandle<Vec<TextMatch>>);
type Waiting = (Vec<Range<u32>>, Vec<oneshot::Receiver<ChunkAnswer>>);

/// [`wait_in_order`] with the thread spawn handed in, so a spawn that fails
/// can be tested.
fn wait_in_order_on(
    chunks: Vec<Chunk>,
    spawn: impl FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<()>,
) -> std::io::Result<Waiting> {
    let mut pages = Vec::with_capacity(chunks.len());
    let mut receivers = Vec::with_capacity(chunks.len());
    let mut waits = Vec::with_capacity(chunks.len());
    for (range, handle) in chunks {
        let (sender, receiver) = oneshot::channel();
        pages.push(range);
        receivers.push(receiver);
        waits.push((handle, sender));
    }
    #[cfg(test)]
    let watch = super::test_seam::watching();
    spawn(Box::new(move || {
        for (handle, sender) in waits {
            // A cancelled chunk answers at once; a receiver gone (the
            // search stopped) only means nobody reads this answer.
            let answer = handle.wait();
            #[cfg(test)]
            super::test_seam::record(watch, &answer);
            let _ = sender.send(answer);
        }
    }))?;
    Ok((pages, receivers))
}

/// Closing Find: a running search stops where it is. The matches found so
/// far stay on screen; the same query searched again starts over.
pub(crate) fn stop(viewer: &Viewer) {
    let status = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        let Some(search) = session.search.as_mut() else {
            return;
        };
        let SearchProgress::Running(running) = &search.progress else {
            return;
        };
        let (page, pages) = (running.searched, running.page_count);
        // Dropping the running state cancels its queued chunks.
        search.progress = SearchProgress::Stopped;
        let status = tr_args(
            "search-stopped",
            &[
                ("query", search.query.as_str().into()),
                ("page", page.into()),
                ("pages", pages.into()),
            ],
        );
        if search.matches.is_empty() {
            session.search = None;
        }
        status
    };
    update_search_controls(viewer);
    viewer.info(&status);
}

/// One search's dispatch loop state, owned by its future.
struct Job {
    viewer: Viewer,
    document: DocumentHandle,
    id: u64,
    query: String,
    case: MatchCase,
    started: Option<Instant>,
    stopped: Rc<Cell<Option<Instant>>>,
}

impl Job {
    /// Queues the next chunk, when this search is still the current one and
    /// has pages left. [`start`] calls it until it says no, before any chunk
    /// can land.
    fn submit_next(&self) -> Option<Chunk> {
        let mut state = self.viewer.state.borrow_mut();
        let running = self.running(&mut state)?;
        let pages = next_chunk(running.next_page, running.page_count)?;
        let handle = PdfiumRenderer::new().search_pages(
            self.document,
            self.query.clone(),
            self.case,
            pages.clone(),
            PRIORITY,
        );
        running.next_page = pages.end;
        running.in_flight.push_back(handle.cancellation_handle());
        Some((pages, handle))
    }

    /// This search's running state, if it is still the one on screen.
    fn running<'a>(&self, state: &'a mut ViewerState) -> Option<&'a mut RunningSearch> {
        let session = state.session.as_mut()?;
        if session.document != self.document || session.next_search_id != self.id {
            return None;
        }
        match &mut session.search.as_mut()?.progress {
            SearchProgress::Running(running) if running.id == self.id => Some(running),
            _ => None,
        }
    }

    /// Applies one chunk's answer. `false` once the search is over: done,
    /// failed, or no longer the current one.
    fn land(&self, pages: Range<u32>, result: ChunkAnswer) -> bool {
        let viewer = &self.viewer;
        let query_chars = self.query.chars().count();
        let (status, first_match, landed_on, more, no_matches) = {
            let mut state = viewer.state.borrow_mut();
            if self.running(&mut state).is_none() {
                drop(state);
                perf::finish(
                    "search.cancel",
                    self.stopped.get(),
                    &[("page", pages.start.into())],
                );
                return false;
            }
            let session = state.session.as_mut().expect("checked by `running`");
            let search = session.search.as_mut().expect("checked by `running`");
            let found = match result {
                Ok(found) => found,
                Err(error) => {
                    // Dropping the state cancels the chunks still queued.
                    session.search = None;
                    drop(state);
                    update_search_controls(viewer);
                    crate::app::selection::redraw(viewer);
                    viewer.notify(
                        Notice::Error,
                        &tr_args("search-failed", &[("error", error.to_string().into())]),
                    );
                    return false;
                }
            };
            let SearchProgress::Running(running) = &mut search.progress else {
                unreachable!("checked by `running`");
            };
            running.in_flight.pop_front();
            running.searched = pages.end;
            let done = running.finished();
            let (page, page_count) = (pages.end, running.page_count);
            let first_match = search.matches.is_empty() && !found.is_empty();
            let landed_on: BTreeSet<usize> = found
                .iter()
                .map(|found| found.page_index as usize)
                .collect();
            search.matches.extend(found);
            let total = search.matches.len();
            let no_matches = done && total == 0;
            let status = if done {
                if total == 0 {
                    session.search = None;
                    Some(tr_args(
                        "search-no-matches",
                        &[("query", self.query.as_str().into())],
                    ))
                } else {
                    search.progress = SearchProgress::Done;
                    Some(search_status(&self.query, search.current, total))
                }
            } else if landed_on.is_empty() {
                // Nothing new to count: the status keeps saying what it said.
                None
            } else {
                Some(tr_args(
                    "search-match-progress",
                    &[
                        ("index", (search.current + 1).into()),
                        ("total", total.into()),
                        ("query", self.query.as_str().into()),
                        ("page", page.into()),
                        ("pages", page_count.into()),
                    ],
                ))
            };
            if done {
                perf::finish(
                    "search.results",
                    self.started,
                    &[
                        ("matches", total.into()),
                        ("query_chars", query_chars.into()),
                    ],
                );
            }
            (status, first_match, landed_on, !done, no_matches)
        };

        if first_match {
            update_search_controls(viewer);
            // Scroll first: moving the adjustment fires `update_viewport`,
            // which writes its own "Showing pages" text. The search status
            // set after it wins.
            scroll_to_current_match(viewer);
            perf::finish(
                "search.first_match",
                self.started,
                &[
                    ("page", landed_on.first().copied().unwrap_or(0).into()),
                    ("query_chars", query_chars.into()),
                ],
            );
        } else if !more {
            update_search_controls(viewer);
        }
        update_search_count(viewer);
        if no_matches {
            // The state went with the search; the counter still says why.
            viewer.search_count.set_text(&count_text(0, 0, None));
        }
        redraw_pages(viewer, &landed_on);
        if let Some(status) = status {
            viewer.info(&status);
        }
        more
    }
}

/// Repaints the highlight layer of the pages that just got matches — not
/// every page's, as a change of the whole match set needs.
fn redraw_pages(viewer: &Viewer, pages: &BTreeSet<usize>) {
    let state = viewer.state.borrow();
    let Some(session) = state.session.as_ref() else {
        return;
    };
    for &page_index in pages {
        if let Some(page) = session.pages.get(page_index) {
            page.highlights.queue_draw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A waiter thread that cannot be spawned is an error the search can
    /// report, not a panic inside the Enter handler.
    #[test]
    fn a_waiter_that_cannot_be_spawned_is_reported() {
        let waited = wait_in_order_on(Vec::new(), |_| Err(std::io::Error::other("no threads")));

        assert!(waited.is_err());
    }

    /// Seen in the full suite: GIO's shared blocking pool held by other
    /// waiters gains threads only slowly. Chunk answers waited for there
    /// (`gio::spawn_blocking` per chunk) stalled a 300-page search for 20 s;
    /// against 64 parked waiters, in a window, it took 13.8 s. So every
    /// answer is received on the search's own thread, never on the pool.
    #[gtk::test]
    fn gtk_ui_chunk_answers_are_received_on_the_searchs_own_thread() {
        let path =
            std::env::temp_dir().join(format!("vitela-search-waiter-{}.pdf", std::process::id()));
        gen_fixtures::perf_reference::generate_reference_pdf(&path, 2 * CHUNK_PAGES)
            .expect("write the reference document");
        let renderer = PdfiumRenderer::new();
        let document = renderer.open_document(&path, None).expect("open it");
        let watch = super::super::test_seam::watch();

        let chunks = [0..CHUNK_PAGES, CHUNK_PAGES..2 * CHUNK_PAGES]
            .into_iter()
            .map(|pages| {
                let handle = renderer.search_pages(
                    document,
                    "Reference".into(),
                    MatchCase::Sensitive,
                    pages.clone(),
                    PRIORITY,
                );
                (pages, handle)
            })
            .collect();
        let (pages, answers) = wait_in_order(chunks).expect("spawn the waiter");
        let found: Vec<usize> = glib::MainContext::default().block_on(async {
            let mut found = Vec::new();
            for answer in answers {
                found.push(answer.await.expect("answered").expect("searched").len());
            }
            found
        });
        let received = watch.answers();

        let _ = renderer.close_document(document);
        let _ = std::fs::remove_file(path);
        assert_eq!(pages, vec![0..CHUNK_PAGES, CHUNK_PAGES..2 * CHUNK_PAGES]);
        assert_eq!(found, vec![CHUNK_PAGES as usize; 2], "one heading a page");
        assert_eq!(received.len(), 2);
        assert!(
            received
                .iter()
                .all(|answer| answer.thread.as_deref() == Some("search-waiter")),
            "received on {:?}",
            received
                .iter()
                .map(|answer| &answer.thread)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn chunks_cover_every_page_once_in_order() {
        let mut next = 0;
        let mut pages = Vec::new();
        while let Some(chunk) = next_chunk(next, 40) {
            next = chunk.end;
            pages.extend(chunk);
        }
        assert_eq!(pages, (0..40).collect::<Vec<_>>());
    }

    #[test]
    fn the_last_chunk_stops_at_the_last_page() {
        assert_eq!(next_chunk(32, 40), Some(32..40));
        assert_eq!(next_chunk(0, 3), Some(0..3));
        assert_eq!(next_chunk(40, 40), None);
        assert_eq!(next_chunk(0, 0), None);
    }
}

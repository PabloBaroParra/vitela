//! What the search tests need to see and to hold, so they assert order and
//! state instead of racing the clock.
//!
//! - [`hold_after`] keeps a search's answers from landing once `n` chunks
//!   have, so a case can act on a partial set of matches. The landing loop
//!   runs on the main thread, and so does every GTK case, so the hold is
//!   thread-local; its guard lifts it, pass or fail.
//! - [`watch`] lists the chunk answers the waiter threads received for the
//!   searches started under it, in order, with the thread that received
//!   them.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use pdf_render::RenderError;

use super::job::ChunkAnswer;

thread_local! {
    static HOLD_AFTER: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Lifts the hold when dropped.
#[must_use = "the hold lasts only while the guard lives"]
pub(crate) struct Hold;

impl Drop for Hold {
    fn drop(&mut self) {
        HOLD_AFTER.with(|hold| hold.set(None));
    }
}

/// Holds every search's answers once `chunks` of them have landed.
pub(crate) fn hold_after(chunks: usize) -> Hold {
    HOLD_AFTER.with(|hold| hold.set(Some(chunks)));
    Hold
}

/// Whether the answer after the first `landed` must wait.
pub(super) fn holds(landed: usize) -> bool {
    HOLD_AFTER.with(|hold| hold.get().is_some_and(|after| landed >= after))
}

/// One chunk answer as a waiter thread received it from the actor.
pub(crate) struct Answer {
    pub(crate) at: Instant,
    pub(crate) cancelled: bool,
    pub(crate) thread: Option<String>,
}

thread_local! {
    static WATCHING: Cell<Option<u64>> = const { Cell::new(None) };
}

static NEXT_WATCH: AtomicU64 = AtomicU64::new(1);

/// Every answer recorded, tagged with the watch its search started under.
static ANSWERS: Mutex<Vec<(u64, Answer)>> = Mutex::new(Vec::new());

/// The answers of the searches started while it lives, and only those: an
/// earlier case's waiter that is still answering records under its own
/// watch, not this one.
#[must_use = "only searches started while the watch lives are recorded"]
pub(crate) struct Watch {
    id: u64,
}

/// Starts recording the answers of every search started from here on, on
/// this thread, until the returned watch drops.
pub(crate) fn watch() -> Watch {
    let id = NEXT_WATCH.fetch_add(1, Ordering::Relaxed);
    WATCHING.with(|watching| watching.set(Some(id)));
    Watch { id }
}

impl Watch {
    /// This watch's answers received since the last call, oldest first.
    /// Other watches' answers stay for them: a plain test can run beside a
    /// GTK case.
    pub(crate) fn answers(&self) -> Vec<Answer> {
        let mut answers = lock_answers();
        let (own, others): (Vec<_>, Vec<_>) = std::mem::take(&mut *answers)
            .into_iter()
            .partition(|(watch, _)| *watch == self.id);
        *answers = others;
        own.into_iter().map(|(_, answer)| answer).collect()
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        WATCHING.with(|watching| {
            if watching.get() == Some(self.id) {
                watching.set(None);
            }
        });
    }
}

/// The watch a search started now belongs to, read on the thread that
/// starts it and handed to its waiter.
pub(super) fn watching() -> Option<u64> {
    WATCHING.with(Cell::get)
}

/// Records `answer` for `watch`; an answer no watch asked for is not kept.
pub(super) fn record(watch: Option<u64>, answer: &ChunkAnswer) {
    let Some(watch) = watch else {
        return;
    };
    let entry = Answer {
        at: Instant::now(),
        cancelled: matches!(answer, Err(RenderError::Cancelled)),
        thread: std::thread::current().name().map(str::to_owned),
    };
    lock_answers().push((watch, entry));
}

fn lock_answers() -> std::sync::MutexGuard<'static, Vec<(u64, Answer)>> {
    ANSWERS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

mod tests {
    use super::*;

    /// An earlier case's waiter can still be answering when the next case
    /// starts; its answers must not count towards the new case.
    #[test]
    fn a_watch_sees_only_the_answers_of_searches_started_under_it() {
        let earlier = watch();
        let late = watching();
        let current = watch();
        let own = watching();

        record(late, &Err(RenderError::Cancelled));
        record(own, &Ok(Vec::new()));
        record(None, &Ok(Vec::new()));

        let answers = current.answers();
        assert_eq!(answers.len(), 1, "only the current watch's answer");
        assert!(!answers[0].cancelled);
        let late = earlier.answers();
        assert_eq!(late.len(), 1, "the late answer stays the earlier watch's");
        assert!(late[0].cancelled);
    }
}

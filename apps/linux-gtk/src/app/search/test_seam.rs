//! What the search tests need to see and to hold, so they assert order and
//! state instead of racing the clock.
//!
//! - [`hold_after`] keeps a search's answers from landing once `n` chunks
//!   have, so a case can act on a partial set of matches. The landing loop
//!   runs on the main thread, and so does every GTK case, so the hold is
//!   thread-local; its guard lifts it, pass or fail.
//! - [`take_answers`] lists the chunk answers the waiter threads received,
//!   in order, with the thread that received them.

use std::cell::Cell;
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

static ANSWERS: Mutex<Vec<Answer>> = Mutex::new(Vec::new());

pub(super) fn record(answer: &ChunkAnswer) {
    let entry = Answer {
        at: Instant::now(),
        cancelled: matches!(answer, Err(RenderError::Cancelled)),
        thread: std::thread::current().name().map(str::to_owned),
    };
    ANSWERS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(entry);
}

/// The answers received since the last call, oldest first.
pub(crate) fn take_answers() -> Vec<Answer> {
    std::mem::take(
        &mut *ANSWERS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()),
    )
}

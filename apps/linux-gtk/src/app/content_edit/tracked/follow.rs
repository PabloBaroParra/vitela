//! Lending this shell's session to `pdf_save::tracked`, which keeps the
//! groups and locks on their items: at an edit's door, and over a save.

use pdf_save::tracked::{self, Saved};

use crate::app::content_edit::checkpoint::Live;
use crate::app::state::{DocumentSession, Viewer};

/// [`tracked::Watch`] for a whole session. Holds nothing where there is no
/// base to save against, which no checkpoint ever swaps.
pub(crate) struct Watch(Option<tracked::Watch>);

/// Call before an edit is recorded or a history step taken.
pub(crate) fn watch(session: &mut DocumentSession) -> Watch {
    Watch(Live::of(session).map(|mut live| tracked::watch(&mut live)))
}

impl Watch {
    /// The edit watched for was recorded.
    pub(crate) fn edited(self, session: &mut DocumentSession) {
        if let Some((watch, mut live)) = self.0.zip(Live::of(session)) {
            watch.edited(&mut live);
        }
    }

    /// The history step watched for was taken, back when `undo`.
    pub(crate) fn stepped(self, session: &mut DocumentSession, undo: bool) {
        if let Some((watch, mut live)) = self.0.zip(Live::of(session)) {
            watch.stepped(&mut live, undo);
        }
    }
}

/// Takes in the edits recorded since the queue was last looked at.
pub(crate) fn note_edits(session: &mut DocumentSession) {
    if let Some(document) = session.document_model.as_ref() {
        session.content_tracked.note_edits(&document.pending_edits);
    }
}

/// Lifts the groups and locks off the document on screen, about to be
/// reopened from the file a save wrote.
pub(crate) fn take_saved(viewer: &Viewer) -> Saved {
    let mut state = viewer.state.borrow_mut();
    let live = state.session.as_mut().and_then(Live::of);
    live.map_or_else(Saved::default, |mut live| live.take_saved())
}

/// Puts what [`take_saved`] lifted on the session the reopen installed.
pub(crate) fn restore_saved(viewer: &Viewer, saved: Saved) {
    let mut state = viewer.state.borrow_mut();
    if let Some(mut live) = state.session.as_mut().and_then(Live::of) {
        live.restore_saved(saved);
    }
}

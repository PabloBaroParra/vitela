//! What the inspector asks a page about the selection, asked again only when
//! the selection or the document changed: the answers take a read of the
//! page, and the panel refreshes far more often than either changes.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use pdf_edit::Selection;

use crate::app::state::DocumentSession;

/// What an answer was given for: the open file (by the address of its
/// bytes, so a tab switch asks again), the edit, the checkpoint, the
/// history step and the selection.
type Key = (usize, u64, u64, usize, Selection);

/// The last answer, and what it was given for.
#[derive(Clone)]
pub(super) struct Asked<T>(Rc<RefCell<Option<(Key, T)>>>);

impl<T> Default for Asked<T> {
    fn default() -> Self {
        Self(Rc::default())
    }
}

impl<T: Clone> Asked<T> {
    pub(super) fn get(
        &self,
        session: &DocumentSession,
        members: Selection,
        ask: impl FnOnce(&Selection) -> T,
    ) -> T {
        let key = (
            session
                .save_backing
                .as_ref()
                .map_or(0, |backing| Arc::as_ptr(&backing.original_bytes) as usize),
            session.edit_revision,
            session.content_checkpoints.generation(),
            session
                .document_model
                .as_ref()
                .map_or(0, |document| document.pending_edits.undo_depth()),
            members,
        );
        if let Some((cached, answer)) = self.0.borrow().as_ref() {
            if *cached == key {
                return answer.clone();
            }
        }
        let answer = ask(&key.4);
        *self.0.borrow_mut() = Some((key, answer.clone()));
        answer
    }
}

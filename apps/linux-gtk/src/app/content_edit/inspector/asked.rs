//! What the inspector asks a page about the selection, asked again only when
//! the selection or the document changed: the answers take a read of the
//! page, and the panel refreshes far more often than either changes.
//!
//! Asking copies the document, so an edit that leaves the pages' content as
//! it was does not call for it: whoever records one says so ([`BeforeEdit`])
//! and the answers go on to the document it made. Only what is seen to be
//! such an edit counts; after anything else they are asked for again.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use pdf_document::Command;
use pdf_edit::Selection;

use crate::app::state::DocumentSession;

/// The document as it is now: the open file (by the address of its bytes, so
/// a tab switch is another), the edit, the checkpoint and the history step.
pub(crate) type Stamp = (usize, u64, u64, usize);

pub(crate) fn stamp(session: &DocumentSession) -> Stamp {
    (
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
    )
}

/// The document as an edit is about to find it.
#[derive(Clone, Copy)]
pub(crate) struct BeforeEdit {
    stamp: Stamp,
    /// How many commands its queue held. A step may also fold into one of
    /// them, and then the last command is not what the step did.
    entries: usize,
}

impl BeforeEdit {
    pub(super) fn of(session: &DocumentSession) -> Self {
        Self {
            stamp: stamp(session),
            entries: session
                .document_model
                .as_ref()
                .map_or(0, |document| document.pending_edits.entries().len()),
        }
    }

    /// The document now, if one edit has been made since and all it did is
    /// add commands to the queue that no page's content is touched by.
    fn after_leaving_content(self, session: &DocumentSession) -> Option<Stamp> {
        let now = stamp(session);
        let (file, edit, checkpoint, step) = self.stamp;
        let log = &session.document_model.as_ref()?.pending_edits;
        let added = log.entries().get(self.entries..)?;
        let is_one_edit = (now.0, now.1, now.2) == (file, edit + 1, checkpoint)
            && !added.is_empty()
            && now.3 == step + added.len();
        (is_one_edit && added.iter().all(leaves_content)).then_some(now)
    }
}

/// Whether `command` changes no page's content, and no page's place or turn.
fn leaves_content(command: &Command) -> bool {
    command.is_annotation_edit()
        || matches!(
            command,
            Command::SetFieldValue { .. } | Command::SetDocumentInfo { .. }
        )
}

/// What an answer was given for: the document and the selection.
type Key = (Stamp, Selection);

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
        let key = (stamp(session), members);
        if let Some((cached, answer)) = self.0.borrow().as_ref() {
            if *cached == key {
                return answer.clone();
            }
        }
        let answer = ask(&key.1);
        *self.0.borrow_mut() = Some((key, answer.clone()));
        answer
    }

    /// Keeps the answer given for the document `before` an edit, if the edit
    /// left the pages' content alone.
    pub(super) fn carry_over(&self, session: &DocumentSession, before: BeforeEdit) {
        let mut asked = self.0.borrow_mut();
        let Some(((stamped, _), _)) = asked.as_mut() else {
            return;
        };
        if *stamped != before.stamp {
            return;
        }
        if let Some(now) = before.after_leaving_content(session) {
            *stamped = now;
        }
    }

    /// What `read` makes of the answer for `members`, if it was asked for.
    pub(super) fn known<R>(
        &self,
        session: &DocumentSession,
        members: &Selection,
        read: impl FnOnce(&T) -> R,
    ) -> Option<R> {
        let asked = self.0.borrow();
        let ((stamped, of), answer) = asked.as_ref()?;
        (*stamped == stamp(session) && of == members).then(|| read(answer))
    }
}

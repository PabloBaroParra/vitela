//! In-memory checkpoints: the "save and reopen" a reader used to do by hand,
//! done by the core when an edit needs it.
//!
//! The policy — when a session may checkpoint, how a refused edit is rebound
//! to the new base, how undo and redo walk across one — is
//! `pdf_save::checkpoint`'s, shared with the shells that call the core
//! directly. What is left here is how this session hands its parse, its bytes
//! and its queue to it.

use pdf_save::tracked::{self, Tracked, TrackedSession};

use super::*;

/// One base as this session keeps it: the parse and the bytes it came from.
pub(super) type Base = (Arc<LopdfDocument>, Vec<u8>);

impl pdf_save::CheckpointSession for DocumentState {
    type Base = Base;

    fn document(&self) -> &Document {
        &self.document
    }

    fn document_mut(&mut self) -> &mut Document {
        &mut self.document
    }

    fn base(&self) -> &LopdfDocument {
        &self.base
    }

    fn original_bytes(&self) -> Option<&[u8]> {
        self.original_bytes.as_deref()
    }

    fn has_password(&self) -> bool {
        self.render_password.is_some()
    }

    fn has_imported_sources(&self) -> bool {
        !self.imported.is_empty()
    }

    fn checkpoints(&self) -> &pdf_save::Checkpoints<Base> {
        &self.checkpoints
    }

    fn checkpoints_mut(&mut self) -> &mut pdf_save::Checkpoints<Base> {
        &mut self.checkpoints
    }

    fn checkpointed_base(&self, base: LopdfDocument, bytes: Vec<u8>) -> Base {
        (Arc::new(base), bytes)
    }

    fn replace_base(&mut self, (base, bytes): Base) -> Base {
        let base = std::mem::replace(&mut self.base, base);
        let bytes = self
            .original_bytes
            .replace(bytes)
            .expect("a checkpointed session has original bytes");
        (base, bytes)
    }
}

impl TrackedSession for DocumentState {
    fn shared_base(&self) -> Arc<LopdfDocument> {
        self.base.clone()
    }

    fn tracked_mut(&mut self) -> &mut Tracked {
        &mut self.tracked
    }
}

impl DocumentState {
    /// The groups, with every edit recorded so far taken in: an item just
    /// added can be grouped, and one undone is not taken for it.
    pub(crate) fn tracked_now(&mut self) -> &mut Tracked {
        self.tracked.note_edits(&self.document.pending_edits);
        &mut self.tracked
    }

    pub(crate) fn tracked(&self) -> &Tracked {
        &self.tracked
    }

    /// Records the page-content edit `command` through `apply`,
    /// checkpointing once when `apply` refuses it and the session may take
    /// one. See `pdf_save::content_edit::record_content`.
    ///
    /// The one door of every edit that may swap the base: the groups follow
    /// their items through it.
    pub(crate) fn record_with_checkpoint(
        &mut self,
        command: Command,
        apply: impl FnMut(&mut DocumentState, Command) -> Result<(), FfiError>,
    ) -> Result<(), FfiError> {
        let watch = tracked::watch(self);
        let recorded = pdf_save::content_edit::record_content(self, command, apply);
        // Told of a refusal too: it left the base as it was.
        watch.edited(self);
        recorded
    }

    pub(super) fn can_undo(&self) -> bool {
        pdf_save::checkpoint::can_undo(self)
    }

    pub(super) fn can_redo(&self) -> bool {
        pdf_save::checkpoint::can_redo(self)
    }

    pub(super) fn content_base_generation(&self) -> u64 {
        self.checkpoints.generation()
    }

    pub(super) fn undo(&mut self) -> bool {
        let watch = tracked::watch(self);
        let stepped = pdf_save::checkpoint::undo(self);
        watch.stepped(self, true);
        stepped
    }

    pub(super) fn redo(&mut self) -> bool {
        let watch = tracked::watch(self);
        let stepped = pdf_save::checkpoint::redo(self);
        watch.stepped(self, false);
        stepped
    }

    pub(crate) fn may_checkpoint(&self) -> bool {
        pdf_save::checkpoint::may_checkpoint(self)
    }
}

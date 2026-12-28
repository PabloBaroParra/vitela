//! The comment threads the panel changes: replying, resolving and reopening,
//! retyping and deleting, each one undo step, by the core's rules
//! (`pdf_annotate::comments`), as `pdf-ffi`'s comment commands. A thread is
//! named by the id of the annotation that carries it, one of the session's or
//! one the opened file carried (lifted on open).
//!
//! A reply and a review state carry no author and no date: the session has
//! neither to give, on any shell.

use pdf_annotate::AnnotateError;
use pdf_document::{AnnotationId, CommentMeta};
use pdf_save::{EditClass, ThreadComment};

use super::DocumentModel;
use crate::error::EngineError;

/// A change to a comment thread, by the id of its root.
#[derive(Debug, Clone, PartialEq)]
pub enum CommentEdit {
    Reply {
        id: u32,
        contents: String,
    },
    SetResolved {
        id: u32,
        resolved: bool,
    },
    SetText {
        id: u32,
        contents: String,
    },
    /// The comment with its replies and review states.
    RemoveThread {
        id: u32,
    },
}

/// Why a thread takes no change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentFreeze {
    /// Read straight from its file, without an id: an imported PDF's, or one
    /// written inline.
    ReadOnly,
    Locked,
    /// The file carries it and is certified against changing its comments.
    Certified,
}

impl DocumentModel {
    /// Gates, builds and records one change to a comment thread as one undo
    /// step; what is already so records nothing. Refused with
    /// `EditNotPermitted` when the document withholds the annotate permission
    /// (asked first), `AnnotationNotFound` for a comment that is gone (or
    /// whose page is), `UnsupportedOperation` for a locked thread or a text
    /// its own appearance draws, and `EditNotPermitted` for a file's comment
    /// its certification keeps as it is.
    pub fn apply_comment_edit(&mut self, edit: CommentEdit) -> Result<(), EngineError> {
        pdf_save::check_edit(self.document.security.as_ref(), EditClass::ANNOTATION)?;
        let (CommentEdit::Reply { id, .. }
        | CommentEdit::SetResolved { id, .. }
        | CommentEdit::SetText { id, .. }
        | CommentEdit::RemoveThread { id }) = edit;
        let id = AnnotationId(u64::from(id));
        let annotations = &self.document.annotations;
        // The model keeps the comments of a removed page, for its undo.
        annotations
            .get(id)
            .filter(|comment| self.document.render_index(comment.page).is_some())
            .ok_or(AnnotateError::AnnotationNotFound(id))?;
        let ids = &mut self.annotation_ids;
        let meta = CommentMeta::default();
        let command = match edit {
            CommentEdit::Reply { contents, .. } => Some(pdf_annotate::add_reply(
                ids,
                annotations,
                id,
                contents,
                meta,
            )?),
            CommentEdit::SetResolved { resolved, .. } => {
                pdf_annotate::set_comment_resolved(ids, annotations, id, resolved, meta)?
            }
            CommentEdit::SetText { contents, .. } => {
                pdf_annotate::edit_comment_text(&self.document, id, &contents, None)?
            }
            CommentEdit::RemoveThread { .. } => {
                Some(pdf_annotate::remove_comment_thread(annotations, id)?)
            }
        };
        let Some(command) = command else {
            return Ok(());
        };
        pdf_save::check_file_comment_edit(&self.document, &command)?;
        self.record(command)
    }

    /// Why the thread `root` roots takes no change, or `None` when it does.
    pub fn comment_freeze(&self, root: &ThreadComment) -> Option<CommentFreeze> {
        let files = &self.document.file_annotations;
        match root.annotation {
            None => Some(CommentFreeze::ReadOnly),
            Some(_) if root.meta.locked => Some(CommentFreeze::Locked),
            Some(id) if files.certified_unchangeable() && files.contains(id) => {
                Some(CommentFreeze::Certified)
            }
            Some(_) => None,
        }
    }

    /// Whether the text of `root` can be retyped, frozen or not.
    pub fn comment_text_editable(&self, root: &ThreadComment) -> bool {
        root.annotation
            .is_some_and(|id| pdf_annotate::comment_text_editable(&self.document, id))
    }
}

#[cfg(test)]
mod tests;

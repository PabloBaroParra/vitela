//! Read-only comment vocabulary, separate from editable session annotations.
//! Threads are changed through `apply_edit`, by the ids listed here.

use pdf_annotate::AnnotateError;
use pdf_document::{Document, ReviewStatus};
use pdf_save::{CommentThread, ThreadComment};

use crate::types::FfiRect;

/// A saved comment or a pending session note, addressed by current page position.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiComment {
    pub page: u32,
    pub rect: FfiRect,
    pub contents: String,
    pub author: Option<String>,
    pub date: Option<String>,
    /// The model annotation's id: a pending note's, or a comment the opened
    /// file carried (lifted into the model on open). `None` for an imported
    /// PDF's comments, which are read-only.
    pub annotation_id: Option<u64>,
}

/// One comment of a thread: its root or one of its replies.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiThreadComment {
    pub contents: String,
    pub author: Option<String>,
    /// When it was written, else last changed, as `D:YYYYMMDDHHmmSS` and an
    /// offset. `None` when the file gives no date that reads as one.
    pub date: Option<String>,
    /// The id an edit takes. `None` for a comment that is read-only: an
    /// imported PDF's, or one written inline in the file.
    pub annotation_id: Option<u64>,
    /// Whether its text can be changed while the thread is unlocked. Not for
    /// a read-only comment, nor for a text box the file carried, whose words
    /// are drawn by its own appearance, nor for a reply the file locked.
    pub text_editable: bool,
}

/// A comment, its replies in order, and whether it is resolved and locked.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiCommentThread {
    pub page: u32,
    pub rect: FfiRect,
    pub root: FfiThreadComment,
    pub replies: Vec<FfiThreadComment>,
    pub resolved: bool,
    /// The whole thread refuses every change but unlocking it.
    pub locked: bool,
}

/// `thread` as a shell reads it. `document` holds it, and says which texts
/// can be changed.
pub(crate) fn ffi_thread(document: &Document, thread: CommentThread) -> FfiCommentThread {
    let replies = thread.replies.into_iter().map(|reply| {
        // The file can lock a reply on its own, and only a root unlocks.
        let own_lock = reply.meta.locked;
        let mut reply = ffi_comment(document, reply);
        reply.text_editable &= !own_lock;
        reply
    });
    FfiCommentThread {
        page: thread.root.page as u32,
        rect: thread.root.rect.into(),
        replies: replies.collect(),
        resolved: thread.state.is_some_and(|state| state.status.is_resolved()),
        locked: thread.root.meta.locked,
        root: ffi_comment(document, thread.root),
    }
}

fn ffi_comment(document: &Document, comment: ThreadComment) -> FfiThreadComment {
    let date = comment.meta.created.or(comment.meta.modified);
    FfiThreadComment {
        // The core's own rule, whatever kind of annotation carries it.
        text_editable: comment.annotation.is_some_and(|id| {
            !matches!(
                pdf_annotate::edit_comment_text(document, id, "", None),
                Err(AnnotateError::UnsupportedOperation(_))
            )
        }),
        contents: comment.contents,
        author: comment.meta.author,
        date: date.map(|date| date.to_pdf_string()),
        annotation_id: comment.annotation.map(|id| id.0),
    }
}

/// The review state that resolves a thread, or reopens it.
pub(crate) fn review_status(resolved: bool) -> ReviewStatus {
    if resolved {
        ReviewStatus::Completed
    } else {
        ReviewStatus::None
    }
}

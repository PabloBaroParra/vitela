//! The `Engine`'s comment edits: what the comments panel does to a thread, by
//! the `annotationId` `Engine.commentThreads` gives its comment. The rules
//! live in [`crate::model`]'s comment module, over the core.

use wasm_bindgen::prelude::*;

use super::edit::Edit;
use super::EditCommand;
use crate::model::CommentEdit;

/// Each is one undo step, refused with `AnnotationNotFound` for a comment that
/// is gone and with `UnsupportedOperation` for a locked one.
#[wasm_bindgen]
impl EditCommand {
    /// Replies to the thread comment `id` roots, with no author and no date.
    #[wasm_bindgen(js_name = addCommentReply)]
    pub fn add_comment_reply(id: u32, contents: String) -> Self {
        EditCommand(Edit::Comment(CommentEdit::Reply { id, contents }))
    }

    /// Resolves the thread comment `id` roots, or reopens it. What it already
    /// is records nothing.
    #[wasm_bindgen(js_name = setCommentResolved)]
    pub fn set_comment_resolved(id: u32, resolved: bool) -> Self {
        EditCommand(Edit::Comment(CommentEdit::SetResolved { id, resolved }))
    }

    /// Retypes comment `id`; its author stays. The text it has records
    /// nothing.
    #[wasm_bindgen(js_name = setCommentText)]
    pub fn set_comment_text(id: u32, contents: String) -> Self {
        EditCommand(Edit::Comment(CommentEdit::SetText { id, contents }))
    }

    /// Removes comment `id` with its replies and review states. One the file
    /// carries makes `previewStale` true and moves `paintRevision`: pdfium
    /// draws it.
    #[wasm_bindgen(js_name = removeCommentThread)]
    pub fn remove_comment_thread(id: u32) -> Self {
        EditCommand(Edit::Comment(CommentEdit::RemoveThread { id }))
    }
}

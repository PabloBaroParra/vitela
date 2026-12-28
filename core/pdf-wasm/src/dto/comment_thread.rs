//! The comment threads `Engine.commentThreads` hands to JavaScript: each
//! comment with its replies and its review status, for the comments panel and
//! a review summary. `Engine.comments` stays the flat list.

use pdf_document::{CommentMeta, ReviewStatus};
use pdf_save::{Comment, CommentThread, ListedThread, ThreadComment};
use wasm_bindgen::prelude::*;

use crate::convert::annotation::{pack_rgb, rect_values};
use crate::dto::CommentEntry;
use crate::model::{CommentFreeze, DocumentModel};

/// One comment and its replies.
#[wasm_bindgen]
#[derive(Debug, Clone)]
pub struct CommentThreadEntry {
    thread: CommentThread,
    listed: Vec<Comment>,
    freeze: Option<CommentFreeze>,
    text_editable: bool,
}

impl CommentThreadEntry {
    /// `model` holds `thread`, and says what can be changed of it.
    pub(crate) fn new(
        model: &DocumentModel,
        ListedThread { thread, listed }: ListedThread,
    ) -> Self {
        CommentThreadEntry {
            freeze: model.comment_freeze(&thread.root),
            text_editable: model.comment_text_editable(&thread.root),
            thread,
            listed,
        }
    }
}

#[wasm_bindgen]
impl CommentThreadEntry {
    /// Position of its page now.
    #[wasm_bindgen(getter)]
    pub fn page(&self) -> u32 {
        // Positions crossed in as `u32`, so they fit going out.
        self.thread.root.page as u32
    }

    /// `x, y, width, height`.
    #[wasm_bindgen(getter)]
    pub fn rect(&self) -> Vec<f64> {
        rect_values(self.thread.root.rect)
    }

    /// The PDF `/Subtype` of the annotation that carries it (`Text`, `Highlight`, ...).
    #[wasm_bindgen(getter)]
    pub fn subtype(&self) -> String {
        self.thread.root.subtype.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn contents(&self) -> String {
        self.thread.root.contents.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn author(&self) -> Option<String> {
        self.thread.root.meta.author.clone()
    }

    /// See [`written`].
    #[wasm_bindgen(getter)]
    pub fn date(&self) -> Option<String> {
        written(&self.thread.root.meta)
    }

    /// The file's own date string, unparsed: its last change (`/M`), else its
    /// `/CreationDate`, as `CommentEntry.date` has it. Absent for a comment
    /// the session wrote.
    #[wasm_bindgen(getter, js_name = fileDate)]
    pub fn file_date(&self) -> Option<String> {
        self.thread.root.file_date.clone()
    }

    /// The annotation's own colour, `0xRRGGBB`; absent when it has none.
    #[wasm_bindgen(getter)]
    pub fn color(&self) -> Option<u32> {
        self.thread.root.color.map(pack_rgb)
    }

    /// Whether its latest review state settles it (the core's rule).
    #[wasm_bindgen(getter)]
    pub fn resolved(&self) -> bool {
        self.thread
            .state
            .as_ref()
            .is_some_and(|state| state.status.is_resolved())
    }

    /// Its latest review state as the PDF names it (`Accepted`, `Rejected`,
    /// `Completed`); absent for one never set or taken back.
    #[wasm_bindgen(getter)]
    pub fn status(&self) -> Option<String> {
        let name = match self.thread.state.as_ref()?.status {
            ReviewStatus::None => return None,
            ReviewStatus::Accepted => "Accepted",
            ReviewStatus::Rejected => "Rejected",
            ReviewStatus::Completed => "Completed",
        };
        Some(name.to_string())
    }

    /// See [`CommentEntry::annotation_id`].
    #[wasm_bindgen(getter, js_name = annotationId)]
    pub fn annotation_id(&self) -> Option<u32> {
        self.thread
            .root
            .annotation
            .and_then(|id| u32::try_from(id.0).ok())
    }

    /// Why its thread takes no change: `readOnly` (read straight from its
    /// file: an imported PDF's, or one written inline), `locked` or
    /// `certified` (the file's certification keeps it). Absent when it does.
    #[wasm_bindgen(getter)]
    pub fn frozen(&self) -> Option<String> {
        let name = match self.freeze? {
            CommentFreeze::ReadOnly => "readOnly",
            CommentFreeze::Locked => "locked",
            CommentFreeze::Certified => "certified",
        };
        Some(name.to_string())
    }

    /// Whether its text can be retyped while the thread takes changes: not a
    /// text box the file drew itself.
    #[wasm_bindgen(getter, js_name = textEditable)]
    pub fn text_editable(&self) -> bool {
        self.text_editable
    }

    /// Its replies, in thread order.
    #[wasm_bindgen(getter)]
    pub fn replies(&self) -> Vec<CommentReplyEntry> {
        self.thread
            .replies
            .iter()
            .cloned()
            .map(Into::into)
            .collect()
    }

    /// The entries of `Engine.comments` that are part of it: itself, its
    /// replies, and the review states with text it shows nowhere else.
    #[wasm_bindgen(getter)]
    pub fn listed(&self) -> Vec<CommentEntry> {
        self.listed.iter().cloned().map(Into::into).collect()
    }
}

/// One reply of a thread.
#[wasm_bindgen]
#[derive(Debug, Clone)]
pub struct CommentReplyEntry {
    reply: ThreadComment,
}

impl From<ThreadComment> for CommentReplyEntry {
    fn from(reply: ThreadComment) -> Self {
        CommentReplyEntry { reply }
    }
}

#[wasm_bindgen]
impl CommentReplyEntry {
    #[wasm_bindgen(getter)]
    pub fn contents(&self) -> String {
        self.reply.contents.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn author(&self) -> Option<String> {
        self.reply.meta.author.clone()
    }

    /// See [`written`].
    #[wasm_bindgen(getter)]
    pub fn date(&self) -> Option<String> {
        written(&self.reply.meta)
    }

    /// The file's own date string, unparsed: its last change (`/M`), else its
    /// `/CreationDate`, as `CommentEntry.date` has it. Absent for a comment
    /// the session wrote.
    #[wasm_bindgen(getter, js_name = fileDate)]
    pub fn file_date(&self) -> Option<String> {
        self.reply.file_date.clone()
    }
}

/// When a comment was written: its creation date, else its last
/// modification, always in the full form `D:YYYYMMDDHHmmSS` followed by `Z`
/// or `+HH'mm'`. Absent when the file gives none that reads as a PDF date.
fn written(meta: &CommentMeta) -> Option<String> {
    meta.created
        .or(meta.modified)
        .map(|date| date.to_pdf_string())
}

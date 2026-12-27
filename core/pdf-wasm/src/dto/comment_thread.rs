//! The comment threads `Engine.commentThreads` hands to JavaScript: each
//! comment with its replies and whether it is resolved, for a review summary.
//! `Engine.comments` stays the flat list the panel shows.

use pdf_document::CommentMeta;
use pdf_save::{Comment, CommentThread, ListedThread, ThreadComment};
use wasm_bindgen::prelude::*;

use crate::convert::annotation::{pack_rgb, rect_values};
use crate::dto::CommentEntry;

/// One comment and its replies.
#[wasm_bindgen]
#[derive(Debug, Clone)]
pub struct CommentThreadEntry {
    thread: CommentThread,
    listed: Vec<Comment>,
}

impl From<ListedThread> for CommentThreadEntry {
    fn from(ListedThread { thread, listed }: ListedThread) -> Self {
        CommentThreadEntry { thread, listed }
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
    /// replies, and the review states and group members with text it shows
    /// nowhere else.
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
}

/// When a comment was written: its creation date, else its last
/// modification, always in the full form `D:YYYYMMDDHHmmSS` followed by `Z`
/// or `+HH'mm'`. Absent when the file gives none that reads as a PDF date.
fn written(meta: &CommentMeta) -> Option<String> {
    meta.created
        .or(meta.modified)
        .map(|date| date.to_pdf_string())
}

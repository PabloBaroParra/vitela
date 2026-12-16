//! Read-only comment vocabulary, separate from editable session annotations.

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

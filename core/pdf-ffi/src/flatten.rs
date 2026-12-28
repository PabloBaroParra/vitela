//! Flatten: a copy of the open document in which its annotations are part of
//! the page content (#916), across the UniFFI boundary.
//!
//! What is drawn, what is kept and why are [`pdf_save::flatten`]'s. This
//! module hands it the live session, unsaved edits included, and carries the
//! bytes and the counts back. The handle is never changed.

use crate::document::DocumentHandle;
use crate::error::FfiError;

/// A flattened copy, and what a shell says about it once it is on disk.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiFlattenedCopy {
    pub bytes: Vec<u8>,
    /// Annotations drawn into their page. Zero is not a refusal: the copy
    /// simply held none.
    pub flattened: u32,
    /// Annotations kept because nothing could draw them.
    pub kept_without_appearance: u32,
    /// Whether the document carried a signature, which the copy breaks.
    pub signed: bool,
}

/// Writes `handle`'s document as a new PDF with its annotations flattened.
///
/// # Errors
///
/// - [`FfiError::UnsupportedOperation`] when `/P` withholds changing the page
///   content or the annotations, or when the document cannot survive a full
///   rewrite.
/// - Whatever the save itself returns.
#[uniffi::export]
pub fn flattened_copy(handle: &DocumentHandle) -> Result<FfiFlattenedCopy, FfiError> {
    let copy = handle.lock().with_save_source(pdf_save::flattened_copy)?;
    let count = |of: usize| u32::try_from(of).unwrap_or(u32::MAX);
    Ok(FfiFlattenedCopy {
        flattened: count(copy.report.flattened),
        kept_without_appearance: count(copy.report.kept_without_appearance),
        signed: copy.signed,
        bytes: copy.bytes,
    })
}

//! Flatten annotations into a copy (#916): a new PDF in which the open
//! session's annotations are part of the page content.
//!
//! ## What a flatten is
//!
//! Each flattened annotation's normal appearance (`/AP /N`, through `/AS`
//! for a dictionary of states) is drawn into its page as a Form XObject,
//! placed by PDF 32000-1 §12.5.5 (the form's `/BBox` through its `/Matrix`,
//! fitted to the annotation's `/Rect`), inside `q … Q` after the page's own
//! content — itself wrapped in `q … Q`, so whatever state it leaves cannot
//! move or tint the drawing. The annotation then leaves `/Annots`, with its
//! popup and its replies and review states: those belong to it, and a reply
//! whose `/IRT` points at nothing reads as a stray note in other viewers.
//!
//! ## What it draws, and what it keeps
//!
//! - **Drawn**: the markup subtypes a reader sees as marks on the page —
//!   Text, FreeText, Line, Square, Circle, Polygon, PolyLine, Highlight,
//!   Underline, Squiggly, StrikeOut, Stamp, Caret, Ink — and Watermark.
//! - **Missing appearances are generated** (`appearance`) for the types
//!   that can be drawn from their own keys. Vitela writes most of its own
//!   markup without `/AP` and leaves drawing to the viewer, so a flatten that
//!   only baked existing streams would flatten almost nothing the user drew.
//!   Anything else without an appearance stays an annotation and is counted
//!   ([`FlattenReport::kept_without_appearance`]).
//! - **Kept interactive**: links (a link is behaviour, not a mark), form
//!   fields and signature fields (flattening a form is a different decision:
//!   the fields stop being fillable), file attachments (the attached file
//!   would be lost), multimedia, and **Redact** — drawing a redaction mark
//!   without removing the content under it would produce a black box that
//!   reads as a redaction and is not one.
//! - **Hidden or NoView** annotations are not drawn and are kept as they are
//!   ([`FlattenReport::kept_hidden`]): the copy looks like the screen. The
//!   Print flag plays no part — the copy is what is seen, not what is printed.
//!
//! ## The copy is the session, not the file
//!
//! [`flattened_copy`] saves the live model — pending annotations, content
//! edits, page operations — through the same full-rewrite writer as Save,
//! and flattens the result before it is serialised. Nothing is recorded on
//! the model: no `Command`, no undo step, no unsaved mark. A shell's
//! "show annotations" toggle is a view setting and plays no part either.
//!
//! ## Gates
//!
//! - `/P` bits 4 (modify contents) **and** 6 (modify annotations): the copy
//!   carries the document's protection, and in it both the page content and
//!   the annotations are changed.
//! - [`crate::full_rewrite_blocker`]: a flattened copy is always a full
//!   rewrite, which an encrypted document opened with one of its passwords,
//!   or with a handler the writer cannot reproduce, cannot have. The copy
//!   keeps the protection — `SaveIntent::Default`, as an extraction does.
//! - Signatures do not survive a rewrite. Like an extraction, the copy is
//!   written anyway (nothing the user is looking at is saved over) and
//!   [`FlattenedCopy::signed`] tells the shell to say so.

pub(crate) mod appearance;
mod geometry;
mod page;
pub(crate) mod stage;
#[cfg(test)]
mod tests;

use std::fmt;

use pdf_document::Document;

use crate::error::SaveError;
use crate::rewrite::{full_rewrite_blocker, RewriteBlocker};
use crate::security::SaveIntent;
use crate::strategy::{
    self, AnnotationLayer, Compression, SaveOptions, SaveSource, SignatureAcknowledgement,
};

/// What a flatten did, counted over every page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FlattenReport {
    /// Annotations drawn into their page and removed.
    pub flattened: usize,
    /// Of those, the ones drawn from an appearance generated here because
    /// the annotation had none.
    pub generated: usize,
    /// Annotations of a flattened subtype kept because they had no
    /// appearance and none could be generated.
    pub kept_without_appearance: usize,
    /// Annotations of a flattened subtype kept because they are Hidden or
    /// NoView, so the screen does not show them either.
    pub kept_hidden: usize,
}

/// The bytes of a flattened copy and what went into them.
#[derive(Debug, Clone)]
pub struct FlattenedCopy {
    pub bytes: Vec<u8>,
    pub report: FlattenReport,
    /// Whether the document carried a signature, which the copy's rewrite
    /// leaves unverifiable.
    pub signed: bool,
}

/// Why [`flattened_copy`] produced no file. The [`fmt::Display`] text of
/// every variant but [`Self::Save`] is written for the person a shell shows
/// it to.
#[derive(Debug)]
#[non_exhaustive]
pub enum FlattenError {
    /// `/P` withholds changing the page content or the annotations.
    ModificationDenied,
    /// The document cannot survive the full rewrite a flatten needs.
    RewriteBlocked(RewriteBlocker),
    /// The save itself failed.
    Save(SaveError),
}

impl fmt::Display for FlattenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ModificationDenied => {
                f.write_str("this document does not permit changing its pages or annotations")
            }
            Self::RewriteBlocked(RewriteBlocker::IncompleteCredentials) => f.write_str(
                "flattening rewrites the whole file, which needs both this document's user and \
                 owner passwords. Reopen it with both to continue.",
            ),
            Self::RewriteBlocked(_) => f.write_str(
                "this document's encryption cannot yet be reproduced when the file is \
                 rewritten, so it cannot be flattened",
            ),
            Self::Save(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for FlattenError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Save(error) => Some(error),
            _ => None,
        }
    }
}

impl From<SaveError> for FlattenError {
    fn from(error: SaveError) -> Self {
        Self::Save(error)
    }
}

/// The gates of a flatten, in the order [`flattened_copy`] asks them:
/// [`FlattenError::ModificationDenied`], then
/// [`FlattenError::RewriteBlocked`]. `None` when the document may be
/// flattened. Cheap — it reads the document's security only — so a shell
/// asks it before offering a file chooser.
pub fn flatten_refusal(document: &Document) -> Option<FlattenError> {
    let security = document.security.as_ref();
    if !pdf_manip::content_editing_is_allowed(security)
        || !pdf_manip::annotation_editing_is_allowed(security)
    {
        return Some(FlattenError::ModificationDenied);
    }
    full_rewrite_blocker(security).map(FlattenError::RewriteBlocked)
}

/// Writes `source` — the live session, pending edits included — as a new
/// PDF with its annotations flattened into the page content. The source is
/// not touched.
///
/// # Errors
///
/// [`flatten_refusal`]'s two gates, then [`FlattenError::Save`] from the
/// writer.
pub fn flattened_copy(source: SaveSource<'_>) -> Result<FlattenedCopy, FlattenError> {
    flattened_copy_with_options(source, SaveOptions::default())
}

pub(crate) fn flattened_copy_with_options(
    source: SaveSource<'_>,
    options: SaveOptions,
) -> Result<FlattenedCopy, FlattenError> {
    if let Some(refusal) = flatten_refusal(source.document) {
        return Err(refusal);
    }
    let input = source.input_for(
        source.document,
        SaveIntent::Default,
        SignatureAcknowledgement::ProceedAndInvalidate,
    );
    let mut report = FlattenReport::default();
    let outcome = strategy::save_with_layer(
        input,
        options,
        AnnotationLayer::Materialize,
        Compression::None,
        Some(&mut report),
    )?;
    Ok(FlattenedCopy {
        bytes: outcome.bytes,
        report,
        signed: pdf_manip::document_has_signatures(source.base),
    })
}

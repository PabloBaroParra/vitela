//! `pdf-document`: the center of the hexagonal core.
//!
//! Holds the pure PDF document data model (`Document`, `Page`, `AnnotationSet`,
//! `EditLog`, `SecurityContext` — landing in Batch 2, see `design.md`), plus
//! the page-content model (`PageContent` — Batch 21), which is modelled here
//! but deliberately not owned by `Document`; see the `content` module docs.
//!
//! This crate MUST NOT depend on pdfium, lopdf, or any I/O-performing crate —
//! it stays pure data so the render/manip/save backends remain swappable (e.g.
//! pdfium -> hayro) without touching this crate or its callers.

pub mod annotation;
pub mod audit_log;
pub mod blocks;
pub mod content;
pub mod document;
pub mod edit_log;
pub mod file_annotation;
pub mod form;
pub mod metadata;
pub mod page_range;
pub mod prune;
pub mod security;
pub mod watermark;

pub use annotation::{
    Annotation, AnnotationId, AnnotationKind, AnnotationSet, Color, CommentMeta, MarkupComment,
    Popup, Rect, ReviewStatus,
};
pub use audit_log::{AuditActor, AuditEntry, AuditEvent, AuditLog};
pub use blocks::{derive_blocks, Block, BlockSource};
pub use content::{
    Affine, Arrange, ContentClip, ContentItemId, FontKind, ImageCrop, ImageItem, ImageSource,
    LineAlign, LineAnchor, PageContent, PathItem, PathPaint, Restack, StyledText, TextPaint,
    TextRun, TextRunLook, TransformItem,
};
pub use document::{
    Document, ImportedDocumentId, Orientation, Page, PageId, PageOrigin, PageSize, Rotation,
};
pub use edit_log::{Command, EditLog};
pub use file_annotation::{FileAnnotation, FileAnnotations, FileObjectId};
pub use form::{
    FieldOrigin, FieldValue, FontFamily, FormField, FormFieldId, FormFieldKind, FormFieldSet,
    RadioOption, TextStyle,
};
pub use metadata::{DocumentInfo, PdfDate, PdfDateOffset, PdfDateParseError};
pub use page_range::PagePositionOutOfRange;
pub use prune::{prune_to, removal_runs};
pub use security::{
    Credential, EncryptionCredentials, Permissions, SecurityContext, SecurityHandler,
};
pub use watermark::{Watermark, WatermarkLayer, WatermarkMark};

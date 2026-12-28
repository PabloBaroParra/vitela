//! `pdf-ffi`: the only crate depending on `uniffi`. Exposes `DocumentHandle`
//! and `BitmapHandle` as UniFFI interface objects (Arc-based reference
//! types, never inline `Vec<u8>` records), FFI commands (open/
//! open_from_bytes/open_with_passwords/open_with_passwords_from_bytes/
//! create_blank_document/create_document_with_blank_page/render_page/
//! apply_edit/insert_image_stamp/
//! read_page_content/save_to_bytes/save_to_path/save_compressed_to_bytes/
//! save_compressed_to_path/undo/redo), and `FfiError`
//! mirroring the core crates' error types. See Batch 7 (T-039..T-043,
//! T-068 DELTA) and `design.md` "FFI Design (pdf-ffi / UniFFI)".
//!
//! ## Module map
//! - [`error`] (T-041): [`FfiError`], the single error type crossing the
//!   boundary, discriminated by variant (never a raw string), mirroring
//!   `pdf_manip`/`pdf_render`/`pdf_save`/`pdf_annotate`'s own error enums.
//! - [`types`] (part of T-040): UniFFI `Record`/`Enum` shapes for the
//!   command surface (`FfiEditCommand`, `FfiRect`, `FfiColor`, ...) and
//!   their conversions to/from the real core types.
//! - [`bitmap`] (T-039): [`BitmapHandle`], wrapping `pdf_render::BitmapHandle`
//!   with release-on-drop lifecycle (spec "Bitmap Handle Lifecycle").
//! - [`selection`] (T-061 DELTA): [`FfiPageCharacters`], wrapping
//!   `pdf_render::PageCharacters` for caret hit-testing and selection-rect
//!   queries in shells that cannot link `pdf-render` directly.
//! - [`document`] (T-039, T-040, T-068 DELTA): [`DocumentHandle`] and every
//!   FFI command function.
//! - [`form`] (T-140): the AcroForm field surface — the shapes a side panel
//!   reads (`FfiFormField` and friends) and the translation of the ten field
//!   commands into real `pdf_document::Command`s, with `pdf-form`'s own
//!   validation run before any of them is recorded. Its own module for the
//!   same reason [`compress`] is: a second crate's vocabulary.
//! - [`compress`] (T-196): the compression surface — the preset a shell
//!   offers, the save that applies it, and the report it reads back. Its own
//!   module rather than more of [`document`], because what it carries across
//!   is a second crate's vocabulary (`pdf-compress`) and one save-time
//!   decision, not another way to edit a page.
//! - [`placement`]: where page-space geometry lands on a page as drawn —
//!   the `/Rotate`-aware transform overlays need, carried from
//!   `pdf_render::selection` for shells that cannot link it.
//! - [`export`]: exporting pages as images — the page-selection grammar, the
//!   file naming and the raster ceiling a shell asks before it writes, and
//!   the encoded page itself. All of it is `pdf-save`/`pdf-render`'s; this
//!   module only carries it across.
//! - [`sign`]: signing the open document with a `.pfx`/`.p12` file — the
//!   unlocked certificate as an opaque object, the gate, and the signed
//!   bytes. `pdf-sign`'s vocabulary, carried across like [`compress`]'s.
//! - [`text_style`]: bold, italic and underline toggles on existing text —
//!   the look a shell's buttons show and the restyles a press records.
//! - [`groups`]: items of a page kept together while the document is open —
//!   `pdf_save::tracked`, which follows them through every edit.
//! - [`extract`]: extracting a subset of pages into a new PDF — the FFI twin
//!   of the Linux shell's `write::extract` chain, sharing its cut
//!   (`pdf_document::prune::prune_to`) rather than reimplementing it.
//!
//! ## Why this crate builds the FFI surface from real APIs, not port traits
//!
//! The Batch 0 port trait stubs (`RenderPort`/`ManipulationPort`/
//! `SaveStrategy` placeholders in `pdf_document`) were deleted before this
//! batch — their signatures didn't match what `pdf-render`/`pdf-manip`/
//! `pdf-save` actually ended up needing (region/options-aware rendering,
//! lopdf-backed manipulation, the incremental/full-rewrite writer split).
//! This crate calls each core crate's real, already-tested public API
//! directly (`pdf_manip::open_document*`, `pdf_save::{document_from_lopdf,
//! save_document}`, `pdf_render::PdfiumRenderer`, `pdf_annotate`'s builders)
//! rather than reintroducing a trait layer.

mod annotation_style;
mod bitmap;
mod blocks;
mod comments;
mod compress;
mod content_clipboard;
mod content_selection;
mod document;
mod error;
mod export;
mod extract;
mod flatten;
mod form;
mod freetext;
mod groups;
mod import;
mod output;
mod page_ids;
mod placement;
mod restack;
mod selection;
mod sign;
mod sign_sources;
mod split;
mod text_blocks;
mod text_style;
mod transform;
mod types;
mod watermark;

pub use annotation_style::{FfiAnnotationStyle, FfiDashPattern, FfiStroke};
pub use bitmap::BitmapHandle;
pub use blocks::{document_blocks, FfiBlockSource, FfiDocumentBlock};
pub use comments::{FfiComment, FfiCommentThread, FfiThreadComment};
pub use compress::{
    compress_presets, compressed_save_will_invalidate_signatures, compression_refusal,
    save_compressed_to_bytes, save_compressed_to_path, FfiCompressOutcome, FfiCompressPreset,
    FfiCompressRefusal, FfiCompressReport, FfiCompressWork, FfiCompressedSave,
};
pub use content_clipboard::{
    copy_content_selection, cut_content_selection, paste_content, FfiContentClip,
};
pub use content_selection::{
    move_content_selection, place_content_selection, remove_content_selection, FfiContentSelection,
};
pub use document::{
    apply_edit, create_blank_document, create_document_with_blank_page, insert_image_stamp, open,
    open_from_bytes, open_with_passwords, open_with_passwords_from_bytes, protect_to_bytes,
    protection_will_invalidate_signatures, redo, refresh_preview, render_page, render_page_tiles,
    save_to_bytes, save_to_path, stamp_placement, undo, will_invalidate_signatures, DocumentHandle,
};
pub use error::FfiError;
pub use export::{
    export_page_image, first_page_too_large_to_export, page_image_file_name, parse_page_selection,
    FfiExportFormat,
};
pub use extract::{extract_pages_to_pdf, extract_source_is_signed};
pub use flatten::{flattened_copy, FfiFlattenedCopy};
pub use form::{
    FfiFieldOrigin, FfiFieldValue, FfiFontFamily, FfiFormField, FfiFormFieldKind, FfiRadioOption,
    FfiTextStyle,
};
pub use freetext::freetext_layout;
pub use groups::{
    carry_tracked_items, group_content_selection, read_page_groups, ungroup_content_selection,
    FfiContentGroup,
};
pub use import::{
    import_pdf, import_prepared, import_refusal, prepare_import, FfiBatchImportReport,
    FfiImportReport, PreparedImport,
};
pub use output::output_snapshot;
pub use page_ids::page_ids;
pub use placement::{
    place_point, place_rect, point_to_pdf, FfiPagePlacement, FfiPageRotation, FfiPlacedRect,
};
pub use restack::{
    restack_annotation, restack_content_selection, FfiAnnotationRestackRefusal, FfiRestack,
    FfiRestackOutcome, FfiRestackRefusal,
};
pub use selection::{FfiCaretRange, FfiPageCharacters};
pub use sign::{
    open_signing_certificate, reopen_signed_document, sign_to_bytes, signing_refusal,
    FfiSigningIdentity, SigningCertificate,
};
pub use sign_sources::{
    open_platform_signing_source, open_token_signing_source, FfiPlatformSigningIdentity,
    FfiSigningAlgorithm, PlatformSigningSource,
};
pub use split::{plan_split, FfiSplitPart};
pub use text_blocks::{
    move_text_block, read_page_paragraph_blocks, read_page_text_blocks, remove_text_block,
    retype_text_block,
};
pub use text_style::{
    restyle_text_runs, text_run_look, FfiTextRunLook, FfiTextRunLookState, FfiTextRunRestyle,
};
pub use transform::{
    read_page_image_turns, transform_content_selection, FfiContentTransform, FfiImageTurn,
    FfiTransformOutcome, FfiTransformRefusal,
};
pub use types::{
    FfiAnnotation, FfiAnnotationKind, FfiColor, FfiContentImageItem, FfiContentPathItem,
    FfiContentTextRun, FfiDocumentInfo, FfiEditCommand, FfiFontKind, FfiFreeTextLayout,
    FfiFreeTextLine, FfiImageWatermark, FfiOrientation, FfiPageContent, FfiPageDimensions,
    FfiPageSize, FfiPathPaint, FfiPdfDate, FfiPdfDateOffset, FfiPoint, FfiRect, FfiRenderOptions,
    FfiRenderTile, FfiSaveIntent, FfiSearchResult, FfiSignatureAcknowledgement, FfiTextAlignment,
    FfiTextBlock, FfiTextLine, FfiTextRect, FfiTextRun, FfiWatermark, FfiWatermarkLayer,
};
pub use watermark::{default_image_watermark, default_watermark};

uniffi::setup_scaffolding!();

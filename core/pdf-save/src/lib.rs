//! `pdf-save`: two writer modes — incremental-update (primary/default) and
//! full-rewrite (structural operations) — plus encrypted-save re-encryption, explicit
//! strip-protection audit logging, deterministic clock/ID-generator hooks,
//! and image export. See Batch 6 (T-032..T-038) and `design.md` "Save
//! Pipeline".
//!
//! ## Module map
//! - [`bridge`] (T-032a): population-on-open + replay-on-save between
//!   `pdf_document::Document` and `pdf_manip::LopdfDocument` — the mandatory
//!   verify-checkpoint gate this batch had to resolve before anything else.
//! - [`annotations`] (part of T-032): writes `Annotation`s into a real lopdf
//!   object graph, assigning the real object ids `pdf-annotate`'s appearance
//!   builders leave as placeholders.
//! - [`security`] (T-034, T-035): re-encrypt-by-default / explicit-strip save
//!   intent for the full-rewrite writer.
//! - [`rewrite`]: whether an encrypted document could be fully rewritten at
//!   all — the question a shell asks before letting an edit be recorded
//!   (batch PDF assembly section 5).
//! - [`edit_gate`] (B26 T-223): the permission and rewrite questions asked
//!   before any edit is recorded, in the order every boundary asks them.
//! - [`clock`] (T-036): injectable clock + trailer-`/ID` generator hooks.
//! - [`content`] (T-156): replays page-content edits (Batch 21) at save
//!   time, and reports whether the rewrite invalidates existing signatures.
//! - [`clipboard`] (B25 T-209): the content clipboard's queue rules — copy,
//!   paste, and what a selection edit does with a pending paste.
//! - [`content_edit`] (T-258a): the questions asked around a page-content
//!   edit — whether it is allowed at all, whether an image could be
//!   replaced, whether a run has a pending move — and recording one through
//!   a checkpointing session.
//! - [`record`] (B25): how a page-content edit joins the pending queue —
//!   folded into the queued edit of the same item, or validated and
//!   appended. Every shell records through it.
//! - [`inserted_text`] (#974): new text in the look of the text it is typed
//!   next to.
//! - [`compress`] (T-195, Batch 24): the compressed-save entry point — when
//!   `pdf-compress` runs over what the writer produced, and the two gates
//!   that decide whether it may.
//! - [`metadata`] (T-170, Batch 22): applies `Command::SetDocumentInfo` to
//!   the `/Info` dict at save time.
//! - [`strategy`] (T-032, T-033): writer selection and
//!   the [`save_document`] auto-selection entry point.
//! - [`export`] (T-037): page export as PNG/JPEG at selectable DPI.
//! - [`extract`] (T-249): pulling a subset of pages out into a new PDF — the
//!   permission and rewrite gates, the prune of a clone, and its save.
//! - [`flatten`] (#916): flattening the session's annotations into the page
//!   content of a new PDF — what is drawn, what stays interactive, the
//!   appearances generated for annotations that carry none.
//! - [`protect`] (T-249): applying new AES-128 password protection to a
//!   snapshot of a document, and writing one with its protection removed.
//! - [`imported_sources`]: session-lifetime registry of imported PDFs,
//!   feeding [`ImportedSources`] at save time (batch PDF assembly §1).
//! - [`import`] (B26 T-223): adding other PDFs' pages as one undo step —
//!   the destination's gates, the id cursors, and registering the sources.
//! - [`prepared_source`] (B26 T-227): opening one PDF as an import source,
//!   the phase before [`import`].
//! - [`repeat`] (#951): the same content on many pages as one undo step —
//!   where each copy goes and which page cannot take one.
//! - [`origin`]: which document and object hold a model page's bytes — the
//!   read path's answer to a `PageId` that is no longer a position (batch PDF
//!   assembly §6).
//! - [`preview`] (B26 T-223): the bytes a boundary reopens in pdfium to
//!   show unsaved edits, minus the session's own annotations.
//! - [`tracked`] (#940, #942): the groups and the locks of a session, kept on
//!   their items across edits, undo and redo, checkpoints and saves.
//! - [`error`]: [`SaveError`], the shared error type across this crate.

pub mod annotations;
mod as_written;
pub mod bridge;
pub mod checkpoint;
pub mod clipboard;
pub mod clock;
pub mod comments;
pub mod compress;
pub mod content;
pub mod content_edit;
pub mod edit_gate;
pub mod error;
pub mod export;
pub mod extract;
mod file_comments;
pub mod flatten;
pub mod forms;
pub mod import;
pub mod imported_sources;
pub mod inserted_text;
pub mod listed_threads;
mod measured_text;
pub mod metadata;
pub mod origin;
pub mod prepared_source;
pub mod preview;
// Reopens through pdfium, which pdf-render only builds off wasm32.
#[cfg(not(target_arch = "wasm32"))]
pub mod preview_geometry;
pub mod protect;
pub mod record;
pub mod repeat;
pub mod rewrite;
pub mod run_look;
pub mod security;
pub mod strategy;
pub mod tracked;

pub use annotations::ObjectSink;
pub use bridge::{
    document_from_lopdf, has_structural_page_changes, imported_pages_from_lopdf,
    page_annotation_objects, page_object_ids, populate_document, read_page_content,
    replay_page_ops, rotation_changes, ImportedSources, ReplayOutcome,
};
pub use checkpoint::{CheckpointSession, Checkpoints};
pub use clipboard::{
    copy_selection_content, move_pending_paste, part_of_paste, paste_not_deletable, pasted_members,
    record_paste, selection_ids, PastedMembers,
};
pub use clock::{
    Clock, FixedClock, IdGenerator, RandomIdGenerator, SequentialIdGenerator, SystemClock,
};
pub use comments::{
    comment_threads, comment_threads_in, comments, Comment, CommentThread, ThreadComment,
    ThreadState,
};
pub use compress::{
    compressed_save_will_invalidate_signatures, compression_blocker, save_document_compressed,
    CompressedSave,
};
pub use content::{
    has_content_edits, replay_content_edits, validate_content_command,
    validate_content_command_after_pending,
};
pub use content_edit::{
    check_image_replacement, content_cut_allowed, content_editing_allowed, ensure_content_editing,
    text_run_has_pending_move, text_run_text_is_decoded, ContentEditRefusal,
};
pub use edit_gate::{
    check_edit, check_file_comment_edit, form_field_editing_allowed, form_fill_allowed, EditClass,
    EditRefusal,
};
pub use error::SaveError;
#[cfg(not(target_arch = "wasm32"))]
pub use export::export_page_as_image;
pub use export::{
    document_file_stem, encode_rgba_image, page_image_file_name, parse_page_selection,
    resolve_split_cuts, split_part_file_name, split_parts, ExportFormat, PageSelectionError,
};
pub use extract::{extracted_pages, extraction_refusal, ExtractError};
pub use flatten::{flatten_refusal, flattened_copy, FlattenError, FlattenReport, FlattenedCopy};
pub use forms::{ensure_acroform, remove_form_fields, removed_existing_fields, write_form_fields};
pub use import::{import_refusal, import_sources, ImportError, ImportOutcome, ImportRefusal};
pub use imported_sources::ImportedSourceRegistry;
pub use inserted_text::{record_inserted_text, text_model_of};
pub use listed_threads::{listed_threads, ListedThread};
pub use metadata::{apply_document_info, pending_document_info};
pub use origin::{
    has_pending_content, image_frames_of, image_turns_of, page_backing, page_font_families_of,
    read_page_content_of, read_pending_page_content_of, retype_text_block_of,
    text_run_font_program_of, text_run_look_of, text_run_style_of, PageBacking, PendingReader,
};
pub use prepared_source::{prepare_source, PrepareError, PreparedSource};
pub use preview::{session_preview, shows_in_session_preview};
#[cfg(not(target_arch = "wasm32"))]
pub use preview_geometry::{preview_page_geometry, preview_page_turns};
pub use protect::{
    protected_bytes, protection_will_invalidate_signatures, unprotected_bytes,
    unprotection_needs_permissions_password, unprotection_refusal,
    unprotection_will_invalidate_signatures, ProtectError, UnprotectError, UnprotectRefusal,
    GRANTED_PROTECTION_PERMISSIONS,
};
pub use record::{
    crop_refusal, lines_redrawn_by, record_content_batch, record_content_command, record_restack,
    record_text_format, restack_offer_of, restack_refusal, selection_offer_of, target,
    text_style_refusal, transform_refusal, RecordError, SelectionOffer, Target,
};
pub use repeat::{record_repeat, saved_rotation, RepeatError, RepeatRefusal};
pub use rewrite::{full_rewrite_blocker, RewriteBlocker};
pub use run_look::pending_text_run_look_of;
pub use security::{apply_encryption_for_full_rewrite, build_encryption_state, SaveIntent};
pub use strategy::{
    append_incremental_update, save_document, save_document_with_options,
    save_document_with_report, save_preview, save_preview_with_report, will_invalidate_signatures,
    SaveInput, SaveOptions, SaveOutcome, SaveSource, SignatureAcknowledgement,
};

//! `pdf-annotate`: builds standard PDF annotation objects (highlight,
//! underline, strikeout, ink/freehand, text-note + /Popup + /Parent, shape,
//! image stamps via `stamp_from_image_bytes`) — see Batch 5 (T-027..T-031)
//! and `design.md` "Annotations Model".
//!
//! - [`builders`] (T-027): pure-data `Annotation` constructors, one per
//!   standard kind, plus `stamp_from_image_bytes` (T-030's bytes-in half).
//! - [`ops`] (T-028): move/resize/restyle/delete operations on annotations.
//! - [`placement`] (T-030): the rect an app-placed stamp gets when no traced
//!   rect exists — a drop or a paste — sized from the image's own proportions.
//! - [`appearance`] (T-029, T-030): builds the actual PDF-level objects —
//!   the `/Popup` + `/Parent` dictionary pair for text notes, and the image
//!   `/AP` appearance stream (with `/SMask` alpha) for stamps.
//! - [`session`] (T-235): the annotation commands a boundary records — id
//!   cursor, add/change/remove, and the retype that records nothing.
//! - [`snapshot`] (T-235): the session's annotations as a boundary shows
//!   them — page position now, plus the free-text layout.
//! - `freetext_style`: a placed text box's family, size and colour, and how
//!   the box grows to hold them.
//! - [`restack`]: Bring forward / Send backward / to front / to back for
//!   the annotations a session drew.
//! - [`comments`]: the comment-thread edits — reply, resolve/reopen, edit
//!   text, lock, remove whole threads (comments panel phase 1).
//! - [`error`]: `AnnotateError`, the shared error type across this crate.

pub mod appearance;
pub mod builders;
pub mod comments;
pub mod error;
pub mod freetext;
mod freetext_style;
pub mod ops;
pub mod placement;
pub mod restack;
pub mod session;
pub mod snapshot;

pub use appearance::{
    build_free_text_appearance, build_stamp_appearance, build_text_note_dicts, FreeTextAppearance,
    StampAppearance,
};
pub use builders::{
    free_text, highlight, ink, shape, stamp_from_image_bytes, strikeout, text_note, underline,
};
pub use comments::{
    add_reply, comment_text_editable, edit_comment_text, highlight_comment, is_thread_root,
    remove_comment_thread, remove_comment_threads, set_comment_locked, set_comment_resolved,
    set_review_state, ThreadRemoval,
};
pub use error::AnnotateError;
pub use freetext::{
    default_free_text_style, layout as layout_free_text, min_free_text_size, FreeTextLayout,
    FreeTextLine, FREE_TEXT_ASCENT, FREE_TEXT_LEADING, FREE_TEXT_PADDING_PT,
};
pub use freetext_style::restyle_free_text;
pub use ops::{
    delete_annotation, move_annotation, resize_annotation, restyle_annotation,
    set_annotation_contents,
};
pub use placement::{stamp_placement, DEFAULT_STAMP_MAX_SIDE_PT};
pub use restack::{annotation_restack_offer, restack_annotation, RestackRefusal};
pub use session::{
    add_annotation, change_annotation, duplicate_annotation, remove_annotation, replace_annotation,
    AnnotationChange, AnnotationIdCursor, NewAnnotation,
};
pub use snapshot::{annotation_snapshot, AnnotationSnapshot};

//! `pdf-edit`: editing the content *inside* a page — the text runs and
//! images painted by the page's content stream — as opposed to annotations
//! and form fields, which are addressable objects hanging off the page
//! dictionary (Batch 21, T-151..T-155).
//!
//! - [`parse`] (T-152): tokenizes a page's content stream and interprets it
//!   far enough to locate every text run and image and compute its bounding
//!   box in page space. Produces `pdf_document::PageContent`.
//! - [`encoding`] (T-153): resolves a font resource to its simple encoding
//!   and metrics, and encodes replacement text against it — reporting an
//!   `EncodingGap` rather than writing a glyph the font cannot show.
//! - [`edit`] (T-154): surgical rewrites of an existing stream — replace a
//!   run's text, move/resize/replace/delete an image — leaving every byte
//!   it did not target untouched.
//! - [`insert`] (T-155): appends genuinely new text or images as page
//!   content, registering the resources they need.
//! - [`text_model`] (#974): the text on a page that text typed next to it
//!   takes its look from, and [`insert_painted`]: the new text written so.
//! - [`images_to_pdf`]: a new PDF with one page per picture, the web's
//!   "Images to PDF" tool.
//! - [`path`] (B25 T-206): move, resize and delete vector paths — the
//!   loose `re`/`m`/`l` operators a table border is made of — by rewriting
//!   their coordinates, so a stretched frame keeps its line width.
//! - [`group`] (B25 T-207): runs on one line joined into the block a reader
//!   sees, and the one-undo-step batches that move, remove or retype it.
//! - [`clipboard`] (B25 T-209): a selection copied out as a self-contained
//!   one-page PDF, and pasted onto any page with its resources renamed.
//!   The same clip goes on many pages with its resources stored once.
//! - [`page_box`]: the box of a page the reader sees, and its turn.
//! - [`image_crop`] (#963): part of an image hidden behind a clip of its own,
//!   which every other edit of the image carries along.
//! - [`restack`]: Bring forward / Send backward / to front / to back —
//!   items taken out of the stream and repainted, with the state they were
//!   painted under, at another place in the page's paint order.
//! - [`transform`]: images and shapes taken through a matrix of page space —
//!   mirrored, each from where it stood before any of them moved.
//! - [`restyle`]: bold, italic, underline and strikethrough toggled on an
//!   existing run — a sibling face when the page has one, synthesized
//!   otherwise.
//! - [`pending`]: a page's content as the reader sees it — the parse with
//!   every page-content edit still pending in the `EditLog` layered on top,
//!   so a shell hit-tests what the refreshed preview paints.
//! - [`style`]: how a run looks — font, size, fill colour, spacing, and its
//!   embedded font program — for a shell drawing an editor over it.
//! - [`error`]: `EditError`, the shared error type across this crate.
//!
//! This crate is deliberately isolated from the rest of the core (the same
//! posture as `pdf-sign`): a future viewer-only build must not have to drag
//! a content-stream interpreter in with it. It depends on `pdf-document`
//! for the data model and `lopdf` for file structure, and on nothing else.
//!
//! **Page content is never cached in `Document`** (batch decision 2). Every
//! entry point here takes the `lopdf::Document` and reads what it needs, on
//! demand, the moment a shell asks — which is the first time the user opens
//! content-edit mode for a page, not document open.
//!
//! ## Naming the page
//!
//! [`read_page_content`] takes a `PageId` and resolves it positionally,
//! which is what a shell reading an untouched document wants. Every
//! *editing* entry point takes the page's `lopdf::ObjectId` instead, because
//! by the time edits are replayed the save may already have deleted,
//! reordered or inserted pages — and a `PageId` is a position, so resolving
//! one then lands the edit on whichever page moved into that slot.
//! [`page_object_id`] does the positional resolution for callers that know
//! their document has not moved underneath them; `pdf-save` uses the mapping
//! its own page replay produced.

pub mod clipboard;
pub mod decode;
pub mod edit;
pub mod encoding;
pub mod error;
pub mod group;
pub mod image_crop;
pub mod image_turn;
pub mod images_to_pdf;
pub mod insert;
pub mod insert_like;
pub mod insert_painted;
pub mod measure;
pub mod page_box;
pub mod parse;
pub mod path;
pub mod pending;
pub mod restack;
pub mod restyle;
pub mod selection;
#[cfg(test)]
mod shared_stream_tests;
pub mod style;
pub mod text_model;
pub mod text_style;
pub mod transform;
pub mod watermark;

#[cfg(test)]
mod fixture;

pub use clipboard::{
    check_clip, check_page_takes_content, copy_selection, paste_clip, pasted_content, repeat_clip,
    PastedClips,
};
pub use decode::{decode_image, probe_image, ImageHeader, MAX_IMAGE_PIXELS, MAX_IMAGE_SIDE};
pub use edit::{
    check_image_source, image_xobject_id, inserted_font_text_bbox, move_image, move_text_run,
    remove_image, remove_text_run, replace_image_source, replace_text_run,
    replace_text_run_with_inserted_font, resize_image, run_named, text_run_bbox,
};
pub use error::EditError;
pub use group::{
    group_text_lines, group_text_paragraphs, group_text_runs, move_block, remove_block,
    retype_block, retype_paragraph, Alignment, TextBlock, TextLine,
};
pub use image_crop::{crop_image, CropRefusal, ImageFrame, SeenSide};
pub use image_turn::ImageTurn;
pub use images_to_pdf::{
    images_to_pdf, ImageMargin, ImagePageSize, ImagesToPdfError, ImagesToPdfOptions,
};
pub use insert::{insert_image, insert_text_run, inserted_text_run_bbox};
pub use insert_like::insert_text_run_like;
pub use insert_painted::{insert_painted_text, painted_text_bbox};
pub use measure::{QueuedSpacing, RunMeasures};
pub use page_box::{page_rotation, visible_page_box};
pub use parse::path::is_flat;
pub use parse::{
    page_font_families, page_image_placements, page_object_font_families, page_object_id,
    read_page_content, read_page_object_content, ImagePlacement,
};
pub use path::{move_path, remove_path, resize_path};
pub use pending::{
    overlay_pending_content, pending_item_id, pending_log_index, PageLines, PendingPage,
    PENDING_ITEM_ID_BASE,
};
pub use restack::{restack_offer, restack_selection, RestackOffer, RestackRefusal};
pub use restyle::carried_in_batch;
pub use restyle::{
    restyle_text_run, run_lines, set_text_run_background, text_run_background, text_run_look,
    BackgroundRefusal, RunLook,
};
pub use selection::{
    mirror_selection, move_selection, place_selection, remove_selection, rotate_selection,
    transform_items, MirrorAxis, Selection,
};
pub use style::{
    text_run_font_program, text_run_style, FontProgram, FontProgramFormat, TextRunStyle,
};
pub use text_model::{text_model, TextModel};
pub use text_style::{
    arranged_text, is_justified, kept_justified, set_text_style, sized_texts, styled_texts,
    text_offer, text_run_places, text_style_offer, word_spacings, ParagraphOffer, TextChange,
    TextOffer, TextPlaces, TextStyleOffer, TextStyleRefusal, LETTER_SPACINGS_EM, TEXT_SIZES_PT,
};
pub use transform::{transform_content, transform_offer, TransformRefusal};
pub use watermark::{check_watermark, stamp_watermark};

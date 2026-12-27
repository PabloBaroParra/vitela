//! `pdf-manip`: lopdf-backed merge/split/rotate/reorder/extract/create-blank/
//! insert-remove-page and decrypt-on-open operations — see Batch 4
//! (T-022..T-026) and `design.md`.
//!
//! `lopdf` is this crate's own dependency and is never re-exported as part
//! of `pdf_document`'s public surface — `pdf_document` has no I/O deps at
//! all (see that crate's docs). Everything crossing *this* crate's public
//! API uses [`LopdfDocument`] (an opaque wrapper this crate owns) or
//! `pdf_document`'s own pure-data types (`PageSize`, `Orientation`,
//! `SecurityContext`, ...) — never a bare `lopdf::Document`/`lopdf::Error`.
//!
//! The Batch 0 port traits were intentionally retired before B7 because their
//! placeholder signatures did not match these operations' real contracts.

mod comments;
mod create_blank;
mod destinations;
mod document;
mod error;
mod form_fields;
mod form_resources;
mod forms;
mod graft;
mod import_source;
mod layout;
mod links;
mod merge_split;
mod open;
mod page_graph;
mod page_ops;
mod page_tree;
mod report;
mod security;
mod signatures;
mod text_string;

pub use comments::PdfComment;
pub use create_blank::{create_blank_document, insert_blank_page, remove_page};
pub use document::{page_rotation_degrees, DocumentInfo, LopdfDocument, PageDimensions};
pub use error::ManipError;
pub use graft::graft_pages;
pub use import_source::open_import_source_from_bytes;
pub use layout::{current_page_dimensions, CurrentPageDimensions, OpenedRotations};
pub use merge_split::{merge, split};
pub use open::{
    authenticates_owner_password, open_document, open_document_from_bytes,
    open_document_with_credentials_from_bytes, open_document_with_passwords,
    open_document_with_passwords_from_bytes, read_security_context,
    read_security_context_from_bytes, OpenCredentials,
};
pub use page_ops::{delete_pages, extract_pages, reorder_pages, rotate_page};
pub use report::{graft_report, GraftOutcome, GraftReport, GraftWarning};
pub use security::{
    annotation_editing_is_allowed, content_editing_is_allowed, document_assembly_is_allowed,
    ensure_text_extraction_allowed, printing_is_allowed, text_extraction_is_allowed,
    TextExtractionDenied,
};
pub use signatures::{certification_permission, document_has_signatures};
pub use text_string::{decode_pdf_text, encode_pdf_text_string, pdf_text_string_object};

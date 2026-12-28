//! The lopdf half of an open document: the model, its security policy, and
//! the page sizes a viewer lays out.
//!
//! None of this touches pdfium, so it builds and is tested on every target.
//! The rules themselves live below this crate — opening with credentials in
//! `pdf_manip::open`, page sizes in `pdf_manip::current_page_dimensions`, the
//! text gate in `pdf_manip::ensure_text_extraction_allowed` — exactly as
//! `pdf-ffi` uses them, so the web and the native shells cannot drift.

use pdf_document::{Document, Rotation};
use pdf_manip::{LopdfDocument, OpenCredentials, OpenedRotations};
use pdf_save::ImportedSourceRegistry;

use crate::error::{EngineError, ErrorKind};

/// One page's layout size in PDF points, the clockwise turn it is drawn at,
/// and the drawn box's lower-left corner in page space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSize {
    pub width_pt: f64,
    pub height_pt: f64,
    pub rotation_degrees: u32,
    pub origin_x_pt: f64,
    pub origin_y_pt: f64,
}

/// The model side of one open document, and its edit session (see
/// [`edit`]).
pub struct DocumentModel {
    document: Document,
    base: LopdfDocument,
    /// The bytes `base` was parsed from: every save and preview is computed
    /// from them plus the queued edits, as in `pdf-ffi`. Always present (a
    /// web session is always opened from bytes), so a session may
    /// checkpoint ([`checkpoint`]). A checkpoint swaps both for the rewrite
    /// it took.
    original_bytes: Vec<u8>,
    /// The bases behind and ahead of this one, which undo and redo walk
    /// across (`pdf_save::checkpoint`). Fresh at every open.
    checkpoints: pdf_save::Checkpoints<checkpoint::Base>,
    /// Whether a password was typed to open the file — asked by the
    /// checkpoint policy, which never rewrites a password-protected session.
    has_password: bool,
    /// The PDFs this session imported pages from ([`import`]), which every
    /// save and preview resolves imported pages through — the same registry
    /// `pdf-ffi` uses. An added PDF is kept for the whole session: a redo of an
    /// undone import needs its sources under the same ids. A copy in `copies`
    /// goes once nothing needs it.
    imported: ImportedSourceRegistry,
    /// The copies of this document that duplicated pages were taken from
    /// ([`duplicate`]), registered in `imported`.
    copies: duplicate::Copies,
    opened_rotations: OpenedRotations,
    /// Hands out the id of each annotation this session adds
    /// ([`annotation`]): one per document, never reused, as in `pdf-ffi`.
    annotation_ids: pdf_annotate::AnnotationIdCursor,
    /// Which point of the history the render side shows ([`preview`]), so
    /// the model knows whether the preview snapshot shows the current state
    /// (`pdf_save::shows_in_session_preview`). An annotation edit never
    /// changes it: the preview leaves the session's annotations out, and the
    /// shell draws them from [`DocumentModel::annotations`].
    preview: preview::PreviewMarks,
}

impl DocumentModel {
    /// Opens `bytes` under `credentials` and builds the editing model, the
    /// same two steps `pdf-ffi`'s `open_with_credentials` takes before it
    /// opens the renderer.
    pub fn open(bytes: &[u8], credentials: &OpenCredentials) -> Result<Self, EngineError> {
        let (base, security) =
            pdf_manip::open_document_with_credentials_from_bytes(bytes, credentials)?;
        // Building the model of a document lopdf has already parsed: a
        // failure here means the bytes are not a PDF this core can edit.
        let document = pdf_save::document_from_lopdf(&base, security)
            .map_err(|err| EngineError::new(ErrorKind::InvalidDocument, err.to_string()))?;
        // Read before any edit exists: at open every page sits at its own
        // base index.
        let opened_rotations = OpenedRotations::capture(&document);
        // Past the ids of the comments lifted from the file on open.
        let annotation_ids = pdf_annotate::AnnotationIdCursor::for_document(&document);
        Ok(DocumentModel {
            document,
            base,
            original_bytes: bytes.to_vec(),
            checkpoints: pdf_save::Checkpoints::default(),
            has_password: credentials.render_password().is_some(),
            imported: ImportedSourceRegistry::new(),
            copies: duplicate::Copies::default(),
            opened_rotations,
            annotation_ids,
            preview: preview::PreviewMarks::default(),
        })
    }

    pub fn page_count(&self) -> u32 {
        self.document.pages.len() as u32
    }

    /// Every page's size, in the order the document has them now.
    pub fn page_sizes(&self) -> Vec<PageSize> {
        let sources = self.imported.pairs();
        let sources = pdf_save::ImportedSources::new(&sources);
        pdf_manip::current_page_dimensions(
            &self.document,
            &self.base,
            &self.opened_rotations,
            |id| sources.get(id),
        )
        .into_iter()
        .map(|page| PageSize {
            width_pt: page.width_pt,
            height_pt: page.height_pt,
            rotation_degrees: degrees(page.rotation),
            origin_x_pt: page.origin_x_pt,
            origin_y_pt: page.origin_y_pt,
        })
        .collect()
    }

    /// Every page's `PageId`, in the order the document has them now. The
    /// id is the page's identity for the session — it survives moves and
    /// removals — so a shell keys per-page state (thumbnails) on it, not on
    /// a position.
    pub fn page_ids(&self) -> Vec<u32> {
        self.document.pages.iter().map(|page| page.id.0).collect()
    }

    /// Whether the document lets its pages be moved, rotated, removed or
    /// imported — the permission `pdf_save::check_edit` asks before every
    /// page edit, so a shell can say so before the user tries one.
    pub fn document_assembly_allowed(&self) -> bool {
        pdf_manip::document_assembly_is_allowed(self.document.security.as_ref())
    }

    /// Whether the document lets itself be printed — the permission
    /// `print_snapshot_bytes` asks before a print, so a shell can say so
    /// before the user tries one.
    pub fn print_allowed(&self) -> bool {
        pdf_manip::printing_is_allowed(self.document.security.as_ref())
    }

    /// Whether the document lets its text be copied or extracted.
    pub fn text_extraction_allowed(&self) -> bool {
        pdf_manip::text_extraction_is_allowed(self.document.security.as_ref())
    }

    /// The gate in front of every text read: text runs, page characters and
    /// search.
    pub fn ensure_text_extraction_allowed(&self) -> Result<(), EngineError> {
        pdf_manip::ensure_text_extraction_allowed(self.document.security.as_ref())?;
        Ok(())
    }

    /// Refuses a position past the last page.
    pub fn ensure_page(&self, page_index: u32) -> Result<(), EngineError> {
        if page_index < self.page_count() {
            Ok(())
        } else {
            Err(EngineError::page_out_of_bounds(page_index))
        }
    }
}

/// The user's answer to "this will break the file's signature" as the
/// core's acknowledgement: `true` only after the UI showed the warning and
/// the user confirmed it.
fn acknowledgement(invalidate_signatures: bool) -> pdf_save::SignatureAcknowledgement {
    if invalidate_signatures {
        pdf_save::SignatureAcknowledgement::ProceedAndInvalidate
    } else {
        pdf_save::SignatureAcknowledgement::Unacknowledged
    }
}

fn degrees(rotation: Rotation) -> u32 {
    match rotation {
        Rotation::None => 0,
        Rotation::Clockwise90 => 90,
        Rotation::Clockwise180 => 180,
        Rotation::Clockwise270 => 270,
    }
}

mod annotation;
mod checkpoint;
mod clipboard;
mod comment;
mod compress;
mod content;
mod crop;
mod duplicate;
mod edit;
mod export;
mod extract;
mod flatten;
mod form;
mod image;
mod images_to_pdf;
mod import;
mod metadata;
mod path;
mod preview;
mod protect;
mod restack;
mod selection;
mod sign;
mod signatures;
mod text_block;
mod text_format;
mod text_run;
mod text_style;
mod transform;
mod watermark;

pub use annotation::{
    font_name, free_text_layout, stamp_placement, AnnotationEdit, AnnotationShape, AnnotationView,
    BoxStyleChange, Stroke, StrokeChange,
};
pub use comment::{CommentEdit, CommentFreeze};
pub use compress::{
    compress_presets, preset_from_name, preset_name, CompressRefusal, CompressedCopy,
};
pub use content::{
    ContentImageView, ContentPathView, ContentRunView, PageContentView, TextBlockView,
    TextLineView, TextRunStyleView,
};
pub use crop::CropOffer;
pub use duplicate::CopyNote;
pub use edit::PageEdit;
pub use export::{
    encode_page_image, format_from_name, format_name, page_image_file_name, parse_page_selection,
    SnapshotUse, EXPORT_FORMATS, PRINT_MAX_DPI,
};
pub use extract::{plan_split, SplitPartPlan};
pub use form::{FieldAuthoring, FieldFill, FieldShape, FormFieldView, NewFieldKind};
pub use image::ImageEdit;
pub use images_to_pdf::{
    image_margin_from_name, image_page_size_from_name, images_to_pdf, ImagesToPdfOutcome,
};
pub use import::{BlockSpan, ImportReport, PreparedInfo, PreparedSources, SpanSource};
pub use metadata::{DocumentProperties, METADATA_FORBIDDEN};
pub use path::PathEdit;
pub use protect::PROTECTION_FORBIDDEN;
pub use restack::restack_from_name;
pub use selection::{ContentMembers, SelectionEdit};
pub use sign::{
    open_signing_certificate, signing_identities, SignatureRequest, SigningIdentityView,
    NOTHING_TO_SIGN, SIGNING_FORBIDDEN,
};
pub use signatures::{
    describe_certificate, identity_code, identity_problem_code, signing_time_source_code,
    split_certificates, SignaturesView,
};
pub use text_block::TextBlockEdit;
pub use text_format::{FormatBlock, FormatGiven, TextFormat};
pub use text_run::TextRunEdit;
pub use text_style::{TextOffer, TextStyleChange};
pub use transform::{Mirror, Transform, TransformBlock, TransformOffer};
pub use watermark::{watermark_defaults, WatermarkDefaults, WatermarkRequest, WatermarkStamp};

// Declared at file level, not inside `mod tests`: there the path would be
// resolved through `src/model/tests/`, a directory that does not exist, which
// Linux and macOS refuse even when a later `..` leaves it again.
#[cfg(test)]
#[path = "../tests/support/pdfs.rs"]
mod pdfs;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;

    fn open(bytes: &[u8], credentials: OpenCredentials) -> Result<DocumentModel, EngineError> {
        DocumentModel::open(bytes, &credentials)
    }

    #[test]
    fn opens_a_plain_document_and_counts_its_pages() {
        let model = open(
            &pdfs::text_document(&["one", "two"]),
            OpenCredentials::NoPassword,
        )
        .expect("opens");
        assert_eq!(model.page_count(), 2);
        assert!(model.text_extraction_allowed());
    }

    #[test]
    fn reports_letter_size_upright() {
        let model = open(&pdfs::text_document(&["one"]), OpenCredentials::NoPassword).unwrap();
        assert_eq!(
            model.page_sizes(),
            vec![PageSize {
                width_pt: 612.0,
                height_pt: 792.0,
                rotation_degrees: 0,
                origin_x_pt: 0.0,
                origin_y_pt: 0.0,
            }]
        );
    }

    #[test]
    fn a_rotated_page_reports_its_turned_size_and_turn() {
        let model = open(&pdfs::rotated_document(90), OpenCredentials::NoPassword).unwrap();
        assert_eq!(
            model.page_sizes(),
            vec![PageSize {
                width_pt: 792.0,
                height_pt: 612.0,
                rotation_degrees: 90,
                origin_x_pt: 0.0,
                origin_y_pt: 0.0,
            }]
        );
    }

    #[test]
    fn an_encrypted_document_needs_a_password() {
        let bytes = pdfs::restricted_document();
        let err = open(&bytes, OpenCredentials::NoPassword).err().unwrap();
        assert_eq!(err.kind, ErrorKind::PasswordRequired);
        let err = open(&bytes, OpenCredentials::Password("nope".into()))
            .err()
            .unwrap();
        assert_eq!(err.kind, ErrorKind::WrongPassword);
    }

    #[test]
    fn the_user_password_honours_the_text_permission() {
        let model = open(
            &pdfs::restricted_document(),
            OpenCredentials::Password(pdfs::USER_PASSWORD.into()),
        )
        .unwrap();
        assert!(!model.text_extraction_allowed());
        assert_eq!(
            model.ensure_text_extraction_allowed().unwrap_err().kind,
            ErrorKind::TextExtractionDenied
        );
    }

    #[test]
    fn both_passwords_open_as_owner_and_lift_the_text_permission() {
        let model = open(
            &pdfs::restricted_document(),
            OpenCredentials::UserAndOwner {
                user: pdfs::USER_PASSWORD.into(),
                owner: pdfs::OWNER_PASSWORD.into(),
            },
        )
        .unwrap();
        assert!(model.text_extraction_allowed());
    }

    #[test]
    fn dual_open_refuses_a_wrong_owner_password() {
        let err = open(
            &pdfs::restricted_document(),
            OpenCredentials::UserAndOwner {
                user: pdfs::USER_PASSWORD.into(),
                owner: "nope".into(),
            },
        )
        .err()
        .unwrap();
        assert_eq!(err.kind, ErrorKind::WrongPassword);
    }

    #[test]
    fn a_promptless_open_still_honours_the_text_permission() {
        let model = open(
            &pdfs::promptless_restricted_document(),
            OpenCredentials::NoPassword,
        )
        .expect("an empty user password opens without a prompt");
        assert!(!model.text_extraction_allowed());
        assert_eq!(
            model.ensure_text_extraction_allowed().unwrap_err().kind,
            ErrorKind::TextExtractionDenied
        );
    }

    #[test]
    fn the_owner_password_lifts_a_promptless_restriction() {
        let model = open(
            &pdfs::promptless_restricted_document(),
            OpenCredentials::Password(pdfs::OWNER_PASSWORD.into()),
        )
        .unwrap();
        assert!(model.text_extraction_allowed());

        let err = open(
            &pdfs::promptless_restricted_document(),
            OpenCredentials::Password("nope".into()),
        )
        .err()
        .unwrap();
        assert_eq!(err.kind, ErrorKind::WrongPassword);
    }

    #[test]
    fn page_ids_follow_the_pages_through_a_move_and_a_removal() {
        let mut model = open(
            &pdfs::text_document(&["one", "two", "three"]),
            OpenCredentials::NoPassword,
        )
        .unwrap();
        let ids = model.page_ids();
        assert_eq!(ids.len(), 3);
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), 3, "every page has its own id: {ids:?}");

        model
            .apply_edit(PageEdit::Move {
                from: 0,
                count: 1,
                to: 2,
            })
            .unwrap();
        assert_eq!(model.page_ids(), [ids[1], ids[2], ids[0]]);
        model
            .apply_edit(PageEdit::Remove { index: 1, count: 1 })
            .unwrap();
        assert_eq!(model.page_ids(), [ids[1], ids[0]]);
        assert!(model.undo());
        assert_eq!(model.page_ids(), [ids[1], ids[2], ids[0]]);
    }

    #[test]
    fn the_assembly_permission_is_the_cores() {
        let plain = open(&pdfs::text_document(&["one"]), OpenCredentials::NoPassword).unwrap();
        assert!(plain.document_assembly_allowed());

        let user = open(
            &pdfs::restricted_document(),
            OpenCredentials::Password(pdfs::USER_PASSWORD.into()),
        )
        .unwrap();
        assert!(!user.document_assembly_allowed());

        let owner = open(
            &pdfs::restricted_document(),
            OpenCredentials::UserAndOwner {
                user: pdfs::USER_PASSWORD.into(),
                owner: pdfs::OWNER_PASSWORD.into(),
            },
        )
        .unwrap();
        assert!(owner.document_assembly_allowed());
    }

    #[test]
    fn ensure_page_refuses_past_the_last_page() {
        let model = open(&pdfs::text_document(&["one"]), OpenCredentials::NoPassword).unwrap();
        assert!(model.ensure_page(0).is_ok());
        assert_eq!(
            model.ensure_page(1).unwrap_err().kind,
            ErrorKind::PageIndexOutOfBounds
        );
    }
}

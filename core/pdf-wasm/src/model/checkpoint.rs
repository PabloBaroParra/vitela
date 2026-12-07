//! In-memory checkpoints for the web session (B26 T-258): the "save and
//! reopen" the core takes when a page-content edit needs one, mirroring
//! `pdf-ffi`'s `document/checkpoint.rs`.
//!
//! The policy — when a session may checkpoint, how a refused edit is rebound
//! to the new base, how undo and redo walk across one — is
//! `pdf_save::checkpoint`'s. What is left here is how this session hands its
//! parse, its bytes and its queue to it.

use pdf_document::Document;
use pdf_manip::LopdfDocument;

use super::DocumentModel;

/// One base as this session keeps it: the parse and the bytes it came from.
pub(super) type Base = (LopdfDocument, Vec<u8>);

impl pdf_save::CheckpointSession for DocumentModel {
    type Base = Base;

    fn document(&self) -> &Document {
        &self.document
    }

    fn document_mut(&mut self) -> &mut Document {
        &mut self.document
    }

    fn base(&self) -> &LopdfDocument {
        &self.base
    }

    /// Always `Some`: a web session is opened from bytes.
    fn original_bytes(&self) -> Option<&[u8]> {
        Some(&self.original_bytes)
    }

    fn has_password(&self) -> bool {
        self.has_password
    }

    fn has_imported_sources(&self) -> bool {
        !self.imported.is_empty()
    }

    fn checkpoints(&self) -> &pdf_save::Checkpoints<Base> {
        &self.checkpoints
    }

    fn checkpoints_mut(&mut self) -> &mut pdf_save::Checkpoints<Base> {
        &mut self.checkpoints
    }

    fn checkpointed_base(&self, base: LopdfDocument, bytes: Vec<u8>) -> Base {
        (base, bytes)
    }

    fn replace_base(&mut self, (base, bytes): Base) -> Base {
        let base = std::mem::replace(&mut self.base, base);
        let bytes = std::mem::replace(&mut self.original_bytes, bytes);
        (base, bytes)
    }
}

impl DocumentModel {
    /// Changes whenever the core writes the pending page-content edits into
    /// a new in-memory base, or undo or redo steps across one. Every content
    /// item read before the change is stale: re-read the page before
    /// building another content edit from it.
    pub fn content_base_generation(&self) -> u64 {
        self.checkpoints.generation()
    }

    /// Whether a page-content edit refused because its item already has an
    /// unsaved edit would instead be written into a new in-memory base and
    /// retried. `false` means the old rule holds: save and reopen first.
    pub fn content_edits_can_checkpoint(&self) -> bool {
        pdf_save::checkpoint::may_checkpoint(self)
    }

    /// Whether this session holds anything from an encrypted PDF: a security
    /// context (which includes the "opens without a prompt but restricts"
    /// kind), a typed password, a base decrypted on load, pages imported
    /// from an encrypted source, or content pasted from one. The rule is
    /// `pdf_save::checkpoint::holds_encrypted_content`, shared with
    /// `pdf-ffi` and the Linux shell: a shell never writes such a session's
    /// bytes anywhere the user did not choose (crash recovery), because they
    /// would land there in plaintext.
    pub fn holds_encrypted_content(&self) -> bool {
        let sources = self.imported.pairs();
        pdf_save::checkpoint::holds_encrypted_content(
            &self.document,
            &self.base,
            pdf_save::ImportedSources::new(&sources),
            &self.checkpoints,
            self.has_password,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{pdfs, ContentMembers, PreparedSources};
    use pdf_manip::OpenCredentials;

    fn open(bytes: &[u8]) -> DocumentModel {
        DocumentModel::open(bytes, &OpenCredentials::NoPassword).expect("opens")
    }

    /// A clip of the first run of page 0 of `source`.
    fn first_run_clip(source: &DocumentModel) -> pdf_document::ContentClip {
        let members = ContentMembers {
            runs: vec![source.read_page_content(0).expect("reads").runs[0].id],
            ..ContentMembers::default()
        };
        source
            .copy_content_selection(0, &members, false)
            .expect("copies")
    }

    #[test]
    fn a_plain_document_holds_no_encrypted_content() {
        let model = open(&pdfs::text_document(&["one"]));
        assert!(!model.holds_encrypted_content());
    }

    #[test]
    fn a_document_opened_with_a_password_holds_encrypted_content() {
        let model = DocumentModel::open(
            &pdfs::locked_document(&["secret"]),
            &OpenCredentials::Password(pdfs::USER_PASSWORD.into()),
        )
        .expect("opens");
        assert!(model.holds_encrypted_content());
    }

    #[test]
    fn a_promptless_restricted_document_holds_encrypted_content() {
        let model = open(&pdfs::promptless_restricted_document());
        assert!(model.holds_encrypted_content());
    }

    #[test]
    fn pages_imported_from_an_encrypted_pdf_are_encrypted_content() {
        let mut prepared = PreparedSources::new();
        let ready = prepared
            .prepare(
                &pdfs::locked_document(&["secret"]),
                Some(pdfs::USER_PASSWORD),
            )
            .expect("prepares");
        let mut model = open(&pdfs::text_document(&["one"]));
        model
            .import_prepared(&mut prepared, &[ready.id], 1)
            .expect("imports");
        assert!(model.holds_encrypted_content());
    }

    #[test]
    fn content_pasted_from_an_encrypted_pdf_is_encrypted_content_while_it_can_be_redone() {
        let source = DocumentModel::open(
            &pdfs::unmodifiable_document(),
            &OpenCredentials::Password(pdfs::USER_PASSWORD.into()),
        )
        .expect("opens");
        let mut target = open(&pdfs::text_document(&["one"]));
        target
            .paste_content(0, first_run_clip(&source), (72.0, 300.0))
            .expect("pastes");
        assert!(target.holds_encrypted_content());

        // Undone, a redo can still bring it back: it still counts.
        assert!(target.undo());
        assert!(target.holds_encrypted_content());
    }

    #[test]
    fn content_pasted_from_a_plain_pdf_is_not_encrypted_content() {
        let source = open(&pdfs::content_document());
        let mut target = open(&pdfs::text_document(&["one"]));
        target
            .paste_content(0, first_run_clip(&source), (72.0, 300.0))
            .expect("pastes");
        assert!(!target.holds_encrypted_content());
    }
}

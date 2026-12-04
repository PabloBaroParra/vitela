//! Permission policy: what an open document's `/Encrypt` permissions
//! actually allow (spec "Open Password-Protected PDF").
//!
//! `pdf_document::Permissions` deliberately stores the raw `/P` bitmask and
//! nothing else — "bit semantics are owned by the encryption layer
//! (`pdf-manip`); this crate stores the raw value only" (see
//! `pdf_document::security`). This module is that layer, and it is the single
//! place a permission bit is interpreted: the FFI boundary reads it for every
//! shell that crosses UniFFI, and the GTK4 shell — which links the core
//! crates directly and bypasses that boundary — reads the same function, so a
//! restricted document behaves identically on every platform.

use pdf_document::{Credential, SecurityContext};

/// `/P` bit 5 (0-indexed bit 4, `lopdf::Permissions::COPYABLE`) per PDF 1.7
/// table 22: "copy or otherwise extract text and graphics from the document".
///
/// Not to be confused with bit 10 (`COPYABLE_FOR_ACCESSIBILITY`), which
/// covers extraction *in support of accessibility* — a document routinely
/// grants that while forbidding plain copying, so gating on bit 10 would let
/// exactly the documents this check exists for through.
const COPY_OR_EXTRACT: u32 = 1 << 4;
const ANNOTATE: u32 = 1 << 5;
/// `/P` bit 4 (0-indexed bit 3) per PDF 1.7 table 22: "modify the contents of
/// the document by operations other than those controlled by" the other
/// content-related bits. This is the general edit-the-page-content
/// permission — distinct from bit 6's narrower "add or modify annotations"
/// (T-161: editing an existing text run or image is a content-stream change,
/// not an annotation, so it is gated on this bit instead).
const MODIFY_CONTENTS: u32 = 1 << 3;
/// `/P` bit 11 (0-indexed bit 10, `lopdf::Permissions::ASSEMBLABLE`) per PDF
/// 1.7 table 22: "assemble the document (insert, rotate, or delete pages and
/// create bookmarks or thumbnail images)".
const ASSEMBLE: u32 = 1 << 10;
/// `/P` bit 3 (0-indexed bit 2, `lopdf::Permissions::PRINTABLE`) per PDF
/// 1.7 table 22: "print the document".
const PRINT: u32 = 1 << 2;
/// `/P` bit 12 (0-indexed bit 11) per PDF 1.7 table 22: with a revision 3 or
/// later handler and bit 3 set, print "to a representation from which a
/// faithful digital copy of the PDF content could be generated". Clear, the
/// document may still be printed, but only at a degraded quality.
///
/// Not part of [`printing_is_allowed`]: it refines bit 3, it never grants
/// printing on its own. A shell that prints a raster no finer than an
/// ordinary print resolution (the web prints at 150 DPI at most) already
/// prints the low-quality copy bit 12 asks for.
#[cfg(test)]
const HIGH_QUALITY_PRINT: u32 = 1 << 11;

/// Whether the document permits copying/extracting its text.
///
/// `None` — an unencrypted document — permits everything. An owner-credential
/// open bypasses the bitmask: the owner password authenticates the party that
/// set the restrictions in the first place.
pub fn text_extraction_is_allowed(security: Option<&SecurityContext>) -> bool {
    match security {
        Some(security) => {
            security.credential == Credential::Owner
                || security.permissions.0 & COPY_OR_EXTRACT != 0
        }
        None => true,
    }
}

/// The refusal [`ensure_text_extraction_allowed`] returns: the document's
/// permissions withhold copying or extracting its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextExtractionDenied;

impl std::fmt::Display for TextExtractionDenied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("text extraction is not permitted")
    }
}

impl std::error::Error for TextExtractionDenied {}

/// The gate every text read goes through — text runs, page characters,
/// search, page content — as a `Result`, so a facade refuses with `?` and
/// every boundary words the refusal the same way.
///
/// Same rule as [`text_extraction_is_allowed`]; this is that rule applied.
pub fn ensure_text_extraction_allowed(
    security: Option<&SecurityContext>,
) -> Result<(), TextExtractionDenied> {
    if text_extraction_is_allowed(security) {
        Ok(())
    } else {
        Err(TextExtractionDenied)
    }
}

/// Whether the document permits changes to annotation objects.
///
/// PDF `/P` bit 6 grants adding or modifying annotations. This is distinct
/// from bit 4's general document-modification permission. As with text
/// extraction, an owner credential bypasses the user permission bitmask and
/// unencrypted documents permit it.
pub fn annotation_editing_is_allowed(security: Option<&SecurityContext>) -> bool {
    match security {
        Some(security) => {
            security.credential == Credential::Owner || security.permissions.0 & ANNOTATE != 0
        }
        None => true,
    }
}

/// Whether the document permits changes to page content (text runs, images).
///
/// As with [`annotation_editing_is_allowed`], an owner credential bypasses
/// the bitmask and unencrypted documents permit it. A document may grant one
/// of the annotate/modify-contents bits without the other, so this must not
/// be inferred from `annotation_editing_is_allowed`.
pub fn content_editing_is_allowed(security: Option<&SecurityContext>) -> bool {
    match security {
        Some(security) => {
            security.credential == Credential::Owner
                || security.permissions.0 & MODIFY_CONTENTS != 0
        }
        None => true,
    }
}

/// Whether the document permits changing which pages it has and in what
/// order — inserting, importing, removing, moving or rotating a page
/// (checklist "Seguridad y firmas", `docs/batch-pdf-assembly.md` section 5).
///
/// This is the destination half of an import: a PDF may be freely readable
/// and still forbid being reassembled, and until now every page command
/// crossed the FFI and the GTK4 shell with no permission asked at all.
///
/// Bit 11 is not the only way to grant it. Table 22 defines bit 11 as
/// permitting assembly *"even if bit 4 is clear"* — which says bit 4, the
/// general modify-contents permission, already carries assembly with it. A
/// document that grants modification and never sets bit 11 (the ordinary
/// shape for a revision-2 handler, where bit 11 has no meaning at all) must
/// therefore not be treated as forbidding it: gating on bit 11 alone would
/// invent a restriction those documents never declared.
///
/// As everywhere else in this module, an owner credential bypasses the
/// bitmask and an unencrypted document permits everything.
pub fn document_assembly_is_allowed(security: Option<&SecurityContext>) -> bool {
    match security {
        Some(security) => {
            security.credential == Credential::Owner
                || security.permissions.0 & (ASSEMBLE | MODIFY_CONTENTS) != 0
        }
        None => true,
    }
}

/// Whether the document permits printing it (PDF 1.7 table 22, bit 3).
///
/// As everywhere else in this module, an owner credential bypasses the
/// bitmask and an unencrypted document permits it. Whether the print may be
/// at full quality (bit 12) is a separate, narrower question that this
/// predicate does not answer (see the note on `HIGH_QUALITY_PRINT`).
pub fn printing_is_allowed(security: Option<&SecurityContext>) -> bool {
    match security {
        Some(security) => {
            security.credential == Credential::Owner || security.permissions.0 & PRINT != 0
        }
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_document::{EncryptionCredentials, Permissions, SecurityHandler};

    fn context(credential: Credential, permissions: u32) -> SecurityContext {
        SecurityContext {
            handler: SecurityHandler::Rc4_128,
            credential,
            credentials: EncryptionCredentials::default(),
            permissions: Permissions(permissions),
        }
    }

    #[test]
    fn an_unencrypted_document_permits_extraction() {
        assert!(text_extraction_is_allowed(None));
    }

    #[test]
    fn a_user_open_follows_the_copy_bit() {
        assert!(!text_extraction_is_allowed(Some(&context(
            Credential::User,
            0
        ))));
        assert!(text_extraction_is_allowed(Some(&context(
            Credential::User,
            COPY_OR_EXTRACT
        ))));
    }

    #[test]
    fn an_owner_open_bypasses_the_copy_bit() {
        assert!(text_extraction_is_allowed(Some(&context(
            Credential::Owner,
            0
        ))));
    }

    #[test]
    fn the_accessibility_bit_alone_does_not_permit_copying() {
        // Bit 10: extraction in support of accessibility. Very common on
        // documents that forbid plain copying — it must not open the gate.
        assert!(!text_extraction_is_allowed(Some(&context(
            Credential::User,
            1 << 9
        ))));
    }

    #[test]
    fn the_extraction_gate_applies_the_extraction_rule() {
        assert_eq!(ensure_text_extraction_allowed(None), Ok(()));
        assert_eq!(
            ensure_text_extraction_allowed(Some(&context(Credential::Owner, 0))),
            Ok(())
        );
        assert_eq!(
            ensure_text_extraction_allowed(Some(&context(Credential::User, COPY_OR_EXTRACT))),
            Ok(())
        );
        assert_eq!(
            ensure_text_extraction_allowed(Some(&context(Credential::User, 0))),
            Err(TextExtractionDenied)
        );
    }

    #[test]
    fn the_extraction_refusal_reads_as_every_boundary_has_always_worded_it() {
        assert_eq!(
            TextExtractionDenied.to_string(),
            "text extraction is not permitted"
        );
    }

    #[test]
    fn a_user_open_follows_the_annotation_bit_for_annotation_edits() {
        assert!(!annotation_editing_is_allowed(Some(&context(
            Credential::User,
            0
        ))));
        assert!(annotation_editing_is_allowed(Some(&context(
            Credential::User,
            ANNOTATE
        ))));
    }

    #[test]
    fn a_user_open_requires_the_annotation_bit_not_the_modify_bit() {
        assert!(!annotation_editing_is_allowed(Some(&context(
            Credential::User,
            1 << 3
        ))));
        assert!(annotation_editing_is_allowed(Some(&context(
            Credential::User,
            ANNOTATE
        ))));
    }

    #[test]
    fn an_owner_open_may_edit_annotations_without_the_modify_bit() {
        assert!(annotation_editing_is_allowed(Some(&context(
            Credential::Owner,
            0
        ))));
    }

    #[test]
    fn a_user_open_follows_the_modify_contents_bit_for_content_edits() {
        assert!(!content_editing_is_allowed(Some(&context(
            Credential::User,
            0
        ))));
        assert!(content_editing_is_allowed(Some(&context(
            Credential::User,
            MODIFY_CONTENTS
        ))));
    }

    /// The annotate bit alone must not open the content-edit gate — a
    /// document can grant one and withhold the other.
    #[test]
    fn the_annotate_bit_alone_does_not_permit_content_edits() {
        assert!(!content_editing_is_allowed(Some(&context(
            Credential::User,
            ANNOTATE
        ))));
    }

    #[test]
    fn an_owner_open_may_edit_content_without_the_modify_bit() {
        assert!(content_editing_is_allowed(Some(&context(
            Credential::Owner,
            0
        ))));
    }

    #[test]
    fn an_unencrypted_document_permits_content_edits() {
        assert!(content_editing_is_allowed(None));
    }

    #[test]
    fn an_unencrypted_document_permits_assembly() {
        assert!(document_assembly_is_allowed(None));
    }

    #[test]
    fn a_user_open_follows_the_assemble_bit() {
        assert!(!document_assembly_is_allowed(Some(&context(
            Credential::User,
            0
        ))));
        assert!(document_assembly_is_allowed(Some(&context(
            Credential::User,
            ASSEMBLE
        ))));
    }

    /// Table 22 grants assembly through bit 11 "even if bit 4 is clear", so
    /// bit 4 on its own already carries it — the common shape for a
    /// revision-2 handler, where bit 11 means nothing.
    #[test]
    fn the_modify_contents_bit_alone_permits_assembly() {
        assert!(document_assembly_is_allowed(Some(&context(
            Credential::User,
            MODIFY_CONTENTS
        ))));
    }

    /// The annotate bit says nothing about page membership, and neither does
    /// the copy bit — a document can grant either and still forbid assembly.
    #[test]
    fn neither_the_annotate_nor_the_copy_bit_permits_assembly() {
        assert!(!document_assembly_is_allowed(Some(&context(
            Credential::User,
            ANNOTATE
        ))));
        assert!(!document_assembly_is_allowed(Some(&context(
            Credential::User,
            COPY_OR_EXTRACT
        ))));
    }

    #[test]
    fn an_unencrypted_document_permits_printing() {
        assert!(printing_is_allowed(None));
    }

    #[test]
    fn a_user_open_follows_the_print_bit() {
        assert!(!printing_is_allowed(Some(&context(Credential::User, 0))));
        assert!(printing_is_allowed(Some(&context(Credential::User, PRINT))));
    }

    /// No other bit carries printing with it — not the copy bit a
    /// print-restricted document still commonly grants, and not bit 12
    /// (high-quality print), which only refines bit 3.
    #[test]
    fn no_other_bit_permits_printing() {
        let everything_but_print = !PRINT;
        assert!(!printing_is_allowed(Some(&context(
            Credential::User,
            everything_but_print
        ))));
        assert!(!printing_is_allowed(Some(&context(
            Credential::User,
            HIGH_QUALITY_PRINT
        ))));
    }

    #[test]
    fn an_owner_open_may_print_without_the_print_bit() {
        assert!(printing_is_allowed(Some(&context(Credential::Owner, 0))));
    }

    #[test]
    fn an_owner_open_may_assemble_without_the_assemble_bit() {
        assert!(document_assembly_is_allowed(Some(&context(
            Credential::Owner,
            0
        ))));
    }
}

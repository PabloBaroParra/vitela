//! Whether the open document may be printed — the PDF print permission
//! (`/P` bit 3, `pdf_manip::printing_is_allowed`), read once at open time and
//! cached on the session like every sibling permission in `state`.

use pdf_document::SecurityContext;
use pdf_manip::ManipError;

use crate::app::i18n::tr;

/// Shaped like [`crate::app::state::TextAccess`]: a pure permission question,
/// answered from the security probe alone. Printing never needs the editable
/// model — a session without one prints straight from the pdfium handle.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PrintAccess {
    /// Unencrypted, or the permissions (or an owner credential) allow it.
    Allowed,
    /// The document's `/P` withholds the print permission.
    Forbidden,
    /// The document's security could not be read at all. Refused rather than
    /// assumed permissive, for the same reason as `TextAccess::Unreadable`;
    /// the document still renders and can still be read.
    Unreadable,
}

impl PrintAccess {
    /// The message to show instead of printing, or `None` when printing is
    /// allowed.
    pub(crate) fn refusal(self) -> Option<String> {
        match self {
            PrintAccess::Allowed => None,
            PrintAccess::Forbidden => Some(tr("refusal-print-forbidden")),
            PrintAccess::Unreadable => Some(tr("refusal-print-unreadable")),
        }
    }
}

/// The print twin of `document::page_assembly_access_from`.
///
/// Whether the print may be at full quality (`/P` bit 12) is not asked: the
/// core's predicate does not answer it either (see
/// `pdf_manip::printing_is_allowed`).
pub(crate) fn print_access_from(
    security: &Result<Option<SecurityContext>, ManipError>,
) -> PrintAccess {
    match security {
        Ok(security) if pdf_manip::printing_is_allowed(security.as_ref()) => PrintAccess::Allowed,
        Ok(_) => PrintAccess::Forbidden,
        Err(_) => PrintAccess::Unreadable,
    }
}

#[cfg(test)]
mod tests {
    use super::{print_access_from, PrintAccess};
    use crate::app::document::open_document;
    use crate::app::i18n::tr;
    use crate::app::state::DocumentSource;
    use crate::app::test_fixtures::{
        one_password_security, unprintable_pdf, UNPRINTABLE_OWNER_PASSWORD,
        UNPRINTABLE_USER_PASSWORD,
    };
    use pdf_document::{Credential, Permissions};
    use pdf_render::PdfiumRenderer;

    #[test]
    fn an_unencrypted_document_may_be_printed() {
        assert_eq!(print_access_from(&Ok(None)), PrintAccess::Allowed);
    }

    #[test]
    fn a_user_open_follows_the_print_bit() {
        let mut security = one_password_security();
        security.permissions = Permissions(!(1 << 2));
        assert_eq!(
            print_access_from(&Ok(Some(security.clone()))),
            PrintAccess::Forbidden
        );
        security.permissions = Permissions(1 << 2);
        assert_eq!(print_access_from(&Ok(Some(security))), PrintAccess::Allowed);
    }

    #[test]
    fn an_owner_open_prints_without_the_print_bit() {
        let mut security = one_password_security();
        security.credential = Credential::Owner;
        security.permissions = Permissions(0);
        assert_eq!(print_access_from(&Ok(Some(security))), PrintAccess::Allowed);
    }

    #[test]
    fn an_unreadable_policy_refuses_like_a_forbidding_one() {
        let unreadable = print_access_from(&Err(pdf_manip::ManipError::UnsupportedSecurityHandler));
        assert_eq!(unreadable, PrintAccess::Unreadable);
        assert!(unreadable.refusal().is_some());
        assert_ne!(unreadable.refusal(), PrintAccess::Forbidden.refusal());
    }

    #[test]
    fn only_allowed_access_skips_the_refusal() {
        assert_eq!(PrintAccess::Allowed.refusal(), None);
        assert_eq!(
            PrintAccess::Forbidden.refusal(),
            Some(tr("refusal-print-forbidden"))
        );
    }

    /// The whole open path, on a real encrypted file: the user password
    /// reads the withheld print bit, the owner password bypasses it.
    #[test]
    fn opening_an_unprintable_document_records_its_print_permission() {
        let source = DocumentSource::Bytes(unprintable_pdf());

        let user = open_document(&source, Some(UNPRINTABLE_USER_PASSWORD)).expect("it opens");
        assert_eq!(user.print_access, PrintAccess::Forbidden);
        let _ = PdfiumRenderer::new().close_document(user.document);

        let owner = open_document(&source, Some(UNPRINTABLE_OWNER_PASSWORD)).expect("it opens");
        assert_eq!(owner.print_access, PrintAccess::Allowed);
        let _ = PdfiumRenderer::new().close_document(owner.document);
    }
}

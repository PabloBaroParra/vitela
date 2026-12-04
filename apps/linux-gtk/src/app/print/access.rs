//! Whether the open document may be printed — the PDF print permission
//! (`/P` bit 3, `pdf_manip::printing_is_allowed`), read once at open time and
//! cached on the session like every sibling permission in `state`.

use pdf_document::SecurityContext;
use pdf_manip::ManipError;

use crate::app::state::PrintAccess;

/// The print twin of `document::page_assembly_access_from` — except that a
/// security dictionary lopdf cannot read does not refuse. Such a file still
/// opens and renders (pdfium reads or repairs it), and it printed before the
/// permission was honoured; Print is only refused when a readable `/P`
/// withholds it.
///
/// Whether the print may be at full quality (`/P` bit 12) is not asked: the
/// core's predicate does not answer it either (see
/// `pdf_manip::printing_is_allowed`).
pub(crate) fn print_access_from(
    security: &Result<Option<SecurityContext>, ManipError>,
) -> PrintAccess {
    match security {
        Ok(security) if !pdf_manip::printing_is_allowed(security.as_ref()) => {
            PrintAccess::Forbidden
        }
        Ok(_) | Err(_) => PrintAccess::Allowed,
    }
}

#[cfg(test)]
mod tests {
    use super::print_access_from;
    use crate::app::document::open_document;
    use crate::app::i18n::tr;
    use crate::app::state::{DocumentSource, PrintAccess};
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

    /// lopdf could not read the security, yet pdfium rendered (or repaired)
    /// the file: there is no `/P` withholding printing that we can see, so
    /// Print runs as it did before the permission was honoured.
    #[test]
    fn an_unreadable_policy_still_prints() {
        let unreadable = print_access_from(&Err(pdf_manip::ManipError::UnsupportedSecurityHandler));
        assert_eq!(unreadable, PrintAccess::Allowed);
        assert_eq!(unreadable.refusal(), None);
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

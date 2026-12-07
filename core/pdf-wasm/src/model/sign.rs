//! Signing a copy of an open document with a `.pfx`/`.p12` certificate
//! (B26 T-277) — `pdf-ffi`'s `sign.rs` for the web.
//!
//! Every rule is the core's or `pdf-ffi`'s, in the same order:
//!
//! 1. The certificate opens with its password, or it is `WrongPassword`
//!    (PKCS#12 cannot tell a wrong password from a file that is not PKCS#12)
//!    or `UnsupportedOperation` with the adapter's clause (a scheme it cannot
//!    read, a key that cannot sign).
//! 2. The document must permit form-field authoring — a signature is a new
//!    `/FT /Sig` field and its widget (batch decision 5) — and have a page.
//! 3. The bytes signed are the file as opened when nothing is pending, so a
//!    signature it carries survives; otherwise the session as it would be
//!    saved, which refuses with `SignaturesWouldBeInvalidated` when those
//!    edits would break one (`pdf-ffi`'s `DocumentState::signing_input`).
//! 4. `pdf_sign` appends the signature as an incremental update; its own
//!    failures cross in `pdf-ffi`'s words.
//!
//! What the web adds is where the signature goes: a page and a box (or
//! none, for an invisible one as the native shells sign), the lines of text
//! the box shows, and `/Reason` and `/Location`. Signing records no edit and
//! leaves the session as it found it; the shell reopens the signed bytes.
//! Nothing here keeps the certificate's password.

use pdf_sign::{CertificateSourcePort, SignError, SignatureOptions};
use pdf_sign_pfx::{PfxAdapterError, PfxCertificateSource};

use super::DocumentModel;
use crate::error::{EngineError, ErrorKind};

/// Why a document whose permissions withhold form authoring cannot be
/// signed — `pdf-ffi`'s clause.
pub const SIGNING_FORBIDDEN: &str = "this document does not permit adding a signature";
/// Why a document with no pages cannot be signed — `pdf-ffi`'s clause.
pub const NOTHING_TO_SIGN: &str = "the document has no pages to sign";

/// One identity an opened certificate can sign as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SigningIdentityView {
    /// What [`DocumentModel::signed_bytes`] signs as.
    pub id: String,
    /// The PKCS#12 entry's alias — `pdf-ffi`'s `display_name`.
    pub display_name: String,
    /// The certificate's common name, for the person: what a visible
    /// signature says signed it.
    pub signer_name: String,
}

/// Where a signature goes and what it says. The box is `x, y, width,
/// height` in PDF points on the page's own (unrotated) space, as every other
/// placement crosses this boundary; `None` signs invisibly.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SignatureRequest {
    /// The page's position in the document as it is now.
    pub page_index: u32,
    pub rect: Option<[f32; 4]>,
    pub lines: Vec<String>,
    pub reason: Option<String>,
    pub location: Option<String>,
}

/// Unlocks `bytes` with `password`, in `pdf-ffi`'s kinds.
///
/// # Errors
///
/// `WrongPassword` when the file does not open with it (or is not
/// PKCS#12), `UnsupportedOperation` with the adapter's clause when it opens
/// and cannot sign — asking for the password again would not help.
pub fn open_signing_certificate(
    bytes: &[u8],
    password: &str,
) -> Result<PfxCertificateSource, EngineError> {
    PfxCertificateSource::from_pkcs12(bytes, password).map_err(|error| match error {
        PfxAdapterError::Unusable(detail) => {
            EngineError::new(ErrorKind::UnsupportedOperation, detail)
        }
        PfxAdapterError::Pkcs12(_) | PfxAdapterError::File(_) => EngineError::new(
            ErrorKind::WrongPassword,
            "the password is wrong or the file is not a PKCS#12 certificate",
        ),
    })
}

/// Every identity `source` can sign as — empty for a file of certificates
/// only.
pub fn signing_identities(source: &dyn CertificateSourcePort) -> Vec<SigningIdentityView> {
    source
        .list_identities()
        .into_iter()
        .map(|identity| SigningIdentityView {
            signer_name: identity.signer_name(),
            id: identity.id,
            display_name: identity.display_name,
        })
        .collect()
}

impl DocumentModel {
    /// Why this document cannot be signed, or `None` when it can. Cheap: it
    /// reads the permissions and the page count.
    pub fn signing_refusal(&self) -> Option<&'static str> {
        if !pdf_save::form_field_editing_allowed(self.document.security.as_ref()) {
            return Some(SIGNING_FORBIDDEN);
        }
        if self.page_count() == 0 {
            return Some(NOTHING_TO_SIGN);
        }
        None
    }

    /// The document signed as `identity_id` from `source`, placed and worded
    /// by `request`. `document_password` is the one it was opened with. The
    /// session is untouched.
    ///
    /// # Errors
    ///
    /// `EditNotPermitted` (see [`Self::signing_refusal`]),
    /// `UnsupportedOperation` for a document with no pages or an identity
    /// that cannot sign, `PageIndexOutOfBounds`,
    /// `SignaturesWouldBeInvalidated` and `SaveFailed` from saving the
    /// pending edits first.
    pub fn signed_bytes(
        &self,
        document_password: Option<&str>,
        source: &dyn CertificateSourcePort,
        identity_id: &str,
        request: &SignatureRequest,
    ) -> Result<Vec<u8>, EngineError> {
        match self.signing_refusal() {
            Some(SIGNING_FORBIDDEN) => {
                return Err(EngineError::new(
                    ErrorKind::EditNotPermitted,
                    SIGNING_FORBIDDEN,
                ))
            }
            Some(refusal) => {
                return Err(EngineError::new(ErrorKind::UnsupportedOperation, refusal))
            }
            None => {}
        }
        if request.page_index >= self.page_count() {
            return Err(EngineError::page_out_of_bounds(request.page_index));
        }
        let bytes = if self.document.pending_edits.can_undo() {
            self.save_to_bytes(false)?
        } else {
            self.original_bytes.clone()
        };
        let options = SignatureOptions {
            rect: request
                .rect
                .map(|[x, y, width, height]| [x, y, x + width, y + height]),
            appearance_lines: request.lines.clone(),
            reason: request.reason.clone(),
            location: request.location.clone(),
        };
        pdf_sign::sign_document_with(
            bytes,
            document_password,
            request.page_index + 1,
            pdf_sign::next_signature_field_name(self.base.as_lopdf()),
            &options,
            source,
            identity_id,
        )
        .map_err(sign_error)
    }
}

/// A signing failure in `pdf-ffi`'s words: the clause a reader can act on
/// where there is one, the core's own otherwise.
fn sign_error(error: SignError) -> EngineError {
    let detail = match error {
        SignError::PageNotFound { page_number } => {
            return EngineError::page_out_of_bounds(page_number.saturating_sub(1));
        }
        SignError::IdentityUnavailable { .. } => {
            "that identity is not in the certificate file".to_string()
        }
        SignError::NoSupportedAlgorithm { .. }
        | SignError::UnsupportedAlgorithm { .. }
        | SignError::IncompatibleCertificateAlgorithm { .. } => {
            "this certificate's key type cannot be used to sign".to_string()
        }
        SignError::MissingCertificateChain { .. } | SignError::InvalidCertificate { .. } => {
            "the certificate in this file could not be read".to_string()
        }
        SignError::InvalidSignatureRect => "the signature box has no area".to_string(),
        other => format!("the document could not be signed ({other})"),
    };
    EngineError::new(ErrorKind::UnsupportedOperation, detail)
}

#[cfg(test)]
mod tests;

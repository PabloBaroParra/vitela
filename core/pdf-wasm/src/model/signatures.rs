//! The signatures an open document carries, and whether each still holds
//! (B26 T-279): `pdf_sign::verify_signatures` over the session's bytes.
//!
//! A signature covers the bytes of the file it signed, so it is read from
//! the file as opened — never from the session as it would be saved, whose
//! pending edits are not written yet and would only show every signature
//! as broken. The answer says when edits are pending, so a reader can tell
//! the person those edits are not part of what was checked.
//!
//! (A session's in-memory checkpoint rewrites its base, but never for a
//! signed document — `pdf_save::checkpoint::can_checkpoint` — so the base
//! bytes of a signed document are always the file as opened.)
//!
//! Read-only: answers however restricted the document is.

use pdf_sign::{ChainProblem, Identity, SignatureReport, SignerCertificate, SigningTimeSource};

use super::DocumentModel;
use crate::error::{EngineError, ErrorKind};

/// Every signature of a document, and whether the session has edits the
/// check did not see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignaturesView {
    /// In AcroForm field order.
    pub signatures: Vec<SignatureReport>,
    /// The session has unsaved edits; the signatures were checked against
    /// the file as opened, without them.
    pub pending_edits: bool,
}

impl DocumentModel {
    /// Every signature of the file as opened, each signer checked against
    /// `trusted` (DER certificates; any that do not parse are ignored) at
    /// `now` (seconds since the Unix epoch).
    ///
    /// # Errors
    ///
    /// `UnsupportedOperation` when the file's signatures cannot be read at
    /// all (an encrypted file lopdf cannot open without its password).
    pub fn signatures(&self, trusted: &[Vec<u8>], now: i64) -> Result<SignaturesView, EngineError> {
        let signatures =
            pdf_sign::verify_signatures(&self.original_bytes, trusted, now).map_err(|error| {
                EngineError::new(ErrorKind::UnsupportedOperation, error.to_string())
            })?;
        Ok(SignaturesView {
            signatures,
            pending_edits: self.document.pending_edits.can_undo(),
        })
    }
}

/// `identity`'s code for JavaScript: `trusted`, `notTrusted`, `expired`,
/// `signingTimeInFuture`, `rejected` or `unknown`.
pub fn identity_code(identity: Identity) -> &'static str {
    match identity {
        Identity::Trusted => "trusted",
        Identity::NotTrusted => "notTrusted",
        Identity::ExpiredAtSigning => "expired",
        Identity::SigningTimeInFuture => "signingTimeInFuture",
        Identity::Rejected(_) => "rejected",
        Identity::Unknown => "unknown",
    }
}

/// The path rule a `rejected` identity breaks, as a code for JavaScript;
/// `None` for any other identity.
pub fn identity_problem_code(identity: Identity) -> Option<&'static str> {
    let Identity::Rejected(problem) = identity else {
        return None;
    };
    Some(match problem {
        ChainProblem::PathLengthExceeded => "pathLengthExceeded",
        ChainProblem::UnknownCriticalExtension => "unknownCriticalExtension",
        ChainProblem::SignerKeyUsage => "signerKeyUsage",
        ChainProblem::SignerExtendedKeyUsage => "signerExtendedKeyUsage",
        ChainProblem::PolicyMappingAnyPolicy => "policyMappingAnyPolicy",
    })
}

/// Where a signing time comes from, as a code for JavaScript.
pub fn signing_time_source_code(source: SigningTimeSource) -> &'static str {
    match source {
        SigningTimeSource::Signer => "signer",
    }
}

/// The certificate in `der`, described for a trust list, or `None` when it
/// is not a DER X.509 certificate.
pub fn describe_certificate(der: &[u8]) -> Option<SignerCertificate> {
    pdf_sign::describe_certificate(der)
}

/// Splits `bytes` into the certificates `lengths` measure, in order. A
/// length past the end yields what is left.
pub fn split_certificates(bytes: &[u8], lengths: &[u32]) -> Vec<Vec<u8>> {
    let mut rest = bytes;
    lengths
        .iter()
        .map(|&length| {
            let (head, tail) = rest.split_at((length as usize).min(rest.len()));
            rest = tail;
            head.to_vec()
        })
        .collect()
}

#[cfg(test)]
mod tests;

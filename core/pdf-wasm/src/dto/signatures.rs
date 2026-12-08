//! What `Engine`'s signatures surface hands to JavaScript (B26 T-279).
//!
//! Verdicts cross as short camelCase codes for the UI to word in its own
//! language; times cross as milliseconds since the Unix epoch, what a
//! JavaScript `Date` takes.

use pdf_sign::{InvalidReason, SignatureReport, SignatureStatus, SignerCertificate};
use wasm_bindgen::prelude::*;

use crate::model::{
    identity_code, identity_problem_code, signing_time_source_code, SignaturesView,
};

fn millis(seconds: i64) -> f64 {
    seconds as f64 * 1000.0
}

/// Every signature of a document as `Engine.readSignatures` found it.
#[wasm_bindgen]
#[derive(Debug, Clone)]
pub struct SignaturesRead {
    view: SignaturesView,
}

impl From<SignaturesView> for SignaturesRead {
    fn from(view: SignaturesView) -> Self {
        SignaturesRead { view }
    }
}

#[wasm_bindgen]
impl SignaturesRead {
    /// The session has unsaved edits, which the check did not see: the
    /// signatures were checked against the file as opened.
    #[wasm_bindgen(getter, js_name = pendingEdits)]
    pub fn pending_edits(&self) -> bool {
        self.view.pending_edits
    }

    /// One entry per signature, in AcroForm field order.
    #[wasm_bindgen(getter)]
    pub fn signatures(&self) -> Vec<SignatureEntry> {
        self.view
            .signatures
            .iter()
            .cloned()
            .map(|report| SignatureEntry { report })
            .collect()
    }
}

/// One signature: who, when, why, where, and the two verdicts.
#[wasm_bindgen]
#[derive(Debug, Clone)]
pub struct SignatureEntry {
    report: SignatureReport,
}

#[wasm_bindgen]
impl SignatureEntry {
    /// The field's fully qualified name.
    #[wasm_bindgen(getter, js_name = fieldName)]
    pub fn field_name(&self) -> String {
        self.report.field_name.clone()
    }

    /// The zero-based page of the field's widget, when it has one.
    #[wasm_bindgen(getter, js_name = pageIndex)]
    pub fn page_index(&self) -> Option<u32> {
        self.report.page_index
    }

    /// The signer certificate's common name, else its subject, else the
    /// signature's unverified `/Name`.
    #[wasm_bindgen(getter, js_name = signerName)]
    pub fn signer_name(&self) -> Option<String> {
        self.report.signer_name().map(str::to_string)
    }

    #[wasm_bindgen(getter)]
    pub fn reason(&self) -> Option<String> {
        self.report.reason.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn location(&self) -> Option<String> {
        self.report.location.clone()
    }

    /// When the document says it was signed (not a trusted timestamp), in
    /// milliseconds since the Unix epoch.
    #[wasm_bindgen(getter, js_name = signedAt)]
    pub fn signed_at(&self) -> Option<f64> {
        self.report.signing_time.map(millis)
    }

    /// Where `signedAt` comes from: `signer` (the signer's own computer;
    /// nothing independent confirms it). `undefined` with no `signedAt`.
    #[wasm_bindgen(getter, js_name = signedAtSource)]
    pub fn signed_at_source(&self) -> Option<String> {
        self.report
            .signing_time_source
            .map(|source| signing_time_source_code(source).to_string())
    }

    /// `valid`, `modifiedAfter` (valid over the revision it signed, the file
    /// changed afterwards), `invalid` or `unsupported`.
    #[wasm_bindgen(getter)]
    pub fn status(&self) -> String {
        match self.report.status {
            SignatureStatus::Valid => "valid",
            SignatureStatus::ValidButModifiedAfter => "modifiedAfter",
            SignatureStatus::Invalid(_) => "invalid",
            SignatureStatus::Unsupported(_) => "unsupported",
        }
        .to_string()
    }

    /// Why an `invalid` signature is: `malformedByteRange`,
    /// `malformedSignature`, `signerCertificateMissing`, `digestMismatch` or
    /// `signatureMismatch`. `undefined` for any other status.
    #[wasm_bindgen(getter)]
    pub fn problem(&self) -> Option<String> {
        let SignatureStatus::Invalid(reason) = &self.report.status else {
            return None;
        };
        Some(
            match reason {
                InvalidReason::MalformedByteRange => "malformedByteRange",
                InvalidReason::MalformedSignature => "malformedSignature",
                InvalidReason::SignerCertificateMissing => "signerCertificateMissing",
                InvalidReason::DigestMismatch => "digestMismatch",
                InvalidReason::SignatureMismatch => "signatureMismatch",
            }
            .to_string(),
        )
    }

    /// What an `unsupported` signature uses that the core cannot check, as
    /// an English clause (not a code: it names OIDs and formats).
    /// `undefined` for any other status.
    #[wasm_bindgen(getter, js_name = unsupportedReason)]
    pub fn unsupported_reason(&self) -> Option<String> {
        match &self.report.status {
            SignatureStatus::Unsupported(reason) => Some(reason.clone()),
            _ => None,
        }
    }

    /// `trusted`, `notTrusted` (no chain to a trusted certificate),
    /// `expired` (a chain to one, with a certificate outside its validity
    /// at the claimed signing time, or now when none is claimed),
    /// `signingTimeInFuture` (a chain to one, but the claimed signing time
    /// is more than a day after now), `rejected` (a chain to one that breaks
    /// a path rule; see `identityProblem`) or `unknown`.
    #[wasm_bindgen(getter)]
    pub fn identity(&self) -> String {
        identity_code(self.report.identity).to_string()
    }

    /// The rule a `rejected` chain breaks: `pathLengthExceeded`,
    /// `unknownCriticalExtension`, `signerKeyUsage`,
    /// `signerExtendedKeyUsage` or `policyMappingAnyPolicy`. `undefined` for
    /// any other identity.
    #[wasm_bindgen(getter, js_name = identityProblem)]
    pub fn identity_problem(&self) -> Option<String> {
        identity_problem_code(self.report.identity).map(str::to_string)
    }

    /// The signer's certificate as DER — what "trust this signer" adds to
    /// the trust list. `undefined` when the signature names none it carries.
    #[wasm_bindgen(getter, js_name = signerCertificate)]
    pub fn signer_certificate(&self) -> Option<Vec<u8>> {
        self.report.signer.as_ref().map(|signer| signer.der.clone())
    }
}

/// A certificate described for a trust list.
#[wasm_bindgen]
#[derive(Debug, Clone)]
pub struct CertificateDescription {
    certificate: SignerCertificate,
}

impl From<SignerCertificate> for CertificateDescription {
    fn from(certificate: SignerCertificate) -> Self {
        CertificateDescription { certificate }
    }
}

#[wasm_bindgen]
impl CertificateDescription {
    /// The subject's common name, when it has one.
    #[wasm_bindgen(getter, js_name = commonName)]
    pub fn common_name(&self) -> Option<String> {
        self.certificate.common_name.clone()
    }

    /// The whole subject, `CN=…,O=…`.
    #[wasm_bindgen(getter)]
    pub fn subject(&self) -> String {
        self.certificate.subject.clone()
    }

    /// The end of its validity, in milliseconds since the Unix epoch.
    #[wasm_bindgen(getter, js_name = notAfter)]
    pub fn not_after(&self) -> f64 {
        millis(self.certificate.not_after)
    }

    /// The certificate re-encoded as DER (canonical, whatever came in).
    #[wasm_bindgen(getter)]
    pub fn der(&self) -> Vec<u8> {
        self.certificate.der.clone()
    }
}

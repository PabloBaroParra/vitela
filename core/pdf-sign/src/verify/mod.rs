//! Reading and verifying the digital signatures a PDF already carries
//! (T-279).
//!
//! Every AcroForm `/FT /Sig` field whose `/V` holds a signature dictionary is
//! reported with what a reader shows beside it — who signed, when, why and
//! where — and two separate verdicts:
//!
//! - [`SignatureStatus`]: whether the bytes the signature covers are the
//!   bytes that were signed (integrity), and whether the file was changed by
//!   a later incremental update.
//! - [`Identity`]: whether the signer's certificate chains to a certificate
//!   the caller trusts.
//!
//! The policy is offline: no OCSP, CRL or timestamp authority is consulted,
//! and "now" is never read — certificate validity is checked against the
//! time the document says it was signed, so this runs on wasm32 too.

mod chain;
mod crypto;
mod der_walk;
mod fields;
mod integrity;
mod time;

use x509_cert::Certificate;

use crate::ByteRange;

/// One signature in a PDF and what is known about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignatureReport {
    /// The field's fully qualified name (`/T` of it and its parents, joined
    /// by dots).
    pub field_name: String,
    /// Zero-based index of the page the field's widget sits on, when it has
    /// one the reader could place.
    pub page_index: Option<u32>,
    /// `/Name` of the signature dictionary: the signer as the signing
    /// software wrote it, unverified.
    pub name: Option<String>,
    /// `/Reason`, when present.
    pub reason: Option<String>,
    /// `/Location`, when present.
    pub location: Option<String>,
    /// `/M` as written in the file (a PDF date string), unparsed.
    pub pdf_signing_time: Option<String>,
    /// When it was signed, in seconds since the Unix epoch: the CMS
    /// `signingTime` attribute, else `/M`. Neither is a trusted timestamp.
    pub signing_time: Option<i64>,
    /// `/SubFilter`, e.g. `adbe.pkcs7.detached`.
    pub sub_filter: Option<String>,
    /// `/ByteRange`, when it holds four non-negative integers.
    pub byte_range: Option<ByteRange>,
    /// The certificate that signed, when the CMS value names one it carries.
    pub signer: Option<SignerCertificate>,
    /// Whether the signed bytes are intact.
    pub status: SignatureStatus,
    /// Whether the signer is vouched for by a trusted certificate. Always
    /// [`Identity::Unknown`] unless `status` says the signature is intact.
    pub identity: Identity,
}

impl SignatureReport {
    /// Who signed, for a person: the certificate's common name, else its
    /// whole subject, else the unverified `/Name`.
    #[must_use]
    pub fn signer_name(&self) -> Option<&str> {
        self.signer
            .as_ref()
            .map(|signer| signer.common_name.as_deref().unwrap_or(&signer.subject))
            .or(self.name.as_deref())
    }
}

/// The signer's certificate, described.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignerCertificate {
    /// The subject's common name (`CN`), when it has one.
    pub common_name: Option<String>,
    /// The whole subject, RFC 4514 style (`CN=…,O=…`).
    pub subject: String,
    /// The whole issuer, same style.
    pub issuer: String,
    /// Start of the validity window, seconds since the Unix epoch.
    pub not_before: i64,
    /// End of the validity window, seconds since the Unix epoch.
    pub not_after: i64,
    /// The certificate's DER bytes — what a shell adds to its trust list.
    pub der: Vec<u8>,
}

/// Whether a signature still matches the bytes it covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignatureStatus {
    /// The signature verifies and covers the whole file.
    Valid,
    /// The signature verifies over the revision it signed, and the file was
    /// changed afterwards by an incremental update.
    ValidButModifiedAfter,
    /// The signature does not verify; the document or the signature was
    /// altered or is malformed.
    Invalid(InvalidReason),
    /// The signature uses a format or algorithm this reader cannot check.
    /// The reason is an English clause naming it.
    Unsupported(String),
}

/// Why a signature is [`SignatureStatus::Invalid`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvalidReason {
    /// `/ByteRange` is missing, does not start at the file start, overlaps,
    /// does not skip exactly the `/Contents` string, or runs past the end.
    MalformedByteRange,
    /// `/Contents` is missing or is not a CMS `SignedData` value.
    MalformedSignature,
    /// The CMS value does not carry the certificate that signed it.
    SignerCertificateMissing,
    /// The covered bytes no longer hash to the value that was signed.
    DigestMismatch,
    /// The signature value does not verify with the signer's key.
    SignatureMismatch,
}

/// Whether the signer is vouched for by a certificate the caller trusts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Identity {
    /// The signer's certificate chains, link by verified link, to a trusted
    /// certificate, and every certificate in the chain was within its
    /// validity window when the document was signed (or that time is
    /// unknown).
    Trusted,
    /// No chain to a trusted certificate.
    NotTrusted,
    /// The signer's certificate chains to a trusted certificate, but a
    /// certificate in that chain was expired, or not yet valid, when the
    /// document says it was signed. A signer with no chain to a trusted
    /// certificate is [`Identity::NotTrusted`], whatever its dates.
    ExpiredAtSigning,
    /// The signer could not be evaluated: the signature is not intact or
    /// names no certificate.
    Unknown,
}

/// Why a document's signatures could not be read at all.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum VerifyError {
    /// The bytes do not open as a PDF.
    #[error("the document could not be read: {message}")]
    Unreadable {
        /// The parser's diagnostic.
        message: String,
    },
}

/// Every signature in `bytes`, verified with no trusted certificates — so
/// an intact signature's identity is [`Identity::NotTrusted`].
///
/// # Errors
///
/// [`VerifyError::Unreadable`] when `bytes` is not a PDF. A malformed
/// signature never fails the call; it is reported in its own entry.
pub fn read_signatures(bytes: &[u8]) -> Result<Vec<SignatureReport>, VerifyError> {
    verify_signatures(bytes, &[])
}

/// Every signature in `bytes`, with each signer checked against `trusted`
/// (DER X.509 certificates; any that do not parse are ignored).
///
/// Signatures are listed in AcroForm field order.
///
/// # Errors
///
/// [`VerifyError::Unreadable`] when `bytes` is not a PDF.
pub fn verify_signatures(
    bytes: &[u8],
    trusted: &[Vec<u8>],
) -> Result<Vec<SignatureReport>, VerifyError> {
    let anchors = chain::Anchor::parse_all(trusted);
    let fields = fields::signature_fields(bytes)?;
    Ok(fields
        .into_iter()
        .map(|field| report(bytes, field, &anchors))
        .collect())
}

fn report(
    bytes: &[u8],
    field: fields::SignatureField,
    anchors: &[chain::Anchor],
) -> SignatureReport {
    let value = &field.value;
    let checked = integrity::check(bytes, value);
    let signing_time = checked.signing_time.or_else(|| {
        value
            .pdf_signing_time
            .as_deref()
            .and_then(time::pdf_date_to_unix)
    });
    let identity = match (&checked.status, &checked.signer) {
        (SignatureStatus::Valid | SignatureStatus::ValidButModifiedAfter, Some(signer)) => {
            chain::identity(signer, &checked.certificates, anchors, signing_time)
        }
        _ => Identity::Unknown,
    };
    SignatureReport {
        field_name: field.name,
        page_index: field.page_index,
        name: value.name.clone(),
        reason: value.reason.clone(),
        location: value.location.clone(),
        pdf_signing_time: value.pdf_signing_time.clone(),
        signing_time,
        sub_filter: value.sub_filter.clone(),
        byte_range: value.byte_range.and_then(|values| {
            values
                .iter()
                .all(|value| *value >= 0)
                .then(|| ByteRange::new(values.map(|value| value as u64)))
        }),
        signer: checked.signer.as_ref().map(describe),
        status: checked.status,
        identity,
    }
}

/// The DER X.509 certificate in `der`, described as a signer is — what a
/// trust list shows of a certificate the user imports. `None` when `der`
/// is not one.
#[must_use]
pub fn describe_certificate(der: &[u8]) -> Option<SignerCertificate> {
    der::Decode::from_der(der)
        .ok()
        .map(|certificate| describe(&certificate))
}

fn describe(certificate: &Certificate) -> SignerCertificate {
    let tbs = &certificate.tbs_certificate;
    SignerCertificate {
        common_name: chain::common_name(&tbs.subject),
        subject: tbs.subject.to_string(),
        issuer: tbs.issuer.to_string(),
        not_before: time::x509_to_unix(tbs.validity.not_before),
        not_after: time::x509_to_unix(tbs.validity.not_after),
        der: der::Encode::to_der(certificate).unwrap_or_default(),
    }
}

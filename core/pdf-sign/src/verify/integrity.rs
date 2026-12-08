//! Whether a signature still matches the bytes it covers: the byte range is
//! well formed, the CMS value's message digest is the digest of those
//! bytes, and the signature over the signed attributes verifies with the
//! signer certificate's key.

use cms::cert::CertificateChoices;
use cms::content_info::ContentInfo;
use cms::signed_data::{SignedData, SignerIdentifier, SignerInfo};
use der::asn1::{ObjectIdentifier, OctetString};
use der::Decode;
use x509_cert::ext::pkix::SubjectKeyIdentifier;
use x509_cert::Certificate;

use super::crypto::{self, Failure};
use super::der_walk;
use super::fields::SignatureValue;
use super::time;
use super::{InvalidReason, SignatureStatus};
use crate::{digest_byte_ranges, ByteRange};

const ID_SIGNED_DATA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.7.2");
const ID_MESSAGE_DIGEST: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.4");
const ID_SIGNING_TIME: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.5");
const ID_SUBJECT_KEY_IDENTIFIER: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.14");

/// The `/SubFilter` values whose `/Contents` is a detached CMS `SignedData`
/// over the byte range.
const SUPPORTED_SUB_FILTERS: [&str; 2] = ["adbe.pkcs7.detached", "ETSI.CAdES.detached"];

/// What checking one signature found.
pub(super) struct Checked {
    pub status: SignatureStatus,
    /// The signer's certificate, when the CMS value names one it carries.
    pub signer: Option<Certificate>,
    /// Every certificate the CMS value carries, signer included.
    pub certificates: Vec<Certificate>,
    /// The CMS `signingTime` signed attribute.
    pub signing_time: Option<i64>,
}

impl Checked {
    fn failed(status: SignatureStatus) -> Self {
        Checked {
            status,
            signer: None,
            certificates: Vec::new(),
            signing_time: None,
        }
    }
}

pub(super) fn check(bytes: &[u8], value: &SignatureValue) -> Checked {
    match value.sub_filter.as_deref() {
        Some(sub_filter) if SUPPORTED_SUB_FILTERS.contains(&sub_filter) => {}
        Some(other) => {
            return Checked::failed(SignatureStatus::Unsupported(format!(
                "the signature format {other} is not supported"
            )))
        }
        None => {
            return Checked::failed(SignatureStatus::Unsupported(
                "the signature names no format (/SubFilter)".to_owned(),
            ))
        }
    }
    let Some(contents) = value.contents.as_deref() else {
        return Checked::failed(SignatureStatus::Invalid(InvalidReason::MalformedSignature));
    };
    let Some(coverage) = value
        .byte_range
        .and_then(|range| validate_byte_range(bytes, range, contents.len()))
    else {
        return Checked::failed(SignatureStatus::Invalid(InvalidReason::MalformedByteRange));
    };

    let cms = match der_walk::leading_element_len(contents) {
        Some(length) => &contents[..length],
        None if contents.starts_with(&[0x30, 0x80]) => {
            return Checked::failed(SignatureStatus::Unsupported(
                "the signature is BER-encoded with indefinite lengths".to_owned(),
            ))
        }
        None => {
            return Checked::failed(SignatureStatus::Invalid(InvalidReason::MalformedSignature))
        }
    };
    let Some(signed_data) = decode_signed_data(cms) else {
        return Checked::failed(SignatureStatus::Invalid(InvalidReason::MalformedSignature));
    };
    let certificates: Vec<Certificate> = signed_data
        .certificates
        .iter()
        .flat_map(|set| set.0.iter())
        .filter_map(|choice| match choice {
            CertificateChoices::Certificate(certificate) => Some(certificate.clone()),
            CertificateChoices::Other(_) => None,
        })
        .collect();
    // Exactly one signer: the digest checked and the attribute bytes the
    // signature covers must come from the same SignerInfo, and `der` sorts
    // a SET OF while `der_walk` reads it in file order.
    let mut signer_infos = signed_data.signer_infos.0.iter();
    let (Some(signer_info), None) = (signer_infos.next(), signer_infos.next()) else {
        return Checked::failed(match signed_data.signer_infos.0.len() {
            0 => SignatureStatus::Invalid(InvalidReason::MalformedSignature),
            _ => SignatureStatus::Unsupported("the signature has more than one signer".to_owned()),
        });
    };
    let signing_time = signing_time(signer_info);
    let signer = certificates
        .iter()
        .find(|certificate| identifies(&signer_info.sid, certificate))
        .cloned();
    let status = match &signer {
        Some(signer) => verify_signer(bytes, coverage, cms, signer_info, signer),
        None => SignatureStatus::Invalid(InvalidReason::SignerCertificateMissing),
    };
    Checked {
        status,
        signer,
        certificates,
        signing_time,
    }
}

/// Where the signature's covered bytes are and whether they reach the end
/// of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Coverage {
    range: ByteRange,
    whole_file: bool,
}

/// `range` when it starts at the file start, skips exactly one hexadecimal
/// string holding `contents_len` bytes, and stays inside the file.
fn validate_byte_range(bytes: &[u8], range: [i64; 4], contents_len: usize) -> Option<Coverage> {
    let [start, first_len, second_start, second_len] = range.map(|value| u64::try_from(value).ok());
    let (start, first_len, second_start, second_len) =
        (start?, first_len?, second_start?, second_len?);
    let file_len = bytes.len() as u64;
    let second_end = second_start.checked_add(second_len)?;
    if start != 0 || first_len >= second_start || second_end > file_len {
        return None;
    }
    let gap = bytes.get(usize::try_from(first_len).ok()?..usize::try_from(second_start).ok()?)?;
    let (b'<', inner, b'>') = (gap.first()?, gap.get(1..gap.len() - 1)?, gap.last()?) else {
        return None;
    };
    let mut digits = 0usize;
    for byte in inner {
        match byte {
            byte if byte.is_ascii_hexdigit() => digits += 1,
            b' ' | b'\t' | b'\r' | b'\n' | b'\x0C' | b'\0' => {}
            _ => return None,
        }
    }
    if digits.div_ceil(2) != contents_len {
        return None;
    }
    let trailing = &bytes[usize::try_from(second_end).ok()?..];
    Some(Coverage {
        range: ByteRange::new([start, first_len, second_start, second_len]),
        // Line ends or padding after the last `%%EOF` are not a revision.
        whole_file: trailing
            .iter()
            .all(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n' | b'\0')),
    })
}

fn decode_signed_data(cms: &[u8]) -> Option<SignedData> {
    let content_info = ContentInfo::from_der(cms).ok()?;
    if content_info.content_type != ID_SIGNED_DATA {
        return None;
    }
    content_info.content.decode_as::<SignedData>().ok()
}

fn identifies(sid: &SignerIdentifier, certificate: &Certificate) -> bool {
    let tbs = &certificate.tbs_certificate;
    match sid {
        SignerIdentifier::IssuerAndSerialNumber(issuer_and_serial) => {
            issuer_and_serial.issuer == tbs.issuer
                && issuer_and_serial.serial_number == tbs.serial_number
        }
        SignerIdentifier::SubjectKeyIdentifier(identifier) => tbs
            .extensions
            .iter()
            .flatten()
            .filter(|extension| extension.extn_id == ID_SUBJECT_KEY_IDENTIFIER)
            .filter_map(|extension| {
                SubjectKeyIdentifier::from_der(extension.extn_value.as_bytes()).ok()
            })
            .any(|own| own.0 == identifier.0),
    }
}

fn signing_time(signer_info: &SignerInfo) -> Option<i64> {
    signer_info
        .signed_attrs
        .iter()
        .flat_map(|attributes| attributes.iter())
        .find(|attribute| attribute.oid == ID_SIGNING_TIME)
        .and_then(|attribute| attribute.values.iter().next())
        .and_then(time::cms_time_to_unix)
}

fn verify_signer(
    bytes: &[u8],
    coverage: Coverage,
    cms: &[u8],
    signer_info: &SignerInfo,
    signer: &Certificate,
) -> SignatureStatus {
    let Some(digest) = crypto::digest_algorithm(signer_info.digest_alg.oid) else {
        return SignatureStatus::Unsupported(format!(
            "the digest algorithm {} is not supported",
            signer_info.digest_alg.oid
        ));
    };
    let Ok(document_digest) = digest_byte_ranges(bytes, coverage.range, digest) else {
        return SignatureStatus::Invalid(InvalidReason::MalformedByteRange);
    };
    // With signed attributes (every PAdES signature, and Vitela's), the
    // signature covers them and they carry the document digest; without,
    // it covers the document digest directly.
    let prehash = match &signer_info.signed_attrs {
        Some(attributes) => {
            let message_digest = attributes
                .iter()
                .find(|attribute| attribute.oid == ID_MESSAGE_DIGEST)
                .and_then(|attribute| attribute.values.iter().next())
                .and_then(|value| value.decode_as::<OctetString>().ok());
            let Some(message_digest) = message_digest else {
                return SignatureStatus::Invalid(InvalidReason::MalformedSignature);
            };
            if message_digest.as_bytes() != document_digest.as_bytes() {
                return SignatureStatus::Invalid(InvalidReason::DigestMismatch);
            }
            let Some(signed) = der_walk::signed_attributes_der(cms) else {
                return SignatureStatus::Invalid(InvalidReason::MalformedSignature);
            };
            crypto::hash(digest, &signed)
        }
        None => document_digest.as_bytes().to_vec(),
    };
    let checked = crypto::verify_cms_signature(
        &signer.tbs_certificate.subject_public_key_info,
        signer_info.signature_algorithm.oid,
        digest,
        &prehash,
        signer_info.signature.as_bytes(),
    );
    match checked {
        Ok(()) if coverage.whole_file => SignatureStatus::Valid,
        Ok(()) => SignatureStatus::ValidButModifiedAfter,
        Err(Failure::Mismatch) if signer_info.signed_attrs.is_none() => {
            // Without signed attributes a changed document shows up here.
            SignatureStatus::Invalid(InvalidReason::DigestMismatch)
        }
        Err(Failure::Mismatch) => SignatureStatus::Invalid(InvalidReason::SignatureMismatch),
        Err(Failure::Unsupported(reason)) => SignatureStatus::Unsupported(reason),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `%PDF` + `<AABB>` + `%%EOF`: the gap is bytes 4..10.
    const FILE: &[u8] = b"%PDF<AABB>%%EOF";

    #[test]
    fn a_range_skipping_exactly_the_contents_string_is_accepted() {
        let coverage = validate_byte_range(FILE, [0, 4, 10, 5], 2).expect("valid range");

        assert_eq!(coverage.range.values(), [0, 4, 10, 5]);
        assert!(coverage.whole_file);
    }

    #[test]
    fn a_range_ending_before_later_bytes_does_not_cover_the_whole_file() {
        let mut file = FILE.to_vec();
        file.extend_from_slice(b"\n1 0 obj\n");

        let coverage = validate_byte_range(&file, [0, 4, 10, 5], 2).expect("valid range");

        assert!(!coverage.whole_file);
    }

    #[test]
    fn a_trailing_line_end_still_covers_the_whole_file() {
        let mut file = FILE.to_vec();
        file.extend_from_slice(b"\r\n");

        assert!(
            validate_byte_range(&file, [0, 4, 10, 5], 2)
                .expect("valid range")
                .whole_file
        );
    }

    #[test]
    fn a_range_not_starting_at_zero_is_refused() {
        assert_eq!(validate_byte_range(FILE, [1, 3, 10, 5], 2), None);
    }

    #[test]
    fn overlapping_ranges_are_refused() {
        assert_eq!(validate_byte_range(FILE, [0, 10, 4, 11], 2), None);
    }

    #[test]
    fn a_gap_that_is_not_the_contents_string_is_refused() {
        // Gap 3..10 starts at "F<": not a hex string.
        assert_eq!(validate_byte_range(FILE, [0, 3, 10, 5], 2), None);
        // The right string, but the dictionary's /Contents is longer.
        assert_eq!(validate_byte_range(FILE, [0, 4, 10, 5], 3), None);
    }

    #[test]
    fn a_range_past_the_end_of_the_file_is_refused() {
        assert_eq!(validate_byte_range(FILE, [0, 4, 10, 6], 2), None);
        assert_eq!(validate_byte_range(FILE, [0, 4, 10, i64::MAX], 2), None);
    }

    #[test]
    fn negative_values_are_refused() {
        assert_eq!(validate_byte_range(FILE, [0, -4, 10, 5], 2), None);
    }

    fn value(sub_filter: &str, contents: Vec<u8>) -> SignatureValue {
        SignatureValue {
            sub_filter: Some(sub_filter.to_owned()),
            byte_range: Some([0, 4, 10, 5]),
            contents: Some(contents),
            ..SignatureValue::default()
        }
    }

    #[test]
    fn an_unknown_sub_filter_is_unsupported() {
        let checked = check(FILE, &value("ETSI.RFC3161", vec![0xAA, 0xBB]));

        assert!(matches!(checked.status, SignatureStatus::Unsupported(_)));
    }

    #[test]
    fn contents_that_are_not_cms_are_a_malformed_signature() {
        let checked = check(FILE, &value("adbe.pkcs7.detached", vec![0xAA, 0xBB]));

        assert_eq!(
            checked.status,
            SignatureStatus::Invalid(InvalidReason::MalformedSignature)
        );
    }

    #[test]
    fn indefinite_length_cms_is_unsupported() {
        let file = b"%PDF<30800000>%%EOF";
        let checked = check(
            file,
            &SignatureValue {
                sub_filter: Some("adbe.pkcs7.detached".to_owned()),
                byte_range: Some([0, 4, 14, 5]),
                contents: Some(vec![0x30, 0x80, 0, 0]),
                ..SignatureValue::default()
            },
        );

        assert!(matches!(checked.status, SignatureStatus::Unsupported(_)));
    }
}

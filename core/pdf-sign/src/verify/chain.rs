//! Whether a signer is vouched for: a chain from the signer's certificate,
//! through certificates the CMS value carries, to one the caller trusts —
//! each link's issuer name matching and its signature verifying.

use der::asn1::{
    Any, BmpString, Ia5StringRef, PrintableStringRef, TeletexStringRef, Utf8StringRef,
};
use der::{Decode, Encode, Tag, Tagged};
use x509_cert::ext::pkix::{BasicConstraints, KeyUsage};
use x509_cert::name::Name;
use x509_cert::Certificate;

use super::crypto;
use super::time;
use super::Identity;

/// Longer chains than this are not followed.
const MAX_CHAIN_LENGTH: usize = 8;

const ID_COMMON_NAME: der::asn1::ObjectIdentifier =
    der::asn1::ObjectIdentifier::new_unwrap("2.5.4.3");
const ID_BASIC_CONSTRAINTS: der::asn1::ObjectIdentifier =
    der::asn1::ObjectIdentifier::new_unwrap("2.5.29.19");
const ID_KEY_USAGE: der::asn1::ObjectIdentifier =
    der::asn1::ObjectIdentifier::new_unwrap("2.5.29.15");

/// A certificate the caller trusts.
pub(super) struct Anchor {
    certificate: Certificate,
    der: Vec<u8>,
}

impl Anchor {
    /// The certificates in `trusted` that parse; the rest are ignored.
    pub(super) fn parse_all(trusted: &[Vec<u8>]) -> Vec<Anchor> {
        trusted
            .iter()
            .filter_map(|der| {
                let certificate = Certificate::from_der(der).ok()?;
                // Compare by canonical encoding, whatever padding came in.
                let der = certificate.to_der().ok()?;
                Some(Anchor { certificate, der })
            })
            .collect()
    }
}

/// The signer's identity, given the certificates the CMS value carries,
/// the trusted anchors and the time the document says it was signed.
pub(super) fn identity(
    signer: &Certificate,
    carried: &[Certificate],
    anchors: &[Anchor],
    signing_time: Option<i64>,
) -> Identity {
    let mut chain = vec![signer];
    let mut trusted = false;
    let mut current = signer;
    while chain.len() <= MAX_CHAIN_LENGTH {
        let current_der = current.to_der().unwrap_or_default();
        if anchors.iter().any(|anchor| anchor.der == current_der) {
            trusted = true;
            break;
        }
        if let Some(anchor) = anchors.iter().find(|anchor| {
            may_issue(&anchor.certificate, false) && issued(current, &anchor.certificate)
        }) {
            chain.push(&anchor.certificate);
            trusted = true;
            break;
        }
        if current.tbs_certificate.issuer == current.tbs_certificate.subject {
            break;
        }
        let next = carried.iter().find(|candidate| {
            !chain.contains(candidate) && may_issue(candidate, true) && issued(current, candidate)
        });
        match next {
            Some(next) => {
                chain.push(next);
                current = next;
            }
            None => break,
        }
    }
    let expired = signing_time.is_some_and(|signed_at| {
        chain
            .iter()
            .any(|certificate| !valid_at(certificate, signed_at))
    });
    match (expired, trusted) {
        (true, _) => Identity::ExpiredAtSigning,
        (false, true) => Identity::Trusted,
        (false, false) => Identity::NotTrusted,
    }
}

/// Whether `issuer` issued `subject`: the names match and `issuer`'s key
/// verifies `subject`'s signature.
fn issued(subject: &Certificate, issuer: &Certificate) -> bool {
    if subject.tbs_certificate.issuer != issuer.tbs_certificate.subject {
        return false;
    }
    let Ok(tbs) = subject.tbs_certificate.to_der() else {
        return false;
    };
    let Some(signature) = subject.signature.as_bytes() else {
        return false;
    };
    crypto::verify_certificate_signature(
        &issuer.tbs_certificate.subject_public_key_info,
        subject.signature_algorithm.oid,
        &tbs,
        signature,
    )
    .is_ok()
}

/// Whether `certificate` may sign other certificates. A carried
/// intermediate must say it is a CA; a trusted anchor only must not say it
/// is not one. A key usage that leaves out certificate signing rules either
/// out.
fn may_issue(certificate: &Certificate, must_be_ca: bool) -> bool {
    let extensions = certificate.tbs_certificate.extensions.iter().flatten();
    let mut ca = None;
    for extension in extensions {
        if extension.extn_id == ID_BASIC_CONSTRAINTS {
            ca = BasicConstraints::from_der(extension.extn_value.as_bytes())
                .map(|constraints| constraints.ca)
                .ok()
                .or(Some(false));
        } else if extension.extn_id == ID_KEY_USAGE {
            let signs_certificates = KeyUsage::from_der(extension.extn_value.as_bytes())
                .map(|usage| usage.key_cert_sign())
                .unwrap_or(false);
            if !signs_certificates {
                return false;
            }
        }
    }
    match ca {
        Some(ca) => ca,
        None => !must_be_ca,
    }
}

fn valid_at(certificate: &Certificate, at: i64) -> bool {
    let validity = &certificate.tbs_certificate.validity;
    time::x509_to_unix(validity.not_before) <= at && at <= time::x509_to_unix(validity.not_after)
}

/// The first common name (`CN`) in `name`.
pub(super) fn common_name(name: &Name) -> Option<String> {
    name.0
        .iter()
        .flat_map(|rdn| rdn.0.iter())
        .find(|attribute| attribute.oid == ID_COMMON_NAME)
        .and_then(|attribute| directory_string(&attribute.value))
}

fn directory_string(value: &Any) -> Option<String> {
    match value.tag() {
        Tag::Utf8String => Utf8StringRef::try_from(value).ok().map(|s| s.to_string()),
        Tag::PrintableString => PrintableStringRef::try_from(value)
            .ok()
            .map(|s| s.to_string()),
        Tag::Ia5String => Ia5StringRef::try_from(value).ok().map(|s| s.to_string()),
        Tag::TeletexString => TeletexStringRef::try_from(value)
            .ok()
            .map(|s| s.to_string()),
        Tag::BmpString => BmpString::from_der(&value.to_der().ok()?)
            .ok()
            .map(|s| s.to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn the_common_name_is_read_from_a_subject() {
        let name = Name::from_str("CN=Ana Signer,O=Vitela").expect("name");

        assert_eq!(common_name(&name).as_deref(), Some("Ana Signer"));
    }

    #[test]
    fn a_subject_without_a_common_name_has_none() {
        let name = Name::from_str("O=Vitela,C=ES").expect("name");

        assert_eq!(common_name(&name), None);
    }

    #[test]
    fn certificates_that_do_not_parse_are_not_anchors() {
        assert!(Anchor::parse_all(&[b"not a certificate".to_vec()]).is_empty());
    }
}

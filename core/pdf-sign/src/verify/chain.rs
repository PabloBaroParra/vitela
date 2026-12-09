//! Whether a signer is vouched for: a chain from the signer's certificate,
//! through certificates the CMS value carries, to one the caller trusts —
//! each link's issuer name matching and its signature verifying — that
//! keeps the path rules ([`ChainProblem`]) and was valid at the time the
//! signer claims (or now, when it claims none).

use der::asn1::{
    Any, BmpString, Ia5StringRef, PrintableStringRef, TeletexStringRef, Utf8StringRef,
};
use der::oid::ObjectIdentifier;
use der::{Decode, Encode, Tag, Tagged};
use x509_cert::ext::pkix::{BasicConstraints, ExtendedKeyUsage, KeyUsage, PolicyMappings};
use x509_cert::name::Name;
use x509_cert::Certificate;

use super::crypto;
use super::time;
use super::{ChainProblem, Identity};
use crate::oid::{
    ADOBE_AUTHENTIC_DOCUMENTS_TRUST, ANY_EXTENDED_KEY_USAGE, ANY_POLICY, ID_AT_COMMON_NAME,
    ID_CE_AUTHORITY_KEY_IDENTIFIER, ID_CE_BASIC_CONSTRAINTS, ID_CE_CERTIFICATE_POLICIES,
    ID_CE_EXT_KEY_USAGE, ID_CE_KEY_USAGE, ID_CE_POLICY_MAPPINGS, ID_CE_SUBJECT_ALT_NAME,
    ID_CE_SUBJECT_KEY_IDENTIFIER, ID_KP_DOCUMENT_SIGNING, ID_KP_EMAIL_PROTECTION,
    MICROSOFT_DOCUMENT_SIGNING,
};

/// Longer chains than this are not followed.
const MAX_CHAIN_LENGTH: usize = 8;

/// How far past "now" a claimed signing time may be and still be put down
/// to the two clocks disagreeing.
const CLOCK_SKEW_SECONDS: i64 = 86_400;

/// The extensions this reader understands, so a certificate below the
/// trust anchor may mark them critical:
///
/// - the ones it checks (`basicConstraints`, `keyUsage`, `extendedKeyUsage`);
/// - the key identifiers, which only help find an issuer and constrain
///   nothing;
/// - `subjectAltName`, which RFC 5280 §4.2.1.6 requires to be critical when
///   the subject is empty, and which only names the subject;
/// - `certificatePolicies` and `policyMappings`. The reader does no policy
///   processing, which is RFC 5280 §6.1 run with `initial-policy-set` =
///   `anyPolicy` and `initial-explicit-policy` unset; with no explicit
///   policy required, `certificatePolicies` cannot make the path fail.
///   `policyMappings` can, in one way only: §6.1.4(a) fails a path whose
///   CA certificates map a policy to or from `anyPolicy`. The reader
///   checks this on every certificate below the anchor, critical or not
///   ([`ChainProblem::PolicyMappingAnyPolicy`]); on the signer, which
///   §6.1.4 does not cover, that is stricter than the RFC.
///
/// Left out on purpose, so a non-anchor certificate marking one critical is
/// rejected, are the extensions that can make a path fail and that the
/// reader does not enforce: `nameConstraints`, which would otherwise let a
/// constrained sub-CA issue outside its scope, and `policyConstraints` and
/// `inhibitAnyPolicy`, whose `requireExplicitPolicy` and `inhibitAnyPolicy`
/// can demand a valid policy on the path.
///
/// The trust anchor's own extensions, its `nameConstraints` included, are
/// not processed at all, as RFC 5280 §6.1 allows.
const UNDERSTOOD_EXTENSIONS: [ObjectIdentifier; 8] = [
    ID_CE_BASIC_CONSTRAINTS,
    ID_CE_KEY_USAGE,
    ID_CE_EXT_KEY_USAGE,
    ID_CE_SUBJECT_KEY_IDENTIFIER,
    ID_CE_AUTHORITY_KEY_IDENTIFIER,
    ID_CE_SUBJECT_ALT_NAME,
    ID_CE_CERTIFICATE_POLICIES,
    ID_CE_POLICY_MAPPINGS,
];

/// The extended key usages that cover signing a document: any purpose,
/// S/MIME (which document signers commonly carry) and the document-signing
/// purposes of RFC 9336, Adobe and Microsoft.
const DOCUMENT_SIGNING_PURPOSES: [ObjectIdentifier; 5] = [
    ANY_EXTENDED_KEY_USAGE,
    ID_KP_EMAIL_PROTECTION,
    ID_KP_DOCUMENT_SIGNING,
    ADOBE_AUTHENTIC_DOCUMENTS_TRUST,
    MICROSOFT_DOCUMENT_SIGNING,
];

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
/// the trusted anchors, the time the signer claims it signed and now.
pub(super) fn identity(
    signer: &Certificate,
    carried: &[Certificate],
    anchors: &[Anchor],
    signing_time: Option<i64>,
    now: i64,
) -> Identity {
    // A signer with no chain to a trusted certificate is not trusted,
    // whatever its dates and extensions, so the reader can still trust it.
    let Some(chain) = trusted_chain(signer, carried, anchors) else {
        return Identity::NotTrusted;
    };
    if let Some(problem) = path_problem(&chain) {
        return Identity::Rejected(problem);
    }
    time_verdict(&chain, signing_time, now)
}

/// The chain from `signer` to a trusted anchor, signer first; `None` when
/// there is none.
fn trusted_chain<'a>(
    signer: &'a Certificate,
    carried: &'a [Certificate],
    anchors: &'a [Anchor],
) -> Option<Vec<&'a Certificate>> {
    let mut chain = vec![signer];
    let mut trusted = false;
    let mut current = signer;
    while chain.len() <= MAX_CHAIN_LENGTH {
        let current_der = current.to_der().unwrap_or_default();
        if anchors.iter().any(|anchor| anchor.der == current_der) {
            trusted = true;
            break;
        }
        // An anchor that is not a CA vouches only for itself (above).
        if let Some(anchor) = anchors
            .iter()
            .find(|anchor| may_issue(&anchor.certificate) && issued(current, &anchor.certificate))
        {
            chain.push(&anchor.certificate);
            trusted = true;
            break;
        }
        if self_issued(current) {
            break;
        }
        let next = carried.iter().find(|candidate| {
            !chain.contains(candidate) && may_issue(candidate) && issued(current, candidate)
        });
        match next {
            Some(next) => {
                chain.push(next);
                current = next;
            }
            None => break,
        }
    }
    trusted.then_some(chain)
}

/// The first path rule `chain` (signer first, anchor last) breaks.
///
/// The anchor's own extensions are not read for criticality: RFC 5280 §6.1
/// takes a trust anchor as given, and many real roots mark extensions this
/// reader does not know critical. When the signer is itself the anchor the
/// chain is that one certificate, so nothing is checked for it either.
fn path_problem(chain: &[&Certificate]) -> Option<ChainProblem> {
    let below_anchor = &chain[..chain.len().saturating_sub(1)];
    if below_anchor.iter().any(|certificate| {
        extensions(certificate).any(|extension| {
            extension.critical && !UNDERSTOOD_EXTENSIONS.contains(&extension.extn_id)
        })
    }) {
        return Some(ChainProblem::UnknownCriticalExtension);
    }
    if below_anchor
        .iter()
        .any(|certificate| maps_any_policy(certificate))
    {
        return Some(ChainProblem::PolicyMappingAnyPolicy);
    }
    if let Some(problem) = chain
        .first()
        .and_then(|signer| signer_usage_problem(signer))
    {
        return Some(problem);
    }
    // RFC 5280 §4.2.1.9: a CA's pathLenConstraint caps the non-self-issued
    // intermediate CAs that may follow it, down to the signer.
    for (index, certificate) in chain.iter().enumerate().skip(1) {
        let Some(limit) = path_length_limit(certificate) else {
            continue;
        };
        let below = chain[1..index]
            .iter()
            .filter(|intermediate| !self_issued(intermediate))
            .count();
        if below > usize::from(limit) {
            return Some(ChainProblem::PathLengthExceeded);
        }
    }
    None
}

/// Whether the signer's key may sign documents: a `keyUsage` must allow
/// `digitalSignature` or `nonRepudiation`, and an `extendedKeyUsage` must
/// name a purpose that covers documents. An extension that does not decode
/// allows nothing.
fn signer_usage_problem(signer: &Certificate) -> Option<ChainProblem> {
    for extension in extensions(signer) {
        let value = extension.extn_value.as_bytes();
        if extension.extn_id == ID_CE_KEY_USAGE {
            let signs = KeyUsage::from_der(value)
                .is_ok_and(|usage| usage.digital_signature() || usage.non_repudiation());
            if !signs {
                return Some(ChainProblem::SignerKeyUsage);
            }
        } else if extension.extn_id == ID_CE_EXT_KEY_USAGE {
            let signs_documents = ExtendedKeyUsage::from_der(value).is_ok_and(|usage| {
                usage
                    .0
                    .iter()
                    .any(|purpose| DOCUMENT_SIGNING_PURPOSES.contains(purpose))
            });
            if !signs_documents {
                return Some(ChainProblem::SignerExtendedKeyUsage);
            }
        }
    }
    None
}

/// Whether `certificate`'s `policyMappings` maps a policy to or from
/// `anyPolicy` (RFC 5280 §6.1.4(a) for CAs; the signer is held to the
/// same rule, stricter than the RFC). A `policyMappings` that does not
/// decode counts as doing so, so a malformed one is never accepted.
fn maps_any_policy(certificate: &Certificate) -> bool {
    extensions(certificate)
        .filter(|extension| extension.extn_id == ID_CE_POLICY_MAPPINGS)
        .any(
            |extension| match PolicyMappings::from_der(extension.extn_value.as_bytes()) {
                Ok(mappings) => mappings.0.iter().any(|mapping| {
                    mapping.issuer_domain_policy == ANY_POLICY
                        || mapping.subject_domain_policy == ANY_POLICY
                }),
                Err(_) => true,
            },
        )
}

/// A CA's `pathLenConstraint`, when it states one.
fn path_length_limit(certificate: &Certificate) -> Option<u8> {
    extensions(certificate)
        .find(|extension| extension.extn_id == ID_CE_BASIC_CONSTRAINTS)
        .and_then(|extension| BasicConstraints::from_der(extension.extn_value.as_bytes()).ok())
        .and_then(|constraints| constraints.path_len_constraint)
}

fn self_issued(certificate: &Certificate) -> bool {
    certificate.tbs_certificate.issuer == certificate.tbs_certificate.subject
}

fn extensions(certificate: &Certificate) -> impl Iterator<Item = &x509_cert::ext::Extension> {
    certificate.tbs_certificate.extensions.iter().flatten()
}

/// The verdict on a chain that keeps the path rules, by its dates. The
/// signing time is the signer's own claim: one later than now (past the
/// clock skew) means the signer's clock cannot be believed; with none, the
/// chain must be valid now.
fn time_verdict(chain: &[&Certificate], signing_time: Option<i64>, now: i64) -> Identity {
    if signing_time.is_some_and(|claimed| claimed > now.saturating_add(CLOCK_SKEW_SECONDS)) {
        return Identity::SigningTimeInFuture;
    }
    let at = signing_time.unwrap_or(now);
    if chain.iter().all(|certificate| valid_at(certificate, at)) {
        Identity::Trusted
    } else {
        Identity::ExpiredAtSigning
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

/// Whether `certificate` may sign other certificates: it must say it is a
/// CA, carried or trusted alike, and a key usage that leaves out
/// certificate signing rules it out.
fn may_issue(certificate: &Certificate) -> bool {
    let mut ca = None;
    for extension in extensions(certificate) {
        if extension.extn_id == ID_CE_BASIC_CONSTRAINTS {
            ca = BasicConstraints::from_der(extension.extn_value.as_bytes())
                .map(|constraints| constraints.ca)
                .ok()
                .or(Some(false));
        } else if extension.extn_id == ID_CE_KEY_USAGE {
            let signs_certificates = KeyUsage::from_der(extension.extn_value.as_bytes())
                .map(|usage| usage.key_cert_sign())
                .unwrap_or(false);
            if !signs_certificates {
                return false;
            }
        }
    }
    ca == Some(true)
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
        .find(|attribute| attribute.oid == ID_AT_COMMON_NAME)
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

    use std::time::Duration;

    use der::asn1::{BitString, OctetString, UtcTime};
    use x509_cert::certificate::{TbsCertificate, Version};
    use x509_cert::ext::pkix::{KeyUsages, PolicyMapping};
    use x509_cert::ext::Extension;
    use x509_cert::serial_number::SerialNumber;
    use x509_cert::spki::{AlgorithmIdentifierOwned, SubjectPublicKeyInfoOwned};
    use x509_cert::time::{Time, Validity};

    use crate::oid::{
        ADOBE_AUTHENTIC_DOCUMENTS_TRUST, ANY_EXTENDED_KEY_USAGE, ID_CE_EXT_KEY_USAGE,
        ID_KP_DOCUMENT_SIGNING, ID_KP_EMAIL_PROTECTION, MICROSOFT_DOCUMENT_SIGNING,
    };

    const DAY: i64 = 86_400;
    /// 2030-01-01T00:00:00Z.
    const Y2030: i64 = 1_893_456_000;
    const SERVER_AUTH: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.6.1.5.5.7.3.1");
    const UNKNOWN: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.3.4.5");

    fn extension(oid: ObjectIdentifier, critical: bool, value: &impl Encode) -> Extension {
        Extension {
            extn_id: oid,
            critical,
            extn_value: OctetString::new(value.to_der().expect("extension value")).expect("octets"),
        }
    }

    fn ca(path_len: Option<u8>) -> Extension {
        extension(
            ID_CE_BASIC_CONSTRAINTS,
            true,
            &BasicConstraints {
                ca: true,
                path_len_constraint: path_len,
            },
        )
    }

    fn key_usage(usage: KeyUsages) -> Extension {
        extension(ID_CE_KEY_USAGE, true, &KeyUsage(usage.into()))
    }

    fn extended_key_usage(purposes: &[ObjectIdentifier]) -> Extension {
        extension(
            ID_CE_EXT_KEY_USAGE,
            false,
            &ExtendedKeyUsage(purposes.to_vec()),
        )
    }

    fn time(seconds: i64) -> Time {
        Time::UtcTime(
            UtcTime::from_unix_duration(Duration::from_secs(seconds as u64)).expect("time"),
        )
    }

    /// A certificate named `subject`, issued by `issuer`, valid over
    /// `window`. Never signed: the rules tested here read only its fields.
    fn certificate(
        subject: &str,
        issuer: &str,
        window: (i64, i64),
        extensions: Vec<Extension>,
    ) -> Certificate {
        let algorithm = AlgorithmIdentifierOwned {
            oid: ObjectIdentifier::new_unwrap("1.2.840.10045.4.3.2"),
            parameters: None,
        };
        Certificate {
            tbs_certificate: TbsCertificate {
                version: Version::V3,
                serial_number: SerialNumber::new(&[1]).expect("serial"),
                signature: algorithm.clone(),
                issuer: Name::from_str(issuer).expect("issuer"),
                validity: Validity {
                    not_before: time(window.0),
                    not_after: time(window.1),
                },
                subject: Name::from_str(subject).expect("subject"),
                subject_public_key_info: SubjectPublicKeyInfoOwned {
                    algorithm: algorithm.clone(),
                    subject_public_key: BitString::from_bytes(&[4, 1, 2]).expect("bits"),
                },
                issuer_unique_id: None,
                subject_unique_id: None,
                extensions: (!extensions.is_empty()).then_some(extensions),
            },
            signature_algorithm: algorithm,
            signature: BitString::from_bytes(&[0]).expect("bits"),
        }
    }

    const WINDOW: (i64, i64) = (Y2030 - 365 * DAY, Y2030 + 365 * DAY);

    fn signer(extensions: Vec<Extension>) -> Certificate {
        certificate("CN=Signer", "CN=Root", WINDOW, extensions)
    }

    fn root(extensions: Vec<Extension>) -> Certificate {
        certificate("CN=Root", "CN=Root", WINDOW, extensions)
    }

    fn problem_of(chain: &[Certificate]) -> Option<ChainProblem> {
        path_problem(&chain.iter().collect::<Vec<_>>())
    }

    #[test]
    fn a_plain_chain_breaks_no_rule() {
        assert_eq!(problem_of(&[signer(vec![]), root(vec![ca(None)])]), None);
    }

    #[test]
    fn a_signer_whose_key_usage_allows_signing_breaks_no_rule() {
        for usage in [KeyUsages::DigitalSignature, KeyUsages::NonRepudiation] {
            let chain = [signer(vec![key_usage(usage)]), root(vec![ca(None)])];

            assert_eq!(problem_of(&chain), None, "{usage:?}");
        }
    }

    #[test]
    fn a_signer_whose_key_usage_leaves_out_signing_is_rejected() {
        let chain = [
            signer(vec![key_usage(KeyUsages::KeyEncipherment)]),
            root(vec![ca(None)]),
        ];

        assert_eq!(problem_of(&chain), Some(ChainProblem::SignerKeyUsage));
    }

    #[test]
    fn a_signer_whose_extended_key_usage_covers_documents_breaks_no_rule() {
        for purpose in [
            ANY_EXTENDED_KEY_USAGE,
            ID_KP_EMAIL_PROTECTION,
            ID_KP_DOCUMENT_SIGNING,
            ADOBE_AUTHENTIC_DOCUMENTS_TRUST,
            MICROSOFT_DOCUMENT_SIGNING,
        ] {
            let chain = [
                signer(vec![extended_key_usage(&[SERVER_AUTH, purpose])]),
                root(vec![ca(None)]),
            ];

            assert_eq!(problem_of(&chain), None, "{purpose}");
        }
    }

    #[test]
    fn a_signer_whose_extended_key_usage_is_only_for_servers_is_rejected() {
        let chain = [
            signer(vec![extended_key_usage(&[SERVER_AUTH])]),
            root(vec![ca(None)]),
        ];

        assert_eq!(
            problem_of(&chain),
            Some(ChainProblem::SignerExtendedKeyUsage)
        );
    }

    const CERTIFICATE_POLICIES: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.32");
    const NAME_CONSTRAINTS: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.30");
    const SUBJECT_ALT_NAME: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.17");
    const POLICY_CONSTRAINTS: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.36");
    const INHIBIT_ANY_POLICY: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.54");

    #[test]
    fn an_unknown_critical_extension_below_the_anchor_is_rejected() {
        let unknown = extension(UNKNOWN, true, &true);

        let on_signer = [signer(vec![unknown.clone()]), root(vec![ca(None)])];
        let on_intermediate = [
            issued_by_intermediate(),
            certificate(
                "CN=Intermediate",
                "CN=Root",
                WINDOW,
                vec![ca(None), unknown],
            ),
            root(vec![ca(None)]),
        ];

        assert_eq!(
            problem_of(&on_signer),
            Some(ChainProblem::UnknownCriticalExtension)
        );
        assert_eq!(
            problem_of(&on_intermediate),
            Some(ChainProblem::UnknownCriticalExtension)
        );
    }

    #[test]
    fn a_trusted_root_may_carry_a_critical_extension_the_reader_does_not_know() {
        let chain = [
            signer(vec![]),
            root(vec![ca(None), extension(UNKNOWN, true, &true)]),
        ];

        assert_eq!(problem_of(&chain), None);
    }

    #[test]
    fn a_trusted_signer_may_carry_a_critical_extension_the_reader_does_not_know() {
        let anchor = certificate(
            "CN=Signer",
            "CN=Signer",
            WINDOW,
            vec![extension(UNKNOWN, true, &true)],
        );

        assert_eq!(problem_of(&[anchor]), None);
    }

    #[test]
    fn an_intermediate_with_critical_certificate_policies_breaks_no_rule() {
        let chain = [
            issued_by_intermediate(),
            certificate(
                "CN=Intermediate",
                "CN=Root",
                WINDOW,
                vec![ca(None), extension(CERTIFICATE_POLICIES, true, &true)],
            ),
            root(vec![ca(None)]),
        ];

        assert_eq!(problem_of(&chain), None);
    }

    #[test]
    fn an_intermediate_with_critical_name_constraints_is_rejected() {
        let chain = [
            issued_by_intermediate(),
            certificate(
                "CN=Intermediate",
                "CN=Root",
                WINDOW,
                vec![ca(None), extension(NAME_CONSTRAINTS, true, &true)],
            ),
            root(vec![ca(None)]),
        ];

        assert_eq!(
            problem_of(&chain),
            Some(ChainProblem::UnknownCriticalExtension)
        );
    }

    #[test]
    fn an_intermediate_with_critical_policy_constraints_is_rejected() {
        let chain = [
            issued_by_intermediate(),
            certificate(
                "CN=Intermediate",
                "CN=Root",
                WINDOW,
                vec![ca(None), extension(POLICY_CONSTRAINTS, true, &true)],
            ),
            root(vec![ca(None)]),
        ];

        assert_eq!(
            problem_of(&chain),
            Some(ChainProblem::UnknownCriticalExtension)
        );
    }

    #[test]
    fn an_intermediate_with_critical_inhibit_any_policy_is_rejected() {
        let chain = [
            issued_by_intermediate(),
            certificate(
                "CN=Intermediate",
                "CN=Root",
                WINDOW,
                vec![ca(None), extension(INHIBIT_ANY_POLICY, true, &true)],
            ),
            root(vec![ca(None)]),
        ];

        assert_eq!(
            problem_of(&chain),
            Some(ChainProblem::UnknownCriticalExtension)
        );
    }

    #[test]
    fn a_trusted_root_with_critical_policy_constraints_breaks_no_rule() {
        let chain = [
            signer(vec![]),
            root(vec![ca(None), extension(POLICY_CONSTRAINTS, true, &true)]),
        ];

        assert_eq!(problem_of(&chain), None);
    }

    #[test]
    fn a_signer_with_critical_policy_constraints_is_rejected() {
        let chain = [
            signer(vec![extension(POLICY_CONSTRAINTS, true, &true)]),
            root(vec![ca(None)]),
        ];

        assert_eq!(
            problem_of(&chain),
            Some(ChainProblem::UnknownCriticalExtension)
        );
    }

    #[test]
    fn a_signer_with_critical_inhibit_any_policy_is_rejected() {
        let chain = [
            signer(vec![extension(INHIBIT_ANY_POLICY, true, &true)]),
            root(vec![ca(None)]),
        ];

        assert_eq!(
            problem_of(&chain),
            Some(ChainProblem::UnknownCriticalExtension)
        );
    }

    const POLICY_A: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.3.4.10");
    const POLICY_B: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.3.4.11");

    fn policy_mappings(pairs: &[(ObjectIdentifier, ObjectIdentifier)]) -> Extension {
        extension(
            ID_CE_POLICY_MAPPINGS,
            true,
            &PolicyMappings(
                pairs
                    .iter()
                    .map(|&(issuer, subject)| PolicyMapping {
                        issuer_domain_policy: issuer,
                        subject_domain_policy: subject,
                    })
                    .collect(),
            ),
        )
    }

    fn mapping_intermediate(mappings: Extension) -> [Certificate; 3] {
        [
            issued_by_intermediate(),
            certificate(
                "CN=Intermediate",
                "CN=Root",
                WINDOW,
                vec![ca(None), mappings],
            ),
            root(vec![ca(None)]),
        ]
    }

    #[test]
    fn an_intermediate_mapping_from_any_policy_is_rejected() {
        let chain = mapping_intermediate(policy_mappings(&[
            (POLICY_A, POLICY_B),
            (ANY_POLICY, POLICY_A),
        ]));

        assert_eq!(
            problem_of(&chain),
            Some(ChainProblem::PolicyMappingAnyPolicy)
        );
    }

    #[test]
    fn an_intermediate_mapping_to_any_policy_is_rejected() {
        let chain = mapping_intermediate(policy_mappings(&[(POLICY_A, ANY_POLICY)]));

        assert_eq!(
            problem_of(&chain),
            Some(ChainProblem::PolicyMappingAnyPolicy)
        );
    }

    #[test]
    fn an_intermediate_any_policy_mapping_is_rejected_when_not_critical() {
        let mut mappings = policy_mappings(&[(ANY_POLICY, POLICY_A)]);
        mappings.critical = false;

        assert_eq!(
            problem_of(&mapping_intermediate(mappings)),
            Some(ChainProblem::PolicyMappingAnyPolicy)
        );
    }

    #[test]
    fn an_intermediate_policy_mapping_that_does_not_decode_is_rejected() {
        let malformed = extension(ID_CE_POLICY_MAPPINGS, false, &true);

        assert_eq!(
            problem_of(&mapping_intermediate(malformed)),
            Some(ChainProblem::PolicyMappingAnyPolicy)
        );
    }

    #[test]
    fn an_intermediate_mapping_between_concrete_policies_breaks_no_rule() {
        let chain = mapping_intermediate(policy_mappings(&[(POLICY_A, POLICY_B)]));

        assert_eq!(problem_of(&chain), None);
    }

    #[test]
    fn a_trusted_root_mapping_any_policy_breaks_no_rule() {
        let chain = [
            signer(vec![]),
            root(vec![ca(None), policy_mappings(&[(ANY_POLICY, POLICY_A)])]),
        ];

        assert_eq!(problem_of(&chain), None);
    }

    #[test]
    fn a_signer_with_an_empty_subject_and_a_critical_subject_alt_name_breaks_no_rule() {
        let mut nameless = signer(vec![extension(SUBJECT_ALT_NAME, true, &true)]);
        nameless.tbs_certificate.subject = Name::default();

        assert_eq!(problem_of(&[nameless, root(vec![ca(None)])]), None);
    }

    #[test]
    fn an_unknown_extension_that_is_not_critical_is_ignored() {
        let chain = [
            signer(vec![extension(UNKNOWN, false, &true)]),
            root(vec![ca(None)]),
        ];

        assert_eq!(problem_of(&chain), None);
    }

    #[test]
    fn every_understood_extension_may_be_critical() {
        for oid in UNDERSTOOD_EXTENSIONS {
            let mut understood = extension(oid, true, &true);
            if oid == ID_CE_KEY_USAGE {
                understood = key_usage(KeyUsages::DigitalSignature);
            } else if oid == ID_CE_EXT_KEY_USAGE {
                understood = extended_key_usage(&[ANY_EXTENDED_KEY_USAGE]);
                understood.critical = true;
            } else if oid == ID_CE_POLICY_MAPPINGS {
                understood = policy_mappings(&[(POLICY_A, POLICY_B)]);
            }
            let chain = [signer(vec![understood]), root(vec![ca(None)])];

            assert_eq!(problem_of(&chain), None, "{oid}");
        }
    }

    fn intermediate(path_len: Option<u8>) -> Certificate {
        certificate("CN=Intermediate", "CN=Root", WINDOW, vec![ca(path_len)])
    }

    fn issued_by_intermediate() -> Certificate {
        certificate("CN=Signer", "CN=Intermediate", WINDOW, vec![])
    }

    #[test]
    fn a_root_whose_path_length_forbids_intermediates_rejects_one() {
        let chain = [
            issued_by_intermediate(),
            intermediate(None),
            root(vec![ca(Some(0))]),
        ];

        assert_eq!(problem_of(&chain), Some(ChainProblem::PathLengthExceeded));
    }

    #[test]
    fn a_path_length_that_allows_the_intermediates_is_kept() {
        let chain = [
            issued_by_intermediate(),
            intermediate(Some(0)),
            root(vec![ca(Some(1))]),
        ];

        assert_eq!(problem_of(&chain), None);
    }

    #[test]
    fn a_ca_with_path_length_zero_may_still_issue_signers() {
        assert_eq!(problem_of(&[signer(vec![]), root(vec![ca(Some(0))])]), None);
    }

    #[test]
    fn a_self_issued_intermediate_does_not_count_toward_the_path_length() {
        // A key rollover: the root's new key, certified by its old one.
        let rollover = certificate("CN=Root", "CN=Root", WINDOW, vec![ca(None)]);
        let chain = [signer(vec![]), rollover, root(vec![ca(Some(0))])];

        assert_eq!(problem_of(&chain), None);
    }

    fn verdict(window: (i64, i64), signing_time: Option<i64>, now: i64) -> Identity {
        let signer = certificate("CN=Signer", "CN=Signer", window, vec![]);
        time_verdict(&[&signer], signing_time, now)
    }

    #[test]
    fn a_claimed_signing_time_within_the_window_and_not_ahead_of_now_is_trusted() {
        assert_eq!(verdict(WINDOW, Some(Y2030), Y2030 + DAY), Identity::Trusted);
    }

    #[test]
    fn a_claimed_signing_time_more_than_a_day_ahead_of_now_is_reported() {
        assert_eq!(
            verdict(WINDOW, Some(Y2030 + DAY + 1), Y2030),
            Identity::SigningTimeInFuture
        );
    }

    #[test]
    fn a_claimed_signing_time_up_to_a_day_ahead_is_clock_skew() {
        assert_eq!(verdict(WINDOW, Some(Y2030 + DAY), Y2030), Identity::Trusted);
    }

    #[test]
    fn a_certificate_valid_when_signed_stays_trusted_after_it_expires() {
        let now = WINDOW.1 + 365 * DAY;

        assert_eq!(verdict(WINDOW, Some(Y2030), now), Identity::Trusted);
    }

    #[test]
    fn a_certificate_expired_at_the_claimed_signing_time_is_reported() {
        assert_eq!(
            verdict(WINDOW, Some(WINDOW.1 + 1), WINDOW.1 + 2 * DAY),
            Identity::ExpiredAtSigning
        );
    }

    #[test]
    fn with_no_claimed_signing_time_the_certificate_is_checked_now() {
        assert_eq!(verdict(WINDOW, None, Y2030), Identity::Trusted);
        assert_eq!(
            verdict(WINDOW, None, WINDOW.1 + 1),
            Identity::ExpiredAtSigning
        );
        assert_eq!(
            verdict(WINDOW, None, WINDOW.0 - 1),
            Identity::ExpiredAtSigning
        );
    }
}

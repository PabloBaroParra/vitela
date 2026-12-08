//! T-279: reading and verifying the signatures a PDF carries, against PDFs
//! signed end to end through the production `.pfx` path (`pdf-sign` +
//! `pdf-sign-pfx`), with certificates generated — and, for the CA cases,
//! really signed — by the test itself.

use std::sync::OnceLock;

use der::{
    asn1::{Any, BitString, OctetString, UtcTime},
    DateTime, Decode, Encode,
};
use p12_keystore::{Certificate, KeyStore, KeyStoreEntry, PrivateKey, PrivateKeyChain};
use p256::ecdsa::signature::Signer as _;
use p256::ecdsa::{Signature as P256Signature, SigningKey as P256SigningKey};
use p256::elliptic_curve::Generate as _;
use p256::pkcs8::{EncodePrivateKey as _, EncodePublicKey as _};
use pdf_document::{Orientation, PageSize};
use pdf_sign::{
    describe_certificate, read_signatures, sign_document_with, verify_signatures,
    CertificateSourcePort, ChainProblem, Identity, InvalidReason, SignatureOptions,
    SignatureStatus, SigningTimeSource,
};
use pdf_sign_pfx::PfxCertificateSource;
use rsa::rand_core::OsRng;
use rsa::{
    pkcs1v15::SigningKey as RsaSigningKey,
    pkcs8::{EncodePrivateKey, EncodePublicKey},
    RsaPrivateKey,
};
use sha2::Sha256;
use signature::{SignatureEncoding, Signer};
use x509_cert::{
    certificate::{TbsCertificate, Version},
    ext::{
        pkix::{BasicConstraints, KeyUsage, KeyUsages},
        Extension,
    },
    name::Name,
    serial_number::SerialNumber,
    spki::{AlgorithmIdentifierOwned, ObjectIdentifier, SubjectPublicKeyInfoOwned},
    time::{Time, Validity},
    Certificate as X509Certificate,
};

const PASSWORD: &str = "password";

/// Now, as the shells pass it: seconds since the Unix epoch.
fn now() -> i64 {
    let since_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("a clock after 1970");
    i64::try_from(since_epoch.as_secs()).expect("seconds fit")
}

enum TestKey {
    Rsa(Box<RsaPrivateKey>),
    P256(P256SigningKey),
}

impl TestKey {
    fn rsa() -> &'static TestKey {
        static KEY: OnceLock<TestKey> = OnceLock::new();
        KEY.get_or_init(|| {
            TestKey::Rsa(Box::new(
                RsaPrivateKey::new(&mut OsRng, 2048).expect("test RSA key should generate"),
            ))
        })
    }

    fn other_rsa() -> &'static TestKey {
        static KEY: OnceLock<TestKey> = OnceLock::new();
        KEY.get_or_init(|| {
            TestKey::Rsa(Box::new(
                RsaPrivateKey::new(&mut OsRng, 2048).expect("test RSA key should generate"),
            ))
        })
    }

    fn p256() -> TestKey {
        TestKey::P256(P256SigningKey::generate())
    }

    fn pkcs8_der(&self) -> Vec<u8> {
        match self {
            TestKey::Rsa(key) => key.to_pkcs8_der().expect("PKCS#8").as_bytes().to_vec(),
            TestKey::P256(key) => key.to_pkcs8_der().expect("PKCS#8").as_bytes().to_vec(),
        }
    }

    fn spki_der(&self) -> Vec<u8> {
        match self {
            TestKey::Rsa(key) => key
                .to_public_key()
                .to_public_key_der()
                .expect("SPKI")
                .as_bytes()
                .to_vec(),
            TestKey::P256(key) => key
                .verifying_key()
                .to_public_key_der()
                .expect("SPKI")
                .as_bytes()
                .to_vec(),
        }
    }

    fn certificate_algorithm(&self) -> AlgorithmIdentifierOwned {
        match self {
            TestKey::Rsa(_) => AlgorithmIdentifierOwned {
                oid: ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.11"),
                parameters: Some(Any::null()),
            },
            TestKey::P256(_) => AlgorithmIdentifierOwned {
                oid: ObjectIdentifier::new_unwrap("1.2.840.10045.4.3.2"),
                parameters: None,
            },
        }
    }

    fn sign(&self, message: &[u8]) -> Vec<u8> {
        match self {
            TestKey::Rsa(key) => RsaSigningKey::<Sha256>::new((**key).clone())
                .sign(message)
                .to_vec(),
            TestKey::P256(key) => {
                let signature: P256Signature = key.sign(message);
                signature.to_der().as_bytes().to_vec()
            }
        }
    }
}

struct CertificateSpec<'a> {
    subject: &'a str,
    issuer: &'a str,
    serial: u8,
    years: (u16, u16),
    ca: bool,
}

fn extension(oid: &str, value: &impl Encode) -> Extension {
    Extension {
        extn_id: ObjectIdentifier::new_unwrap(oid),
        critical: true,
        extn_value: OctetString::new(value.to_der().expect("extension value should encode"))
            .expect("extension value should wrap"),
    }
}

fn ca_constraints(path_len_constraint: Option<u8>) -> Extension {
    extension(
        "2.5.29.19",
        &BasicConstraints {
            ca: true,
            path_len_constraint,
        },
    )
}

/// A certificate for `subject_key`, really signed by `issuer_key`.
fn certificate(subject_key: &TestKey, issuer_key: &TestKey, spec: &CertificateSpec<'_>) -> Vec<u8> {
    let extensions = if spec.ca {
        vec![ca_constraints(None)]
    } else {
        Vec::new()
    };
    certificate_with(subject_key, issuer_key, spec, extensions)
}

/// [`certificate`] with exactly `extensions` (`spec.ca` is not read).
fn certificate_with(
    subject_key: &TestKey,
    issuer_key: &TestKey,
    spec: &CertificateSpec<'_>,
    extensions: Vec<Extension>,
) -> Vec<u8> {
    let algorithm = issuer_key.certificate_algorithm();
    let extensions = (!extensions.is_empty()).then_some(extensions);
    let tbs_certificate = TbsCertificate {
        version: Version::V3,
        serial_number: SerialNumber::new(&[spec.serial]).expect("serial"),
        signature: algorithm.clone(),
        issuer: spec.issuer.parse::<Name>().expect("issuer name"),
        validity: Validity {
            not_before: Time::UtcTime(test_time(spec.years.0)),
            not_after: Time::UtcTime(test_time(spec.years.1)),
        },
        subject: spec.subject.parse::<Name>().expect("subject name"),
        subject_public_key_info: SubjectPublicKeyInfoOwned::from_der(&subject_key.spki_der())
            .expect("SPKI should decode"),
        issuer_unique_id: None,
        subject_unique_id: None,
        extensions,
    };
    let signature = issuer_key.sign(&tbs_certificate.to_der().expect("TBS should encode"));
    X509Certificate {
        tbs_certificate,
        signature_algorithm: algorithm,
        signature: BitString::from_bytes(&signature).expect("signature bits"),
    }
    .to_der()
    .expect("certificate should encode")
}

fn self_signed(key: &TestKey, name: &str, years: (u16, u16)) -> Vec<u8> {
    certificate(
        key,
        key,
        &CertificateSpec {
            subject: name,
            issuer: name,
            serial: 1,
            years,
            ca: false,
        },
    )
}

fn test_time(year: u16) -> UtcTime {
    DateTime::new(year, 1, 1, 0, 0, 0)
        .and_then(UtcTime::from_date_time)
        .expect("test time should be valid")
}

fn pfx(key: &TestKey, chain: Vec<Vec<u8>>) -> PfxCertificateSource {
    let certificates = chain
        .into_iter()
        .map(|der| Certificate::from_der(&der).expect("test certificate should import"))
        .collect::<Vec<_>>();
    let mut store = KeyStore::new();
    store.add_entry(
        "signer",
        KeyStoreEntry::PrivateKeyChain(PrivateKeyChain::new(
            "test-key-id",
            PrivateKey::from_der(&key.pkcs8_der()).expect("PKCS#8 should import"),
            certificates,
        )),
    );
    let bytes = store
        .writer(PASSWORD)
        .write()
        .expect("PKCS#12 should write");
    PfxCertificateSource::from_pkcs12(&bytes, PASSWORD).expect("PKCS#12 should import")
}

fn blank_pdf() -> Vec<u8> {
    let empty = pdf_manip::create_blank_document(PageSize::A4, Orientation::Portrait);
    let mut document = pdf_manip::insert_blank_page(&empty, 0, PageSize::A4, Orientation::Portrait)
        .expect("one page")
        .into_lopdf();
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("blank PDF should save");
    bytes
}

fn sign(bytes: Vec<u8>, source: &PfxCertificateSource) -> Vec<u8> {
    let identity = source.list_identities().pop().expect("one identity");
    sign_document_with(
        bytes,
        None,
        1,
        "Signature1",
        &SignatureOptions {
            reason: Some("Approval".to_owned()),
            location: Some("Madrid".to_owned()),
            ..SignatureOptions::default()
        },
        source,
        &identity.id,
    )
    .expect("the document should sign")
}

fn signed_self_signed(key: &TestKey, name: &str) -> (Vec<u8>, Vec<u8>) {
    let certificate = self_signed(key, name, (2025, 2045));
    let source = pfx(key, vec![certificate.clone()]);
    (sign(blank_pdf(), &source), certificate)
}

#[test]
fn an_unsigned_pdf_has_no_signatures() {
    assert!(read_signatures(&blank_pdf()).expect("readable").is_empty());
}

#[test]
fn a_document_that_is_not_a_pdf_is_an_error_not_a_panic() {
    assert!(read_signatures(b"not a pdf").is_err());
}

#[test]
fn an_rsa_signature_over_the_whole_file_is_valid_and_described() {
    let (signed, certificate) = signed_self_signed(TestKey::rsa(), "CN=Ana Signer,O=Vitela");

    let reports = read_signatures(&signed).expect("readable");

    assert_eq!(reports.len(), 1);
    let report = &reports[0];
    assert_eq!(report.status, SignatureStatus::Valid);
    assert_eq!(report.field_name, "Signature1");
    assert_eq!(report.page_index, Some(0));
    assert_eq!(report.reason.as_deref(), Some("Approval"));
    assert_eq!(report.location.as_deref(), Some("Madrid"));
    assert_eq!(report.sub_filter.as_deref(), Some("adbe.pkcs7.detached"));
    assert!(report.byte_range.is_some());
    assert!(report.signing_time.is_some());
    assert_eq!(report.signing_time_source, Some(SigningTimeSource::Signer));
    assert!(report.pdf_signing_time.is_some());
    let signer = report.signer.as_ref().expect("signer certificate");
    assert_eq!(signer.common_name.as_deref(), Some("Ana Signer"));
    assert_eq!(report.signer_name(), Some("Ana Signer"));
    assert_eq!(signer.der, certificate);
    assert!(signer.not_before < signer.not_after);
    // No anchors: the integrity holds, the identity is not vouched for.
    assert_eq!(report.identity, Identity::NotTrusted);
}

#[test]
fn a_p256_signature_over_the_whole_file_is_valid() {
    let key = TestKey::p256();
    let (signed, _) = signed_self_signed(&key, "CN=Elliptic Signer");

    let reports = read_signatures(&signed).expect("readable");

    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].status, SignatureStatus::Valid);
}

#[test]
fn a_byte_changed_inside_a_signed_range_makes_the_signature_invalid() {
    let (mut signed, _) = signed_self_signed(TestKey::rsa(), "CN=Ana Signer");
    // "%PDF-1.x": the version digit is covered by the first range and
    // changing it keeps the file loadable.
    assert_eq!(&signed[..5], b"%PDF-");
    signed[7] = if signed[7] == b'4' { b'5' } else { b'4' };

    let reports = read_signatures(&signed).expect("readable");

    assert_eq!(
        reports[0].status,
        SignatureStatus::Invalid(InvalidReason::DigestMismatch)
    );
}

#[test]
fn an_incremental_update_after_signing_is_reported_as_modified_after() {
    let (signed, _) = signed_self_signed(TestKey::rsa(), "CN=Ana Signer");
    let (document, _) =
        pdf_manip::open_document_from_bytes(&signed, None).expect("signed PDF should open");
    let updated = pdf_save::append_incremental_update(signed.clone(), document, |writer| {
        use pdf_save::ObjectSink as _;
        writer.add_object(lopdf::Object::string_literal("later revision"));
        Ok(())
    })
    .expect("an incremental update should append");
    assert!(updated.len() > signed.len());

    let reports = read_signatures(&updated).expect("readable");

    assert_eq!(reports[0].status, SignatureStatus::ValidButModifiedAfter);
}

#[test]
fn a_self_signed_signer_listed_as_an_anchor_is_trusted() {
    let (signed, certificate) = signed_self_signed(TestKey::rsa(), "CN=Ana Signer");

    let reports = verify_signatures(&signed, &[certificate], now()).expect("readable");

    assert_eq!(reports[0].identity, Identity::Trusted);
}

#[test]
fn an_unrelated_anchor_does_not_make_the_signer_trusted() {
    let (signed, _) = signed_self_signed(TestKey::rsa(), "CN=Ana Signer");
    let unrelated = self_signed(TestKey::other_rsa(), "CN=Someone Else", (2025, 2045));

    let reports = verify_signatures(&signed, &[unrelated], now()).expect("readable");

    assert_eq!(reports[0].identity, Identity::NotTrusted);
}

#[test]
fn an_anchor_with_the_signer_name_but_another_key_is_not_trusted() {
    let (signed, _) = signed_self_signed(TestKey::rsa(), "CN=Ana Signer");
    let impostor = self_signed(TestKey::other_rsa(), "CN=Ana Signer", (2025, 2045));

    let reports = verify_signatures(&signed, &[impostor], now()).expect("readable");

    assert_eq!(reports[0].identity, Identity::NotTrusted);
}

fn ca_signed(ca_key: &TestKey, leaf_key: &TestKey) -> (Vec<u8>, Vec<u8>) {
    let ca = certificate(
        ca_key,
        ca_key,
        &CertificateSpec {
            subject: "CN=Test Root CA",
            issuer: "CN=Test Root CA",
            serial: 1,
            years: (2024, 2049),
            ca: true,
        },
    );
    let leaf = certificate(
        leaf_key,
        ca_key,
        &CertificateSpec {
            subject: "CN=Issued Signer",
            issuer: "CN=Test Root CA",
            serial: 2,
            years: (2025, 2045),
            ca: false,
        },
    );
    let source = pfx(leaf_key, vec![leaf, ca.clone()]);
    (sign(blank_pdf(), &source), ca)
}

#[test]
fn a_signer_issued_by_an_rsa_ca_listed_as_an_anchor_is_trusted() {
    let leaf_key = TestKey::p256();
    let (signed, ca) = ca_signed(TestKey::rsa(), &leaf_key);

    let reports = verify_signatures(&signed, &[ca], now()).expect("readable");

    assert_eq!(reports[0].status, SignatureStatus::Valid);
    assert_eq!(reports[0].identity, Identity::Trusted);
    assert_eq!(reports[0].signer_name(), Some("Issued Signer"));
}

#[test]
fn a_signer_issued_by_a_p256_ca_listed_as_an_anchor_is_trusted() {
    let ca_key = TestKey::p256();
    let (signed, ca) = ca_signed(&ca_key, TestKey::rsa());

    let reports = verify_signatures(&signed, &[ca], now()).expect("readable");

    assert_eq!(reports[0].identity, Identity::Trusted);
}

#[test]
fn a_ca_issued_signer_without_anchors_is_not_trusted() {
    let leaf_key = TestKey::p256();
    let (signed, _) = ca_signed(TestKey::rsa(), &leaf_key);

    let reports = verify_signatures(&signed, &[], now()).expect("readable");

    assert_eq!(reports[0].identity, Identity::NotTrusted);
}

#[test]
fn a_certificate_expired_when_the_document_was_signed_is_reported() {
    let key = TestKey::rsa();
    let certificate = self_signed(key, "CN=Old Signer", (2000, 2001));
    let source = pfx(key, vec![certificate.clone()]);
    let signed = sign(blank_pdf(), &source);

    let reports = verify_signatures(&signed, &[certificate], now()).expect("readable");

    assert_eq!(reports[0].status, SignatureStatus::Valid);
    assert_eq!(reports[0].identity, Identity::ExpiredAtSigning);
}

#[test]
fn an_expired_signer_nobody_trusts_is_not_trusted_rather_than_expired() {
    // Expiry only matters for a chain that reaches a trusted certificate:
    // an untrusted signer is "not trusted", so the reader can still trust it.
    let key = TestKey::rsa();
    let certificate = self_signed(key, "CN=Old Signer", (2000, 2001));
    let signed = sign(blank_pdf(), &pfx(key, vec![certificate]));

    let reports = verify_signatures(&signed, &[], now()).expect("readable");

    assert_eq!(reports[0].status, SignatureStatus::Valid);
    assert_eq!(reports[0].identity, Identity::NotTrusted);
}

/// A root CA, an intermediate CA it issued, and a leaf the intermediate
/// issued, signing with `leaf_key`; the CMS value carries the leaf, then
/// the intermediate when `carry_intermediate`, then the root. Returns the
/// signed PDF and the root.
fn intermediate_signed(leaf_key: &TestKey, carry_intermediate: bool) -> (Vec<u8>, Vec<u8>) {
    let root_key = TestKey::rsa();
    let intermediate_key = TestKey::p256();
    let root = certificate(
        root_key,
        root_key,
        &CertificateSpec {
            subject: "CN=Test Root CA",
            issuer: "CN=Test Root CA",
            serial: 1,
            years: (2024, 2049),
            ca: true,
        },
    );
    let intermediate = certificate(
        &intermediate_key,
        root_key,
        &CertificateSpec {
            subject: "CN=Test Intermediate CA",
            issuer: "CN=Test Root CA",
            serial: 2,
            years: (2024, 2049),
            ca: true,
        },
    );
    let leaf = certificate(
        leaf_key,
        &intermediate_key,
        &CertificateSpec {
            subject: "CN=Chained Signer",
            issuer: "CN=Test Intermediate CA",
            serial: 3,
            years: (2025, 2045),
            ca: false,
        },
    );
    let chain = if carry_intermediate {
        vec![leaf, intermediate, root.clone()]
    } else {
        vec![leaf, root.clone()]
    };
    (sign(blank_pdf(), &pfx(leaf_key, chain)), root)
}

#[test]
fn a_signer_chained_through_a_carried_intermediate_to_a_trusted_root_is_trusted() {
    let (signed, root) = intermediate_signed(TestKey::other_rsa(), true);

    let reports = verify_signatures(&signed, &[root], now()).expect("readable");

    assert_eq!(reports[0].status, SignatureStatus::Valid);
    assert_eq!(reports[0].signer_name(), Some("Chained Signer"));
    assert_eq!(reports[0].identity, Identity::Trusted);
}

#[test]
fn a_signer_whose_intermediate_is_not_carried_is_not_trusted() {
    let (signed, root) = intermediate_signed(TestKey::other_rsa(), false);

    let reports = verify_signatures(&signed, &[root], now()).expect("readable");

    assert_eq!(reports[0].status, SignatureStatus::Valid);
    assert_eq!(reports[0].identity, Identity::NotTrusted);
}

#[test]
fn garbage_contents_are_invalid_without_a_panic() {
    let (signed, _) = signed_self_signed(TestKey::rsa(), "CN=Ana Signer");
    let start = find(&signed, b"/Contents<").expect("the signature contents") + b"/Contents<".len();
    let end = start
        + signed[start..]
            .iter()
            .position(|&b| b == b'>')
            .expect("end");
    let mut garbage = signed.clone();
    for (index, byte) in garbage[start..end].iter_mut().enumerate() {
        *byte = b"DEADBEEF"[index % 8];
    }

    let reports = verify_signatures(&garbage, &[], now()).expect("readable");

    assert_eq!(
        reports[0].status,
        SignatureStatus::Invalid(InvalidReason::MalformedSignature)
    );
    assert_eq!(reports[0].identity, Identity::Unknown);
    assert!(reports[0].signer.is_none());
}

#[test]
fn a_forged_signature_value_is_a_signature_mismatch() {
    let (signed, _) = signed_self_signed(TestKey::rsa(), "CN=Ana Signer");
    let start = find(&signed, b"/Contents<").expect("the signature contents") + b"/Contents<".len();
    let end = start
        + signed[start..]
            .iter()
            .position(|&b| b == b'>')
            .expect("end");
    let hex = std::str::from_utf8(&signed[start..end]).expect("hex");
    let mut cms: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).expect("hex digit"))
        .collect();
    // SEQUENCE with a two-byte length; the signer's signature value is the
    // last thing in it, so flip its final byte.
    assert_eq!(&cms[..2], &[0x30, 0x82]);
    let der_end = 4 + (usize::from(cms[2]) << 8 | usize::from(cms[3]));
    cms[der_end - 1] ^= 0x01;
    let mut forged = signed.clone();
    let rewritten: String = cms.iter().map(|byte| format!("{byte:02X}")).collect();
    forged[start..end].copy_from_slice(rewritten.as_bytes());

    let reports = read_signatures(&forged).expect("readable");

    assert_eq!(
        reports[0].status,
        SignatureStatus::Invalid(InvalidReason::SignatureMismatch)
    );
    assert_eq!(reports[0].identity, Identity::Unknown);
}

#[test]
fn a_certificate_is_described_for_a_trust_list() {
    let certificate = self_signed(TestKey::rsa(), "CN=Ana Signer,O=Vitela", (2025, 2045));

    let described = describe_certificate(&certificate).expect("a certificate");

    assert_eq!(described.common_name.as_deref(), Some("Ana Signer"));
    assert_eq!(described.not_after, 2_366_841_600); // 2045-01-01T00:00:00Z
    assert_eq!(described.der, certificate);
    assert!(describe_certificate(b"not a certificate").is_none());
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[test]
fn a_second_signer_info_is_refused_whatever_digest_it_claims() {
    // Guards the forgery where `der`'s sorted order and file order pick different signers.
    use cms::{content_info::*, signed_data::*};
    use der::asn1::SetOfVec;

    let (signed, certificate) = signed_self_signed(TestKey::rsa(), "CN=Ana Signer");
    let start = find(&signed, b"/Contents<").expect("contents") + b"/Contents<".len();
    let end = start + find(&signed[start..], b">").expect("end");
    let raw: Vec<u8> = (start..end)
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(std::str::from_utf8(&signed[i..i + 2]).expect("hex"), 16)
                .expect("hex")
        })
        .collect();
    let content_info =
        ContentInfo::from_der(&raw[..4 + (usize::from(raw[2]) << 8 | usize::from(raw[3]))])
            .expect("CMS");
    let mut signed_data: SignedData = content_info.content.decode_as().expect("SignedData");
    let genuine = signed_data.signer_infos.0.as_slice()[0].clone();
    let mut second = genuine.clone();
    second.version = CmsVersion::V3;
    signed_data.signer_infos = SignerInfos(SetOfVec::try_from(vec![genuine, second]).expect("set"));
    let content = Any::encode_from(&signed_data).expect("any");
    let cms = ContentInfo {
        content_type: content_info.content_type,
        content,
    }
    .to_der()
    .expect("CMS");
    let hex: String = cms.iter().map(|byte| format!("{byte:02X}")).collect();
    let mut forged = signed.clone();
    forged[start..start + hex.len()].copy_from_slice(hex.as_bytes());

    let reports = verify_signatures(&forged, &[certificate], now()).expect("readable");

    assert!(matches!(reports[0].status, SignatureStatus::Unsupported(_)));
    assert_eq!(reports[0].identity, Identity::Unknown);
}

#[test]
fn a_trusted_signer_that_is_not_a_ca_does_not_vouch_for_certificates_its_key_mints() {
    let friend = TestKey::other_rsa();
    let friend_certificate = self_signed(friend, "CN=Friendly Signer", (2025, 2045));
    let impostor = TestKey::p256();
    let minted = certificate(
        &impostor,
        friend,
        &CertificateSpec {
            subject: "CN=Your Bank",
            issuer: "CN=Friendly Signer",
            serial: 9,
            years: (2025, 2045),
            ca: false,
        },
    );
    let signed = sign(
        blank_pdf(),
        &pfx(&impostor, vec![minted, friend_certificate.clone()]),
    );

    let reports = verify_signatures(&signed, &[friend_certificate], now()).expect("readable");

    assert_eq!(reports[0].status, SignatureStatus::Valid);
    assert_eq!(reports[0].identity, Identity::NotTrusted);
}

#[test]
fn a_trusted_signer_claiming_to_sign_after_now_is_reported() {
    let (signed, certificate) = signed_self_signed(TestKey::rsa(), "CN=Ana Signer");
    let claimed = read_signatures(&signed).expect("readable")[0]
        .signing_time
        .expect("a claimed signing time");

    let a_week_earlier = verify_signatures(
        &signed,
        std::slice::from_ref(&certificate),
        claimed - 7 * 86_400,
    )
    .expect("readable");
    let an_hour_earlier =
        verify_signatures(&signed, &[certificate], claimed - 3_600).expect("readable");

    assert_eq!(a_week_earlier[0].identity, Identity::SigningTimeInFuture);
    assert_eq!(an_hour_earlier[0].identity, Identity::Trusted);
}

#[test]
fn a_trusted_signer_whose_key_may_only_sign_certificates_is_rejected() {
    let key = TestKey::rsa();
    let spec = CertificateSpec {
        subject: "CN=Issuing Key",
        issuer: "CN=Issuing Key",
        serial: 1,
        years: (2025, 2045),
        ca: false,
    };
    let certificate = certificate_with(
        key,
        key,
        &spec,
        vec![extension(
            "2.5.29.15",
            &KeyUsage(KeyUsages::KeyCertSign.into()),
        )],
    );
    let signed = sign(blank_pdf(), &pfx(key, vec![certificate.clone()]));

    let reports = verify_signatures(&signed, &[certificate], now()).expect("readable");

    assert_eq!(reports[0].status, SignatureStatus::Valid);
    assert_eq!(
        reports[0].identity,
        Identity::Rejected(ChainProblem::SignerKeyUsage)
    );
}

#[test]
fn a_root_that_allows_no_intermediate_does_not_vouch_through_one() {
    let root_key = TestKey::rsa();
    let intermediate_key = TestKey::p256();
    let leaf_key = TestKey::other_rsa();
    let spec = |subject, issuer, serial| CertificateSpec {
        subject,
        issuer,
        serial,
        years: (2024, 2049),
        ca: true,
    };
    let root = certificate_with(
        root_key,
        root_key,
        &spec("CN=Strict Root", "CN=Strict Root", 1),
        vec![ca_constraints(Some(0))],
    );
    let intermediate = certificate(
        &intermediate_key,
        root_key,
        &spec("CN=Intermediate CA", "CN=Strict Root", 2),
    );
    let leaf = certificate_with(
        leaf_key,
        &intermediate_key,
        &spec("CN=Chained Signer", "CN=Intermediate CA", 3),
        Vec::new(),
    );
    let signed = sign(
        blank_pdf(),
        &pfx(leaf_key, vec![leaf, intermediate, root.clone()]),
    );

    let reports = verify_signatures(&signed, &[root], now()).expect("readable");

    assert_eq!(reports[0].status, SignatureStatus::Valid);
    assert_eq!(
        reports[0].identity,
        Identity::Rejected(ChainProblem::PathLengthExceeded)
    );
}

/// A root, an intermediate it issued and a leaf the intermediate issued,
/// with `root_extra` and `intermediate_extra` added to the two CAs, all
/// carried; the verdict against the root as the only anchor.
fn identity_through_cas(
    root_extra: Vec<Extension>,
    intermediate_extra: Vec<Extension>,
) -> Identity {
    let root_key = TestKey::rsa();
    let intermediate_key = TestKey::p256();
    let leaf_key = TestKey::other_rsa();
    let spec = |subject, issuer, serial| CertificateSpec {
        subject,
        issuer,
        serial,
        years: (2024, 2049),
        ca: true,
    };
    let with_ca = |extra: Vec<Extension>| {
        let mut extensions = vec![ca_constraints(None)];
        extensions.extend(extra);
        extensions
    };
    let root = certificate_with(
        root_key,
        root_key,
        &spec("CN=Policy Root", "CN=Policy Root", 1),
        with_ca(root_extra),
    );
    let intermediate = certificate_with(
        &intermediate_key,
        root_key,
        &spec("CN=Policy Intermediate", "CN=Policy Root", 2),
        with_ca(intermediate_extra),
    );
    let leaf = certificate_with(
        leaf_key,
        &intermediate_key,
        &spec("CN=Chained Signer", "CN=Policy Intermediate", 3),
        Vec::new(),
    );
    let signed = sign(
        blank_pdf(),
        &pfx(leaf_key, vec![leaf, intermediate, root.clone()]),
    );

    let reports = verify_signatures(&signed, &[root], now()).expect("readable");
    assert_eq!(reports[0].status, SignatureStatus::Valid);
    reports[0].identity
}

#[test]
fn a_trusted_root_with_a_critical_extension_the_reader_does_not_know_still_vouches() {
    let identity = identity_through_cas(vec![extension("1.2.3.4.5", &true)], Vec::new());

    assert_eq!(identity, Identity::Trusted);
}

#[test]
fn an_intermediate_with_critical_certificate_policies_is_trusted() {
    let identity = identity_through_cas(Vec::new(), vec![extension("2.5.29.32", &true)]);

    assert_eq!(identity, Identity::Trusted);
}

#[test]
fn an_intermediate_with_critical_name_constraints_is_rejected() {
    let identity = identity_through_cas(Vec::new(), vec![extension("2.5.29.30", &true)]);

    assert_eq!(
        identity,
        Identity::Rejected(ChainProblem::UnknownCriticalExtension)
    );
}

#[test]
fn an_intermediate_with_critical_policy_constraints_is_rejected() {
    let identity = identity_through_cas(Vec::new(), vec![extension("2.5.29.36", &true)]);

    assert_eq!(
        identity,
        Identity::Rejected(ChainProblem::UnknownCriticalExtension)
    );
}

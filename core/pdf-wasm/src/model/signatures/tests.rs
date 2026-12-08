use super::*;
use crate::model::{pdfs, DocumentProperties};
use pdf_manip::OpenCredentials;
use pdf_sign::{ChainProblem, Identity, SignatureStatus, SigningTimeSource};

const SIGNED: &[u8] = include_bytes!("../../../../../tests/fixtures/signed/rsa2048_sha256.pdf");
const TWO_SIGNATURES: &[u8] =
    include_bytes!("../../../../../tests/fixtures/signed/two_signatures_rsa2048_sha256.pdf");

/// 2030-01-01T00:00:00Z: a "now" the fixtures' signers do not postdate.
const NOW: i64 = 1_893_456_000;

fn open(bytes: &[u8]) -> DocumentModel {
    DocumentModel::open(bytes, &OpenCredentials::NoPassword).expect("opens")
}

#[test]
fn an_unsigned_document_has_no_signatures() {
    let view = open(&pdfs::text_document(&["one"]))
        .signatures(&[], NOW)
        .expect("reads");

    assert_eq!(
        view,
        SignaturesView {
            signatures: Vec::new(),
            pending_edits: false
        }
    );
}

#[test]
fn a_signed_document_reports_its_signature_valid_and_not_trusted() {
    let view = open(SIGNED).signatures(&[], NOW).expect("reads");

    assert_eq!(view.signatures.len(), 1);
    assert_eq!(view.signatures[0].status, SignatureStatus::Valid);
    assert_eq!(view.signatures[0].identity, Identity::NotTrusted);
    assert!(!view.pending_edits);
}

#[test]
fn trusting_the_signers_certificate_makes_it_trusted() {
    let model = open(SIGNED);
    let signer = model.signatures(&[], NOW).expect("reads").signatures[0]
        .signer
        .clone()
        .expect("a signer certificate");

    let view = model.signatures(&[signer.der], NOW).expect("reads");

    assert_eq!(view.signatures[0].identity, Identity::Trusted);
}

#[test]
fn with_no_claimed_signing_time_the_signer_is_checked_now() {
    // The fixture's signature claims no signing time (no CMS `signingTime`,
    // no `/M`), so its certificate is held against `now`.
    let model = open(SIGNED);
    let signature = model.signatures(&[], NOW).expect("reads").signatures[0].clone();
    assert_eq!(signature.signing_time, None);
    assert_eq!(signature.signing_time_source, None);
    let signer = signature.signer.expect("a signer certificate");

    let view = model
        .signatures(std::slice::from_ref(&signer.der), signer.not_after + 1)
        .expect("reads");

    assert_eq!(view.signatures[0].identity, Identity::ExpiredAtSigning);
}

#[test]
fn identities_cross_as_codes() {
    for (identity, code, problem) in [
        (Identity::Trusted, "trusted", None),
        (Identity::NotTrusted, "notTrusted", None),
        (Identity::ExpiredAtSigning, "expired", None),
        (Identity::SigningTimeInFuture, "signingTimeInFuture", None),
        (Identity::Unknown, "unknown", None),
        (
            Identity::Rejected(ChainProblem::PathLengthExceeded),
            "rejected",
            Some("pathLengthExceeded"),
        ),
        (
            Identity::Rejected(ChainProblem::UnknownCriticalExtension),
            "rejected",
            Some("unknownCriticalExtension"),
        ),
        (
            Identity::Rejected(ChainProblem::SignerKeyUsage),
            "rejected",
            Some("signerKeyUsage"),
        ),
        (
            Identity::Rejected(ChainProblem::SignerExtendedKeyUsage),
            "rejected",
            Some("signerExtendedKeyUsage"),
        ),
        (
            Identity::Rejected(ChainProblem::PolicyMappingAnyPolicy),
            "rejected",
            Some("policyMappingAnyPolicy"),
        ),
    ] {
        assert_eq!(identity_code(identity), code);
        assert_eq!(identity_problem_code(identity), problem);
    }
}

#[test]
fn a_signing_time_crosses_as_coming_from_the_signer() {
    assert_eq!(
        signing_time_source_code(SigningTimeSource::Signer),
        "signer"
    );
}

#[test]
fn pending_edits_are_reported_and_do_not_break_the_signature() {
    let mut model = open(SIGNED);
    model
        .set_document_properties(DocumentProperties {
            title: Some("Changed".into()),
            ..model.document_properties()
        })
        .expect("records");

    let view = model.signatures(&[], NOW).expect("reads");

    assert!(view.pending_edits);
    assert_eq!(view.signatures[0].status, SignatureStatus::Valid);
}

#[test]
fn an_earlier_signature_is_reported_as_modified_after() {
    let view = open(TWO_SIGNATURES).signatures(&[], NOW).expect("reads");

    assert_eq!(view.signatures.len(), 2);
    assert!(view
        .signatures
        .iter()
        .any(|signature| signature.status == SignatureStatus::ValidButModifiedAfter));
}

#[test]
fn certificates_are_split_by_their_lengths() {
    assert_eq!(
        split_certificates(b"abcdef", &[2, 3, 9]),
        vec![b"ab".to_vec(), b"cde".to_vec(), b"f".to_vec()]
    );
    assert!(split_certificates(b"", &[]).is_empty());
}

#[test]
fn something_that_is_not_a_certificate_is_not_described() {
    assert!(describe_certificate(b"junk").is_none());
}

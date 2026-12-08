use super::*;
use crate::model::{pdfs, DocumentProperties};
use pdf_manip::OpenCredentials;
use pdf_sign::{Identity, SignatureStatus};

const SIGNED: &[u8] = include_bytes!("../../../../../tests/fixtures/signed/rsa2048_sha256.pdf");
const TWO_SIGNATURES: &[u8] =
    include_bytes!("../../../../../tests/fixtures/signed/two_signatures_rsa2048_sha256.pdf");

fn open(bytes: &[u8]) -> DocumentModel {
    DocumentModel::open(bytes, &OpenCredentials::NoPassword).expect("opens")
}

#[test]
fn an_unsigned_document_has_no_signatures() {
    let view = open(&pdfs::text_document(&["one"]))
        .signatures(&[])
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
    let view = open(SIGNED).signatures(&[]).expect("reads");

    assert_eq!(view.signatures.len(), 1);
    assert_eq!(view.signatures[0].status, SignatureStatus::Valid);
    assert_eq!(view.signatures[0].identity, Identity::NotTrusted);
    assert!(!view.pending_edits);
}

#[test]
fn trusting_the_signers_certificate_makes_it_trusted() {
    let model = open(SIGNED);
    let signer = model.signatures(&[]).expect("reads").signatures[0]
        .signer
        .clone()
        .expect("a signer certificate");

    let view = model.signatures(&[signer.der]).expect("reads");

    assert_eq!(view.signatures[0].identity, Identity::Trusted);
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

    let view = model.signatures(&[]).expect("reads");

    assert!(view.pending_edits);
    assert_eq!(view.signatures[0].status, SignatureStatus::Valid);
}

#[test]
fn an_earlier_signature_is_reported_as_modified_after() {
    let view = open(TWO_SIGNATURES).signatures(&[]).expect("reads");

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

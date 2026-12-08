use super::*;
use crate::model::{pdfs, PageEdit};
use lopdf::{Dictionary, Object};
use pdf_manip::OpenCredentials;
use pdf_sign::{ByteRange, DigestAlgorithm};

// Throwaway test keys from `pdf-sign-pfx`'s legacy-export corpus
// (`tests/fixtures/generate.sh`); every one's password is this fixture
// credential.
const PFX_PASSWORD: &str = "password";
const RSA_PFX: &[u8] =
    include_bytes!("../../../../pdf-sign-pfx/tests/fixtures/rsa-pbes2-aes-256.p12");
const P256_PFX: &[u8] = include_bytes!("../../../../pdf-sign-pfx/tests/fixtures/p256-rc2-40.p12");
const P384_PFX: &[u8] = include_bytes!("../../../../pdf-sign-pfx/tests/fixtures/p384.p12");
const SIGNER: &str = "Vitela legacy export test";
/// The signedData content type (1.2.840.113549.1.7.2) as DER.
const SIGNED_DATA_OID: &[u8] = &[
    0x06, 0x09, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x07, 0x02,
];

fn open(bytes: &[u8]) -> DocumentModel {
    DocumentModel::open(bytes, &OpenCredentials::NoPassword).expect("opens")
}

fn certificate(pfx: &[u8]) -> (PfxCertificateSource, String) {
    let source = open_signing_certificate(pfx, PFX_PASSWORD).expect("unlocks");
    let identities = signing_identities(&source);
    assert_eq!(identities.len(), 1);
    assert_eq!(identities[0].signer_name, SIGNER);
    let id = identities[0].id.clone();
    (source, id)
}

fn visible_on(page_index: u32) -> SignatureRequest {
    SignatureRequest {
        page_index,
        rect: Some([72.0, 72.0, 200.0, 60.0]),
        lines: vec![format!("Signed by {SIGNER}"), "2026-12-07".into()],
        reason: Some("Approved".into()),
        location: Some("Madrid".into()),
    }
}

/// The signature dictionary whose `/ByteRange` reaches the end of `bytes` —
/// the one the last revision added.
fn last_signature(document: &lopdf::Document, length: usize) -> Dictionary {
    document
        .objects
        .values()
        .filter_map(|o| o.as_dict().ok())
        .filter(|d| d.has_type(b"Sig"))
        .find(|d| {
            let range = byte_range(d);
            (range[2] + range[3]) as usize == length
        })
        .cloned()
        .expect("a signature covering the whole file")
}

fn byte_range(signature: &Dictionary) -> [u64; 4] {
    let values: Vec<u64> = signature
        .get(b"ByteRange")
        .and_then(Object::as_array)
        .unwrap()
        .iter()
        .map(|v| v.as_i64().unwrap() as u64)
        .collect();
    values.try_into().unwrap()
}

/// What `pdf-sign`'s tests check of a signed file: the byte range covers
/// everything but the `/Contents` hex string, which holds a DER CMS
/// `SignedData` whose message digest is the SHA-256 of those ranges.
fn assert_structurally_signed(signed: &[u8]) -> lopdf::Document {
    let document = lopdf::Document::load_mem(signed).expect("lopdf reads the signed file");
    let signature = last_signature(&document, signed.len());
    let range = byte_range(&signature);
    assert_eq!(range[0], 0);
    let gap = &signed[range[1] as usize..range[2] as usize];
    assert_eq!(gap.first(), Some(&b'<'));
    assert_eq!(gap.last(), Some(&b'>'));
    let cms = signature.get(b"Contents").unwrap().as_str().unwrap();
    assert_eq!(cms[0], 0x30, "a DER SEQUENCE");
    assert!(cms
        .windows(SIGNED_DATA_OID.len())
        .any(|w| w == SIGNED_DATA_OID));
    let digest =
        pdf_sign::digest_byte_ranges(signed, ByteRange::new(range), DigestAlgorithm::Sha256)
            .expect("digests");
    assert!(
        cms.windows(32).any(|w| w == digest.as_bytes()),
        "the CMS message digest is the byte ranges' SHA-256"
    );
    document
}

fn signature_widgets(document: &lopdf::Document) -> Vec<Dictionary> {
    document
        .objects
        .values()
        .filter_map(|o| o.as_dict().ok())
        .filter(|d| d.get(b"FT").and_then(Object::as_name).ok() == Some(b"Sig"))
        .cloned()
        .collect()
}

#[test]
fn rsa_and_ecdsa_certificates_sign_a_visible_box_on_the_chosen_page() {
    let original = pdfs::text_document(&["one", "two"]);
    for pfx in [RSA_PFX, P256_PFX] {
        let model = open(&original);
        assert_eq!(model.signing_refusal(), None);
        let (source, id) = certificate(pfx);

        let signed = model
            .signed_bytes(None, &source, &id, &visible_on(1))
            .expect("signs");

        assert!(signed.starts_with(&original), "an incremental append");
        let document = assert_structurally_signed(&signed);
        let widgets = signature_widgets(&document);
        assert_eq!(widgets.len(), 1);
        let widget = &widgets[0];
        let page_two = document.get_pages()[&2];
        assert_eq!(widget.get(b"P").unwrap().as_reference().unwrap(), page_two);
        let rect: Vec<f32> = widget
            .get(b"Rect")
            .and_then(Object::as_array)
            .unwrap()
            .iter()
            .map(|v| v.as_float().unwrap())
            .collect();
        assert_eq!(rect, vec![72.0, 72.0, 272.0, 132.0]);
        assert!(widget.get(b"AP").is_ok(), "a visible signature has a face");
        assert_eq!(widget.get(b"T").unwrap().as_str().unwrap(), b"Signature_1");
        let signature = last_signature(&document, signed.len());
        assert_eq!(
            signature.get(b"Reason").unwrap().as_str().unwrap(),
            b"Approved"
        );
        assert_eq!(
            signature.get(b"Location").unwrap().as_str().unwrap(),
            b"Madrid"
        );
        // The signed file opens again as a document of the same pages.
        assert_eq!(open(&signed).page_count(), 2);
    }
}

#[test]
fn without_a_box_the_signature_is_invisible_as_the_native_shells_sign() {
    let model = open(&pdfs::text_document(&["one"]));
    let (source, id) = certificate(RSA_PFX);
    let request = SignatureRequest::default();

    let signed = model.signed_bytes(None, &source, &id, &request).unwrap();

    let document = assert_structurally_signed(&signed);
    let widget = &signature_widgets(&document)[0];
    assert!(widget.get(b"AP").is_err());
    let signature = last_signature(&document, signed.len());
    assert!(signature.get(b"Reason").is_err());
}

#[test]
fn a_wrong_password_is_wrong_password() {
    let err = open_signing_certificate(RSA_PFX, "not it").unwrap_err();
    assert_eq!(err.kind, ErrorKind::WrongPassword);
    let err = open_signing_certificate(b"not a certificate", PFX_PASSWORD).unwrap_err();
    assert_eq!(err.kind, ErrorKind::WrongPassword);
}

#[test]
fn a_key_that_cannot_sign_says_why_and_asks_no_password_again() {
    let err = open_signing_certificate(P384_PFX, PFX_PASSWORD).unwrap_err();
    assert_eq!(err.kind, ErrorKind::UnsupportedOperation);
    assert!(
        err.message.contains("not an RSA or P-256 key"),
        "{}",
        err.message
    );
}

#[test]
fn pending_edits_are_saved_into_the_signed_copy_and_the_session_is_untouched() {
    let mut model = open(&pdfs::text_document(&["one", "two", "three"]));
    model
        .apply_edit(PageEdit::Remove { index: 0, count: 1 })
        .unwrap();
    let (source, id) = certificate(P256_PFX);

    let signed = model
        .signed_bytes(None, &source, &id, &visible_on(0))
        .unwrap();

    assert_structurally_signed(&signed);
    assert_eq!(open(&signed).page_count(), 2);
    assert_eq!(model.page_count(), 2);
    assert!(model.can_undo(), "signing records no step and drops none");
}

#[test]
fn a_turn_appends_and_leaves_an_existing_signature_whole() {
    let mut model = open(pdfs::SIGNED);
    model
        .apply_edit(PageEdit::Rotate {
            from: 0,
            count: 1,
            delta_degrees: 90,
        })
        .unwrap();
    let (source, id) = certificate(RSA_PFX);

    let signed = model
        .signed_bytes(None, &source, &id, &visible_on(0))
        .unwrap();

    assert!(signed.starts_with(pdfs::SIGNED));
    assert_structurally_signed(&signed);
}

#[test]
fn a_signed_file_is_signed_again_without_breaking_its_first_signature() {
    let model = open(pdfs::SIGNED);
    let (source, id) = certificate(RSA_PFX);

    let signed = model
        .signed_bytes(None, &source, &id, &visible_on(0))
        .unwrap();

    assert!(
        signed.starts_with(pdfs::SIGNED),
        "the first revision is intact"
    );
    let document = assert_structurally_signed(&signed);
    let names: Vec<Vec<u8>> = signature_widgets(&document)
        .iter()
        .map(|w| w.get(b"T").unwrap().as_str().unwrap().to_vec())
        .collect();
    assert_eq!(names.len(), 2);
    assert_ne!(names[0], names[1], "the new field takes a free name");
}

#[test]
fn edits_that_would_break_an_existing_signature_are_refused() {
    // A new page is a structural change only a full rewrite can write.
    let mut model = open(pdfs::SIGNED);
    model
        .apply_edit(PageEdit::InsertBlank {
            index: 1,
            orientation: pdf_document::Orientation::Portrait,
        })
        .unwrap();
    let (source, id) = certificate(RSA_PFX);

    let err = model
        .signed_bytes(None, &source, &id, &visible_on(0))
        .unwrap_err();

    assert_eq!(err.kind, ErrorKind::SignaturesWouldBeInvalidated);
}

#[test]
fn a_document_that_withholds_form_authoring_is_refused_first() {
    let model = DocumentModel::open(
        &pdfs::restricted_document(),
        &OpenCredentials::Password(pdfs::USER_PASSWORD.into()),
    )
    .unwrap();
    assert_eq!(model.signing_refusal(), Some(SIGNING_FORBIDDEN));
    let (source, id) = certificate(RSA_PFX);

    let err = model
        .signed_bytes(Some(pdfs::USER_PASSWORD), &source, &id, &visible_on(99))
        .unwrap_err();

    assert_eq!(err.kind, ErrorKind::EditNotPermitted);
    assert_eq!(err.message, SIGNING_FORBIDDEN);
}

#[test]
fn an_encrypted_document_is_signed_under_its_own_protection() {
    let model = DocumentModel::open(
        &pdfs::locked_document(&["one"]),
        &OpenCredentials::Password(pdfs::USER_PASSWORD.into()),
    )
    .unwrap();
    let (source, id) = certificate(RSA_PFX);

    let signed = model
        .signed_bytes(Some(pdfs::USER_PASSWORD), &source, &id, &visible_on(0))
        .unwrap();

    let err = DocumentModel::open(&signed, &OpenCredentials::NoPassword)
        .err()
        .unwrap();
    assert_eq!(err.kind, ErrorKind::PasswordRequired);
    let reopened = DocumentModel::open(
        &signed,
        &OpenCredentials::Password(pdfs::USER_PASSWORD.into()),
    )
    .expect("the same password opens the signed copy");
    assert_eq!(reopened.page_count(), 1);
}

#[test]
fn a_page_past_the_end_or_a_box_with_no_area_is_refused() {
    let model = open(&pdfs::text_document(&["one"]));
    let (source, id) = certificate(RSA_PFX);

    let err = model
        .signed_bytes(None, &source, &id, &visible_on(1))
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::PageIndexOutOfBounds);

    let flat = SignatureRequest {
        rect: Some([10.0, 10.0, 0.0, 20.0]),
        ..visible_on(0)
    };
    let err = model.signed_bytes(None, &source, &id, &flat).unwrap_err();
    assert_eq!(err.kind, ErrorKind::UnsupportedOperation);
    assert_eq!(err.message, "the signature box has no area");
}

#[test]
fn an_identity_the_file_does_not_hold_is_named_as_such() {
    let model = open(&pdfs::text_document(&["one"]));
    let (source, _) = certificate(RSA_PFX);

    let err = model
        .signed_bytes(None, &source, "nobody", &visible_on(0))
        .unwrap_err();

    assert_eq!(err.kind, ErrorKind::UnsupportedOperation);
    assert_eq!(err.message, "that identity is not in the certificate file");
}

//! Production signing pipeline (T-178, `docs/batch-digital-signature.md`):
//! opens a document, appends an unsigned signature widget, digests it, asks a
//! [`CertificateSourcePort`] to sign that digest, and writes the result back.
//!
//! This is the same five-step dance
//! `tests/fixtures/gen-fixtures/src/signed.rs`'s `append_signed_revision`
//! already proves works — that function stays as the fixture corpus's own
//! generator, this is its production twin: typed errors instead of
//! `io::Error`, a caller-chosen page instead of a hardcoded `1`, and a
//! signing algorithm picked from the identity's own capabilities (batch
//! decision 7) instead of a hardcoded one.

use lopdf::{Dictionary, Object};
use pdf_save::ObjectSink;

use crate::{
    append_signature_bytes, digest_byte_ranges, prepare_signature_bytes, CertificateSourcePort,
    CmsSignedDataBuilder, SignError, SignatureFieldBuilder,
};

/// Signs `bytes` with the identity `identity_id` names on `source`, adding a
/// new (invisible — batch decision 4) signature field to page `page_number`
/// (one-based, matching `lopdf`'s own page-numbering convention).
///
/// `document_password` opens an encrypted document the same way
/// `pdf_manip::open_document_from_bytes` always has — `None` for an
/// unencrypted one.
///
/// The signing algorithm is the first entry in the identity's
/// `supported_algorithms` — nothing here asks the caller to choose one by
/// hand (decision 7: a user without cryptography background has no basis to
/// pick between RSA and ECDSA).
///
/// # Errors
///
/// [`SignError::PageNotFound`] if `page_number` does not exist,
/// [`SignError::IdentityUnavailable`] if `identity_id` is not currently
/// listed by `source`, [`SignError::NoSupportedAlgorithm`] if the identity
/// advertises no algorithm at all, [`SignError::DocumentOpen`]/
/// [`SignError::IncrementalWrite`] for the `pdf-manip`/`pdf-save` steps, or
/// any other `SignError` from digesting, building the CMS value, or
/// inserting it (see those functions' own docs).
pub fn sign_document(
    bytes: Vec<u8>,
    document_password: Option<&str>,
    page_number: u32,
    field_name: impl Into<String>,
    source: &dyn CertificateSourcePort,
    identity_id: &str,
) -> Result<Vec<u8>, SignError> {
    sign_document_with(
        bytes,
        document_password,
        page_number,
        field_name,
        &SignatureOptions::default(),
        source,
        identity_id,
    )
}

/// What a signature shows and says beyond the CMS value itself: where its
/// box is (none for an invisible signature), the lines of text inside it,
/// and the `/Reason` and `/Location` a reader lists beside it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SignatureOptions {
    /// `[x0, y0, x1, y1]` in the page's default user space (points, origin
    /// at the bottom left of the unrotated page). `None` signs invisibly.
    pub rect: Option<[f32; 4]>,
    /// The text a visible signature shows, top to bottom — composed by the
    /// shell in the user's language. Ignored when `rect` is `None`.
    pub appearance_lines: Vec<String>,
    /// Why the document was signed; omitted when `None` or empty.
    pub reason: Option<String>,
    /// Where it was signed; omitted when `None` or empty.
    pub location: Option<String>,
}

/// [`sign_document`] with a visible box, text, reason and location — see
/// [`SignatureOptions`]. Same errors, plus
/// [`SignError::InvalidSignatureRect`] for a box with no positive area.
///
/// # Errors
///
/// As [`sign_document`].
pub fn sign_document_with(
    bytes: Vec<u8>,
    document_password: Option<&str>,
    page_number: u32,
    field_name: impl Into<String>,
    options: &SignatureOptions,
    source: &dyn CertificateSourcePort,
    identity_id: &str,
) -> Result<Vec<u8>, SignError> {
    let identity = source
        .list_identities()
        .into_iter()
        .find(|identity| identity.id == identity_id)
        .ok_or_else(|| SignError::IdentityUnavailable {
            identity_id: identity_id.to_owned(),
        })?;
    let signing_algorithm = identity
        .supported_algorithms
        .first()
        .copied()
        .ok_or_else(|| SignError::NoSupportedAlgorithm {
            identity_id: identity_id.to_owned(),
        })?;

    let (base, _security) = pdf_manip::open_document_from_bytes(&bytes, document_password)
        .map_err(|error| SignError::DocumentOpen {
            message: error.to_string(),
        })?;
    let page_object_id = *base
        .as_lopdf()
        .get_pages()
        .get(&page_number)
        .ok_or(SignError::PageNotFound { page_number })?;
    let catalog_id = base
        .as_lopdf()
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .map_err(|_| SignError::DocumentOpen {
            message: "document trailer has no /Root reference".to_owned(),
        })?;

    let mut builder =
        SignatureFieldBuilder::new(field_name, page_object_id, options.rect.unwrap_or([0.0; 4]))
            .appearance_lines(options.appearance_lines.clone());
    if let Some(reason) = &options.reason {
        builder = builder.reason(reason.clone());
    }
    if let Some(location) = &options.location {
        builder = builder.location(location.clone());
    }
    let placeholder = builder.build()?;
    let contents_capacity = placeholder.contents_capacity;
    let signature_dictionary = placeholder.signature_dictionary;
    let field_dictionary = placeholder.field_dictionary;
    let appearance = placeholder.appearance;

    let with_field = pdf_save::append_incremental_update(bytes, base, move |writer| {
        let signature_id = writer.add_object(Object::Dictionary(signature_dictionary));
        let mut field = field_dictionary;
        field.set("V", Object::Reference(signature_id));
        if let Some(appearance) = appearance {
            let appearance_id = writer.add_object(Object::Stream(appearance));
            let mut ap = Dictionary::new();
            ap.set("N", Object::Reference(appearance_id));
            field.set("AP", ap);
        }
        let field_id = writer.add_object(Object::Dictionary(field));

        // A document that already carries a signature must extend /Annots,
        // never replace it — the array may already be inline or an indirect
        // object depending on how the earlier signature (or this shell's own
        // annotations) wrote it.
        let annotations_entry = writer
            .page_dict_mut(page_object_id)?
            .get(b"Annots")
            .cloned();
        match annotations_entry {
            Ok(Object::Reference(annotations_id)) => {
                writer.opt_clone_object_to_new_document(annotations_id)?;
                writer
                    .new_document
                    .get_object_mut(annotations_id)
                    .and_then(Object::as_array_mut)?
                    .push(Object::Reference(field_id));
            }
            Ok(Object::Array(mut annotations)) => {
                annotations.push(Object::Reference(field_id));
                writer
                    .page_dict_mut(page_object_id)?
                    .set("Annots", annotations);
            }
            _ => {
                writer
                    .page_dict_mut(page_object_id)?
                    .set("Annots", vec![Object::Reference(field_id)]);
            }
        }

        // Compliant readers discover signature fields through /AcroForm
        // /Fields (PDF 32000-1 §12.7.2) as well as the page's /Annots;
        // register the field there too, with SigFlags = SignaturesExist |
        // AppendOnly (3), same as every signed fixture in the test corpus.
        //
        // The /AcroForm may be inline in the catalog or an indirect object
        // (what `pdf_save` writes after any form-fill save), and its /Fields
        // inline or indirect too. Each indirect one is updated in place as a
        // new revision of the same object, so every earlier field — earlier
        // signatures included — and keys like /DR stay.
        writer.opt_clone_object_to_new_document(catalog_id)?;
        let acro_form_entry = writer
            .new_document
            .get_object(catalog_id)
            .and_then(Object::as_dict)?
            .get(b"AcroForm")
            .cloned();
        let acro_form_id = match acro_form_entry {
            Ok(Object::Reference(id)) => {
                writer.opt_clone_object_to_new_document(id)?;
                Some(id)
            }
            _ => None,
        };
        let mut acro_form = match (acro_form_id, acro_form_entry) {
            (Some(id), _) => writer
                .new_document
                .get_object(id)
                .and_then(Object::as_dict)?
                .clone(),
            (None, Ok(Object::Dictionary(existing))) => existing,
            (None, _) => Dictionary::new(),
        };
        match acro_form.get(b"Fields").cloned() {
            Ok(Object::Reference(fields_id)) => {
                writer.opt_clone_object_to_new_document(fields_id)?;
                writer
                    .new_document
                    .get_object_mut(fields_id)
                    .and_then(Object::as_array_mut)?
                    .push(Object::Reference(field_id));
            }
            Ok(Object::Array(mut existing)) => {
                existing.push(Object::Reference(field_id));
                acro_form.set("Fields", existing);
            }
            _ => acro_form.set("Fields", vec![Object::Reference(field_id)]),
        }
        acro_form.set("SigFlags", 3);
        match acro_form_id {
            Some(id) => *writer.new_document.get_object_mut(id)? = Object::Dictionary(acro_form),
            None => writer
                .new_document
                .get_object_mut(catalog_id)
                .and_then(Object::as_dict_mut)?
                .set("AcroForm", Object::Dictionary(acro_form)),
        }
        Ok(())
    })
    .map_err(|error| SignError::IncrementalWrite {
        message: error.to_string(),
    })?;

    let prepared = prepare_signature_bytes(with_field, contents_capacity)?;
    let digest = digest_byte_ranges(
        &prepared.bytes,
        prepared.byte_range,
        signing_algorithm.digest_algorithm(),
    )?;
    let cms = CmsSignedDataBuilder::new(source, &identity, &digest, signing_algorithm).build()?;
    append_signature_bytes(prepared.bytes, prepared.byte_range, &cms)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use der::asn1::{Any, BitString, UtcTime};
    use der::{DateTime, Encode};
    use spki::{AlgorithmIdentifierOwned, ObjectIdentifier, SubjectPublicKeyInfoOwned};
    use x509_cert::certificate::{TbsCertificate, Version};
    use x509_cert::name::Name;
    use x509_cert::serial_number::SerialNumber;
    use x509_cert::time::{Time, Validity};
    use x509_cert::Certificate as X509Certificate;

    use crate::{DigestAlgorithm, SigningAlgorithm, SigningIdentity};

    use super::*;

    const RSA_ENCRYPTION: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.1");
    const SHA_256_WITH_RSA_ENCRYPTION: ObjectIdentifier =
        ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.11");
    /// Arbitrary bytes standing in for a real platform signature.
    /// `CmsSignedDataBuilder` never verifies the signature cryptographically
    /// (that is the reader's job, not the writer's) — it only checks the
    /// certificate's public-key-algorithm OID matches the requested signing
    /// algorithm family and that the bytes aren't empty, exactly what
    /// `cms.rs`'s own `RecordingCertificateSource`/`test_certificate` test
    /// helpers already rely on. `sign_document`'s five-step *plumbing* is
    /// what these tests exercise, not real cryptography — that is already
    /// covered by `pdf-sign-pfx`'s and `pdf-sign-pkcs11`'s own test suites
    /// against their real adapters.
    const FAKE_SIGNATURE: &[u8] = b"orchestrate-test-signature";

    /// A syntactically well-formed but unsigned (no real CA, no real key)
    /// RSA leaf certificate DER — same shape `cms.rs`'s own
    /// `test_certificate` helper builds, duplicated here rather than shared
    /// because it is `cfg(test)`-only in both places and small enough that a
    /// shared home would be more ceremony than the duplication it removes.
    fn fake_rsa_certificate_der() -> Vec<u8> {
        let name = Name::from_str("CN=pdf-sign orchestrate test").expect("test name must parse");
        let certificate_algorithm = AlgorithmIdentifierOwned {
            oid: SHA_256_WITH_RSA_ENCRYPTION,
            parameters: Some(Any::null()),
        };
        let public_key_algorithm = AlgorithmIdentifierOwned {
            oid: RSA_ENCRYPTION,
            parameters: Some(Any::null()),
        };
        let not_before = DateTime::new(2025, 1, 1, 0, 0, 0)
            .and_then(UtcTime::from_date_time)
            .expect("test start time must be valid");
        let not_after = DateTime::new(2035, 1, 1, 0, 0, 0)
            .and_then(UtcTime::from_date_time)
            .expect("test end time must be valid");

        let certificate = X509Certificate {
            tbs_certificate: TbsCertificate {
                version: Version::V3,
                serial_number: SerialNumber::new(&[1]).expect("test serial must be valid"),
                signature: certificate_algorithm.clone(),
                issuer: name.clone(),
                validity: Validity {
                    not_before: Time::UtcTime(not_before),
                    not_after: Time::UtcTime(not_after),
                },
                subject: name,
                subject_public_key_info: SubjectPublicKeyInfoOwned {
                    algorithm: public_key_algorithm,
                    subject_public_key: BitString::from_bytes(&[1, 2, 3])
                        .expect("test public key must encode"),
                },
                issuer_unique_id: None,
                subject_unique_id: None,
                extensions: None,
            },
            signature_algorithm: certificate_algorithm,
            signature: BitString::from_bytes(&[4, 5, 6])
                .expect("test certificate signature must encode"),
        };

        certificate.to_der().expect("test certificate must encode")
    }

    struct FakeCertificateSource {
        identity: SigningIdentity,
    }

    impl FakeCertificateSource {
        fn new() -> Self {
            Self {
                identity: SigningIdentity {
                    id: "orchestrate-test-identity".to_owned(),
                    display_name: "Orchestrate test signer".to_owned(),
                    certificate_chain_der: vec![fake_rsa_certificate_der()],
                    supported_algorithms: vec![SigningAlgorithm::RsaPkcs1v15(
                        DigestAlgorithm::Sha256,
                    )],
                },
            }
        }
    }

    impl CertificateSourcePort for FakeCertificateSource {
        fn list_identities(&self) -> Vec<SigningIdentity> {
            vec![self.identity.clone()]
        }

        fn sign_digest_raw(
            &self,
            identity_id: &str,
            _digest: &[u8],
            _algorithm: SigningAlgorithm,
        ) -> Result<Vec<u8>, SignError> {
            if identity_id != self.identity.id {
                return Err(SignError::IdentityUnavailable {
                    identity_id: identity_id.to_owned(),
                });
            }
            Ok(FAKE_SIGNATURE.to_vec())
        }
    }

    /// `create_blank_document` alone has zero pages (`Kids: []`) — this adds
    /// the one page these tests need to sign.
    fn blank_document_bytes() -> Vec<u8> {
        let empty = pdf_manip::create_blank_document(
            pdf_document::PageSize::A4,
            pdf_document::Orientation::Portrait,
        );
        let one_page = pdf_manip::insert_blank_page(
            &empty,
            0,
            pdf_document::PageSize::A4,
            pdf_document::Orientation::Portrait,
        )
        .expect("test document must accept a blank page");
        let mut document = one_page.into_lopdf();
        let mut bytes = Vec::new();
        document
            .save_to(&mut bytes)
            .expect("blank test document must serialize");
        bytes
    }

    #[test]
    fn signs_an_encrypted_document_without_removing_protection() {
        assert_encrypted_signing(pdf_document::SecurityHandler::Aes128);
    }

    #[test]
    fn signs_an_rc4_document_without_removing_protection() {
        assert_encrypted_signing(pdf_document::SecurityHandler::Rc4_128);
    }

    fn assert_encrypted_signing(handler: pdf_document::SecurityHandler) {
        use pdf_document::{Credential, EncryptionCredentials, Permissions, SecurityContext};
        let source = FakeCertificateSource::new();
        let (base, _) = pdf_manip::open_document_from_bytes(&blank_document_bytes(), None).unwrap();
        let mut document = base.into_lopdf();
        let file_id = Object::string_literal("encrypted-sign-test");
        document.trailer.set("ID", vec![file_id.clone(), file_id]);
        let security = SecurityContext {
            handler,
            credential: Credential::Owner,
            credentials: EncryptionCredentials::both("user-test", "owner-test"),
            permissions: Permissions(0xFFFF_FFFC),
        };
        pdf_save::apply_encryption_for_full_rewrite(
            &mut document,
            Some(&security),
            pdf_save::SaveIntent::ApplyProtection,
        )
        .unwrap();
        let mut bytes = Vec::new();
        document.save_to(&mut bytes).unwrap();
        let signed = sign_document(
            bytes.clone(),
            Some("owner-test"),
            1,
            "Signature_1",
            &source,
            &source.identity.id,
        )
        .expect("encrypted signing must succeed");
        assert!(signed.starts_with(&bytes));
        assert!(pdf_manip::open_document_from_bytes(&signed, None).is_err());
        let (reopened, reopened_security) =
            pdf_manip::open_document_from_bytes(&signed, Some("user-test")).unwrap();
        assert!(reopened_security.is_some());
        let (original, _) =
            pdf_manip::open_document_from_bytes(&bytes, Some("owner-test")).unwrap();
        assert!(
            original
                .as_lopdf()
                .encryption_state
                .as_ref()
                .unwrap()
                .file_encryption_key()
                == reopened
                    .as_lopdf()
                    .encryption_state
                    .as_ref()
                    .unwrap()
                    .file_encryption_key(),
            "file key preserved"
        );
        let signature = reopened
            .as_lopdf()
            .objects
            .values()
            .filter_map(|o| o.as_dict().ok())
            .find(|dict| dict.has_type(b"Sig"))
            .expect("signature dictionary");
        assert_eq!(
            signature.get(b"Contents").unwrap().as_str().unwrap()[0],
            0x30,
            "CMS remains cleartext DER"
        );
        assert!(
            signature
                .get(b"M")
                .unwrap()
                .as_str()
                .unwrap()
                .starts_with(b"D:"),
            "Other signature strings decrypt normally: {:?}",
            signature.get(b"M")
        );
        let twice = sign_document(
            signed.clone(),
            Some("user-test"),
            1,
            "Signature_2",
            &source,
            &source.identity.id,
        )
        .expect("encrypted re-signing must succeed");
        assert!(twice.starts_with(&signed));
        pdf_manip::open_document_from_bytes(&twice, Some("owner-test"))
            .expect("owner can reopen second signature");
    }

    #[test]
    fn signs_a_document_with_no_prior_acroform() {
        let source = FakeCertificateSource::new();
        let bytes = blank_document_bytes();

        let signed = sign_document(bytes, None, 1, "Signature_1", &source, &source.identity.id)
            .expect("signing a blank document must succeed");

        let (document, _) =
            pdf_manip::open_document_from_bytes(&signed, None).expect("signed bytes must reopen");
        let root_id = document
            .as_lopdf()
            .trailer
            .get(b"Root")
            .and_then(Object::as_reference)
            .expect("signed document must keep its /Root reference");
        let acro_form = document
            .as_lopdf()
            .get_object(root_id)
            .and_then(Object::as_dict)
            .and_then(|catalog| catalog.get(b"AcroForm"))
            .and_then(Object::as_dict)
            .expect("signing must add an /AcroForm dictionary");
        let fields = acro_form
            .get(b"Fields")
            .and_then(Object::as_array)
            .expect("/AcroForm must carry a /Fields array");
        assert_eq!(fields.len(), 1, "exactly one signature field must be added");
    }

    #[test]
    fn signing_twice_keeps_both_fields() {
        let source = FakeCertificateSource::new();
        let bytes = blank_document_bytes();

        let once = sign_document(bytes, None, 1, "Signature_1", &source, &source.identity.id)
            .expect("first signature must succeed");
        let twice = sign_document(once, None, 1, "Signature_2", &source, &source.identity.id)
            .expect("second signature must succeed");

        let (document, _) = pdf_manip::open_document_from_bytes(&twice, None)
            .expect("twice-signed bytes must reopen");
        let root_id = document
            .as_lopdf()
            .trailer
            .get(b"Root")
            .and_then(Object::as_reference)
            .expect("twice-signed document must keep its /Root reference");
        let fields = document
            .as_lopdf()
            .get_object(root_id)
            .and_then(Object::as_dict)
            .and_then(|catalog| catalog.get(b"AcroForm"))
            .and_then(Object::as_dict)
            .and_then(|acro_form| acro_form.get(b"Fields"))
            .and_then(Object::as_array)
            .expect("twice-signed document must keep an /AcroForm /Fields array");
        assert_eq!(
            fields.len(),
            2,
            "a second signature must add to /Fields, not replace the first entry"
        );
    }

    /// A one-page document whose catalog `/AcroForm` is an indirect object
    /// holding one text field, `/DR` and `/NeedAppearances` — the shape
    /// `pdf_save::forms::ensure_acroform` writes after any form-fill save.
    /// With `indirect_fields`, `/Fields` is itself a reference to an array.
    fn document_with_indirect_acroform(indirect_fields: bool) -> Vec<u8> {
        let (base, _) = pdf_manip::open_document_from_bytes(&blank_document_bytes(), None).unwrap();
        let mut document = base.into_lopdf();
        let text_field = document.add_object(Dictionary::from_iter([
            ("FT", Object::Name(b"Tx".to_vec())),
            ("T", Object::string_literal("full_name")),
            ("V", Object::string_literal("Ada")),
        ]));
        let fields = vec![Object::Reference(text_field)];
        let fields = if indirect_fields {
            Object::Reference(document.add_object(Object::Array(fields)))
        } else {
            Object::Array(fields)
        };
        let acro_form = document.add_object(Dictionary::from_iter([
            ("Fields", fields),
            ("DR", Object::Dictionary(Dictionary::new())),
            ("NeedAppearances", Object::Boolean(true)),
        ]));
        let root_id = document
            .trailer
            .get(b"Root")
            .and_then(Object::as_reference)
            .unwrap();
        document
            .get_object_mut(root_id)
            .and_then(Object::as_dict_mut)
            .unwrap()
            .set("AcroForm", Object::Reference(acro_form));
        let mut bytes = Vec::new();
        document.save_to(&mut bytes).unwrap();
        bytes
    }

    /// The reopened document's `/AcroForm`, following a reference if it is one.
    fn reopened_acro_form(bytes: &[u8]) -> (lopdf::Document, Dictionary) {
        let (document, _) = pdf_manip::open_document_from_bytes(bytes, None).unwrap();
        let lopdf = document.into_lopdf();
        let root_id = lopdf
            .trailer
            .get(b"Root")
            .and_then(Object::as_reference)
            .unwrap();
        let entry = lopdf
            .get_object(root_id)
            .and_then(Object::as_dict)
            .and_then(|catalog| catalog.get(b"AcroForm"))
            .unwrap()
            .clone();
        let acro_form = match entry {
            Object::Reference(id) => lopdf
                .get_object(id)
                .and_then(Object::as_dict)
                .unwrap()
                .clone(),
            Object::Dictionary(dict) => dict,
            other => panic!("/AcroForm must be a dictionary, got {other:?}"),
        };
        (lopdf, acro_form)
    }

    fn field_names(document: &lopdf::Document, acro_form: &Dictionary) -> Vec<String> {
        let fields = match acro_form.get(b"Fields").unwrap() {
            Object::Reference(id) => document.get_object(*id).and_then(Object::as_array).unwrap(),
            other => other.as_array().unwrap(),
        };
        fields
            .iter()
            .map(|field| {
                let id = field.as_reference().unwrap();
                let name = document
                    .get_object(id)
                    .and_then(Object::as_dict)
                    .unwrap()
                    .get(b"T")
                    .unwrap();
                String::from_utf8_lossy(name.as_str().unwrap()).into_owned()
            })
            .collect()
    }

    #[test]
    fn signing_over_an_indirect_acroform_keeps_its_fields() {
        for indirect_fields in [false, true] {
            let source = FakeCertificateSource::new();
            let bytes = document_with_indirect_acroform(indirect_fields);

            let once = sign_document(
                bytes.clone(),
                None,
                1,
                "Signature_1",
                &source,
                &source.identity.id,
            )
            .expect("first signature must succeed");
            let twice = sign_document(
                once.clone(),
                None,
                1,
                "Signature_2",
                &source,
                &source.identity.id,
            )
            .expect("second signature must succeed");
            assert!(
                once.starts_with(&bytes) && twice.starts_with(&once),
                "signing stays incremental"
            );

            let (document, acro_form) = reopened_acro_form(&twice);
            assert_eq!(
                field_names(&document, &acro_form),
                ["full_name", "Signature_1", "Signature_2"],
                "indirect /Fields: {indirect_fields}"
            );
            assert_eq!(
                acro_form.get(b"SigFlags").and_then(Object::as_i64).unwrap(),
                3
            );
            assert!(acro_form.get(b"DR").is_ok(), "/DR must survive signing");
            assert!(
                acro_form
                    .get(b"NeedAppearances")
                    .and_then(Object::as_bool)
                    .unwrap(),
                "/NeedAppearances must survive signing"
            );
        }
    }

    fn signature_field(document: &lopdf::Document) -> &Dictionary {
        document
            .objects
            .values()
            .filter_map(|o| o.as_dict().ok())
            .find(|dict| dict.get(b"FT").and_then(Object::as_name).ok() == Some(b"Sig"))
            .expect("a signature field")
    }

    fn signature_value(document: &lopdf::Document) -> &Dictionary {
        document
            .objects
            .values()
            .filter_map(|o| o.as_dict().ok())
            .find(|dict| dict.has_type(b"Sig"))
            .expect("a signature dictionary")
    }

    #[test]
    fn an_invisible_signature_has_an_empty_rect_and_no_appearance() {
        let source = FakeCertificateSource::new();
        let signed = sign_document(
            blank_document_bytes(),
            None,
            1,
            "Signature_1",
            &source,
            &source.identity.id,
        )
        .unwrap();
        let (document, _) = pdf_manip::open_document_from_bytes(&signed, None).unwrap();
        let field = signature_field(document.as_lopdf());
        assert!(field.get(b"AP").is_err());
        let signature = signature_value(document.as_lopdf());
        assert!(signature.get(b"Reason").is_err());
        assert!(signature.get(b"Location").is_err());
    }

    #[test]
    fn a_visible_signature_draws_its_lines_in_its_box() {
        let source = FakeCertificateSource::new();
        let options = SignatureOptions {
            rect: Some([100.0, 100.0, 300.0, 160.0]),
            appearance_lines: vec!["Signed by Tester".into(), "2026-12-07".into()],
            reason: Some("Approval".into()),
            location: Some("Madrid, España".into()),
        };
        let bytes = blank_document_bytes();
        let signed = sign_document_with(
            bytes.clone(),
            None,
            1,
            "Signature_1",
            &options,
            &source,
            &source.identity.id,
        )
        .expect("a visible signature signs");
        assert!(
            signed.starts_with(&bytes),
            "signing is an incremental append"
        );

        let (document, _) = pdf_manip::open_document_from_bytes(&signed, None).unwrap();
        let lopdf = document.as_lopdf();
        let field = signature_field(lopdf);
        let rect: Vec<f32> = field
            .get(b"Rect")
            .and_then(Object::as_array)
            .unwrap()
            .iter()
            .map(|v| v.as_float().unwrap())
            .collect();
        assert_eq!(rect, vec![100.0, 100.0, 300.0, 160.0]);
        let appearance_id = field
            .get(b"AP")
            .and_then(Object::as_dict)
            .and_then(|ap| ap.get(b"N"))
            .and_then(Object::as_reference)
            .expect("/AP /N is an indirect form");
        let stream = lopdf
            .get_object(appearance_id)
            .and_then(Object::as_stream)
            .unwrap();
        let content = stream
            .decompressed_content()
            .unwrap_or(stream.content.clone());
        let text = String::from_utf8_lossy(&content);
        assert!(text.contains("(Signed by Tester) Tj"), "{text}");
        assert!(text.contains("(2026-12-07) Tj"), "{text}");

        let signature = signature_value(lopdf);
        assert_eq!(
            signature.get(b"Reason").unwrap().as_str().unwrap(),
            b"Approval"
        );
        assert_eq!(
            signature.get(b"Location").unwrap().as_str().unwrap()[..2],
            [0xFE, 0xFF],
            "non-ASCII text strings are UTF-16BE"
        );
    }

    #[test]
    fn a_visible_signature_goes_on_the_page_it_names() {
        let source = FakeCertificateSource::new();
        let (base, _) = pdf_manip::open_document_from_bytes(&blank_document_bytes(), None).unwrap();
        let two_pages = pdf_manip::insert_blank_page(
            &base,
            1,
            pdf_document::PageSize::A4,
            pdf_document::Orientation::Portrait,
        )
        .unwrap();
        let mut document = two_pages.into_lopdf();
        let mut bytes = Vec::new();
        document.save_to(&mut bytes).unwrap();
        let options = SignatureOptions {
            rect: Some([10.0, 10.0, 110.0, 40.0]),
            ..SignatureOptions::default()
        };

        let signed = sign_document_with(
            bytes,
            None,
            2,
            "Signature_1",
            &options,
            &source,
            &source.identity.id,
        )
        .unwrap();

        let (reopened, _) = pdf_manip::open_document_from_bytes(&signed, None).unwrap();
        let lopdf = reopened.as_lopdf();
        let page_two = lopdf.get_pages()[&2];
        let field = signature_field(lopdf);
        assert_eq!(
            field.get(b"P").and_then(Object::as_reference).unwrap(),
            page_two
        );
        let annots = lopdf
            .get_dictionary(page_two)
            .unwrap()
            .get(b"Annots")
            .and_then(Object::as_array)
            .unwrap();
        assert_eq!(annots.len(), 1);
    }

    #[test]
    fn a_box_with_no_area_is_refused() {
        let source = FakeCertificateSource::new();
        let options = SignatureOptions {
            rect: Some([50.0, 50.0, 50.0, 90.0]),
            ..SignatureOptions::default()
        };
        let error = sign_document_with(
            blank_document_bytes(),
            None,
            1,
            "Signature_1",
            &options,
            &source,
            &source.identity.id,
        )
        .unwrap_err();
        assert_eq!(error, SignError::InvalidSignatureRect);
    }

    #[test]
    fn rejects_a_page_number_that_does_not_exist() {
        let source = FakeCertificateSource::new();
        let bytes = blank_document_bytes();

        let error = sign_document(bytes, None, 2, "Signature_1", &source, &source.identity.id)
            .expect_err("a blank one-page document has no page 2");

        assert_eq!(error, SignError::PageNotFound { page_number: 2 });
    }

    #[test]
    fn rejects_an_identity_id_the_source_does_not_list() {
        let source = FakeCertificateSource::new();
        let bytes = blank_document_bytes();

        let error = sign_document(
            bytes,
            None,
            1,
            "Signature_1",
            &source,
            "not-a-real-identity",
        )
        .expect_err("an unknown identity id must be refused before touching the document");

        assert_eq!(
            error,
            SignError::IdentityUnavailable {
                identity_id: "not-a-real-identity".to_owned()
            }
        );
    }
}

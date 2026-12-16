//! Protect (T-249): applying new AES-128 password protection to a snapshot
//! of a document and returning the protected bytes — and its inverse,
//! writing a snapshot with the protection removed ([`unprotected_bytes`]).
//!
//! Moved here from `pdf-ffi` so every boundary — UniFFI today, wasm next —
//! applies the same password rules and builds the same security context
//! instead of each carrying its own copy.
//!
//! The live model is never mutated: the security context is set on a
//! **clone**, so a caller may cancel or fail while writing the destination
//! without changing the open document's security state.

use std::fmt;

use pdf_document::{
    AuditActor, AuditEvent, Credential, Document, EncryptionCredentials, Permissions,
    SecurityContext, SecurityHandler,
};

use crate::error::SaveError;
use crate::security::SaveIntent;
use crate::strategy::{self, SaveSource, SignatureAcknowledgement};

/// The permission mask used when a shell applies password protection without
/// offering a restrictions editor. The passwords control access; every
/// document permission remains granted.
pub const GRANTED_PROTECTION_PERMISSIONS: u32 = 0xFFFF_FFFC;

/// Why [`protected_bytes`] produced no file.
#[derive(Debug)]
#[non_exhaustive]
pub enum ProtectError {
    /// One of the two password roles was left empty.
    MissingPassword,
    /// Both password roles were given the same value. That would let everyone
    /// who can open the file also bypass its permission policy, which is not
    /// an equivalent simplification.
    SamePasswords,
    /// The protected save itself failed — including a refusal to break a
    /// signature the caller has not acknowledged.
    Save(SaveError),
}

impl fmt::Display for ProtectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingPassword => {
                f.write_str("both open and permissions passwords are required")
            }
            Self::SamePasswords => {
                f.write_str("the open and permissions passwords must be different")
            }
            Self::Save(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ProtectError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Save(error) => Some(error),
            Self::MissingPassword | Self::SamePasswords => None,
        }
    }
}

impl From<SaveError> for ProtectError {
    fn from(error: SaveError) -> Self {
        Self::Save(error)
    }
}

/// Applies new AES-128 protection to a snapshot of `source.document` and
/// returns the protected PDF bytes.
///
/// Both PDF password roles are required and must differ — checked before
/// anything is cloned or saved.
///
/// # Errors
///
/// [`ProtectError::MissingPassword`], [`ProtectError::SamePasswords`], or
/// [`ProtectError::Save`] wrapping whatever the save refused with.
pub fn protected_bytes(
    source: SaveSource<'_>,
    open_password: &str,
    permissions_password: &str,
    signatures: SignatureAcknowledgement,
) -> Result<Vec<u8>, ProtectError> {
    if open_password.is_empty() || permissions_password.is_empty() {
        return Err(ProtectError::MissingPassword);
    }
    if open_password == permissions_password {
        return Err(ProtectError::SamePasswords);
    }

    let document = protected_clone(source.document, open_password, permissions_password);
    strategy::save_document(source.input_for(&document, SaveIntent::ApplyProtection, signatures))
        .map_err(Into::into)
}

/// Whether applying new password protection to `source.document` would
/// invalidate a signature — asked with placeholder passwords, since the
/// answer depends on the save's shape and not on which passwords it uses.
pub fn protection_will_invalidate_signatures(source: SaveSource<'_>) -> Result<bool, SaveError> {
    let document = protected_clone(source.document, "probe-open", "probe-permissions");
    strategy::will_invalidate_signatures(source.input_for(
        &document,
        SaveIntent::ApplyProtection,
        SignatureAcknowledgement::Unacknowledged,
    ))
}

/// A clone of `document` carrying the AES-128 security context a protected
/// save writes.
fn protected_clone(
    document: &Document,
    open_password: &str,
    permissions_password: &str,
) -> Document {
    let mut document = document.clone();
    document.security = Some(SecurityContext {
        handler: SecurityHandler::Aes128,
        credential: Credential::Owner,
        credentials: EncryptionCredentials::both(open_password, permissions_password),
        permissions: Permissions(GRANTED_PROTECTION_PERMISSIONS),
    });
    document
}

/// Why a document's password was not removed. Each is refused before
/// anything is cloned or saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum UnprotectRefusal {
    /// The document carries no encryption: there is no password to remove.
    NotProtected,
    /// The document was not opened with its permissions (owner) password —
    /// it was opened with its open password, or with none at all (an empty
    /// open password) — and none was given. Lifting the protection is the
    /// owner's decision, so it takes the permissions password.
    PermissionsPasswordRequired,
    /// The permissions password given is not this document's.
    WrongPermissionsPassword,
}

impl UnprotectRefusal {
    /// The refusal as the core's lower-case clause — the sentence every
    /// boundary forwards verbatim.
    pub fn reason(self) -> &'static str {
        match self {
            Self::NotProtected => "this document is not password-protected",
            Self::PermissionsPasswordRequired => {
                "removing the password needs its permissions password"
            }
            Self::WrongPermissionsPassword => "that is not this document's permissions password",
        }
    }
}

impl fmt::Display for UnprotectRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.reason())
    }
}

/// Why [`unprotected_bytes`] produced no file.
#[derive(Debug)]
#[non_exhaustive]
pub enum UnprotectError {
    /// See [`unprotection_refusal`].
    Refused(UnprotectRefusal),
    /// The unprotected save itself failed — including a refusal to break a
    /// signature the caller has not acknowledged.
    Save(SaveError),
}

impl fmt::Display for UnprotectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(refusal) => refusal.fmt(f),
            Self::Save(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for UnprotectError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Save(error) => Some(error),
            Self::Refused(_) => None,
        }
    }
}

impl From<SaveError> for UnprotectError {
    fn from(error: SaveError) -> Self {
        Self::Save(error)
    }
}

/// Why `document`'s password cannot be removed whatever is typed, or `None`
/// when it can. Cheap: it reads the security context, it saves nothing.
/// Only [`UnprotectRefusal::NotProtected`] is answered here; whether the
/// permissions password must still be typed is
/// [`unprotection_needs_permissions_password`].
pub fn unprotection_refusal(document: &Document) -> Option<UnprotectRefusal> {
    document
        .security
        .is_none()
        .then_some(UnprotectRefusal::NotProtected)
}

/// Whether removing `source.document`'s password needs its permissions
/// (owner) password typed: it is protected, was not opened with that
/// password — opened with its open password, or with none (an empty open
/// password) — and that password is not itself empty.
///
/// Whoever holds only the open password was let in under the owner's policy,
/// and removing the encryption would lift that policy for everyone, so the
/// owner password is verified before any copy is written. An empty owner
/// password is proven against the document's own encryption here instead:
/// the open does not upgrade an empty password to the owner (other shells'
/// permission gates rely on that), yet nothing typed could prove more.
pub fn unprotection_needs_permissions_password(source: SaveSource<'_>) -> bool {
    source
        .document
        .security
        .as_ref()
        .is_some_and(|security| security.credential != Credential::Owner)
        && !pdf_manip::authenticates_owner_password(source.base, "")
}

/// Writes a snapshot of `source.document` with its encryption removed and
/// returns the plaintext PDF bytes — pending edits included.
///
/// When the document was not opened with its permissions password (see
/// [`unprotection_needs_permissions_password`]), `permissions_password` is
/// verified against the document's own encryption first
/// ([`pdf_manip::authenticates_owner_password`]); otherwise it is not asked
/// for and is ignored. It is only compared, never kept.
///
/// The save is [`SaveIntent::StripProtection`] on a clone, so it always
/// takes the full-rewrite writer (an append cannot decrypt the revisions
/// already written) and the open document keeps its own security. The
/// clone records [`AuditEvent::StripProtectionConsent`], as that intent's
/// contract asks.
///
/// # Errors
///
/// [`UnprotectError::Refused`] — no password to remove, the permissions
/// password missing or wrong — or [`UnprotectError::Save`] wrapping whatever
/// the save refused with.
pub fn unprotected_bytes(
    source: SaveSource<'_>,
    permissions_password: Option<&str>,
    signatures: SignatureAcknowledgement,
) -> Result<Vec<u8>, UnprotectError> {
    if let Some(refusal) = unprotection_refusal(source.document) {
        return Err(UnprotectError::Refused(refusal));
    }
    if unprotection_needs_permissions_password(source) {
        let Some(password) = permissions_password else {
            return Err(UnprotectError::Refused(
                UnprotectRefusal::PermissionsPasswordRequired,
            ));
        };
        if !pdf_manip::authenticates_owner_password(source.base, password) {
            return Err(UnprotectError::Refused(
                UnprotectRefusal::WrongPermissionsPassword,
            ));
        }
    }
    let document = unprotected_clone(source.document);
    strategy::save_document(source.input_for(&document, SaveIntent::StripProtection, signatures))
        .map_err(Into::into)
}

/// Whether removing `source.document`'s password would invalidate a
/// signature. Removing it is always a full rewrite, so a signed file answers
/// `true` even with nothing edited.
pub fn unprotection_will_invalidate_signatures(source: SaveSource<'_>) -> Result<bool, SaveError> {
    let document = unprotected_clone(source.document);
    strategy::will_invalidate_signatures(source.input_for(
        &document,
        SaveIntent::StripProtection,
        SignatureAcknowledgement::Unacknowledged,
    ))
}

/// A clone of `document` with no security context, carrying the
/// strip-protection consent its save is asked under.
fn unprotected_clone(document: &Document) -> Document {
    let mut document = document.clone();
    document.security = None;
    document
        .audit_log
        .record(AuditEvent::StripProtectionConsent, AuditActor::User);
    document
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::{document_from_lopdf, ImportedSources};
    use pdf_manip::LopdfDocument;

    struct Fixture {
        document: Document,
        base: LopdfDocument,
        bytes: Vec<u8>,
    }

    impl Fixture {
        fn source(&self) -> SaveSource<'_> {
            SaveSource {
                document: &self.document,
                base: &self.base,
                original_bytes: Some(&self.bytes),
                imported_sources: ImportedSources::none(),
            }
        }
    }

    fn fixture() -> Fixture {
        let mut doc = gen_fixtures::build_base_document("Protected by pdf-save");
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).expect("save fixture");
        let (base, security) =
            pdf_manip::open_document_from_bytes(&bytes, None).expect("open fixture");
        let document = document_from_lopdf(&base, security).expect("model");
        Fixture {
            document,
            base,
            bytes,
        }
    }

    #[test]
    fn protected_bytes_require_the_new_open_password() {
        let fixture = fixture();

        let protected = protected_bytes(
            fixture.source(),
            "open-pw",
            "permissions-pw",
            SignatureAcknowledgement::Unacknowledged,
        )
        .expect("protection should be applied");

        assert!(pdf_manip::open_document_from_bytes(&protected, None).is_err());
        let (_, security) = pdf_manip::open_document_from_bytes(&protected, Some("open-pw"))
            .expect("the open password opens it");
        let security = security.expect("the output is encrypted");
        assert_eq!(security.handler, SecurityHandler::Aes128);
    }

    #[test]
    fn protecting_leaves_the_source_model_unprotected() {
        let fixture = fixture();

        protected_bytes(
            fixture.source(),
            "open-pw",
            "permissions-pw",
            SignatureAcknowledgement::Unacknowledged,
        )
        .expect("protection should be applied");

        assert!(fixture.document.security.is_none());
    }

    #[test]
    fn an_empty_password_role_is_refused() {
        let fixture = fixture();

        for (open, permissions) in [("", "permissions-pw"), ("open-pw", ""), ("", "")] {
            let result = protected_bytes(
                fixture.source(),
                open,
                permissions,
                SignatureAcknowledgement::Unacknowledged,
            );
            assert!(matches!(result, Err(ProtectError::MissingPassword)));
        }
    }

    #[test]
    fn equal_password_roles_are_refused() {
        let fixture = fixture();

        let result = protected_bytes(
            fixture.source(),
            "same-pw",
            "same-pw",
            SignatureAcknowledgement::Unacknowledged,
        );

        assert!(matches!(result, Err(ProtectError::SamePasswords)));
    }

    /// The FFI boundary forwards these strings to shells verbatim, so they
    /// are part of its contract.
    #[test]
    fn refusals_keep_their_boundary_messages() {
        assert_eq!(
            ProtectError::MissingPassword.to_string(),
            "both open and permissions passwords are required"
        );
        assert_eq!(
            ProtectError::SamePasswords.to_string(),
            "the open and permissions passwords must be different"
        );
    }

    #[test]
    fn an_unsigned_document_reports_no_signature_to_invalidate() {
        let fixture = fixture();

        assert!(!protection_will_invalidate_signatures(fixture.source()).unwrap());
    }

    /// One AES-128 page under distinct open and permissions passwords.
    fn encrypted_bytes() -> (Vec<u8>, gen_fixtures::FixtureSpec) {
        let spec = gen_fixtures::CORPUS[1];
        let mut doc = gen_fixtures::build_base_document("Unlocked by pdf-save");
        gen_fixtures::encrypt_with_spec(&mut doc, &spec).expect("encrypt fixture");
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).expect("save fixture");
        (bytes, spec)
    }

    fn encrypted_fixture(password: &str) -> Fixture {
        let (bytes, _) = encrypted_bytes();
        let (base, security) =
            pdf_manip::open_document_from_bytes(&bytes, Some(password)).expect("open fixture");
        let document = document_from_lopdf(&base, security).expect("model");
        Fixture {
            document,
            base,
            bytes,
        }
    }

    fn owner_fixture() -> Fixture {
        encrypted_fixture(gen_fixtures::CORPUS[1].owner_password)
    }

    fn highlight(document: &Document) -> pdf_document::Command {
        pdf_document::Command::AddAnnotation(pdf_document::Annotation {
            id: pdf_document::AnnotationId(1),
            page: document.pages[0].id,
            kind: pdf_document::AnnotationKind::Highlight {
                comment: None,
                opacity: pdf_document::annotation::Opacity::OPAQUE,
                rect: pdf_document::Rect {
                    x: 10.0,
                    y: 20.0,
                    width: 30.0,
                    height: 10.0,
                },
                color: pdf_document::Color { r: 250, g: 0, b: 0 },
            },
        })
    }

    #[test]
    fn unprotected_bytes_open_without_a_password_and_carry_no_encrypt() {
        let fixture = owner_fixture();
        assert_eq!(unprotection_refusal(&fixture.document), None);

        let bytes = unprotected_bytes(
            fixture.source(),
            None,
            SignatureAcknowledgement::Unacknowledged,
        )
        .expect("the owner may remove the password");

        let reloaded = lopdf::Document::load_mem(&bytes).expect("reloads");
        assert!(!reloaded.is_encrypted());
        assert!(reloaded.trailer.get(b"Encrypt").is_err());
        let (base, security) =
            pdf_manip::open_document_from_bytes(&bytes, None).expect("opens with no password");
        assert!(security.is_none());
        assert_eq!(base.as_lopdf().get_pages().len(), 1);
        let text = base.as_lopdf().extract_text(&[1]).expect("text");
        assert!(text.contains("Unlocked by pdf-save"), "{text:?}");
    }

    #[test]
    fn unprotecting_keeps_pending_edits_and_leaves_the_source_protected() {
        let mut fixture = owner_fixture();
        let command = highlight(&fixture.document);
        let mut log = std::mem::take(&mut fixture.document.pending_edits);
        log.apply(&mut fixture.document, command);
        fixture.document.pending_edits = log;

        let bytes = unprotected_bytes(
            fixture.source(),
            None,
            SignatureAcknowledgement::Unacknowledged,
        )
        .expect("unprotected");

        let reloaded = lopdf::Document::load_mem(&bytes).expect("reloads");
        let page_id = *reloaded.get_pages().get(&1).expect("page 1");
        let page = reloaded.get_dictionary(page_id).expect("page dict");
        let annots = page
            .get(b"Annots")
            .expect("the pending highlight is written");
        let annots = match annots {
            lopdf::Object::Reference(id) => reloaded.get_object(*id).unwrap().as_array().unwrap(),
            other => other.as_array().unwrap(),
        };
        assert_eq!(annots.len(), 1);

        let security = fixture.document.security.as_ref().expect("still protected");
        assert_eq!(security.credential, Credential::Owner);
        assert!(fixture.document.audit_log.entries().is_empty());
    }

    fn reloads_unencrypted(bytes: &[u8]) {
        let reloaded = lopdf::Document::load_mem(bytes).expect("reloads");
        assert!(!reloaded.is_encrypted());
        assert!(reloaded.encryption_state.is_none());
        let (_, security) =
            pdf_manip::open_document_from_bytes(bytes, None).expect("opens with no password");
        assert!(security.is_none());
    }

    #[test]
    fn an_open_password_alone_needs_the_permissions_password_typed() {
        let spec = gen_fixtures::CORPUS[1];
        let fixture = encrypted_fixture(spec.user_password);
        assert_eq!(unprotection_refusal(&fixture.document), None);
        assert!(unprotection_needs_permissions_password(fixture.source()));

        let without = unprotected_bytes(
            fixture.source(),
            None,
            SignatureAcknowledgement::Unacknowledged,
        );
        assert!(matches!(
            without,
            Err(UnprotectError::Refused(
                UnprotectRefusal::PermissionsPasswordRequired
            ))
        ));
        // The open password is not the permissions password.
        let wrong = unprotected_bytes(
            fixture.source(),
            Some(spec.user_password),
            SignatureAcknowledgement::Unacknowledged,
        );
        assert!(matches!(
            wrong,
            Err(UnprotectError::Refused(
                UnprotectRefusal::WrongPermissionsPassword
            ))
        ));

        let bytes = unprotected_bytes(
            fixture.source(),
            Some(spec.owner_password),
            SignatureAcknowledgement::Unacknowledged,
        )
        .expect("the permissions password, typed, removes it");
        reloads_unencrypted(&bytes);
        // The session keeps the credential it was opened with.
        let security = fixture.document.security.as_ref().expect("still protected");
        assert_eq!(security.credential, Credential::User);
    }

    #[test]
    fn a_promptless_restricted_document_takes_its_permissions_password() {
        // An empty open password: lopdf decrypts it on load, it opens with
        // no prompt as the user, and only its owner may lift the restriction.
        let spec = gen_fixtures::FixtureSpec {
            file_name: "promptless.pdf",
            algorithm: gen_fixtures::Algorithm::Aes128,
            user_password: "",
            owner_password: "owner-promptless",
        };
        let mut doc = gen_fixtures::build_base_document("Promptless");
        gen_fixtures::encrypt_with_spec(&mut doc, &spec).expect("encrypt fixture");
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).expect("save fixture");
        let (base, security) =
            pdf_manip::open_document_from_bytes(&bytes, None).expect("opens without a prompt");
        let fixture = Fixture {
            document: document_from_lopdf(&base, security).expect("model"),
            base,
            bytes,
        };
        assert_eq!(
            fixture.document.security.as_ref().map(|s| s.credential),
            Some(Credential::User)
        );
        assert_eq!(unprotection_refusal(&fixture.document), None);
        assert!(unprotection_needs_permissions_password(fixture.source()));

        for wrong in [None, Some(""), Some("not-it")] {
            let refused = unprotected_bytes(
                fixture.source(),
                wrong,
                SignatureAcknowledgement::Unacknowledged,
            );
            assert!(
                matches!(refused, Err(UnprotectError::Refused(_))),
                "{wrong:?} must not remove it"
            );
        }
        let bytes = unprotected_bytes(
            fixture.source(),
            Some(spec.owner_password),
            SignatureAcknowledgement::Unacknowledged,
        )
        .expect("the permissions password removes it");
        reloads_unencrypted(&bytes);
        let text = lopdf::Document::load_mem(&bytes)
            .unwrap()
            .extract_text(&[1])
            .expect("text");
        assert!(text.contains("Promptless"), "{text:?}");
    }

    /// One page encrypted under `spec`, opened with `password`.
    fn spec_fixture(spec: &gen_fixtures::FixtureSpec, password: Option<&str>) -> Fixture {
        let mut doc = gen_fixtures::build_base_document("Empty owner");
        gen_fixtures::encrypt_with_spec(&mut doc, spec).expect("encrypt fixture");
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).expect("save fixture");
        let (base, security) =
            pdf_manip::open_document_from_bytes(&bytes, password).expect("open fixture");
        Fixture {
            document: document_from_lopdf(&base, security).expect("model"),
            base,
            bytes,
        }
    }

    #[test]
    fn an_empty_permissions_password_is_already_proven() {
        // Both passwords empty: it opens with no prompt as the user, and the
        // owner password the user would type is the empty string the web
        // never sends — so it is not asked for.
        let spec = gen_fixtures::FixtureSpec {
            file_name: "empty-both.pdf",
            algorithm: gen_fixtures::Algorithm::Aes128,
            user_password: "",
            owner_password: "",
        };
        let fixture = spec_fixture(&spec, None);
        assert_eq!(
            fixture.document.security.as_ref().map(|s| s.credential),
            Some(Credential::User)
        );
        assert_eq!(unprotection_refusal(&fixture.document), None);
        assert!(!unprotection_needs_permissions_password(fixture.source()));

        let bytes = unprotected_bytes(
            fixture.source(),
            None,
            SignatureAcknowledgement::Unacknowledged,
        )
        .expect("an empty permissions password removes it untyped");
        reloads_unencrypted(&bytes);
        let reloaded = lopdf::Document::load_mem(&bytes).unwrap();
        assert!(reloaded.trailer.get(b"Encrypt").is_err());
    }

    #[test]
    fn an_open_password_with_an_empty_permissions_password_removes_it_untyped() {
        let spec = gen_fixtures::FixtureSpec {
            file_name: "empty-owner.pdf",
            algorithm: gen_fixtures::Algorithm::Rc4_128,
            user_password: "open-only",
            owner_password: "",
        };
        let fixture = spec_fixture(&spec, Some(spec.user_password));
        assert!(!unprotection_needs_permissions_password(fixture.source()));

        let bytes = unprotected_bytes(
            fixture.source(),
            None,
            SignatureAcknowledgement::Unacknowledged,
        )
        .expect("an empty permissions password removes it untyped");
        reloads_unencrypted(&bytes);
    }

    #[test]
    fn the_owner_needs_no_password_typed() {
        let fixture = owner_fixture();
        assert!(!unprotection_needs_permissions_password(fixture.source()));
        // Whatever is passed is not asked for, so it is not checked.
        let bytes = unprotected_bytes(
            fixture.source(),
            Some("ignored"),
            SignatureAcknowledgement::Unacknowledged,
        )
        .expect("owner");
        reloads_unencrypted(&bytes);
    }

    #[test]
    fn an_unprotected_document_has_no_password_to_remove() {
        let fixture = fixture();
        assert_eq!(
            unprotection_refusal(&fixture.document),
            Some(UnprotectRefusal::NotProtected)
        );
        assert!(!unprotection_needs_permissions_password(fixture.source()));

        let result = unprotected_bytes(
            fixture.source(),
            None,
            SignatureAcknowledgement::Unacknowledged,
        );

        assert!(matches!(
            result,
            Err(UnprotectError::Refused(UnprotectRefusal::NotProtected))
        ));
    }

    #[test]
    fn unprotect_refusals_keep_their_boundary_messages() {
        assert_eq!(
            UnprotectRefusal::NotProtected.to_string(),
            "this document is not password-protected"
        );
        assert_eq!(
            UnprotectError::Refused(UnprotectRefusal::PermissionsPasswordRequired).to_string(),
            "removing the password needs its permissions password"
        );
        assert_eq!(
            UnprotectRefusal::WrongPermissionsPassword.to_string(),
            "that is not this document's permissions password"
        );
    }

    #[test]
    fn an_unsigned_protected_document_reports_no_signature_to_invalidate() {
        let fixture = owner_fixture();

        assert!(!unprotection_will_invalidate_signatures(fixture.source()).unwrap());
    }

    #[test]
    fn a_signed_protected_document_needs_the_users_yes() {
        use lopdf::dictionary;

        let spec = gen_fixtures::CORPUS[1];
        let mut doc = gen_fixtures::build_base_document("Signed and protected");
        doc.add_object(dictionary! {
            "Type" => "Sig",
            "Filter" => "Adobe.PPKLite",
            "SubFilter" => "adbe.pkcs7.detached",
        });
        gen_fixtures::encrypt_with_spec(&mut doc, &spec).expect("encrypt fixture");
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).expect("save fixture");
        let (base, security) =
            pdf_manip::open_document_from_bytes(&bytes, Some(spec.owner_password)).expect("open");
        let fixture = Fixture {
            document: document_from_lopdf(&base, security).expect("model"),
            base,
            bytes,
        };

        assert!(unprotection_will_invalidate_signatures(fixture.source()).unwrap());
        let refused = unprotected_bytes(
            fixture.source(),
            None,
            SignatureAcknowledgement::Unacknowledged,
        );
        assert!(matches!(
            refused,
            Err(UnprotectError::Save(
                SaveError::SignaturesWouldBeInvalidated
            ))
        ));

        let bytes = unprotected_bytes(
            fixture.source(),
            None,
            SignatureAcknowledgement::ProceedAndInvalidate,
        )
        .expect("acknowledged");
        assert!(!lopdf::Document::load_mem(&bytes).unwrap().is_encrypted());
    }
}

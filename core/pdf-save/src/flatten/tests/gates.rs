//! The permission and rewrite gates, asked before any save.

use super::*;

fn secured(permissions: u32, credentials: EncryptionCredentials) -> SecurityContext {
    SecurityContext {
        handler: SecurityHandler::Aes128,
        credential: Credential::User,
        credentials,
        permissions: Permissions(permissions),
    }
}

#[test]
fn a_document_withholding_content_or_annotation_changes_is_refused() {
    const MODIFY_CONTENTS: u32 = 1 << 3;
    const ANNOTATE: u32 = 1 << 5;
    for permissions in [!MODIFY_CONTENTS, !ANNOTATE] {
        let mut fixture = Fixture::with(|_| Vec::new());
        fixture.document.security = Some(secured(
            permissions,
            EncryptionCredentials::both("user", "owner"),
        ));

        let refusal = flattened_copy(fixture.source()).unwrap_err();

        assert!(
            matches!(refusal, FlattenError::ModificationDenied),
            "{refusal}"
        );
    }
}

#[test]
fn a_document_opened_with_one_password_is_refused_before_any_save() {
    let mut fixture = Fixture::with(|_| Vec::new());
    fixture.document.security = Some(secured(u32::MAX, EncryptionCredentials::user("user")));

    let refusal = flatten_refusal(&fixture.document).expect("refused");

    assert!(matches!(
        refusal,
        FlattenError::RewriteBlocked(RewriteBlocker::IncompleteCredentials)
    ));
    assert!(refusal.to_string().contains("both"));
}

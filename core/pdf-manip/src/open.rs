//! Decrypt-on-open (T-025/T-026): opens a PDF, returning a decrypted
//! `LopdfDocument` plus the `SecurityContext` used, or a clean error for a
//! missing/wrong password (spec "Open Password-Protected PDF").
//!
//! [`read_security_context`] exposes the security half on its own, for a
//! caller that holds the document open through another backend and needs the
//! permissions but not the model — see [`crate::text_extraction_is_allowed`].

use std::path::Path;

use lopdf::{Dictionary, Document as LopdfRawDocument, LoadOptions};
use pdf_document::{
    Credential, EncryptionCredentials, Permissions, SecurityContext, SecurityHandler,
};

use crate::document::LopdfDocument;
use crate::error::ManipError;

/// Opens the PDF at `path`. If it is encrypted, `credential` must be `Some`
/// with either its user or owner password — unless its user password is
/// empty, which opens with `None` (see below). The returned `SecurityContext`
/// records the authenticated role and the one known password. This is enough
/// for incremental saves; use [`open_document_with_passwords`] before an
/// encrypted full rewrite so both PDF password roles can be preserved.
///
/// Wrong passwords and missing-password-on-encrypted-document both return a
/// clean `Err`, never a panic and never a partial/garbled document (spec
/// "Open Password-Protected PDF" — wrong-password scenario).
///
/// A document with an **empty user password** opens with `credential: None`
/// and still reports its `SecurityContext` (user role, empty user password),
/// so its `/P` restrictions reach every gate — the same context
/// [`read_security_context`] reports.
///
/// Implementation note (lopdf 0.44 gotcha): `Document::load(path)` on an
/// *encrypted* file does NOT populate `objects` beyond the `/Encrypt`
/// dictionary itself — `load_encrypted_document` early-returns as soon as it
/// determines no password is available, before unpacking any raw object
/// bytes (see `reader.rs`). A later `doc.decrypt(password)` on that same
/// handle is therefore a no-op that still reports success, silently
/// producing a "decrypted" document with zero pages. The only way to get a
/// fully populated, decrypted `Document` is `load_with_options` with the
/// password supplied up front (as `gen-fixtures`' own tests already do), so
/// this function uses a cheap unauthenticated `load()` purely to read the
/// still-encrypted `/Encrypt` dictionary (handler/permissions) and probe
/// which credential kind matches, then performs the real, fully-decrypting
/// load via `load_with_options` for the document it actually returns.
pub fn open_document(
    path: &Path,
    credential: Option<&str>,
) -> Result<(LopdfDocument, Option<SecurityContext>), ManipError> {
    open_probed(
        LopdfRawDocument::load(path)?,
        credential,
        admit_any,
        |password| load_decrypted(path, password),
    )
}

/// Opens an encrypted PDF after independently verifying both its user and
/// owner passwords. The resulting context can safely take either writer path,
/// including a full rewrite that recreates the encryption dictionary.
///
/// A truly unencrypted document is opened normally and returns no security
/// context. One whose user password is empty opens without a prompt but is
/// still encrypted: both passwords are verified against it all the same, and
/// it returns the same owner context carrying both credentials.
///
/// Both passwords are checked before loading so a typo cannot become a silent
/// security-policy change at save time.
pub fn open_document_with_passwords(
    path: &Path,
    user_password: &str,
    owner_password: &str,
) -> Result<(LopdfDocument, Option<SecurityContext>), ManipError> {
    open_probed_with_passwords(
        LopdfRawDocument::load(path)?,
        user_password,
        owner_password,
        |password| load_decrypted(path, password),
    )
}

/// The shared body of [`open_document`] and [`open_document_from_bytes`],
/// given the unauthenticated probe each loaded and the fully decrypting load
/// each performs for a document that is still encrypted.
///
/// `admit` sees the resolved security context before the decrypting load
/// runs and may refuse the open with its own error — the import-source gate
/// uses it; the plain opens pass [`admit_any`].
fn open_probed(
    probe: LopdfRawDocument,
    credential: Option<&str>,
    admit: impl FnOnce(Option<&SecurityContext>) -> Result<(), ManipError>,
    load_decrypted: impl FnOnce(&str) -> Result<LopdfRawDocument, ManipError>,
) -> Result<(LopdfDocument, Option<SecurityContext>), ManipError> {
    if !probe.is_encrypted() {
        let security = unlocked_security(&probe, credential)?;
        admit(security.as_ref())?;
        return Ok((LopdfDocument(probe), security));
    }

    let password = credential.ok_or(ManipError::PasswordRequired)?;
    let security = security_from_encrypt_dict(&probe, password)?;
    admit(Some(&security))?;
    let doc = load_decrypted(password)?;

    Ok((LopdfDocument(doc), Some(security)))
}

/// The `admit` of an open that applies no gate of its own.
fn admit_any(_: Option<&SecurityContext>) -> Result<(), ManipError> {
    Ok(())
}

/// The shared body of [`open_document_with_passwords`] and
/// [`open_document_with_passwords_from_bytes`], given the probe each loaded
/// and the fully decrypting load each performs.
fn open_probed_with_passwords(
    probe: LopdfRawDocument,
    user_password: &str,
    owner_password: &str,
    load_decrypted: impl FnOnce(&str) -> Result<LopdfRawDocument, ManipError>,
) -> Result<(LopdfDocument, Option<SecurityContext>), ManipError> {
    if !probe.is_encrypted() {
        let security = unlocked_security_with_passwords(&probe, user_password, owner_password)?;
        return Ok((LopdfDocument(probe), security));
    }

    verify_both_passwords(&probe, user_password, owner_password)?;

    let (handler, permissions) = encryption_settings(&probe)?;
    let doc = load_decrypted(owner_password)?;

    Ok((
        LopdfDocument(doc),
        Some(SecurityContext {
            handler,
            credential: Credential::Owner,
            credentials: EncryptionCredentials::both(user_password, owner_password),
            permissions,
        }),
    ))
}

/// Checks each password against its own role in `doc`'s `/Encrypt`; either
/// one failing is [`ManipError::WrongPassword`]. The one place a dual-password
/// open is verified, whether `doc` is the probe itself or a [`relocked`]
/// stand-in for one lopdf already unlocked.
fn verify_both_passwords(
    doc: &LopdfRawDocument,
    user_password: &str,
    owner_password: &str,
) -> Result<(), ManipError> {
    if doc.authenticate_user_password(user_password).is_err()
        || doc.authenticate_owner_password(owner_password).is_err()
    {
        return Err(ManipError::WrongPassword);
    }
    Ok(())
}

/// What a caller hands over to open a PDF from bytes: nothing, one password
/// (user or owner — the document decides which it matches), or both.
///
/// A session that opens the same bytes twice — once through lopdf for the
/// model, once through a renderer for pixels — has to give the renderer a
/// password that opens them too. [`OpenCredentials::render_password`] is that
/// choice, made once here instead of in every facade.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenCredentials {
    /// No password: enough for an unencrypted document or one whose user
    /// password is empty, and refused with [`ManipError::PasswordRequired`]
    /// by any other encrypted one.
    NoPassword,
    /// One password, matched against the user and then the owner password.
    Password(String),
    /// Both passwords, each verified against its own role — required before
    /// an encrypted full rewrite (see [`open_document_with_passwords`]).
    UserAndOwner { user: String, owner: String },
}

impl From<Option<String>> for OpenCredentials {
    fn from(password: Option<String>) -> Self {
        password.map_or(Self::NoPassword, Self::Password)
    }
}

impl OpenCredentials {
    /// The password a renderer must be given to open the same bytes.
    ///
    /// With both passwords it is the owner one: the lopdf side decrypts with
    /// the owner password and records an owner credential, so the renderer
    /// is opened under the same role the model was. Any password is passed
    /// on even for an unencrypted document, which a renderer ignores.
    pub fn render_password(&self) -> Option<&str> {
        match self {
            Self::NoPassword => None,
            Self::Password(password) => Some(password),
            Self::UserAndOwner { owner, .. } => Some(owner),
        }
    }

    /// Owned [`Self::render_password`], for a session that keeps it to
    /// reopen the renderer later.
    pub fn into_render_password(self) -> Option<String> {
        match self {
            Self::NoPassword => None,
            Self::Password(password) => Some(password),
            Self::UserAndOwner { owner, .. } => Some(owner),
        }
    }
}

/// Opens `bytes` with whichever credentials the caller has: dispatches to
/// [`open_document_from_bytes`] or [`open_document_with_passwords_from_bytes`]
/// and returns exactly what that function does.
pub fn open_document_with_credentials_from_bytes(
    bytes: &[u8],
    credentials: &OpenCredentials,
) -> Result<(LopdfDocument, Option<SecurityContext>), ManipError> {
    match credentials {
        OpenCredentials::NoPassword => open_document_from_bytes(bytes, None),
        OpenCredentials::Password(password) => open_document_from_bytes(bytes, Some(password)),
        OpenCredentials::UserAndOwner { user, owner } => {
            open_document_with_passwords_from_bytes(bytes, user, owner)
        }
    }
}

/// Reads a document's [`SecurityContext`] without decrypting it — the probe
/// half of [`open_document`], on its own.
///
/// This exists for a caller that already has the document open through
/// another backend and needs nothing from lopdf but the security policy: the
/// GTK4 shell renders through pdfium and never builds an lopdf model, yet
/// still has to honour the text-extraction permission (see
/// [`crate::text_extraction_is_allowed`]). It skips the second, fully
/// decrypting load that [`open_document`] performs, so an encrypted document
/// costs only the cheap unauthenticated probe.
///
/// Unlike [`open_document`], a `None` credential is not an error: an
/// encrypted document is probed with the empty user password, which is
/// exactly how the common "opens without any prompt, but forbids copying"
/// document authenticates. A document that genuinely needs a password still
/// reports [`ManipError::WrongPassword`] — pass the same password the
/// document was opened with.
pub fn read_security_context(
    path: &Path,
    credential: Option<&str>,
) -> Result<Option<SecurityContext>, ManipError> {
    let probe = LopdfRawDocument::load(path)?;
    security_from_probe(&probe, credential)
}

/// Bytes-based equivalent of [`read_security_context`] — for a shell holding
/// a byte buffer (Android/iOS, or the GTK4 shell's compiled-in samples)
/// rather than a path.
pub fn read_security_context_from_bytes(
    bytes: &[u8],
    credential: Option<&str>,
) -> Result<Option<SecurityContext>, ManipError> {
    let probe = LopdfRawDocument::load_mem(bytes)?;
    security_from_probe(&probe, credential)
}

/// Resolves a loaded probe's security state, whichever of lopdf's two shapes
/// it arrived in.
///
/// A probe of an encrypted document normally still carries its `/Encrypt`
/// dictionary, because the unauthenticated load stops before decrypting
/// anything. There is one exception: when the document's **user password is
/// empty**, that load already succeeds, so lopdf decrypts the whole document
/// in place, records the derived state in `Document::encryption_state`, and
/// *removes* `/Encrypt` from the trailer (see `reader.rs`'s
/// `load_encrypted_document`). Such a document then looks unencrypted to
/// `is_encrypted()` while still carrying real permissions — and "opens
/// without a prompt, but forbids copying" is the single most common shape of
/// restricted PDF in the wild, so the gate reads the recovered state instead
/// of waving it through.
fn security_from_probe(
    probe: &LopdfRawDocument,
    credential: Option<&str>,
) -> Result<Option<SecurityContext>, ManipError> {
    if probe.is_encrypted() {
        return security_from_encrypt_dict(probe, credential.unwrap_or("")).map(Some);
    }

    unlocked_security(probe, credential)
}

/// Builds the context for a document lopdf already unlocked with the empty
/// user password (see [`security_from_probe`]): its `/Encrypt` dictionary is
/// gone, but the decoded state carries the same handler and `/P` bits.
///
/// The credential is `User` because that is what an open with no password
/// supplied *is* — the same access level pdfium grants such a document. An
/// owner-password holder who wants the owner's bypass has to present it;
/// [`unlocked_security`] then checks it against a rebuilt `/Encrypt` and
/// swaps in the role it authenticates, keeping this handler and `/P`.
fn security_from_unlocked_state(
    state: &lopdf::EncryptionState,
) -> Result<SecurityContext, ManipError> {
    // Which `/CF` entry names the cipher: the one the string filter points
    // at, else the stream filter's, else `StdCF` — the entry
    // [`security_handler_from_dict`] reads. lopdf's map holds only declared
    // `/CF` entries, so `/StrF /Identity` (strings in the clear) or a filter
    // left to its default would otherwise find nothing and refuse a document
    // the password path opens.
    let filters = state.crypt_filters();
    let crypt_filter_method = filters
        .get(state.default_string_filter())
        .or_else(|| filters.get(state.default_stream_filter()))
        .or_else(|| filters.get(b"StdCF".as_slice()))
        .map(|filter| filter.method().to_vec());

    Ok(SecurityContext {
        handler: security_handler(state.version(), crypt_filter_method.as_deref())?,
        credential: Credential::User,
        credentials: EncryptionCredentials::user(""),
        permissions: Permissions(state.permissions().bits() as u32),
    })
}

/// The security context of a probe that `is_encrypted()` calls plain, for an
/// open that was given at most one password.
///
/// `None` only when the document really is unencrypted. A document lopdf
/// already unlocked with the empty user password (see [`security_from_probe`])
/// is still restricted by its `/P`, so an open must report it exactly as
/// [`read_security_context`] does — otherwise every permission gate
/// downstream would treat the most common shape of restricted PDF as
/// unrestricted.
///
/// A non-empty password is checked against the recovered `/O` and `/U`, the
/// same as for any other encrypted document: the owner password lifts the
/// restrictions, anything else is [`ManipError::WrongPassword`].
fn unlocked_security(
    probe: &LopdfRawDocument,
    credential: Option<&str>,
) -> Result<Option<SecurityContext>, ManipError> {
    let Some(state) = probe.encryption_state.as_ref() else {
        return Ok(None);
    };
    let unlocked = security_from_unlocked_state(state)?;

    match credential {
        None | Some("") => Ok(Some(unlocked)),
        Some(password) => {
            // Only the password is checked against the stand-in. The handler
            // already came from `state`; going through
            // `security_from_encrypt_dict` would re-derive it from `/CF/StdCF`
            // alone and refuse a filter with any other name before the
            // password is even looked at.
            let (credential, credentials) = resolve_credential(&relocked(probe, state)?, password)?;
            Ok(Some(SecurityContext {
                credential,
                credentials,
                ..unlocked
            }))
        }
    }
}

/// [`unlocked_security`] for an open that was given both passwords: each is
/// verified against its own role, then the context carries both — what an
/// encrypted full rewrite needs to re-apply the same protection.
fn unlocked_security_with_passwords(
    probe: &LopdfRawDocument,
    user_password: &str,
    owner_password: &str,
) -> Result<Option<SecurityContext>, ManipError> {
    let Some(state) = probe.encryption_state.as_ref() else {
        return Ok(None);
    };
    verify_both_passwords(&relocked(probe, state)?, user_password, owner_password)?;

    Ok(Some(SecurityContext {
        credential: Credential::Owner,
        credentials: EncryptionCredentials::both(user_password, owner_password),
        ..security_from_unlocked_state(state)?
    }))
}

/// Whether `password` is the permissions (owner) password of `document`, a
/// document already open — whichever credential opened it.
///
/// Checked against the encryption lopdf recovered when it decrypted the
/// document (its `encryption_state` and the trailer's `/ID`), so it needs
/// neither the original bytes nor a second parse, and it covers the
/// promptless shape too: a document lopdf unlocked with the empty user
/// password, whose `/Encrypt` is already gone. `false` for a document that
/// carries no encryption. The password is only compared, never kept.
pub fn authenticates_owner_password(document: &LopdfDocument, password: &str) -> bool {
    let document = document.as_lopdf();
    if document.is_encrypted() {
        return document.authenticate_owner_password(password).is_ok();
    }
    let Some(state) = document.encryption_state.as_ref() else {
        return false;
    };
    relocked(document, state)
        .is_ok_and(|stand_in| stand_in.authenticate_owner_password(password).is_ok())
}

/// A stand-in that carries only what lopdf's password checks read — the
/// `/Encrypt` dictionary re-encoded from `state` and the trailer's `/ID` —
/// so a password can be verified against a document lopdf already unlocked
/// and stripped of `/Encrypt`, without cloning its objects.
fn relocked(
    probe: &LopdfRawDocument,
    state: &lopdf::EncryptionState,
) -> Result<LopdfRawDocument, ManipError> {
    let encrypt = state
        .encode()
        .map_err(|_| ManipError::UnsupportedSecurityHandler)?;

    let mut relocked = LopdfRawDocument::new();
    let encrypt_id = relocked.add_object(encrypt);
    relocked.trailer.set("Encrypt", encrypt_id);
    if let Ok(file_id) = probe.trailer.get(b"ID") {
        relocked.trailer.set("ID", file_id.clone());
    }
    Ok(relocked)
}

/// Reads an already-loaded, still-encrypted probe's `/Encrypt` dictionary and
/// resolves which credential role `password` authenticates.
///
/// The single-password open paths and [`read_security_context`] share this
/// for a probe that still carries `/Encrypt`. A probe lopdf already unlocked
/// goes through [`unlocked_security`] instead; both resolve the password with
/// [`resolve_credential`]. The caller must have established that `probe` is
/// encrypted.
fn security_from_encrypt_dict(
    probe: &LopdfRawDocument,
    password: &str,
) -> Result<SecurityContext, ManipError> {
    let (handler, permissions) = encryption_settings(probe)?;
    let (credential, credentials) = resolve_credential(probe, password)?;

    Ok(SecurityContext {
        handler,
        credential,
        credentials,
        permissions,
    })
}

/// Which role `password` authenticates against `doc`'s `/Encrypt`: the owner
/// first, so a password that is both wins the owner's bypass, then the user;
/// anything else is [`ManipError::WrongPassword`]. The one place a single
/// password is mapped to a role and its credentials.
fn resolve_credential(
    doc: &LopdfRawDocument,
    password: &str,
) -> Result<(Credential, EncryptionCredentials), ManipError> {
    if doc.authenticate_owner_password(password).is_ok() {
        Ok((Credential::Owner, EncryptionCredentials::owner(password)))
    } else if doc.authenticate_user_password(password).is_ok() {
        Ok((Credential::User, EncryptionCredentials::user(password)))
    } else {
        Err(ManipError::WrongPassword)
    }
}

/// Reads the handler and raw permission bitmask out of an encrypted probe's
/// `/Encrypt` dictionary.
fn encryption_settings(
    probe: &LopdfRawDocument,
) -> Result<(SecurityHandler, Permissions), ManipError> {
    let encrypt_dict = probe
        .get_encrypted()
        .map_err(|_| ManipError::UnsupportedSecurityHandler)?;
    Ok((
        security_handler_from_dict(encrypt_dict)?,
        permissions_from_dict(encrypt_dict),
    ))
}

fn load_decrypted(path: &Path, password: &str) -> Result<LopdfRawDocument, ManipError> {
    LopdfRawDocument::load_with_options(path, LoadOptions::with_password(password)).map_err(|err| {
        match err {
            lopdf::Error::Decryption(_) | lopdf::Error::InvalidPassword => {
                ManipError::WrongPassword
            }
            other => ManipError::Lopdf(other),
        }
    })
}

/// Bytes-based equivalent of [`open_document`] — the **canonical**
/// cross-platform entrypoint (spec delta "FileAccessPort"): Android (Storage
/// Access Framework) and iOS (security-scoped bookmarks) never hand a shell a
/// plain filesystem path, only a byte stream. `open_document`'s path-based
/// contract remains as a convenience solely for the GTK4 shell, which bypasses
/// the FFI boundary and can read its own files with `std::fs` directly.
///
/// Same gotcha as the path-based loader (see `open_document`'s doc comment):
/// a cheap unauthenticated `load_mem` probes the still-encrypted `/Encrypt`
/// dictionary and which credential kind matches, then the real, fully
/// decrypting load goes through `load_mem_with_options` with the password
/// supplied up front.
pub fn open_document_from_bytes(
    bytes: &[u8],
    credential: Option<&str>,
) -> Result<(LopdfDocument, Option<SecurityContext>), ManipError> {
    open_probed(
        LopdfRawDocument::load_mem(bytes)?,
        credential,
        admit_any,
        |password| load_decrypted_from_bytes(bytes, password),
    )
}

/// [`open_document_from_bytes`] behind a gate: `admit` sees the security
/// context before the decrypting load runs, and an `Err` from it is returned
/// as is — the import-source permission check (see
/// [`crate::open_import_source_from_bytes`]).
///
/// Errors are exactly those of [`read_security_context_from_bytes`] followed
/// by [`open_document_from_bytes`], with the bytes parsed one time fewer: a
/// `None` credential is resolved as the empty password, the way the probe
/// does, so a document that needs a password reports
/// [`ManipError::WrongPassword`] rather than [`ManipError::PasswordRequired`].
/// (lopdf's unauthenticated load already unlocks any document the empty
/// password opens, so on a probe that is still encrypted it never matches.)
pub(crate) fn open_document_from_bytes_admitted(
    bytes: &[u8],
    credential: Option<&str>,
    admit: impl FnOnce(Option<&SecurityContext>) -> Result<(), ManipError>,
) -> Result<(LopdfDocument, Option<SecurityContext>), ManipError> {
    open_probed(
        LopdfRawDocument::load_mem(bytes)?,
        Some(credential.unwrap_or("")),
        admit,
        |password| load_decrypted_from_bytes(bytes, password),
    )
}

/// Bytes-based equivalent of [`open_document_with_passwords`] — see that
/// function's doc comment; used before an encrypted full rewrite so both PDF
/// password roles can be preserved when the caller only has a byte buffer
/// (Android/iOS), not a path.
pub fn open_document_with_passwords_from_bytes(
    bytes: &[u8],
    user_password: &str,
    owner_password: &str,
) -> Result<(LopdfDocument, Option<SecurityContext>), ManipError> {
    open_probed_with_passwords(
        LopdfRawDocument::load_mem(bytes)?,
        user_password,
        owner_password,
        |password| load_decrypted_from_bytes(bytes, password),
    )
}

fn load_decrypted_from_bytes(bytes: &[u8], password: &str) -> Result<LopdfRawDocument, ManipError> {
    LopdfRawDocument::load_mem_with_options(bytes, LoadOptions::with_password(password)).map_err(
        |err| match err {
            lopdf::Error::Decryption(_) | lopdf::Error::InvalidPassword => {
                ManipError::WrongPassword
            }
            other => ManipError::Lopdf(other),
        },
    )
}

/// Maps the `/Encrypt` dictionary's `/V` (and, for `/V 4`, its crypt
/// filter's `/CFM`) to `pdf_document::SecurityHandler`. Only the two
/// handlers covered by Batch 0's encrypted-PDF corpus are recognized — RC4
/// (`/V` 1 or 2) and AES-128 (`/V 4`, `StdCF`/`AESV2`); anything else is
/// `UnsupportedSecurityHandler` until a future batch extends this (AES-256,
/// `/V 5`, is mapped for forward-compatibility with `SecurityHandler`'s
/// `#[non_exhaustive]` variant, though no fixture exercises it yet).
fn security_handler_from_dict(encrypt: &Dictionary) -> Result<SecurityHandler, ManipError> {
    let version = encrypt
        .get(b"V")
        .and_then(|o| o.as_i64())
        .map_err(|_| ManipError::UnsupportedSecurityHandler)?;

    let crypt_filter_method = encrypt
        .get(b"CF")
        .and_then(|o| o.as_dict())
        .and_then(|cf| cf.get(b"StdCF"))
        .and_then(|o| o.as_dict())
        .and_then(|std_cf| std_cf.get(b"CFM"))
        .and_then(|o| o.as_name())
        .ok();

    security_handler(version, crypt_filter_method)
}

/// Maps an `/Encrypt` `/V` (plus, for `/V 4`, its crypt filter's `/CFM`) to a
/// [`SecurityHandler`]. Shared by the dictionary reader above and the
/// already-unlocked path, which recovers the same two facts from lopdf's
/// decoded `EncryptionState`.
fn security_handler(
    version: i64,
    crypt_filter_method: Option<&[u8]>,
) -> Result<SecurityHandler, ManipError> {
    match version {
        1 | 2 => Ok(SecurityHandler::Rc4_128),
        4 => match crypt_filter_method {
            Some(b"AESV2") => Ok(SecurityHandler::Aes128),
            Some(b"V2") => Ok(SecurityHandler::Rc4_128),
            _ => Err(ManipError::UnsupportedSecurityHandler),
        },
        5 => Ok(SecurityHandler::Aes256),
        _ => Err(ManipError::UnsupportedSecurityHandler),
    }
}

/// Reads the raw `/P` permission bitmask into `pdf_document::Permissions`
/// (bit semantics are owned by this crate per `security.rs`'s doc comment;
/// `pdf_document` stores the raw value only).
fn permissions_from_dict(encrypt: &Dictionary) -> Permissions {
    let raw = encrypt.get(b"P").and_then(|o| o.as_i64()).unwrap_or(0);
    Permissions((raw as i32) as u32)
}

//! The `Engine`'s signing surface (B26 T-277): `pdf-ffi`'s
//! `open_signing_certificate`, `signing_refusal` and `sign_to_bytes`, with
//! the web's placement of a visible signature.
//!
//! The rules live in [`crate::model`]'s sign module. The unlocked
//! certificate stays in the engine, addressed by an id like a document, so
//! its private key never crosses to JavaScript; the password is used once to
//! unlock it and is not kept.

use pdf_sign::CertificateSourcePort;
use wasm_bindgen::prelude::*;

use super::{js_error, Engine};
use crate::dto::OpenedCertificate;
use crate::error::{EngineError, ErrorKind};
use crate::model::{open_signing_certificate, signing_identities, SignatureRequest};

#[wasm_bindgen]
impl Engine {
    /// Unlocks the `.pfx`/`.p12` file in `bytes` with `password` and keeps
    /// it under a new id. Refused with `WrongPassword` (which covers a file
    /// that is not PKCS#12) and `UnsupportedOperation` (the file opens and
    /// cannot sign; the message says why).
    #[wasm_bindgen(js_name = openSigningCertificate)]
    pub fn open_signing_certificate(
        &mut self,
        bytes: Vec<u8>,
        password: String,
    ) -> Result<OpenedCertificate, JsValue> {
        let source = open_signing_certificate(&bytes, &password).map_err(js_error)?;
        drop(password);
        let identities = signing_identities(&source);
        let id = self.next_certificate;
        self.next_certificate = self.next_certificate.wrapping_add(1);
        self.certificates.insert(id, source);
        Ok(OpenedCertificate::new(id, identities))
    }

    /// Drops an unlocked certificate and its keys. `false` when `id` holds
    /// nothing.
    #[wasm_bindgen(js_name = closeSigningCertificate)]
    pub fn close_signing_certificate(&mut self, id: u32) -> bool {
        self.certificates.remove(&id).is_some()
    }

    /// Why the document cannot be signed, as the core's clause, or
    /// `undefined` when it can.
    #[wasm_bindgen(js_name = signingRefusal)]
    pub fn signing_refusal(&self, doc: u32) -> Result<Option<String>, JsValue> {
        self.document(doc)
            .map(|open| open.model.signing_refusal().map(str::to_string))
            .map_err(js_error)
    }

    /// The document signed as `identityId` from certificate `certificate`,
    /// as the bytes of a new file: every pending edit saved in first, the
    /// signature appended. `rect` is `x, y, width, height` in PDF points on
    /// page `pageIndex`, or empty for an invisible signature; `lines` is
    /// what the visible box says. The session is untouched.
    ///
    /// Refused with `EditNotPermitted` (see `signingRefusal`),
    /// `PageIndexOutOfBounds`, `SignaturesWouldBeInvalidated` (the pending
    /// edits would break a signature the file carries), `SaveFailed`, and
    /// `UnsupportedOperation` for the rest, in `pdf-ffi`'s words.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = signToBytes)]
    pub fn sign_to_bytes(
        &self,
        doc: u32,
        certificate: u32,
        identity_id: String,
        page_index: u32,
        rect: Vec<f32>,
        lines: Vec<String>,
        reason: Option<String>,
        location: Option<String>,
    ) -> Result<Vec<u8>, JsValue> {
        let open = self.document(doc).map_err(js_error)?;
        let source: &dyn CertificateSourcePort =
            self.certificates.get(&certificate).ok_or_else(|| {
                js_error(EngineError::new(
                    ErrorKind::UnsupportedOperation,
                    "the certificate is no longer open",
                ))
            })?;
        let rect = match rect.as_slice() {
            [] => None,
            [x, y, width, height] => Some([*x, *y, *width, *height]),
            _ => {
                return Err(js_error(EngineError::new(
                    ErrorKind::UnsupportedOperation,
                    "the signature box has no area",
                )))
            }
        };
        let request = SignatureRequest {
            page_index,
            rect,
            lines,
            reason,
            location,
        };
        open.model
            .signed_bytes(
                open.render_password.as_deref(),
                source,
                &identity_id,
                &request,
            )
            .map_err(js_error)
    }
}

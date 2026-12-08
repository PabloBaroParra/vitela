//! The `Engine`'s signatures surface (B26 T-279): every signature the open
//! document carries, verified offline against the certificates the person
//! trusts, and the description of a certificate they import into that list.
//!
//! The rules live in [`crate::model`]'s signatures module and in
//! `pdf_sign::verify_signatures`; this is the JavaScript boundary. The trust
//! list is the shell's (it keeps it); it crosses on every read as one
//! buffer of DER certificates and their lengths.

use pdf_save::Clock as _;
use wasm_bindgen::prelude::*;

use super::{js_error, Engine};
use crate::dto::{CertificateDescription, SignaturesRead};
use crate::model::{describe_certificate as describe, split_certificates};

#[wasm_bindgen]
impl Engine {
    /// Every signature of the file as opened (pending edits are not part of
    /// what is checked; `pendingEdits` says when there are some), each
    /// signer checked against the trusted certificates: `trustedDer` holds
    /// them back to back, `trustedLengths` measures each. Certificates that
    /// do not parse are ignored. Checked at the browser's `Date.now()`, the
    /// time a claimed signing time is held against. Read-only.
    ///
    /// Refused with `UnsupportedOperation` when the file's signatures cannot
    /// be read at all.
    #[wasm_bindgen(js_name = readSignatures)]
    pub fn read_signatures(
        &self,
        doc: u32,
        trusted_der: Vec<u8>,
        trusted_lengths: Vec<u32>,
    ) -> Result<SignaturesRead, JsValue> {
        let trusted = split_certificates(&trusted_der, &trusted_lengths);
        // `SystemClock` reads `Date.now()` on wasm32, never `SystemTime`.
        let now = i64::try_from(pdf_save::SystemClock.unix_seconds()).unwrap_or(i64::MAX);
        self.document(doc)
            .and_then(|open| open.model.signatures(&trusted, now))
            .map(SignaturesRead::from)
            .map_err(js_error)
    }
}

/// The DER X.509 certificate in `der`, described for a trust list, or
/// `undefined` when it is not one.
#[wasm_bindgen(js_name = describeCertificate)]
pub fn describe_certificate(der: Vec<u8>) -> Option<CertificateDescription> {
    describe(&der).map(CertificateDescription::from)
}

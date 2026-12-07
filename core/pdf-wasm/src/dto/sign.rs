//! What `Engine`'s signing surface hands to JavaScript (B26 T-277).

use wasm_bindgen::prelude::*;

use crate::model::SigningIdentityView;

/// A certificate `Engine.openSigningCertificate` unlocked, held by the
/// engine under `id` until `closeSigningCertificate`. Its identities are
/// three parallel lists, one entry per identity.
#[wasm_bindgen]
#[derive(Debug)]
pub struct OpenedCertificate {
    id: u32,
    identity_ids: Vec<String>,
    display_names: Vec<String>,
    signer_names: Vec<String>,
}

impl OpenedCertificate {
    pub(crate) fn new(id: u32, identities: Vec<SigningIdentityView>) -> Self {
        let mut opened = OpenedCertificate {
            id,
            identity_ids: Vec::with_capacity(identities.len()),
            display_names: Vec::with_capacity(identities.len()),
            signer_names: Vec::with_capacity(identities.len()),
        };
        for identity in identities {
            opened.identity_ids.push(identity.id);
            opened.display_names.push(identity.display_name);
            opened.signer_names.push(identity.signer_name);
        }
        opened
    }
}

#[wasm_bindgen]
impl OpenedCertificate {
    /// What `signToBytes` and `closeSigningCertificate` name it by.
    #[wasm_bindgen(getter)]
    pub fn id(&self) -> u32 {
        self.id
    }

    /// Each identity's id, passed back to `signToBytes`. Empty for a file
    /// that holds only certificates.
    #[wasm_bindgen(getter, js_name = identityIds)]
    pub fn identity_ids(&self) -> Vec<String> {
        self.identity_ids.clone()
    }

    /// Each identity's PKCS#12 alias (`pdf-ffi`'s `display_name`).
    #[wasm_bindgen(getter, js_name = displayNames)]
    pub fn display_names(&self) -> Vec<String> {
        self.display_names.clone()
    }

    /// Each identity's certificate common name: who a visible signature
    /// says signed.
    #[wasm_bindgen(getter, js_name = signerNames)]
    pub fn signer_names(&self) -> Vec<String> {
        self.signer_names.clone()
    }
}

//! What `Engine.restackOffer` hands to JavaScript.

use pdf_edit::{RestackOffer, RestackRefusal};
use wasm_bindgen::prelude::*;

use crate::error::ErrorKind;

/// Why a selection cannot go each way in the order its page paints things:
/// the `name` the refused edit's error would have, `undefined` where it can.
#[wasm_bindgen]
pub struct RestackOfferEntry {
    offer: RestackOffer,
}

impl From<RestackOffer> for RestackOfferEntry {
    fn from(offer: RestackOffer) -> Self {
        RestackOfferEntry { offer }
    }
}

#[wasm_bindgen]
impl RestackOfferEntry {
    #[wasm_bindgen(getter)]
    pub fn forward(&self) -> Option<String> {
        name(self.offer[0])
    }

    #[wasm_bindgen(getter)]
    pub fn backward(&self) -> Option<String> {
        name(self.offer[1])
    }

    #[wasm_bindgen(getter, js_name = toFront)]
    pub fn to_front(&self) -> Option<String> {
        name(self.offer[2])
    }

    #[wasm_bindgen(getter, js_name = toBack)]
    pub fn to_back(&self) -> Option<String> {
        name(self.offer[3])
    }
}

/// `offer` is in `pdf_document::Restack::ALL`'s order.
fn name(one: Result<(), RestackRefusal>) -> Option<String> {
    let refusal = one.err()?;
    Some(ErrorKind::RestackRefused(refusal).name().to_string())
}

//! What `Engine.transformOffer` hands to JavaScript.

use wasm_bindgen::prelude::*;

use crate::error::ErrorKind;
use crate::model::TransformOffer;

/// Whether a selection can be mirrored and turned, and how one image alone
/// lies on its page.
#[wasm_bindgen]
pub struct TransformOfferEntry {
    offer: TransformOffer,
}

impl From<TransformOffer> for TransformOfferEntry {
    fn from(offer: TransformOffer) -> Self {
        TransformOfferEntry { offer }
    }
}

#[wasm_bindgen]
impl TransformOfferEntry {
    /// The `name` the refused edit's error would have, `undefined` where it
    /// can be, or where only trying tells.
    #[wasm_bindgen(getter)]
    pub fn refusal(&self) -> Option<String> {
        let block = self.offer.refusal?;
        Some(ErrorKind::TransformRefused(block).name().to_string())
    }

    /// In degrees clockwise as the page is drawn, over -180 and up to 180;
    /// `undefined` for anything but one image.
    #[wasm_bindgen(getter)]
    pub fn angle(&self) -> Option<f64> {
        self.offer.angle
    }

    /// Whether other proportions would slant that image.
    #[wasm_bindgen(getter)]
    pub fn oblique(&self) -> bool {
        self.offer.oblique
    }
}

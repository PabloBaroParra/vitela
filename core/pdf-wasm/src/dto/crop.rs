//! What `Engine.cropOffer` hands to JavaScript.

use wasm_bindgen::prelude::*;

use crate::error::ErrorKind;
use crate::model::CropOffer;

/// Whether an image can be cropped, and how it is now.
#[wasm_bindgen]
pub struct CropOfferEntry {
    offer: CropOffer,
}

impl From<CropOffer> for CropOfferEntry {
    fn from(offer: CropOffer) -> Self {
        CropOfferEntry { offer }
    }
}

#[wasm_bindgen]
impl CropOfferEntry {
    /// The `name` the refused edit's error would have, `undefined` where the
    /// image can be cropped.
    #[wasm_bindgen(getter)]
    pub fn refusal(&self) -> Option<String> {
        let refusal = self.offer.refusal?;
        Some(ErrorKind::CropRefused(refusal).name().to_string())
    }

    /// `[left, top, right, bottom]`: how much is hidden on each side as the
    /// page is drawn, in points along the image's own edge.
    #[wasm_bindgen(getter)]
    pub fn hidden(&self) -> Vec<f64> {
        self.offer.hidden.to_vec()
    }

    /// `[x, y, …]` in PDF points: the corners of the whole image, hidden
    /// parts included, from the one drawn at the top left on clockwise;
    /// `undefined` where they cannot be told.
    #[wasm_bindgen(getter)]
    pub fn corners(&self) -> Option<Vec<f64>> {
        let corners = self.offer.corners?;
        Some(corners.into_iter().flat_map(|(x, y)| [x, y]).collect())
    }

    /// The part of its width, and of its height, that has to stay in sight.
    #[wasm_bindgen(getter)]
    pub fn least(&self) -> f64 {
        self.offer.least
    }
}

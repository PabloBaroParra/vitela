//! The value `imagesToPdf` hands to JavaScript.

use wasm_bindgen::prelude::*;

use crate::model::ImagesToPdfOutcome;

/// What making a PDF of images came to: the PDF (`takeBytes`), or the
/// position of the image the core could not read (`unreadableIndex`, with
/// the core's `reason`), or that the batch needs more memory than the core
/// allows (`tooLarge`); in either refusal nothing was made.
#[wasm_bindgen]
pub struct ImagesToPdfResult {
    bytes: Vec<u8>,
    unreadable_index: Option<u32>,
    reason: Option<String>,
    too_large: bool,
}

impl From<ImagesToPdfOutcome> for ImagesToPdfResult {
    fn from(outcome: ImagesToPdfOutcome) -> Self {
        match outcome {
            ImagesToPdfOutcome::Created(bytes) => ImagesToPdfResult {
                bytes,
                unreadable_index: None,
                reason: None,
                too_large: false,
            },
            ImagesToPdfOutcome::Unreadable { index, reason } => ImagesToPdfResult {
                bytes: Vec::new(),
                unreadable_index: Some(index),
                reason: Some(reason),
                too_large: false,
            },
            ImagesToPdfOutcome::TooLarge => ImagesToPdfResult {
                bytes: Vec::new(),
                unreadable_index: None,
                reason: None,
                too_large: true,
            },
        }
    }
}

#[wasm_bindgen]
impl ImagesToPdfResult {
    /// The zero-based position of the image that could not be read, or
    /// `undefined` when the PDF was made.
    #[wasm_bindgen(getter, js_name = unreadableIndex)]
    pub fn unreadable_index(&self) -> Option<u32> {
        self.unreadable_index
    }

    /// Whether the images need more memory together than the core allows
    /// one job: nothing was made, and fewer images at a time would fit.
    #[wasm_bindgen(getter, js_name = tooLarge)]
    pub fn too_large(&self) -> bool {
        self.too_large
    }

    /// Why that image could not be read, in the core's words.
    #[wasm_bindgen(getter)]
    pub fn reason(&self) -> Option<String> {
        self.reason.clone()
    }

    /// Moves the PDF out (one copy into a JS `Uint8Array`); a second call,
    /// or a call on an unreadable outcome, returns an empty array.
    #[wasm_bindgen(js_name = takeBytes)]
    pub fn take_bytes(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.bytes)
    }
}

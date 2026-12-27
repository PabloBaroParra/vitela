//! The value `Engine`'s flatten surface hands to JavaScript (#916).

use wasm_bindgen::prelude::*;

/// A flattened copy: the bytes and the core's report on them
/// (`pdf_save::FlattenedCopy`).
#[wasm_bindgen]
pub struct FlattenedDocument {
    copy: pdf_save::FlattenedCopy,
}

impl From<pdf_save::FlattenedCopy> for FlattenedDocument {
    fn from(copy: pdf_save::FlattenedCopy) -> Self {
        FlattenedDocument { copy }
    }
}

#[wasm_bindgen]
impl FlattenedDocument {
    /// Annotations drawn into their page and removed.
    #[wasm_bindgen(getter)]
    pub fn flattened(&self) -> u32 {
        self.copy.report.flattened as u32
    }

    /// Annotations kept because they had no appearance and none could be
    /// made.
    #[wasm_bindgen(getter, js_name = keptWithoutAppearance)]
    pub fn kept_without_appearance(&self) -> u32 {
        self.copy.report.kept_without_appearance as u32
    }

    /// Annotations kept because they are hidden.
    #[wasm_bindgen(getter, js_name = keptHidden)]
    pub fn kept_hidden(&self) -> u32 {
        self.copy.report.kept_hidden as u32
    }

    /// Whether the document carries a signature, which does not verify in
    /// the copy.
    #[wasm_bindgen(getter)]
    pub fn signed(&self) -> bool {
        self.copy.signed
    }

    /// Moves the PDF out (one copy into a JS `Uint8Array`); a second call
    /// returns an empty array.
    #[wasm_bindgen(js_name = takeBytes)]
    pub fn take_bytes(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.copy.bytes)
    }
}

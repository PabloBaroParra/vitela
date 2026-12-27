//! The `Engine`'s flatten surface: a copy whose annotations are part of the
//! page content (#916), and the gate a shell asks before it offers one.
//!
//! The rules live in [`crate::model`]'s flatten module, over the core; this
//! is the JavaScript boundary. Flattening records no edit: the history and
//! the preview are untouched.

use wasm_bindgen::prelude::*;

use super::{js_error, Engine};
use crate::dto::FlattenedDocument;

#[wasm_bindgen]
impl Engine {
    /// Why the document's annotations cannot be flattened, as the core's
    /// sentence, or `undefined` when they can: its permissions withhold
    /// changing the pages or the annotations, or its encryption cannot
    /// survive the rewrite.
    #[wasm_bindgen(js_name = flattenRefusal)]
    pub fn flatten_refusal(&self, doc: u32) -> Result<Option<String>, JsValue> {
        self.document(doc)
            .map(|open| open.model.flatten_refusal())
            .map_err(js_error)
    }

    /// A new PDF with every pending edit applied and the annotations drawn
    /// into the pages, protected as the source is. Refused (see
    /// `flattenRefusal`) with `EditNotPermitted` or `UnsupportedOperation`,
    /// and with `SaveFailed`.
    #[wasm_bindgen(js_name = flattenToBytes)]
    pub fn flatten_to_bytes(&self, doc: u32) -> Result<FlattenedDocument, JsValue> {
        self.document(doc)
            .and_then(|open| open.model.flattened_copy())
            .map(Into::into)
            .map_err(js_error)
    }
}

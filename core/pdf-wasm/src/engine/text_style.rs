//! The `Engine`'s surface for the size and the colour of text already on a
//! page: what it looks like now and what of that can be changed, and the
//! change. The rules live in [`crate::model`]'s text-style module, over the
//! core; this is the JavaScript boundary. Ids cross as numbers (below 2^53).
//!
//! The change is not an `EditCommand`: it also answers where the selection is
//! afterwards, which no place on the page can tell.

use wasm_bindgen::prelude::*;

use super::content::item_id;
use super::selection::members;
use super::{js_error, Engine};
use crate::dto::{ContentMembersEntry, TextOfferEntry};
use crate::model::TextStyleChange;

/// What `Engine.setTextStyle` changes; what is not set stays as it is.
#[wasm_bindgen]
#[derive(Default)]
pub struct TextStyleRequest {
    change: TextStyleChange,
}

#[wasm_bindgen]
impl TextStyleRequest {
    #[wasm_bindgen(constructor)]
    pub fn new() -> TextStyleRequest {
        TextStyleRequest::default()
    }

    /// In points as the reader sees it.
    #[wasm_bindgen(js_name = setSize)]
    pub fn set_size(&mut self, points: f64) {
        self.change.size = Some(points);
    }

    /// Each channel `0..=255`.
    #[wasm_bindgen(js_name = setFill)]
    pub fn set_fill(&mut self, r: u8, g: u8, b: u8) {
        self.change.fill = Some([r, g, b]);
    }
}

#[wasm_bindgen]
impl Engine {
    /// How the runs `run_ids` of page `page_index` look now, every pending
    /// edit included, and what of it can be changed; `undefined` when the
    /// page cannot say. Same gate as `readPageContent`, then
    /// `UnsupportedOperation` for no runs or an id the page does not hold
    /// now.
    #[wasm_bindgen(js_name = textOffer)]
    pub fn text_offer(
        &self,
        doc: u32,
        page_index: u32,
        run_ids: Vec<f64>,
    ) -> Result<Option<TextOfferEntry>, JsValue> {
        let runs = run_ids.into_iter().map(item_id);
        let runs = runs.collect::<Result<Vec<_>, _>>().map_err(js_error)?;
        self.document(doc)
            .and_then(|open| open.model.text_offer(page_index, &runs))
            .map(|offer| offer.map(Into::into))
            .map_err(js_error)
    }

    /// Gives the text among the members of a selection on page `page_index`
    /// what `request` asks for, as one undo step, and answers the members by
    /// the ids the page has for them now, each kind in the order given;
    /// `undefined` when one cannot be told. Refused as `contentEditingRefusal`
    /// says, then `PageIndexOutOfBounds`, or `UnsupportedOperation` for
    /// members without text, an id the page does not hold now, a size outside
    /// 1–1000 pt or text that cannot take it (`textOffer` says so first). It
    /// makes `previewStale` true and moves `paintRevision`.
    #[wasm_bindgen(js_name = setTextStyle)]
    pub fn set_text_style(
        &mut self,
        doc: u32,
        page_index: u32,
        run_ids: Vec<f64>,
        image_ids: Vec<f64>,
        path_ids: Vec<f64>,
        request: &TextStyleRequest,
    ) -> Result<Option<ContentMembersEntry>, JsValue> {
        let members = members(run_ids, image_ids, path_ids).map_err(js_error)?;
        let change = request.change;
        self.document_mut(doc)
            .and_then(|open| open.model.set_text_style(page_index, &members, change))
            .map(|now| now.map(Into::into))
            .map_err(js_error)
    }
}

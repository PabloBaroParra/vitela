//! The `Engine`'s surface for the size, the colour and the letter spacing of
//! text already on a page, and the alignment and the line spacing of its
//! paragraphs: what it looks like now and what of that can be changed, and the
//! change. The rules live in [`crate::model`]'s text-style module, over the
//! core; this is the JavaScript boundary. Ids cross as numbers (below 2^53).
//!
//! The change is not an `EditCommand`: it also answers where the selection is
//! afterwards, which no place on the page can tell.

use wasm_bindgen::prelude::*;

use super::content::item_id;
use super::selection::members;
use super::{js_error, Engine};
use crate::dto::{alignment_named, ContentMembersEntry, TextOfferEntry};
use crate::error::{EngineError, ErrorKind};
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

    /// What is added after each letter, in points; less than nothing draws
    /// them together.
    #[wasm_bindgen(js_name = setLetterSpacing)]
    pub fn set_letter_spacing(&mut self, points: f64) {
        self.change.letter_spacing = Some(points);
    }

    /// Where the lines of the paragraph go: `left`, `center`, `right` or
    /// `justified`; any other is an `UnsupportedOperation`.
    #[wasm_bindgen(js_name = setAlignment)]
    pub fn set_alignment(&mut self, name: &str) -> Result<(), JsValue> {
        let unknown = || {
            let message = format!("no alignment is called {name:?}");
            js_error(EngineError::new(ErrorKind::UnsupportedOperation, message))
        };
        self.change.align = Some(alignment_named(name).ok_or_else(unknown)?);
        Ok(())
    }

    /// From one baseline of the paragraph to the next, in points.
    #[wasm_bindgen(js_name = setLeading)]
    pub fn set_leading(&mut self, points: f64) {
        self.change.leading = Some(points);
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
    /// 1–1000 pt, a letter spacing outside -0.2–1 times the size it is asked
    /// at or text that cannot take it (`textOffer` says so first, but
    /// for what is known only by trying). The error's `reason` then names why,
    /// as the offer does. It makes `previewStale` true and moves `paintRevision`.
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

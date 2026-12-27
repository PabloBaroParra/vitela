//! The `Engine`'s surface for what is painted over what on a page: what
//! bringing a selection forward or sending it back would do, and doing it.
//! The rules live in [`crate::model`]'s restack module, over the core; this is
//! the JavaScript boundary. Ids cross as numbers (below 2^53).
//!
//! The change is not an `EditCommand`: it also answers what the selection is
//! called afterwards, which no place on the page can tell.

use wasm_bindgen::prelude::*;

use super::selection::members;
use super::{js_error, Engine};
use crate::dto::{ContentMembersEntry, RestackOfferEntry};
use crate::model::restack_from_name;

#[wasm_bindgen]
impl Engine {
    /// Why the members of a selection on page `page_index` cannot go each
    /// way, every pending edit included; `undefined` when the page cannot
    /// say without trying. Same gate as `readPageContent`, then
    /// `UnsupportedOperation` for no members or an id the page does not hold
    /// now.
    #[wasm_bindgen(js_name = restackOffer)]
    pub fn restack_offer(
        &self,
        doc: u32,
        page_index: u32,
        run_ids: Vec<f64>,
        image_ids: Vec<f64>,
        path_ids: Vec<f64>,
    ) -> Result<Option<RestackOfferEntry>, JsValue> {
        let members = members(run_ids, image_ids, path_ids).map_err(js_error)?;
        self.document(doc)
            .and_then(|open| open.model.restack_offer(page_index, &members))
            .map(|offer| offer.map(Into::into))
            .map_err(js_error)
    }

    /// Sends the members of a selection on page `page_index` `"forward"`
    /// (over the next item that overlaps them), `"backward"`, `"toFront"` or
    /// `"toBack"`, as one undo step, and answers them by the ids the page has
    /// for them now, each kind in the order given. Refused as
    /// `contentEditingRefusal` says, then `PageIndexOutOfBounds`,
    /// `UnsupportedOperation` for no members or an id the page does not hold
    /// now, one of the names `restackOffer` gives, or `SaveFirst`. It makes
    /// `previewStale` true and moves `paintRevision`.
    #[wasm_bindgen(js_name = restackContent)]
    pub fn restack_content(
        &mut self,
        doc: u32,
        page_index: u32,
        run_ids: Vec<f64>,
        image_ids: Vec<f64>,
        path_ids: Vec<f64>,
        to: &str,
    ) -> Result<ContentMembersEntry, JsValue> {
        let members = members(run_ids, image_ids, path_ids).map_err(js_error)?;
        let to = restack_from_name(to).map_err(js_error)?;
        self.document_mut(doc)
            .and_then(|open| open.model.restack_content(page_index, &members, to))
            .map(Into::into)
            .map_err(js_error)
    }
}

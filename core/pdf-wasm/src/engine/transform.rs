//! The `Engine`'s surface for mirroring and turning the images and shapes
//! already on a page: whether a selection can be, how an image lies, and
//! doing it. The rules live in [`crate::model`]'s transform module, over the
//! core; this is the JavaScript boundary. Ids cross as numbers (below 2^53).
//!
//! The change is not an `EditCommand`: it also answers what the selection is
//! called afterwards, which no place on the page can tell.

use wasm_bindgen::prelude::*;

use super::selection::members;
use super::{js_error, Engine};
use crate::dto::{ContentMembersEntry, TransformOfferEntry};
use crate::error::EngineError;
use crate::model::{Mirror, Transform};

#[wasm_bindgen]
impl Engine {
    /// Whether the members of a selection on page `page_index` can be
    /// mirrored and turned, and the angle one image alone is at, every
    /// pending edit included. Same gate as `readPageContent`, then
    /// `UnsupportedOperation` for no members or an id the page does not hold
    /// now.
    #[wasm_bindgen(js_name = transformOffer)]
    pub fn transform_offer(
        &self,
        doc: u32,
        page_index: u32,
        run_ids: Vec<f64>,
        image_ids: Vec<f64>,
        path_ids: Vec<f64>,
    ) -> Result<TransformOfferEntry, JsValue> {
        let members = members(run_ids, image_ids, path_ids).map_err(js_error)?;
        self.document(doc)
            .and_then(|open| open.model.transform_offer(page_index, &members))
            .map(Into::into)
            .map_err(js_error)
    }

    /// Turns the members of a selection on page `page_index` over, left to
    /// right as the page is drawn (`horizontal`) or top to bottom, about the
    /// middle of the box they cover together, as one undo step. Answers them
    /// by the ids the page has for them now, each kind in the order given.
    /// Refused as `contentEditingRefusal` says, then `PageIndexOutOfBounds`,
    /// `UnsupportedOperation` for no members or an id the page does not hold
    /// now, one of the names `transformOffer` gives, or `SaveFirst`. It makes
    /// `previewStale` true and moves `paintRevision`.
    #[wasm_bindgen(js_name = mirrorContent)]
    pub fn mirror_content(
        &mut self,
        doc: u32,
        page_index: u32,
        run_ids: Vec<f64>,
        image_ids: Vec<f64>,
        path_ids: Vec<f64>,
        horizontal: bool,
    ) -> Result<ContentMembersEntry, JsValue> {
        let way = if horizontal {
            Mirror::Horizontal
        } else {
            Mirror::Vertical
        };
        self.transform(
            doc,
            page_index,
            [run_ids, image_ids, path_ids],
            Transform::Mirror(way),
        )
        .map_err(js_error)
    }

    /// `mirrorContent`'s twin: turns them by `degrees`, clockwise as the page
    /// is drawn. By none, or by whole turns, it records nothing.
    /// `UnsupportedOperation` too for a number that is not finite, and
    /// `TransformUnmeasured` for a turn by anything but quarters whose
    /// outcome cannot be read.
    #[wasm_bindgen(js_name = turnContent)]
    pub fn turn_content(
        &mut self,
        doc: u32,
        page_index: u32,
        run_ids: Vec<f64>,
        image_ids: Vec<f64>,
        path_ids: Vec<f64>,
        degrees: f64,
    ) -> Result<ContentMembersEntry, JsValue> {
        self.transform(
            doc,
            page_index,
            [run_ids, image_ids, path_ids],
            Transform::Turn(degrees),
        )
        .map_err(js_error)
    }
}

impl Engine {
    fn transform(
        &mut self,
        doc: u32,
        page_index: u32,
        [runs, images, paths]: [Vec<f64>; 3],
        change: Transform,
    ) -> Result<ContentMembersEntry, EngineError> {
        let members = members(runs, images, paths)?;
        self.document_mut(doc)
            .and_then(|open| open.model.transform_content(page_index, &members, change))
            .map(Into::into)
    }
}

//! The `Engine`'s surface for cropping an image already on a page: whether it
//! can be and how it is, doing it, and the page drawn with none of it hidden.
//! The rules live in [`crate::model`]'s crop module, over the core; this is
//! the JavaScript boundary. Ids cross as numbers (below 2^53).
//!
//! The change is not an `EditCommand`: it also answers what the image is
//! called afterwards, which its place cannot tell from one just like it.

use pdf_render::RenderOptions;
use wasm_bindgen::prelude::*;

use super::content::item_id;
use super::{js_error, Engine};
use crate::convert::tight_rgba;
use crate::dto::{ContentMembersEntry, CropOfferEntry, RenderedPage};
use crate::error::EngineError;

#[wasm_bindgen]
impl Engine {
    /// Whether image `image_id` on page `page_index` can be cropped, how much
    /// of it is hidden and where the whole of it is, every pending edit
    /// included. Same gate as `readPageContent`, then `UnsupportedOperation`
    /// for an image the page does not hold now.
    #[wasm_bindgen(js_name = cropOffer)]
    pub fn crop_offer(
        &self,
        doc: u32,
        page_index: u32,
        image_id: f64,
    ) -> Result<CropOfferEntry, JsValue> {
        let image = item_id(image_id).map_err(js_error)?;
        self.document(doc)
            .and_then(|open| open.model.crop_offer(page_index, image))
            .map(Into::into)
            .map_err(js_error)
    }

    /// Hides `left`, `top`, `right` and `bottom` points of the whole image
    /// `image_id` on page `page_index`, as `cropOffer` tells them, as one undo
    /// step. None at all shows it whole; what is hidden already records
    /// nothing. The hidden part stays in the file. Answers the image by the id
    /// the page has for it now. Refused as `contentEditingRefusal` says, then
    /// `PageIndexOutOfBounds`, `UnsupportedOperation` for an image the page
    /// does not hold now, one of the names `cropOffer` gives or
    /// `CropOutOfRange` where too little would stay in sight, or `SaveFirst`.
    /// It makes `previewStale` true and moves `paintRevision`.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = cropImage)]
    pub fn crop_image(
        &mut self,
        doc: u32,
        page_index: u32,
        image_id: f64,
        left: f64,
        top: f64,
        right: f64,
        bottom: f64,
    ) -> Result<ContentMembersEntry, JsValue> {
        let image = item_id(image_id).map_err(js_error)?;
        self.document_mut(doc)
            .and_then(|open| {
                let hidden = [left, top, right, bottom];
                open.model.crop_image(page_index, image, hidden)
            })
            .map(Into::into)
            .map_err(js_error)
    }

    /// `renderPage` with nothing of image `image_id` hidden, for a shell to
    /// show what is being cropped. It costs as much as refreshing the preview
    /// and leaves the document, its history and its preview as they are.
    /// Refused as `cropOffer` is, and where the crop could only be taken off
    /// in a file written first.
    #[wasm_bindgen(js_name = renderUncropped)]
    pub fn render_uncropped(
        &mut self,
        doc: u32,
        page_index: u32,
        image_id: f64,
        dpi: u32,
        hide_annotations: Option<bool>,
    ) -> Result<RenderedPage, JsValue> {
        let options = RenderOptions::new().with_hide_annotations(hide_annotations.unwrap_or(false));
        item_id(image_id)
            .and_then(|image| self.uncropped(doc, page_index, image, dpi, options))
            .map_err(js_error)
    }
}

impl Engine {
    fn uncropped(
        &mut self,
        doc: u32,
        page_index: u32,
        image: u64,
        dpi: u32,
        options: RenderOptions,
    ) -> Result<RenderedPage, EngineError> {
        let open = self.document(doc)?;
        let bytes = open.model.uncropped_preview(page_index, image)?;
        let password = open.render_password.clone();
        let whole = self
            .renderer
            .open_document_from_bytes(bytes, password.as_deref())?;
        let drawn = self
            .renderer
            .render_page(whole, page_index, dpi, None, options);
        self.renderer.close_document(whole);
        let bitmap = drawn?;
        let (width, height) = (bitmap.width, bitmap.height);
        Ok(RenderedPage::new(width, height, tight_rgba(bitmap)))
    }
}

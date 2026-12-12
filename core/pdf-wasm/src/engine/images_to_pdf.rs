//! The engine's "Images to PDF" surface: a free function, since no
//! document is open for it. The rules live in [`crate::model`]'s
//! `images_to_pdf` module, over `pdf_edit::images_to_pdf`.

use wasm_bindgen::prelude::*;

use super::js_error;
use crate::dto::ImagesToPdfResult;
use crate::model::images_to_pdf as build;

/// A new PDF with one page per image of `images` (PNG or JPEG bytes), in
/// order. `pageSize` is `fit` (the page is the image, one pixel a point),
/// `a4` or `letter` (turned to landscape for a wide image, the image scaled
/// to fit and centred); `margin` is `none` or `small` (A4 and Letter only).
/// An image the core cannot read (`unreadableIndex`) and a batch past the
/// core's memory budget (`tooLarge`) are outcomes, not throws. Refused with `UnsupportedOperation` (no images, an unknown
/// option) and `SaveFailed`.
#[wasm_bindgen(js_name = imagesToPdf)]
pub fn images_to_pdf(
    images: Vec<js_sys::Uint8Array>,
    page_size: String,
    margin: String,
) -> Result<ImagesToPdfResult, JsValue> {
    let images: Vec<Vec<u8>> = images.iter().map(js_sys::Uint8Array::to_vec).collect();
    build(&images, &page_size, &margin)
        .map(Into::into)
        .map_err(js_error)
}

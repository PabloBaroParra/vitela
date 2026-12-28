//! The `Engine`'s surface for the format of one text given to another. The
//! rules live in [`crate::model`]'s text-format module, over the core; this
//! is the JavaScript boundary. Ids cross as numbers (below 2^53).
//!
//! As `setTextStyle` it is not an `EditCommand`: it also answers where the
//! selection is afterwards.

use wasm_bindgen::prelude::*;

use super::content::item_id;
use super::selection::members;
use super::{js_error, Engine};
use crate::dto::{FormatGivenEntry, TextFormatEntry};

#[wasm_bindgen]
impl Engine {
    /// The format of the runs `run_ids` of page `page_index`, every pending
    /// edit included: what is the same all along them of their size, letter
    /// spacing, colour, bold, italic and underline. Same gate as
    /// `readPageContent`, then `UnsupportedOperation` for no runs or an id the
    /// page does not hold now, `FormatMixed` when nothing is the same and
    /// `FormatUnreadable` when the page cannot say.
    #[wasm_bindgen(js_name = copyTextFormat)]
    pub fn copy_text_format(
        &self,
        doc: u32,
        page_index: u32,
        run_ids: Vec<f64>,
    ) -> Result<TextFormatEntry, JsValue> {
        let runs = run_ids.into_iter().map(item_id);
        let runs = runs.collect::<Result<Vec<_>, _>>().map_err(js_error)?;
        self.document(doc)
            .and_then(|open| open.model.copy_text_format(page_index, &runs))
            .map(Into::into)
            .map_err(js_error)
    }

    /// Gives `format` to the text among the members of a selection on page
    /// `page_index`, as one undo step, and answers whether that changed
    /// anything and what the members are called after it. Refused as
    /// `contentEditingRefusal` says, then `PageIndexOutOfBounds`,
    /// `UnsupportedOperation` for members without text or an id the page does
    /// not hold now, `FormatUnreadable`, `FormatBoldFixed` or
    /// `FormatItalicFixed` for a font that is so itself, and as
    /// `setTextStyle`, with a `reason`, for text that cannot take the size,
    /// the letter spacing or the colour. When it changes something it makes
    /// `previewStale` true and moves `paintRevision`.
    #[wasm_bindgen(js_name = giveTextFormat)]
    pub fn give_text_format(
        &mut self,
        doc: u32,
        page_index: u32,
        run_ids: Vec<f64>,
        image_ids: Vec<f64>,
        path_ids: Vec<f64>,
        format: &TextFormatEntry,
    ) -> Result<FormatGivenEntry, JsValue> {
        let members = members(run_ids, image_ids, path_ids).map_err(js_error)?;
        self.document_mut(doc)
            .and_then(|open| (open.model).give_text_format(page_index, &members, &format.format))
            .map(Into::into)
            .map_err(js_error)
    }
}

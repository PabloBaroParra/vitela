//! The values `Engine`'s text-style surface hands to JavaScript: how some
//! text looks and what of it can be changed, and where a selection is after
//! a change.

use wasm_bindgen::prelude::*;

use pdf_edit::{TextStyleOffer, TextStyleRefusal};

use crate::model::{ContentMembers, TextOffer};

/// How some text looks now, as `Engine.textOffer` reads it.
#[wasm_bindgen]
pub struct TextOfferEntry {
    offer: TextOffer,
}

impl From<TextOffer> for TextOfferEntry {
    fn from(offer: TextOffer) -> Self {
        TextOfferEntry { offer }
    }
}

#[wasm_bindgen]
impl TextOfferEntry {
    /// One per run the page paints the text with, moved out (empty
    /// afterwards).
    #[wasm_bindgen(js_name = takeRuns)]
    pub fn take_runs(&mut self) -> Vec<TextRunOfferEntry> {
        let runs = std::mem::take(&mut self.offer.runs).into_iter();
        runs.map(|offer| TextRunOfferEntry { offer }).collect()
    }
}

/// How one run looks and what of it can be changed.
#[wasm_bindgen]
pub struct TextRunOfferEntry {
    offer: TextStyleOffer,
}

#[wasm_bindgen]
impl TextRunOfferEntry {
    /// The size a reader sees, in points.
    #[wasm_bindgen(getter, js_name = fontSize)]
    pub fn font_size(&self) -> f64 {
        self.offer.style.font_size
    }

    /// The fill colour as `r, g, b`, each `0..=1`; `undefined` for one the
    /// core cannot read (a pattern, a separation), which is not black.
    #[wasm_bindgen(getter, js_name = fillRgb)]
    pub fn fill_rgb(&self) -> Option<Vec<f64>> {
        let style = &self.offer.style;
        style.fill_known.then(|| style.fill_rgb.to_vec())
    }

    /// Why it cannot take another size (`refusal_code`), else `undefined`.
    #[wasm_bindgen(getter, js_name = sizeRefusal)]
    pub fn size_refusal(&self) -> Option<String> {
        self.offer.size.err().map(refusal_code)
    }

    /// Why it cannot take another colour, the same way.
    #[wasm_bindgen(getter, js_name = fillRefusal)]
    pub fn fill_refusal(&self) -> Option<String> {
        self.offer.fill.err().map(refusal_code)
    }
}

/// The members of a selection, by the ids its page has for them now.
#[wasm_bindgen]
pub struct ContentMembersEntry {
    members: ContentMembers,
}

impl From<ContentMembers> for ContentMembersEntry {
    fn from(members: ContentMembers) -> Self {
        ContentMembersEntry { members }
    }
}

#[wasm_bindgen]
impl ContentMembersEntry {
    #[wasm_bindgen(getter, js_name = runIds)]
    pub fn run_ids(&self) -> Vec<f64> {
        numbers(&self.members.runs)
    }

    #[wasm_bindgen(getter, js_name = imageIds)]
    pub fn image_ids(&self) -> Vec<f64> {
        numbers(&self.members.images)
    }

    #[wasm_bindgen(getter, js_name = pathIds)]
    pub fn path_ids(&self) -> Vec<f64> {
        numbers(&self.members.paths)
    }
}

fn numbers(ids: &[u64]) -> Vec<f64> {
    ids.iter().map(|&id| id as f64).collect()
}

/// The name a refusal crosses under; the shell words it for the reader.
fn refusal_code(refusal: TextStyleRefusal) -> String {
    use TextStyleRefusal as R;
    let code = match refusal {
        R::Invisible => "invisible",
        R::Clips => "clips",
        R::OutlineOnly => "outlineOnly",
        R::DrawnGlyphs => "drawnGlyphs",
        R::DrawnAgain => "drawnAgain",
        R::NoSize => "noSize",
        R::BorrowedColour => "borrowedColor",
        // Neither a size nor a colour is refused for these: they are about a
        // value, or about where lines and letters go.
        R::SizeOutOfRange
        | R::NotOneParagraph
        | R::SharedLine
        | R::PaintedTwice
        | R::InTheWay
        | R::TextBeside
        | R::NotLevel
        | R::InForm
        | R::Clipped
        | R::SpacingOutOfRange
        | R::LetterSpacingOutOfRange
        | R::NoSpaces
        | R::GapsTooWide
        | R::WordsPutApart => "other",
    };
    code.to_string()
}

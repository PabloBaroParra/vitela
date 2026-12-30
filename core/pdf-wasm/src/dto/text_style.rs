//! The values `Engine`'s text-style surface hands to JavaScript: how some
//! text looks and what of it can be changed, and where a selection is after
//! a change.

use wasm_bindgen::prelude::*;

use pdf_document::{LineAlign, LineAnchor};
use pdf_edit::{ParagraphOffer, TextStyleOffer, TextStyleRefusal};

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

    /// How the lines of the text are arranged, moved out; `undefined` when it
    /// is not exactly one paragraph of several lines.
    #[wasm_bindgen(js_name = takeParagraph)]
    pub fn take_paragraph(&mut self) -> Option<ParagraphOfferEntry> {
        let offer = self.offer.paragraph.take()?;
        Some(ParagraphOfferEntry { offer })
    }
}

/// How the lines of a paragraph are arranged, and what of it can be changed.
/// A refusal is a `refusal_code`, or `undefined`.
#[wasm_bindgen]
pub struct ParagraphOfferEntry {
    offer: ParagraphOffer,
}

#[wasm_bindgen]
impl ParagraphOfferEntry {
    /// The alignments the lines are at already, of [`ALIGNMENTS`]: several
    /// where they are as wide as each other.
    #[wasm_bindgen(getter, js_name = alignedAs)]
    pub fn aligned_as(&self) -> Vec<String> {
        let at = ALIGNMENTS.iter().filter(|(_, at)| self.offer.is_at(*at));
        at.map(|(name, _)| name.to_string()).collect()
    }

    /// From one baseline to the next in points, on average.
    #[wasm_bindgen(getter)]
    pub fn leading(&self) -> f64 {
        self.offer.leading
    }

    /// Whether every line is as far below the one above as the next.
    #[wasm_bindgen(getter, js_name = evenlySpaced)]
    pub fn evenly_spaced(&self) -> bool {
        self.offer.is_evenly_spaced()
    }

    /// Why its lines can be neither aligned nor spaced otherwise.
    #[wasm_bindgen(getter)]
    pub fn refusal(&self) -> Option<String> {
        self.offer.refusal.map(refusal_code)
    }

    /// Why they cannot be put closer or further apart, where that is all.
    #[wasm_bindgen(getter, js_name = spacingRefusal)]
    pub fn spacing_refusal(&self) -> Option<String> {
        self.offer.spacing_refusal.map(refusal_code)
    }

    /// Why they cannot be justified, where that is all.
    #[wasm_bindgen(getter, js_name = justifyRefusal)]
    pub fn justify_refusal(&self) -> Option<String> {
        self.offer.justify_refusal.map(refusal_code)
    }

    /// Why they can only stay justified, where that is all.
    #[wasm_bindgen(getter, js_name = edgeRefusal)]
    pub fn edge_refusal(&self) -> Option<String> {
        self.offer.edge_refusal.map(refusal_code)
    }
}

/// The alignments of a paragraph, by the names they cross under.
const ALIGNMENTS: [(&str, LineAlign); 4] = [
    ("left", LineAlign::To(LineAnchor::Left)),
    ("center", LineAlign::To(LineAnchor::Center)),
    ("right", LineAlign::To(LineAnchor::Right)),
    ("justified", LineAlign::Justified),
];

/// The alignment that crosses as `name`.
pub(crate) fn alignment_named(name: &str) -> Option<LineAlign> {
    let mut named = ALIGNMENTS.iter().filter(|(known, _)| *known == name);
    named.next().map(|(_, align)| *align)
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

    /// What is added after each of its letters, in points: less than nothing
    /// where they are drawn together.
    #[wasm_bindgen(getter, js_name = letterSpacing)]
    pub fn letter_spacing(&self) -> f64 {
        self.offer.letter_spacing
    }

    /// The fill colour as `r, g, b`, each `0..=1`; `undefined` for one the
    /// core cannot read (a pattern, a separation), which is not black.
    #[wasm_bindgen(getter, js_name = fillRgb)]
    pub fn fill_rgb(&self) -> Option<Vec<f64>> {
        let style = &self.offer.style;
        style.fill_known.then(|| style.fill_rgb.to_vec())
    }

    /// Why it can take neither another size nor another letter spacing
    /// (`refusal_code`), else `undefined`.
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
pub(crate) fn refusal_code(refusal: TextStyleRefusal) -> String {
    use TextStyleRefusal as R;
    let code = match refusal {
        R::Invisible => "invisible",
        R::Clips => "clips",
        R::OutlineOnly => "outlineOnly",
        R::DrawnGlyphs => "drawnGlyphs",
        R::DrawnAgain => "drawnAgain",
        R::NoSize => "noSize",
        R::BorrowedColour => "borrowedColor",
        R::SizeOutOfRange => "sizeOutOfRange",
        R::NotOneParagraph => "notOneParagraph",
        R::SharedLine => "sharedLine",
        R::PaintedTwice => "paintedTwice",
        R::InTheWay => "inTheWay",
        R::TextBeside => "textBeside",
        R::NotLevel => "notLevel",
        R::InForm => "inForm",
        R::Clipped => "clipped",
        R::SpacingOutOfRange => "spacingOutOfRange",
        R::LetterSpacingOutOfRange => "letterSpacingOutOfRange",
        R::NoSpaces => "noSpaces",
        R::GapsTooWide => "gapsTooWide",
        R::WordsPutApart => "wordsPutApart",
        R::LettersMissing => "lettersMissing",
    };
    code.to_string()
}

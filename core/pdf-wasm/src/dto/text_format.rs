//! The values `Engine`'s text-format surface takes from JavaScript and hands
//! to it: the format of a text, and what giving it to another did.

use wasm_bindgen::prelude::*;

use super::ContentMembersEntry;
use crate::model::{FormatGiven, TextFormat};

/// The format of a text. What is `undefined` was not the same all along it,
/// and leaves what the text it is given to has.
#[wasm_bindgen]
#[derive(Default)]
pub struct TextFormatEntry {
    pub(crate) format: TextFormat,
}

impl From<TextFormat> for TextFormatEntry {
    fn from(format: TextFormat) -> Self {
        TextFormatEntry { format }
    }
}

#[wasm_bindgen]
impl TextFormatEntry {
    /// One that says nothing yet.
    #[wasm_bindgen(constructor)]
    pub fn new() -> TextFormatEntry {
        TextFormatEntry::default()
    }

    /// In points as the reader sees it.
    #[wasm_bindgen(getter)]
    pub fn size(&self) -> Option<f64> {
        self.format.size
    }

    #[wasm_bindgen(setter)]
    pub fn set_size(&mut self, points: Option<f64>) {
        self.format.size = points;
    }

    /// What is added after each letter, in points.
    #[wasm_bindgen(getter, js_name = letterSpacing)]
    pub fn letter_spacing(&self) -> Option<f64> {
        self.format.letter_spacing
    }

    #[wasm_bindgen(setter, js_name = letterSpacing)]
    pub fn set_letter_spacing(&mut self, points: Option<f64>) {
        self.format.letter_spacing = points;
    }

    /// `[r, g, b]`, each `0..=255`.
    #[wasm_bindgen(getter)]
    pub fn fill(&self) -> Option<Vec<u8>> {
        self.format.fill.map(|rgb| rgb.to_vec())
    }

    #[wasm_bindgen(js_name = setFill)]
    pub fn set_fill(&mut self, r: u8, g: u8, b: u8) {
        self.format.fill = Some([r, g, b]);
    }

    #[wasm_bindgen(getter)]
    pub fn bold(&self) -> Option<bool> {
        self.format.bold
    }

    #[wasm_bindgen(setter)]
    pub fn set_bold(&mut self, bold: Option<bool>) {
        self.format.bold = bold;
    }

    #[wasm_bindgen(getter)]
    pub fn italic(&self) -> Option<bool> {
        self.format.italic
    }

    #[wasm_bindgen(setter)]
    pub fn set_italic(&mut self, italic: Option<bool>) {
        self.format.italic = italic;
    }

    #[wasm_bindgen(getter)]
    pub fn underline(&self) -> Option<bool> {
        self.format.underline
    }

    #[wasm_bindgen(setter)]
    pub fn set_underline(&mut self, underline: Option<bool>) {
        self.format.underline = underline;
    }
}

/// What `Engine.giveTextFormat` did.
#[wasm_bindgen]
pub struct FormatGivenEntry {
    given: FormatGiven,
}

impl From<FormatGiven> for FormatGivenEntry {
    fn from(given: FormatGiven) -> Self {
        FormatGivenEntry { given }
    }
}

#[wasm_bindgen]
impl FormatGivenEntry {
    /// Whether it is a step: not when the text looked so already.
    #[wasm_bindgen(getter)]
    pub fn changed(&self) -> bool {
        self.given.changed
    }

    /// The members by the ids the page has for them now, moved out;
    /// `undefined` when one cannot be told.
    #[wasm_bindgen(js_name = takeMembers)]
    pub fn take_members(&mut self) -> Option<ContentMembersEntry> {
        self.given.members.take().map(Into::into)
    }
}

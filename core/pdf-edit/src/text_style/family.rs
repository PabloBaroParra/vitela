//! Text in another font family: the letters a run shows, written again in the
//! codes of a standard font.
//!
//! Only letters that are known for certain are written again. Where the page
//! is only shown, a code that is guessed at does no harm; here the guess would
//! take the place of what the page says.

use lopdf::{Dictionary, Document, Object};
use pdf_document::{FontFamily, FontKind};

use super::write::refused;
use super::TextStyleRefusal;
use crate::encoding::fallback::{
    face_for, font_look, is_fallback_resource, standard_font_info, without_subset_tag, Look,
};
use crate::encoding::{resolve_font, said_encoding, simple_encoding, FontInfo};
use crate::error::EditError;
use crate::insert::{
    dereferenced_dict, free_font_name, is_standard_font, standard_font_dictionary,
};
use crate::parse::LocatedTextRun;
use crate::style::{font_descriptor, font_dictionary, name_of};

/// The standard font a run is written in, and the one it is in.
#[derive(Debug)]
pub(super) struct Face {
    pub(super) base_font: &'static str,
    pub(super) own: FontInfo,
    pub(super) info: FontInfo,
    /// What each code of `own` is by its encoding, where the file tells.
    told: Vec<Option<char>>,
}

impl Face {
    /// `family` as bold and as slanted as the font of `run`; `None` when that
    /// is the font it has.
    pub(super) fn of(
        document: &Document,
        resources: &Dictionary,
        run: &LocatedTextRun,
        family: FontFamily,
    ) -> Result<Option<Self>, EditError> {
        let missing = || refused(TextStyleRefusal::LettersMissing);
        let name = run.run.resource_font_name.as_str();
        let font = font_dictionary(document, resources, name).ok_or_else(missing)?;
        let base_font = face_for(Look {
            fixed: family == FontFamily::Courier,
            serif: family == FontFamily::TimesRoman,
            ..font_look(document, &font)
        });
        let has = name_of(document, &font, b"BaseFont").unwrap_or_default();
        // A stretch in a fallback font goes along with the text around it, or
        // the two would no longer be one line.
        if without_subset_tag(&has) == base_font && !is_fallback_resource(name) {
            return Ok(None);
        }
        // Text that goes down, or whose CMap is in the file and may say so,
        // has no place in a font that goes across.
        let encoding = name_of(document, &font, b"Encoding").unwrap_or_default();
        if run.run.font_kind == FontKind::EmbeddedComposite && !encoding.ends_with('H') {
            return Err(missing());
        }
        Ok(Some(Self {
            base_font,
            own: resolve_font(document, &font, name).map_err(|_| missing())?,
            info: standard_font_info(base_font, name),
            told: told(document, &font, &has).ok_or_else(missing)?,
        }))
    }

    /// The codes of what the glyph `codes` of its own font shows; `None` when
    /// that is not certain, or the family does not have it.
    pub(super) fn recoded(&self, codes: &[u8]) -> Option<Vec<u8>> {
        let text = self.own.certain_text(codes, &self.told)?;
        self.info.encode(&text).ok()
    }
}

/// What the codes of `font`, called `name`, are, but for those only the font
/// itself tells; `None` for one of pictures, whatever its file says they are.
fn told(document: &Document, font: &Dictionary, name: &str) -> Option<Vec<Option<char>>> {
    let name = name.to_ascii_lowercase();
    let pictures = ["symbol", "dingbats", "wingdings", "webdings"];
    let is_embedded = font_descriptor(document, font).is_some_and(|descriptor| {
        [&b"FontFile"[..], b"FontFile2", b"FontFile3"]
            .iter()
            .any(|key| descriptor.has(key))
    });
    let read = if is_embedded {
        said_encoding
    } else {
        simple_encoding
    };
    (!pictures.iter().any(|word| name.contains(word))).then(|| read(document, font))
}

/// The names the standard fonts of an edit go by in the resources of a page or
/// a form, given before any of them is written there.
pub(super) struct Names {
    fonts: Dictionary,
    given: Vec<(&'static str, String)>,
}

impl Names {
    pub(super) fn in_resources(document: &Document, resources: &Dictionary) -> Self {
        let fonts = resources.get(b"Font").ok();
        Self {
            fonts: (fonts.and_then(|fonts| dereferenced_dict(document, fonts))).unwrap_or_default(),
            given: Vec::new(),
        }
    }

    /// The name of `base_font`: one that is there and is no more than that
    /// font, or a new one.
    pub(super) fn name(&mut self, document: &Document, base_font: &'static str) -> String {
        if let Some((_, name)) = self.given.iter().find(|(given, _)| *given == base_font) {
            return name.clone();
        }
        let is_it = |font: &Object| {
            dereferenced_dict(document, font).is_some_and(|font| {
                // One with widths or letters of its own may lack some.
                is_standard_font(document, &font, base_font)
                    && !font.has(b"Widths")
                    && !font.has(b"FontDescriptor")
            })
        };
        let there = (self.fonts.iter())
            .map(|(name, font)| (String::from_utf8_lossy(name).into_owned(), font))
            .find(|(name, font)| !is_fallback_resource(name) && is_it(font));
        let name = there.map_or_else(|| free_font_name(&self.fonts), |(name, _)| name);
        // The next one must not get the same.
        (self.fonts).set(name.as_str(), standard_font_dictionary(base_font));
        self.given.push((base_font, name.clone()));
        name
    }

    /// Every font named, and what it is called.
    pub(super) fn given(self) -> Vec<(&'static str, String)> {
        self.given
    }
}

impl FontInfo {
    /// The text of `codes`, one glyph, where the file leaves no doubt of it.
    /// `told` is that of its [`Face`].
    fn certain_text(&self, codes: &[u8], told: &[Option<char>]) -> Option<String> {
        let text = self.decode(codes);
        if text.is_empty() || text.contains('\u{FFFD}') {
            return None;
        }
        if self.kind == FontKind::EmbeddedComposite {
            return Some(text);
        }
        let mapped = codes.iter().all(|code| self.is_mapped(*code));
        // Of two tables that name different letters one is wrong. Several for
        // one glyph are a ligature, and one blank is as good as another.
        let painted = codes.first().and_then(|code| told[usize::from(*code)]);
        let is_blank = |text: &str| text.chars().all(char::is_whitespace);
        let agree = painted.is_none_or(|painted| {
            let painted = painted.to_string();
            text == painted || text.chars().count() > 1 || is_blank(&text) && is_blank(&painted)
        });
        ((mapped || painted.is_some()) && agree).then_some(text)
    }
}

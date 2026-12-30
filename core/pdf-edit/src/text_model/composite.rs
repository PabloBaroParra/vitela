//! What new text takes of a text in a composite (`Type0`) font (#976): all of
//! its look but the font. Text in one cannot be edited, and the file has few
//! letters besides those it shows, so the new text is in the closest standard
//! font, which it brings along.

use lopdf::{Dictionary, Document, Object};
use pdf_document::TextPaint;

use super::{opacity_of, unplaced, UNSEEN};
use crate::encoding::fallback::{face_for, font_look_by_words, without_subset_tag};
use crate::encoding::font_name::is_of_icons;
use crate::encoding::resolved_name;
use crate::parse::{decode_stream, LocatedTextRun, Matrix};
use crate::restyle::synthetic::{shear_of, with_shear, FILL_AND_STROKE, SHEAR_THRESHOLD};
use crate::style::{descendant_font, TextRunStyle};
use crate::text_style::strokes_in_its_fill;

/// What fonts with no letters in them have in their names.
const NO_LETTERS: [&str; 8] = [
    "symbol",
    "dingbat",
    "wingding",
    "webding",
    "emoji",
    "icomoon",
    "glyphicon",
    "awesome",
];

const MAX_CMAP_BYTES: usize = 4 * 1024 * 1024;

/// How many CMaps may each be written on top of the next.
const MAX_CMAPS: usize = 8;

pub(super) fn is_composite(document: &Document, font: &Dictionary) -> bool {
    resolved_name(document, font, b"Subtype").as_deref() == Some("Type0")
}

/// Whether `text`, in the composite `font`, is a line of letters as far as can
/// be told: a font need not say what its codes are.
pub(super) fn is_text(document: &Document, font: &Dictionary, text: &str) -> bool {
    let is_letter = |char: char| char.is_alphanumeric() || char == '\u{FFFD}';
    let name = resolved_name(document, &described(document, font), b"BaseFont").unwrap_or_default();
    let letters = name.to_ascii_lowercase();
    text.chars().any(is_letter)
        && !NO_LETTERS.iter().any(|word| letters.contains(word))
        && !is_of_icons(without_subset_tag(&name))
        && !is_vertical(document, font)
}

/// Turns the look of `found`, in the composite `font`, into that of the same
/// text in the closest standard font. Gives the name of that.
pub(super) fn in_a_standard_font(
    document: &Document,
    resources: &Dictionary,
    font: &Dictionary,
    found: &LocatedTextRun,
    style: &mut TextRunStyle,
    paint: &mut TextPaint,
) -> &'static str {
    let mut look = font_look_by_words(document, &described(document, font));
    // Bold and slant that are faked are those of the font from here on, or
    // there would be two of them.
    let (fill, _) = opacity_of(document, resources, &paint.state);
    if style.render_mode == FILL_AND_STROKE
        && fill > UNSEEN
        && strokes_in_its_fill(document, resources, found)
    {
        look.bold = true;
        style.render_mode = 0;
        paint.state.extend_from_slice(b" 0 Tr");
    }
    // Leaning is of the two matrices together, so what is left upright is too.
    let page = Matrix::from(paint.ctm);
    let placed = Matrix::from(paint.text_matrix).then(page);
    if let (true, Some(back)) = (shear_of(placed).abs() > SHEAR_THRESHOLD, page.invert()) {
        look.italic = true;
        paint.text_matrix = unplaced(with_shear(placed, 0.0).then(back));
    }
    // What comes after a letter shown on its own is where the next one is put.
    if found.placement.glyphs < 2 {
        style.char_spacing = 0.0;
        paint.state.extend_from_slice(b" 0 Tc");
    }
    let face = face_for(look);
    style.base_font = face.to_string();
    (style.bold, style.italic) = (look.bold, look.italic);
    face
}

/// The font that tells what `font` looks like: the one it is made of, by the
/// name of the whole if it has none, or the whole if that cannot be read.
fn described(document: &Document, font: &Dictionary) -> Dictionary {
    let Some(mut part) = descendant_font(document, font) else {
        return font.clone();
    };
    if let (None, Ok(name)) = (
        resolved_name(document, &part, b"BaseFont"),
        font.get(b"BaseFont"),
    ) {
        part.set("BaseFont", name.clone());
    }
    part
}

/// Whether `font` writes from top to bottom.
pub(crate) fn is_vertical(document: &Document, font: &Dictionary) -> bool {
    let mut next = font.get(b"Encoding").ok();
    for _ in 0..MAX_CMAPS {
        let (stream, id) = match next {
            Some(Object::Name(name)) => return is_vertical_name(name),
            Some(Object::Reference(id)) => match document.get_object(*id) {
                Ok(Object::Name(name)) => return is_vertical_name(name),
                Ok(Object::Stream(stream)) => (stream, *id),
                _ => return false,
            },
            _ => return false,
        };
        let told = match stream.dict.get(b"WMode") {
            Ok(Object::Reference(id)) => document.get_object(*id).ok(),
            Ok(direct) => Some(direct),
            Err(_) => None,
        };
        let written = || {
            let cmap = decode_stream(document, stream, id, MAX_CMAP_BYTES).ok()?;
            writing_mode(&cmap.bytes)
        };
        if let Some(mode) = told.and_then(|mode| mode.as_i64().ok()).or_else(written) {
            return mode == 1;
        }
        next = stream.dict.get(b"UseCMap").ok();
    }
    false
}

fn is_vertical_name(cmap: &[u8]) -> bool {
    cmap == b"V" || cmap.ends_with(b"-V")
}

/// The number after the `/WMode` of a CMap.
fn writing_mode(cmap: &[u8]) -> Option<i64> {
    const KEY: &[u8] = b"/WMode";
    let at = cmap.windows(KEY.len()).position(|bytes| bytes == KEY)?;
    let mut words = cmap[at + KEY.len()..].split(|byte| byte.is_ascii_whitespace());
    let number = words.find(|word| !word.is_empty())?;
    std::str::from_utf8(number).ok()?.parse().ok()
}

#[cfg(test)]
mod tests;

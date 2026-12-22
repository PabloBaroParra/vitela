//! What selected text looks like, and how its size is written and read. Pure:
//! no widgets, no session.

use pdf_document::{Color, TextRun};
use pdf_edit::{Alignment, TextStyleOffer, TextStyleRefusal, TEXT_SIZES_PT};

use crate::app::content_edit::inspector::frame::parse_length;
use crate::app::i18n::shortest;

/// Finer than anyone types a size, and what the field shows is what is kept.
const SIZE_DECIMALS: usize = 2;
pub(super) const UNIT: &str = "pt";

/// One value for all of the text, or several.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Shared<T> {
    One(T),
    Mixed,
}

impl<T: PartialEq> Shared<T> {
    /// `None` when there is nothing to share it.
    fn of(mut values: impl Iterator<Item = T>) -> Option<Self> {
        let first = values.next()?;
        Some(if values.all(|value| value == first) {
            Self::One(first)
        } else {
            Self::Mixed
        })
    }
}

/// The lines of one paragraph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Paragraph {
    pub(super) alignment: Alignment,
    /// From one baseline to the next, in points.
    pub(super) spacing: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Look {
    pub(super) font: Shared<String>,
    /// In points, to the field's decimals.
    pub(super) size: Shared<f64>,
    /// `None` for a colour that cannot be told, which is not black.
    pub(super) color: Shared<Option<Color>>,
    /// Where the text is one paragraph of several lines.
    pub(super) paragraph: Option<Paragraph>,
    /// Why some of it cannot take another size, and another colour.
    pub(super) size_refusal: Option<TextStyleRefusal>,
    pub(super) color_refusal: Option<TextStyleRefusal>,
}

impl Look {
    /// The look of `runs`, which `offers` say one by one. A run can be told
    /// in pieces, so there may be more of those.
    pub(crate) fn of(runs: &[TextRun], offers: &[TextStyleOffer]) -> Option<Self> {
        let styles = || offers.iter().map(|offer| &offer.style);
        Some(Self {
            font: Shared::of(styles().map(|style| font_name(&style.base_font)))?,
            size: Shared::of(styles().map(|style| rounded(style.font_size)))?,
            color: Shared::of(
                styles().map(|style| style.fill_known.then(|| color_of(style.fill_rgb))),
            )?,
            paragraph: paragraph(runs),
            size_refusal: offers.iter().find_map(|offer| offer.size.err()),
            color_refusal: offers.iter().find_map(|offer| offer.fill.err()),
        })
    }

    /// The size as its field shows it: nothing where there are several.
    pub(super) fn size_text(&self) -> String {
        match self.size {
            Shared::One(size) => shortest(size, SIZE_DECIMALS),
            Shared::Mixed => String::new(),
        }
    }
}

/// `runs` as one paragraph of several lines, when that is all they are.
fn paragraph(runs: &[TextRun]) -> Option<Paragraph> {
    let blocks = pdf_edit::group_text_paragraphs(runs);
    let [block] = blocks.as_slice() else {
        return None;
    };
    Some(Paragraph {
        alignment: block.alignment,
        spacing: block.leading?,
    })
}

/// `base_font` without the tag of a subset (`ABCDEF+`), which is the file's
/// and not the font's.
fn font_name(base_font: &str) -> String {
    let name = match base_font.split_once('+') {
        Some((tag, name)) if tag.len() == 6 && tag.bytes().all(|b| b.is_ascii_uppercase()) => name,
        _ => base_font,
    };
    name.to_string()
}

fn rounded(size: f64) -> f64 {
    let scale = 10f64.powi(SIZE_DECIMALS as i32);
    (size * scale).round() / scale
}

/// A size as it was typed, with its unit or without. `None` for what is no
/// size text can have.
pub(super) fn parse_size(text: &str) -> Option<f64> {
    let value = parse_length(text.trim().trim_end_matches(UNIT))?;
    Some(rounded(value)).filter(|size| TEXT_SIZES_PT.contains(size))
}

pub(super) fn color_of(rgb: [f64; 3]) -> Color {
    let [r, g, b] = rgb.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8);
    Color { r, g, b }
}

pub(super) fn rgb_of(color: Color) -> [f64; 3] {
    [color.r, color.g, color.b].map(|channel| f64::from(channel) / 255.0)
}

pub(super) fn alignment_key(alignment: Alignment) -> &'static str {
    match alignment {
        Alignment::Left => "edit-text-look-left",
        Alignment::Center => "edit-text-look-center",
        Alignment::Right => "edit-text-look-right",
    }
}

/// Why the text cannot be changed, in the reader's words.
pub(super) fn refusal_key(refusal: TextStyleRefusal) -> &'static str {
    match refusal {
        TextStyleRefusal::Invisible => "edit-text-look-invisible",
        TextStyleRefusal::Clips => "edit-text-look-clips",
        TextStyleRefusal::OutlineOnly => "edit-text-look-outline",
        TextStyleRefusal::DrawnGlyphs => "edit-text-look-drawn-glyphs",
        TextStyleRefusal::DrawnAgain => "edit-text-look-drawn-again",
        TextStyleRefusal::NoSize => "edit-text-look-no-size",
        TextStyleRefusal::BorrowedColour => "edit-text-look-borrowed-color",
        TextStyleRefusal::SizeOutOfRange => "edit-text-look-size-invalid",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_read_with_its_unit_and_either_separator() {
        for (typed, size) in [
            ("12", Some(12.0)),
            (" 10,5 pt", Some(10.5)),
            ("7.126", Some(7.13)),
            ("1", Some(1.0)),
            ("1000", Some(1000.0)),
            ("0.4", None),
            ("1001", None),
            ("-12", None),
            ("", None),
            ("big", None),
            ("1,2.3", None),
        ] {
            assert_eq!(parse_size(typed), size, "{typed:?}");
        }
    }

    #[test]
    fn only_the_tag_of_a_subset_comes_off_a_font_name() {
        assert_eq!(font_name("ABCDEF+Lato-Bold"), "Lato-Bold");
        assert_eq!(font_name("Lato+Icons"), "Lato+Icons");
        assert_eq!(font_name("abcdef+Lato"), "abcdef+Lato");
    }

    #[test]
    fn a_colour_goes_to_the_page_and_back_as_it_was() {
        let color = Color {
            r: 1,
            g: 127,
            b: 254,
        };
        assert_eq!(color_of(rgb_of(color)), color);
    }

    #[test]
    fn values_that_differ_are_mixed() {
        assert_eq!(Shared::of([1, 1].into_iter()), Some(Shared::One(1)));
        assert_eq!(Shared::of([1, 2].into_iter()), Some(Shared::Mixed));
        assert_eq!(Shared::<u8>::of([].into_iter()), None);
    }
}

//! What selected text looks like, and how its size is written and read. Pure:
//! no widgets, no session.

use pdf_document::{Color, FontFamily, LineAlign, LineAnchor};
use pdf_edit::{ParagraphOffer, TextStyleOffer, TextStyleRefusal, TEXT_SIZES_PT};

use crate::app::content_edit::inspector::frame::parse_length;
use crate::app::i18n::shortest;

/// Finer than anyone types a size or a spacing, and what the field shows is
/// what is kept.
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

/// The font of some text: one of those it can be given, bold and slanted
/// alike, since Bold and Italic say that; or another, by its name.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Font {
    Family(FontFamily),
    Other(String),
}

impl Font {
    fn of(base_font: &str) -> Self {
        let name = font_name(base_font);
        match name.as_str() {
            "Helvetica" | "Helvetica-Bold" | "Helvetica-Oblique" | "Helvetica-BoldOblique" => {
                Self::Family(FontFamily::Helvetica)
            }
            "Times-Roman" | "Times-Bold" | "Times-Italic" | "Times-BoldItalic" => {
                Self::Family(FontFamily::TimesRoman)
            }
            "Courier" | "Courier-Bold" | "Courier-Oblique" | "Courier-BoldOblique" => {
                Self::Family(FontFamily::Courier)
            }
            _ => Self::Other(name),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Look {
    pub(super) font: Shared<Font>,
    /// In points, to the field's decimals.
    pub(crate) size: Shared<f64>,
    /// What is added between its letters, the same way.
    pub(crate) letters: Shared<f64>,
    /// `None` for a colour that cannot be told, which is not black.
    pub(crate) color: Shared<Option<Color>>,
    /// Where the text is one paragraph of several lines.
    pub(super) paragraph: Option<ParagraphOffer>,
    /// Why some of it cannot take another size, and another colour.
    pub(crate) size_refusal: Option<TextStyleRefusal>,
    pub(super) color_refusal: Option<TextStyleRefusal>,
}

impl Look {
    /// The look of the text that `offers` say run by run, and `paragraph` of
    /// its lines together.
    pub(crate) fn of(offers: &[TextStyleOffer], paragraph: Option<ParagraphOffer>) -> Option<Self> {
        let styles = || offers.iter().map(|offer| &offer.style);
        Some(Self {
            font: Shared::of(styles().map(|style| Font::of(&style.base_font)))?,
            size: Shared::of(styles().map(|style| rounded(style.font_size)))?,
            letters: Shared::of(offers.iter().map(|offer| rounded(offer.letter_spacing)))?,
            color: Shared::of(
                styles().map(|style| style.fill_known.then(|| color_of(style.fill_rgb))),
            )?,
            paragraph,
            size_refusal: offers.iter().find_map(|offer| offer.size.err()),
            color_refusal: offers.iter().find_map(|offer| offer.fill.err()),
        })
    }

    /// The size as its field shows it: nothing where there are several.
    pub(super) fn size_text(&self) -> String {
        points_text(&self.size)
    }

    /// The letter spacing, the same way.
    pub(super) fn letters_text(&self) -> String {
        points_text(&self.letters)
    }

    /// Which of the buttons its lines have down.
    pub(super) fn align(&self) -> Option<LineAlign> {
        let lines = self.paragraph.as_ref()?;
        Some(if lines.justified {
            LineAlign::Justified
        } else {
            lines.alignment.into()
        })
    }

    /// The line spacing, to the field's decimals.
    pub(super) fn spacing(&self) -> Option<f64> {
        self.paragraph.as_ref().map(|lines| rounded(lines.leading))
    }

    /// The same as its field shows it.
    pub(super) fn spacing_text(&self) -> String {
        let shown = |spacing| shortest(spacing, SIZE_DECIMALS);
        self.spacing().map(shown).unwrap_or_default()
    }
}

fn points_text(points: &Shared<f64>) -> String {
    match points {
        Shared::One(points) => shortest(*points, SIZE_DECIMALS),
        Shared::Mixed => String::new(),
    }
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
    // What is next to nothing is not less than nothing: there is no "-0".
    (size * scale).round() / scale + 0.0
}

/// A size as it was typed, with its unit or without. `None` for what is no
/// size text can have.
pub(super) fn parse_size(text: &str) -> Option<f64> {
    let value = parse_length(text.trim().trim_end_matches(UNIT))?;
    Some(rounded(value)).filter(|size| TEXT_SIZES_PT.contains(size))
}

/// A line spacing as it was typed. Whether it is one the text can have is
/// told by its size.
pub(super) fn parse_spacing(text: &str) -> Option<f64> {
    let value = parse_length(text.trim().trim_end_matches(UNIT))?;
    Some(rounded(value)).filter(|spacing| *spacing > 0.0)
}

/// A letter spacing as it was typed: none and less than that are some too.
/// Whether it is one the text can have is told by its size.
pub(super) fn parse_letters(text: &str) -> Option<f64> {
    parse_length(text.trim().trim_end_matches(UNIT)).map(rounded)
}

pub(crate) fn color_of(rgb: [f64; 3]) -> Color {
    let [r, g, b] = rgb.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8);
    Color { r, g, b }
}

pub(crate) fn rgb_of(color: Color) -> [f64; 3] {
    [color.r, color.g, color.b].map(|channel| f64::from(channel) / 255.0)
}

pub(super) fn alignment_key(align: LineAlign) -> &'static str {
    match align {
        LineAlign::To(LineAnchor::Left) => "edit-text-look-left",
        LineAlign::To(LineAnchor::Center) => "edit-text-look-center",
        LineAlign::To(LineAnchor::Right) => "edit-text-look-right",
        LineAlign::Justified => "edit-text-look-justified",
    }
}

/// What pressing the button of `align` does.
pub(super) fn align_key(align: LineAlign) -> &'static str {
    match align {
        LineAlign::To(LineAnchor::Left) => "edit-text-look-align-left",
        LineAlign::To(LineAnchor::Center) => "edit-text-look-align-center",
        LineAlign::To(LineAnchor::Right) => "edit-text-look-align-right",
        LineAlign::Justified => "edit-text-look-align-justified",
    }
}

/// Why the text cannot be changed, in the reader's words.
pub(crate) fn refusal_key(refusal: TextStyleRefusal) -> &'static str {
    match refusal {
        TextStyleRefusal::Invisible => "edit-text-look-invisible",
        TextStyleRefusal::Clips => "edit-text-look-clips",
        TextStyleRefusal::OutlineOnly => "edit-text-look-outline",
        TextStyleRefusal::DrawnGlyphs => "edit-text-look-drawn-glyphs",
        TextStyleRefusal::DrawnAgain => "edit-text-look-drawn-again",
        TextStyleRefusal::NoSize => "edit-text-look-no-size",
        TextStyleRefusal::BorrowedColour => "edit-text-look-borrowed-color",
        TextStyleRefusal::SizeOutOfRange => "edit-text-look-size-invalid",
        TextStyleRefusal::NotOneParagraph => "edit-text-look-not-a-paragraph",
        TextStyleRefusal::SharedLine => "edit-text-look-shared-line",
        TextStyleRefusal::PaintedTwice => "edit-text-look-painted-twice",
        TextStyleRefusal::InTheWay => "edit-text-look-in-the-way",
        TextStyleRefusal::TextBeside => "edit-text-look-text-beside",
        TextStyleRefusal::NotLevel => "edit-text-look-not-level",
        TextStyleRefusal::InForm => "edit-text-look-in-form",
        TextStyleRefusal::Clipped => "edit-text-look-clipped",
        TextStyleRefusal::SpacingOutOfRange => "edit-text-look-spacing-invalid",
        TextStyleRefusal::LetterSpacingOutOfRange => "edit-text-look-letters-invalid",
        TextStyleRefusal::NoSpaces => "edit-text-look-no-spaces",
        TextStyleRefusal::GapsTooWide => "edit-text-look-gaps-too-wide",
        TextStyleRefusal::WordsPutApart => "edit-text-look-words-put-apart",
        TextStyleRefusal::LettersMissing => "edit-text-look-letters-missing",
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
    fn a_spacing_is_read_the_same_way() {
        for (typed, spacing) in [
            ("14,4 pt", Some(14.4)),
            ("7.126", Some(7.13)),
            ("0.001", None),
            ("0", None),
            ("-14", None),
            ("", None),
            ("wide", None),
        ] {
            assert_eq!(parse_spacing(typed), spacing, "{typed:?}");
        }
    }

    #[test]
    fn a_letter_spacing_can_be_none_or_less() {
        for (typed, spacing) in [
            ("1,5 pt", Some(1.5)),
            ("0", Some(0.0)),
            ("-0.5", Some(-0.5)),
            ("0.126", Some(0.13)),
            ("", None),
            ("inf", None),
            ("wide", None),
        ] {
            assert_eq!(parse_letters(typed), spacing, "{typed:?}");
        }
        let none = parse_letters("-0.001").expect("a number");
        assert_eq!(points_text(&Shared::One(none)), "0", "and not -0");
    }

    #[test]
    fn only_the_tag_of_a_subset_comes_off_a_font_name() {
        assert_eq!(font_name("ABCDEF+Lato-Bold"), "Lato-Bold");
        assert_eq!(font_name("Lato+Icons"), "Lato+Icons");
        assert_eq!(font_name("abcdef+Lato"), "abcdef+Lato");
    }

    #[test]
    fn a_face_of_a_font_text_can_be_given_goes_by_its_family() {
        use FontFamily::{Courier, Helvetica, TimesRoman};
        for (name, family) in [
            ("Helvetica", Helvetica),
            ("ABCDEF+Helvetica-BoldOblique", Helvetica),
            ("Times-Bold", TimesRoman),
            ("Courier-Oblique", Courier),
        ] {
            assert_eq!(Font::of(name), Font::Family(family), "{name}");
        }
        for name in ["Helvetica-Light", "TimesNewRoman", "CourierNew", ""] {
            assert_eq!(Font::of(name), Font::Other(name.to_string()));
        }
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

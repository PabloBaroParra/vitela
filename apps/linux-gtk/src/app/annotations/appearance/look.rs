//! What a selected annotation looks like, and how its numbers are written and
//! read. Pure: no widgets, no session.

use std::num::NonZeroU8;

use pdf_document::annotation::{DashPattern, Opacity};
use pdf_document::{Annotation, AnnotationKind, Color, FontFamily};

use crate::app::content_edit::inspector::frame::parse_length;
use crate::app::i18n::fixed;

use super::super::style::{annotation_opacity, selected_color, stroke_dash, stroke_width};

/// The text sizes offered, in points: the ones a form field takes.
const SIZES_PT: std::ops::RangeInclusive<f64> = 4.0..=400.0;
/// Finer than anyone types a size, and what the field shows is what is kept.
const SIZE_DECIMALS: usize = 2;

/// The look of one annotation. A part it does not have is `None`, and its row
/// is not shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Look {
    pub(super) color: Color,
    pub(super) opacity: Option<Opacity>,
    pub(super) width: Option<NonZeroU8>,
    pub(super) dash: Option<DashPattern>,
    pub(super) font: Option<FontFamily>,
    pub(super) size_pt: Option<f64>,
}

impl Look {
    /// `None` for what has no look to change: notes, stamps, and comments the
    /// file carried, which their own appearance draws.
    pub(super) fn of(annotation: &Annotation) -> Option<Self> {
        let style = match &annotation.kind {
            AnnotationKind::FreeText { style, .. } => Some(style),
            _ => None,
        };
        Some(Self {
            color: selected_color(annotation)?,
            opacity: annotation_opacity(annotation),
            width: stroke_width(annotation),
            dash: stroke_dash(annotation),
            font: style.map(|style| style.font),
            size_pt: style.map(|style| style.size_pt),
        })
    }
}

/// The values that are typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app::annotations) enum Field {
    Opacity,
    Width,
    Size,
}

/// A value read from a [`Field`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Typed {
    Opacity(Opacity),
    Width(NonZeroU8),
    Size(f64),
}

impl Field {
    pub(super) const ALL: [Self; 3] = [Self::Opacity, Self::Width, Self::Size];

    pub(super) fn index(self) -> usize {
        self as usize
    }

    pub(super) fn caption_key(self) -> &'static str {
        match self {
            Self::Opacity => "annotate-opacity",
            Self::Width => "annotate-stroke-width",
            Self::Size => "annotate-appearance-size",
        }
    }

    pub(super) fn name_key(self) -> &'static str {
        match self {
            Self::Opacity => "annotate-appearance-opacity-name",
            Self::Width => "annotate-appearance-width-name",
            Self::Size => "annotate-appearance-size-name",
        }
    }

    /// What is said when what was typed is no such value.
    pub(super) fn invalid_key(self) -> &'static str {
        match self {
            Self::Opacity => "annotate-appearance-opacity-invalid",
            Self::Width => "annotate-appearance-width-invalid",
            Self::Size => "annotate-appearance-size-invalid",
        }
    }

    pub(super) fn unit(self) -> &'static str {
        match self {
            Self::Opacity => "%",
            Self::Width | Self::Size => "pt",
        }
    }

    pub(super) fn of(self, look: Look) -> Option<Typed> {
        match self {
            Self::Opacity => look.opacity.map(Typed::Opacity),
            Self::Width => look.width.map(Typed::Width),
            Self::Size => look.size_pt.map(Typed::Size),
        }
    }

    /// The value `text` writes, its unit typed or not.
    pub(super) fn parse(self, text: &str) -> Option<Typed> {
        let value = parse_length(text.trim().trim_end_matches(self.unit()))?;
        let whole = || Some(value as u8).filter(|whole| f64::from(*whole) == value);
        match self {
            Self::Opacity => whole().and_then(Opacity::from_percent).map(Typed::Opacity),
            Self::Width => whole().and_then(NonZeroU8::new).map(Typed::Width),
            Self::Size => {
                let scale = 10f64.powi(SIZE_DECIMALS as i32);
                SIZES_PT
                    .contains(&value)
                    .then(|| Typed::Size((value * scale).round() / scale))
            }
        }
    }
}

impl Typed {
    /// As the field shows it: no zeros at the end.
    pub(super) fn text(self) -> String {
        match self {
            Self::Opacity(opacity) => opacity.percent().to_string(),
            Self::Width(width) => width.to_string(),
            Self::Size(size) => {
                let text = fixed(size, SIZE_DECIMALS);
                let text = text.trim_end_matches('0').trim_end_matches(['.', ',']);
                text.to_string()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::i18n::{speak, Language};

    #[test]
    fn a_value_is_typed_with_its_unit_or_without_and_shown_one_way() {
        for (field, typed, text) in [
            (Field::Opacity, "50", "50"),
            (Field::Opacity, " 50 % ", "50"),
            (Field::Width, "3.0", "3"),
            (Field::Width, "3 pt", "3"),
            (Field::Size, "18", "18"),
            (Field::Size, "100", "100"),
            (Field::Size, "10,5pt", "10.5"),
            (Field::Size, "10.126", "10.13"),
        ] {
            let value = field.parse(typed).unwrap_or_else(|| panic!("{typed}"));
            assert_eq!(value.text(), text, "{typed}");
            assert_eq!(field.parse(text), Some(value), "{typed} reads back");
        }
        let _spanish = speak(Language::Spanish);
        assert_eq!(Typed::Size(10.5).text(), "10,5");
    }

    #[test]
    fn what_the_model_cannot_hold_is_not_a_value() {
        for (field, typed) in [
            (Field::Opacity, "0"),
            (Field::Opacity, "101"),
            (Field::Opacity, "49.5"),
            (Field::Opacity, ""),
            (Field::Width, "0"),
            (Field::Width, "-2"),
            (Field::Width, "1.5"),
            (Field::Width, "256"),
            (Field::Width, "thick"),
            (Field::Size, "3.9"),
            (Field::Size, "401"),
            (Field::Size, "NaN"),
        ] {
            assert_eq!(field.parse(typed), None, "{field:?} {typed}");
        }
    }
}

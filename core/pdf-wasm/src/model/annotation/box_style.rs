//! The look of a text box's text: its font, its size and its colour.
//!
//! JavaScript names a font by a word and any of the three may be left out
//! ([`BoxStyleChange`]); they are untrusted, so a font the core has not, or a
//! size out of range, is refused here with `UnsupportedOperation`. What a
//! change does to the box is the core's (`pdf_annotate::restyle_free_text`).

use std::ops::RangeInclusive;

use pdf_annotate::AnnotateError;
use pdf_document::{Annotation, AnnotationKind, Color, FontFamily, Rect, TextStyle};

use crate::error::{EngineError, ErrorKind};

/// The text sizes taken, in points: linux-gtk's (`appearance::look`).
const SIZES_PT: RangeInclusive<f64> = 4.0..=400.0;
/// What a shell's geometry may round off a box traced as narrow as it allows.
const ROUNDING_PT: f64 = 0.01;

/// What an edit asks of a text box's look; `None` leaves that as it is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BoxStyleChange {
    /// See [`font_name`].
    pub font: Option<String>,
    pub size_pt: Option<f64>,
    pub color: Option<Color>,
}

impl BoxStyleChange {
    /// `style` with what this asks for in place of what it had.
    pub(super) fn applied_to(&self, mut style: TextStyle) -> Result<TextStyle, EngineError> {
        if let Some(name) = &self.font {
            style.font = FontFamily::ALL
                .into_iter()
                .find(|font| font_name(*font) == name)
                .ok_or_else(|| {
                    refused("the text of a box is in Helvetica, Times or Courier".to_string())
                })?;
        }
        if let Some(size) = self.size_pt {
            if !SIZES_PT.contains(&size) {
                return Err(refused(format!(
                    "the text of a box is from {} to {} points, not {size}",
                    SIZES_PT.start(),
                    SIZES_PT.end()
                )));
            }
            style.size_pt = size;
        }
        if let Some(color) = self.color {
            style.color = color;
        }
        Ok(style)
    }
}

/// Gives a text box what `change` asks for; `lower_edge` is the y its page
/// ends at. Refused, with nothing changed, when the text would no longer fit
/// the box: `TextBoxTooNarrow` for its width, `TextBoxNoRoom` for its height,
/// however far down the page it grew.
pub(super) fn restyle(
    annotation: &mut Annotation,
    change: &BoxStyleChange,
    lower_edge: f64,
) -> Result<(), EngineError> {
    let AnnotationKind::FreeText { rect, style, .. } = &annotation.kind else {
        return Err(refused(
            "only a text box has a font and a size to change".to_string(),
        ));
    };
    let (rect, style) = (*rect, change.applied_to(*style)?);
    pdf_annotate::restyle_free_text(annotation, style, rect.y - lower_edge).map_err(|error| {
        match error {
            AnnotateError::InvalidRect if too_narrow(&rect, &style) => letter_too_wide(),
            AnnotateError::InvalidRect => no_room(),
            other => other.into(),
        }
    })
}

/// Holds a new box, drawn at `rect`, to what [`restyle`] asks of one already
/// there: refused as it is when no box from that top down to `lower_edge`
/// would show the text.
pub(super) fn check_fits(
    rect: &Rect,
    contents: &str,
    style: &TextStyle,
    lower_edge: f64,
) -> Result<(), EngineError> {
    let traced = Rect {
        width: rect.width + ROUNDING_PT,
        ..*rect
    };
    if too_narrow(&traced, style) {
        return Err(letter_too_wide());
    }
    let to_the_edge = rect.y + rect.height - lower_edge;
    let height = rect.height.max(to_the_edge);
    if pdf_annotate::layout_free_text(contents, style, rect.width, height)?.overflow {
        return Err(no_room());
    }
    Ok(())
}

fn too_narrow(rect: &Rect, style: &TextStyle) -> bool {
    pdf_annotate::min_free_text_size(style).0 > rect.width
}

fn letter_too_wide() -> EngineError {
    EngineError::new(
        ErrorKind::TextBoxTooNarrow,
        "one letter of the text is wider than its box",
    )
}

fn no_room() -> EngineError {
    EngineError::new(
        ErrorKind::TextBoxNoRoom,
        "the page ends before the text of the box does",
    )
}

/// The font as JavaScript names it: `helvetica`, `timesRoman` or `courier`.
pub fn font_name(font: FontFamily) -> &'static str {
    match font {
        FontFamily::Helvetica => "helvetica",
        FontFamily::TimesRoman => "timesRoman",
        FontFamily::Courier => "courier",
    }
}

fn refused(message: String) -> EngineError {
    EngineError::new(ErrorKind::UnsupportedOperation, message)
}

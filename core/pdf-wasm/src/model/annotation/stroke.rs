//! The line of a shape or an ink stroke: its width, opacity and dash.
//!
//! JavaScript names the three as plain numbers and a word, any of them left
//! out ([`StrokeChange`]); they are untrusted, so each is checked against
//! the core's own types here, and one that no line can have is refused with
//! `UnsupportedOperation` rather than rounded: a whole number of points from
//! 1 to 255, a whole percentage from 1 to 100, and a dash the core knows.

use std::num::NonZeroU8;

use pdf_document::annotation::{DashPattern, Opacity};
use pdf_document::AnnotationKind;

use crate::error::{EngineError, ErrorKind};

/// How the line of a shape or an ink stroke is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stroke {
    pub width_pt: NonZeroU8,
    pub opacity: Opacity,
    pub dash: DashPattern,
}

/// What an edit asks of a line, as it came in; `None` leaves that as it is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StrokeChange {
    pub width_pt: Option<f64>,
    pub opacity_percent: Option<f64>,
    /// See [`Stroke::dash_name`].
    pub dash: Option<String>,
}

impl Stroke {
    /// The dash as JavaScript names it: `solid`, `dashed` or `dotted`.
    pub fn dash_name(&self) -> &'static str {
        dash_name(self.dash)
    }
}

impl StrokeChange {
    /// `stroke` with what this asks for in place of what it had.
    fn applied_to(&self, mut stroke: Stroke) -> Result<Stroke, EngineError> {
        if let Some(width) = self.width_pt {
            stroke.width_pt = whole(width).and_then(NonZeroU8::new).ok_or_else(|| {
                refused(format!(
                    "a stroke is a whole number of points wide, from 1 to 255, not {width}"
                ))
            })?;
        }
        if let Some(percent) = self.opacity_percent {
            stroke.opacity = whole(percent)
                .and_then(Opacity::from_percent)
                .ok_or_else(|| {
                    refused(format!(
                        "an opacity is a whole percentage from 1 to 100, not {percent}"
                    ))
                })?;
        }
        if let Some(name) = &self.dash {
            stroke.dash = DashPattern::ALL
                .into_iter()
                .find(|dash| dash_name(*dash) == name)
                .ok_or_else(|| refused("a line is solid, dashed or dotted".to_string()))?;
        }
        Ok(stroke)
    }
}

/// Gives the line of `kind` what `change` asks for. Refused, with `kind`
/// untouched, for a value no line can have or a kind that has no line.
pub(super) fn restroke(
    kind: &mut AnnotationKind,
    change: &StrokeChange,
) -> Result<(), EngineError> {
    let (AnnotationKind::Shape {
        width_pt,
        opacity,
        dash,
        ..
    }
    | AnnotationKind::Ink {
        width_pt,
        opacity,
        dash,
        ..
    }) = kind
    else {
        return Err(refused(
            "only a shape or an ink stroke has a line to change".to_string(),
        ));
    };
    let stroke = change.applied_to(Stroke {
        width_pt: *width_pt,
        opacity: *opacity,
        dash: *dash,
    })?;
    (*width_pt, *opacity, *dash) = (stroke.width_pt, stroke.opacity, stroke.dash);
    Ok(())
}

/// `value` when it is a whole number a byte can hold (NaN is not one).
fn whole(value: f64) -> Option<u8> {
    // A float cast saturates and takes NaN to 0, so only an exact value survives the way back.
    let byte = value as u8;
    (f64::from(byte) == value).then_some(byte)
}

fn dash_name(dash: DashPattern) -> &'static str {
    match dash {
        DashPattern::Solid => "solid",
        DashPattern::Dashed => "dashed",
        DashPattern::Dotted => "dotted",
    }
}

fn refused(message: String) -> EngineError {
    EngineError::new(ErrorKind::UnsupportedOperation, message)
}

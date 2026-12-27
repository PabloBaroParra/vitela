//! How an annotation is drawn, beside its colour: opacity, and the width and
//! dash of the line of a shape or an ink stroke.
//!
//! A shell reads the three together in `FfiAnnotation::style` and writes them
//! back together with `FfiEditCommand::SetAnnotationStyle`, one undo step. A
//! value no annotation can have is refused rather than rounded, and so is a
//! line for a kind that has none.

use std::num::NonZeroU8;

use pdf_document::annotation::{DashPattern, Opacity};
use pdf_document::{Annotation, AnnotationId, AnnotationKind, AnnotationSet, Command};

use crate::error::FfiError;

/// Mirrors `pdf_document::annotation::DashPattern`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiDashPattern {
    Solid,
    /// Three stroke widths on, three off.
    Dashed,
    /// One stroke width on, two off.
    Dotted,
}

/// The line of a shape or an ink stroke.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct FfiStroke {
    /// Whole points, from 1.
    pub width_pt: u8,
    pub dash: FfiDashPattern,
}

/// See the module docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct FfiAnnotationStyle {
    /// From 1 to 100.
    pub opacity_percent: u8,
    /// `None` for text markup, which has no line of its own.
    pub stroke: Option<FfiStroke>,
}

impl From<DashPattern> for FfiDashPattern {
    fn from(dash: DashPattern) -> Self {
        match dash {
            DashPattern::Solid => Self::Solid,
            DashPattern::Dashed => Self::Dashed,
            DashPattern::Dotted => Self::Dotted,
        }
    }
}

impl From<FfiDashPattern> for DashPattern {
    fn from(dash: FfiDashPattern) -> Self {
        match dash {
            FfiDashPattern::Solid => Self::Solid,
            FfiDashPattern::Dashed => Self::Dashed,
            FfiDashPattern::Dotted => Self::Dotted,
        }
    }
}

/// The style of `kind`, or `None` for a kind that has none to change.
pub(crate) fn style_of(kind: &AnnotationKind) -> Option<FfiAnnotationStyle> {
    match kind {
        AnnotationKind::Highlight { opacity, .. }
        | AnnotationKind::Underline { opacity, .. }
        | AnnotationKind::Strikeout { opacity, .. } => Some(FfiAnnotationStyle {
            opacity_percent: opacity.percent(),
            stroke: None,
        }),
        AnnotationKind::Ink {
            width_pt,
            opacity,
            dash,
            ..
        }
        | AnnotationKind::Shape {
            width_pt,
            opacity,
            dash,
            ..
        } => Some(FfiAnnotationStyle {
            opacity_percent: opacity.percent(),
            stroke: Some(FfiStroke {
                width_pt: width_pt.get(),
                dash: (*dash).into(),
            }),
        }),
        _ => None,
    }
}

/// The command that gives annotation `id` this `style`, or `None` when it
/// already has it.
pub(crate) fn set_style(
    annotations: &AnnotationSet,
    id: u64,
    style: FfiAnnotationStyle,
) -> Result<Option<Command>, FfiError> {
    let id = AnnotationId(id);
    let mut after = annotations
        .get(id)
        .cloned()
        .ok_or(pdf_annotate::AnnotateError::AnnotationNotFound(id))?;
    apply(&mut after, style)?;
    Ok(pdf_annotate::replace_annotation(annotations, after)?)
}

/// `add`, a command that adds an annotation, with that annotation in `style`.
pub(crate) fn styled(mut add: Command, style: FfiAnnotationStyle) -> Result<Command, FfiError> {
    if let Command::AddAnnotation(annotation) = &mut add {
        apply(annotation, style)?;
    }
    Ok(add)
}

fn apply(annotation: &mut Annotation, style: FfiAnnotationStyle) -> Result<(), FfiError> {
    let new_opacity = Opacity::from_percent(style.opacity_percent)
        .ok_or_else(|| refused("an opacity is a percentage from 1 to 100"))?;
    match (&mut annotation.kind, style.stroke) {
        (
            AnnotationKind::Highlight { opacity, .. }
            | AnnotationKind::Underline { opacity, .. }
            | AnnotationKind::Strikeout { opacity, .. },
            None,
        ) => *opacity = new_opacity,
        (
            AnnotationKind::Ink {
                width_pt,
                opacity,
                dash,
                ..
            }
            | AnnotationKind::Shape {
                width_pt,
                opacity,
                dash,
                ..
            },
            Some(stroke),
        ) => {
            *width_pt = NonZeroU8::new(stroke.width_pt)
                .ok_or_else(|| refused("a stroke is at least 1 point wide"))?;
            *opacity = new_opacity;
            *dash = stroke.dash.into();
        }
        _ => return Err(refused("this annotation is not drawn in that style")),
    }
    Ok(())
}

fn refused(detail: &str) -> FfiError {
    FfiError::UnsupportedOperation {
        detail: detail.to_string(),
    }
}

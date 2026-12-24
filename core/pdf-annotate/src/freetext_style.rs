//! A placed text box's own look: its family, its size and its colour.
//!
//! The box was drawn for the text it had, so a larger size or a wider family
//! may no longer fit it. Its bottom edge then moves down, as far as the page
//! lets it. Down is the text's own: its lines run along the page's x and
//! stack towards smaller y whatever the page's `/Rotate` is, so the first
//! line stays where it was at every turn.

use pdf_document::{Annotation, AnnotationKind, Rect, TextStyle};

use crate::error::AnnotateError;
use crate::freetext::{is_drawable, layout, min_free_text_size, text_height_pt};

/// Gives a text box `style`, keeping its text and, when the text no longer
/// fits, moving the bottom edge down by no more than `room_pt`.
///
/// Text may already run past its box: typing and resizing allow it. A change
/// that makes that no worse leaves the box as it is; one that would is held
/// by a box that grows to fit all of the text.
///
/// Refused with [`AnnotateError::InvalidRect`], and nothing changed, when the
/// room is not enough or one letter would be wider than the box. A new colour
/// alone takes no room, so it never resizes and is never refused.
pub fn restyle_free_text(
    annotation: &mut Annotation,
    style: TextStyle,
    room_pt: f64,
) -> Result<(), AnnotateError> {
    let AnnotationKind::FreeText {
        rect,
        contents,
        style: current,
    } = &mut annotation.kind
    else {
        return Err(AnnotateError::UnsupportedOperation("restyle text"));
    };
    if (style.font, style.size_pt) != (current.font, current.size_pt) {
        *rect = refitted(*rect, contents, current, &style, room_pt)?;
    }
    *current = style;
    Ok(())
}

fn refitted(
    rect: Rect,
    contents: &str,
    before: &TextStyle,
    after: &TextStyle,
    room_pt: f64,
) -> Result<Rect, AnnotateError> {
    if !(after.size_pt.is_finite() && after.size_pt > 0.0 && is_drawable(&rect)) {
        return Err(AnnotateError::InvalidRect);
    }
    let (min_width, min_height) = min_free_text_size(after);
    if min_width > rect.width.max(min_free_text_size(before).0) {
        return Err(AnnotateError::InvalidRect);
    }
    let height_in = |style: &TextStyle| -> Result<f64, AnnotateError> {
        let lines = layout(contents, style, rect.width, rect.height)?.lines;
        Ok(text_height_pt(&lines, style.size_pt))
    };
    let needed = height_in(after)?;
    if needed <= rect.height || needed <= height_in(before)? {
        return Ok(rect);
    }
    let height = needed.max(min_height);
    let growth = height - rect.height;
    if growth > room_pt {
        return Err(AnnotateError::InvalidRect);
    }
    Ok(Rect {
        y: rect.y - growth,
        height,
        ..rect
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_free_text;
    use pdf_document::{AnnotationId, Color, FontFamily, PageId};

    const RECT: Rect = Rect {
        x: 100.0,
        y: 600.0,
        width: 100.0,
        height: 40.0,
    };
    const TEXT: &str = "Canción de años y más palabras";

    fn text_box() -> Annotation {
        crate::free_text(AnnotationId(1), PageId(0), RECT, TEXT).expect("valid")
    }

    fn sized(size_pt: f64) -> TextStyle {
        TextStyle {
            size_pt,
            ..crate::default_free_text_style()
        }
    }

    fn parts(annotation: &Annotation) -> (Rect, String, TextStyle) {
        match &annotation.kind {
            AnnotationKind::FreeText {
                rect,
                contents,
                style,
            } => (*rect, contents.clone(), *style),
            other => panic!("not a text box: {other:?}"),
        }
    }

    fn overflows(annotation: &Annotation) -> bool {
        let (rect, contents, style) = parts(annotation);
        layout_free_text(&contents, &style, rect.width, rect.height)
            .expect("lays out")
            .overflow
    }

    #[test]
    fn a_change_that_fits_leaves_the_box_alone() {
        for style in [
            sized(8.0),
            TextStyle {
                color: Color { r: 9, g: 8, b: 7 },
                ..sized(12.0)
            },
            TextStyle {
                font: FontFamily::TimesRoman,
                ..sized(12.0)
            },
        ] {
            let mut annotation = text_box();
            assert!(!overflows(&annotation));
            restyle_free_text(&mut annotation, style, 0.0).expect("fits");
            assert_eq!(parts(&annotation), (RECT, TEXT.to_string(), style));
        }
    }

    /// The text keeps its first line where it was and the box is exactly as
    /// tall as the text needs.
    #[test]
    fn a_larger_size_moves_the_bottom_edge_down_just_enough() {
        let mut annotation = text_box();
        restyle_free_text(&mut annotation, sized(20.0), 500.0).expect("room");

        let (rect, contents, style) = parts(&annotation);
        assert_eq!((contents.as_str(), style), (TEXT, sized(20.0)));
        assert_eq!((rect.x, rect.width), (RECT.x, RECT.width));
        assert!(rect.height > RECT.height);
        assert!((rect.y + rect.height - (RECT.y + RECT.height)).abs() < 1e-9);
        assert!(!overflows(&annotation));
        let shorter = layout_free_text(TEXT, &style, rect.width, rect.height - 0.1).unwrap();
        assert!(shorter.overflow, "no taller than it has to be");
    }

    #[test]
    fn a_wider_family_grows_the_box_too() {
        let courier = TextStyle {
            font: FontFamily::Courier,
            ..sized(12.0)
        };
        let mut annotation = text_box();
        restyle_free_text(&mut annotation, courier, 500.0).expect("room");
        assert!(parts(&annotation).0.height > RECT.height);
        assert!(!overflows(&annotation));
    }

    fn too_tall_for(rect: Rect) -> Annotation {
        let annotation = crate::free_text(AnnotationId(1), PageId(0), rect, TEXT).expect("valid");
        assert!(overflows(&annotation));
        annotation
    }

    /// Typing and resizing may leave text running past its box. A change that
    /// runs past it no further is taken as it is, room or no room.
    #[test]
    fn an_overflow_that_gets_no_worse_leaves_the_box_alone() {
        let times = TextStyle {
            font: FontFamily::TimesRoman,
            ..sized(12.0)
        };
        // Lower than the text, and lower than one line; then too narrow for
        // one letter at either size.
        for rect in [
            Rect {
                height: 18.0,
                ..RECT
            },
            Rect {
                height: 10.0,
                ..RECT
            },
            Rect { width: 9.0, ..RECT },
        ] {
            for style in [sized(11.0), sized(8.0), times] {
                for room in [0.0, 500.0] {
                    let mut annotation = too_tall_for(rect);
                    restyle_free_text(&mut annotation, style, room)
                        .unwrap_or_else(|error| panic!("{rect:?} {style:?} {room}: {error:?}"));
                    assert_eq!(parts(&annotation), (rect, TEXT.to_string(), style));
                }
            }
        }
    }

    #[test]
    fn an_overflow_that_would_get_worse_grows_the_box_or_is_refused() {
        let courier = TextStyle {
            font: FontFamily::Courier,
            ..sized(12.0)
        };
        let tight = Rect {
            height: 18.0,
            ..RECT
        };
        for style in [sized(16.0), courier] {
            let mut annotation = too_tall_for(tight);
            let before = annotation.clone();
            assert_eq!(
                restyle_free_text(&mut annotation, style, 5.0),
                Err(AnnotateError::InvalidRect)
            );
            assert_eq!(annotation, before);
            restyle_free_text(&mut annotation, style, 500.0).expect("room");
            assert!(!overflows(&annotation));
        }
    }

    /// A box that holds its line but is under the least a resize may leave
    /// still holds it: nothing stopped fitting, so nothing grows.
    #[test]
    fn a_line_that_still_fits_does_not_grow_a_low_box() {
        let low = Rect {
            height: 16.0,
            ..RECT
        };
        let mut annotation = crate::free_text(AnnotationId(1), PageId(0), low, "Año").unwrap();
        restyle_free_text(&mut annotation, sized(12.5), 0.0).expect("fits");
        assert_eq!(parts(&annotation).0, low);
    }

    #[test]
    fn what_cannot_fit_is_refused_and_changes_nothing() {
        let before = text_box();
        for (style, room) in [
            // Not enough page under it.
            (sized(20.0), 10.0),
            // A box off the page has less than no room.
            (sized(20.0), -30.0),
            // One letter is wider than the box, which only grows down.
            (sized(100.0), 5000.0),
            (sized(0.0), 500.0),
            (sized(f64::NAN), 500.0),
        ] {
            let mut annotation = before.clone();
            assert_eq!(
                restyle_free_text(&mut annotation, style, room),
                Err(AnnotateError::InvalidRect),
                "{style:?} {room}"
            );
            assert_eq!(annotation, before);
        }
    }

    /// The colour takes no room, so it changes even in a box whose text
    /// already ran past it.
    #[test]
    fn a_colour_never_resizes_an_overflowing_box() {
        let tight = Rect {
            height: 10.0,
            ..RECT
        };
        let mut annotation =
            crate::free_text(AnnotationId(1), PageId(0), tight, TEXT).expect("valid");
        assert!(overflows(&annotation));
        let red = TextStyle {
            color: Color { r: 255, g: 0, b: 0 },
            ..sized(12.0)
        };
        restyle_free_text(&mut annotation, red, 0.0).expect("a colour");
        assert_eq!(parts(&annotation), (tight, TEXT.to_string(), red));
    }

    #[test]
    fn only_a_text_box_has_a_text_style() {
        let mut note = crate::text_note(AnnotationId(1), PageId(0), RECT, "hi");
        assert!(matches!(
            restyle_free_text(&mut note, sized(12.0), 0.0),
            Err(AnnotateError::UnsupportedOperation(_))
        ));
    }
}

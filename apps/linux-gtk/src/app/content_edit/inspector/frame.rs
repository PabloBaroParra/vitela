//! The inspector's numbers and the page's boxes, both ways. Pure.
//!
//! A field reads a box as the reader sees it: points from the **displayed**
//! page's top-left corner, X to the right and Y down — the origin the rulers
//! count from and guides are kept in (`guides`). On a turned page that is
//! not PDF space, which has its origin bottom-left and never turns, so a
//! typed value is carried back by the turn's own arithmetic.
//!
//! Going back never round-trips through `place_rect`'s `f32` boxes: the new
//! PDF box is the old one moved by the typed displacement and resized about
//! the displayed top-left corner, all in `f64`, so an axis nobody typed in
//! stays exactly where it was.

use pdf_document::Rect;
use pdf_edit::is_flat;
use pdf_render::{place_point, place_rect, point_to_pdf, PagePlacement, PageRotation, TextRect};

/// The smallest side a typed size may give a box: what a corner drag
/// stops at (`geometry::MIN_IMAGE_PT`).
pub(crate) const MIN_SIDE_PT: f64 = super::super::geometry::MIN_IMAGE_PT;

/// The largest page side PDF allows (ISO 32000-1, Annex C: 200 inches).
const MAX_EXTENT_PT: f64 = 14_400.0;

/// A box in the displayed page's frame, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shown {
    pub(crate) left: f64,
    pub(crate) top: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

/// One of the four numeric fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    X,
    Y,
    Width,
    Height,
}

impl Field {
    pub(crate) const ALL: [Self; 4] = [Self::X, Self::Y, Self::Width, Self::Height];

    pub(crate) fn index(self) -> usize {
        self as usize
    }

    pub(crate) fn is_size(self) -> bool {
        matches!(self, Self::Width | Self::Height)
    }

    /// The field's value in `shown`.
    pub(crate) fn of(self, shown: Shown) -> f64 {
        match self {
            Self::X => shown.left,
            Self::Y => shown.top,
            Self::Width => shown.width,
            Self::Height => shown.height,
        }
    }
}

/// Where the PDF-space `rect` is drawn on `page`, at one point per point.
pub(crate) fn shown(rect: Rect, page: PagePlacement) -> Shown {
    let placed = place_rect(
        TextRect {
            x_pt: rect.x as f32,
            y_pt: rect.y as f32,
            width_pt: rect.width as f32,
            height_pt: rect.height as f32,
        },
        PagePlacement { scale: 1.0, ..page },
    );
    Shown {
        left: placed.left,
        top: placed.top,
        width: placed.width,
        height: placed.height,
    }
}

/// Where a pointer at `pixels` on `page`'s drawn layer is in the same
/// frame: points from the displayed top-left corner, X right and Y down.
/// The footer's readout counts here, so it reads what the rulers and the
/// X/Y fields read.
pub(crate) fn shown_point(pixels: (f64, f64), page: PagePlacement) -> (f64, f64) {
    let (x, y) = point_to_pdf(pixels.0, pixels.1, page);
    place_point(
        (f64::from(x), f64::from(y)),
        PagePlacement { scale: 1.0, ..page },
    )
}

/// `was` with `field` set to `value` points. With `locked`, a new width
/// carries the height along in proportion, and the other way round — unless
/// the box is flat along either axis, which has no proportion to keep.
pub(crate) fn edited(was: Shown, field: Field, value: f64, locked: bool) -> Shown {
    let proportional = locked && !is_flat(was.width) && !is_flat(was.height);
    match field {
        Field::X => Shown { left: value, ..was },
        Field::Y => Shown { top: value, ..was },
        Field::Width => Shown {
            width: value,
            height: if proportional {
                was.height * value / was.width
            } else {
                was.height
            },
            ..was
        },
        Field::Height => Shown {
            width: if proportional {
                was.width * value / was.height
            } else {
                was.width
            },
            height: value,
            ..was
        },
    }
}

/// Whether `now` is a box the page can take in place of `was`: finite, no
/// side under [`MIN_SIDE_PT`] or past what a PDF page can be (a side that is
/// not changing is kept whatever it is, and a flat side stays flat — a rule
/// has no height to stretch), and still touching the page, so nothing typed
/// can send a selection where no pointer can reach it again.
pub(crate) fn accepts(was: Shown, now: Shown, page: PagePlacement) -> bool {
    let values = [now.left, now.top, now.width, now.height];
    if values.iter().any(|value| !value.is_finite()) {
        return false;
    }
    let side = |old: f64, new: f64| {
        new == old || (!is_flat(old) && (MIN_SIDE_PT..=MAX_EXTENT_PT).contains(&new))
    };
    if !side(was.width, now.width) || !side(was.height, now.height) {
        return false;
    }
    let (page_width, page_height) = (f64::from(page.width_pt), f64::from(page.height_pt));
    now.left <= page_width
        && now.left + now.width >= 0.0
        && now.top <= page_height
        && now.top + now.height >= 0.0
}

/// The PDF-space box `rect` becomes when its displayed box goes from `was`
/// to `now` on a page turned by `rotation`: resized about the displayed
/// top-left corner, then moved by the displayed displacement.
pub(crate) fn to_pdf(rect: Rect, was: Shown, now: Shown, rotation: PageRotation) -> Rect {
    let quarter = matches!(
        rotation,
        PageRotation::Clockwise90 | PageRotation::Clockwise270
    );
    // A side nobody typed keeps the box's own size, not `was`'s `f32` one,
    // so a move stays a move.
    let (mut width, mut height) = (rect.width, rect.height);
    if now.width != was.width {
        *if quarter { &mut height } else { &mut width } = now.width;
    }
    if now.height != was.height {
        *if quarter { &mut width } else { &mut height } = now.height;
    }
    // The PDF edges under the displayed top-left corner stay put: the left
    // or right one, and the bottom or top one, depending on the turn.
    let keeps_right = matches!(
        rotation,
        PageRotation::Clockwise180 | PageRotation::Clockwise270
    );
    let keeps_top = matches!(rotation, PageRotation::None | PageRotation::Clockwise270);
    let x = if keeps_right && width != rect.width {
        rect.x + rect.width - width
    } else {
        rect.x
    };
    let y = if keeps_top && height != rect.height {
        rect.y + rect.height - height
    } else {
        rect.y
    };
    let (right, down) = (now.left - was.left, now.top - was.top);
    let (dx, dy) = match rotation {
        PageRotation::None => (right, -down),
        PageRotation::Clockwise90 => (down, right),
        PageRotation::Clockwise180 => (-right, down),
        PageRotation::Clockwise270 => (-down, -right),
    };
    Rect {
        x: x + dx,
        y: y + dy,
        width,
        height,
    }
}

/// A typed length: a decimal number written with a point or with a comma,
/// so Spanish and English input both read. `None` for anything else.
pub(crate) fn parse_length(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() || (text.contains('.') && text.contains(',')) {
        return None;
    }
    text.replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    /// An A4 page drawn at `rotation`.
    fn a4(rotation: PageRotation) -> PagePlacement {
        let quarter = matches!(
            rotation,
            PageRotation::Clockwise90 | PageRotation::Clockwise270
        );
        let (width, height) = if quarter {
            (842.0, 595.0)
        } else {
            (595.0, 842.0)
        };
        PagePlacement {
            width_pt: width,
            height_pt: height,
            rotation,
            scale: 2.5,
            origin_x_pt: 0.0,
            origin_y_pt: 0.0,
        }
    }

    const TURNS: [PageRotation; 4] = [
        PageRotation::None,
        PageRotation::Clockwise90,
        PageRotation::Clockwise180,
        PageRotation::Clockwise270,
    ];

    fn close(a: Shown, b: Shown) {
        let pairs = [
            (a.left, b.left),
            (a.top, b.top),
            (a.width, b.width),
            (a.height, b.height),
        ];
        assert!(
            pairs.iter().all(|(a, b)| (a - b).abs() < 1e-3),
            "{a:?} vs {b:?}"
        );
    }

    #[test]
    fn an_upright_box_counts_from_the_top_left_corner() {
        let shown = shown(rect(100.0, 700.0, 80.0, 40.0), a4(PageRotation::None));
        close(
            shown,
            Shown {
                left: 100.0,
                top: 102.0,
                width: 80.0,
                height: 40.0,
            },
        );
    }

    /// A pointer on a box's drawn top-left corner reads the box's own X
    /// and Y, at every turn and zoom.
    #[test]
    fn a_pointer_reads_the_frame_a_box_is_shown_in() {
        let from = rect(100.0, 300.0, 80.0, 40.0);
        for rotation in TURNS {
            let page = a4(rotation);
            let at = shown(from, page);
            let pixels = (at.left * page.scale, at.top * page.scale);
            let (x, y) = shown_point(pixels, page);
            assert!((x - at.left).abs() < 1e-3, "{rotation:?}");
            assert!((y - at.top).abs() < 1e-3, "{rotation:?}");
            assert_eq!(shown_point((0.0, 0.0), page), (0.0, 0.0), "{rotation:?}");
        }
    }

    /// Every turn: typing any field and carrying the box back lands it
    /// where the reader typed it, and nothing else moves.
    #[test]
    fn every_typed_field_round_trips_through_every_turn() {
        let from = rect(100.0, 300.0, 80.0, 40.0);
        for rotation in TURNS {
            let page = a4(rotation);
            let was = shown(from, page);
            for (field, value) in [
                (Field::X, was.left + 25.0),
                (Field::Y, was.top - 12.5),
                (Field::Width, was.width * 1.5),
                (Field::Height, was.height / 2.0),
            ] {
                for locked in [false, true] {
                    let now = edited(was, field, value, locked);
                    let to = to_pdf(from, was, now, rotation);
                    close(shown(to, page), now);
                }
            }
        }
    }

    #[test]
    fn an_axis_nobody_typed_in_stays_exactly_where_it_was() {
        let from = rect(100.123_456_7, 300.765_432_1, 80.0, 40.0);
        for rotation in TURNS {
            let was = shown(from, a4(rotation));
            let now = edited(was, Field::X, was.left + 10.0, false);
            let to = to_pdf(from, was, now, rotation);
            let moved_x = matches!(rotation, PageRotation::None | PageRotation::Clockwise180);
            if moved_x {
                assert_eq!(to.y, from.y, "{rotation:?}");
            } else {
                assert_eq!(to.x, from.x, "{rotation:?}");
            }
            assert_eq!((to.width, to.height), (from.width, from.height));
        }
    }

    #[test]
    fn a_move_keeps_the_exact_size_of_an_awkward_box() {
        let from = rect(100.0, 300.0, 80.123_456_7, 40.765_432_1);
        for rotation in TURNS {
            let was = shown(from, a4(rotation));
            let now = edited(was, Field::Y, was.top + 3.0, true);
            let to = to_pdf(from, was, now, rotation);
            assert_eq!((to.width, to.height), (from.width, from.height));
        }
    }

    #[test]
    fn a_lock_keeps_the_proportion_and_a_flat_box_has_none() {
        let was = Shown {
            left: 10.0,
            top: 10.0,
            width: 80.0,
            height: 40.0,
        };
        assert_eq!(edited(was, Field::Width, 160.0, true).height, 80.0);
        assert_eq!(edited(was, Field::Height, 10.0, true).width, 20.0);
        assert_eq!(edited(was, Field::Width, 160.0, false).height, 40.0);
        let rule = Shown { height: 0.0, ..was };
        assert_eq!(edited(rule, Field::Width, 160.0, true).height, 0.0);
    }

    #[test]
    fn a_box_off_the_page_too_small_or_too_big_is_refused() {
        let page = a4(PageRotation::None);
        let was = Shown {
            left: 10.0,
            top: 10.0,
            width: 80.0,
            height: 40.0,
        };
        let refused = |field, value| !accepts(was, edited(was, field, value, false), page);
        assert!(refused(Field::X, 600.0));
        assert!(refused(Field::X, -81.0));
        assert!(refused(Field::Y, 900.0));
        assert!(refused(Field::Width, 0.0));
        assert!(refused(Field::Width, -5.0));
        assert!(refused(Field::Width, MIN_SIDE_PT - 0.5));
        assert!(refused(Field::Height, 20_000.0));
        assert!(refused(Field::X, f64::NAN));
        // Hanging off an edge is a place a drag can leave a box, too.
        assert!(!refused(Field::X, -40.0));
        assert!(!refused(Field::Width, MIN_SIDE_PT));
        let rule = Shown { height: 0.0, ..was };
        assert!(!accepts(
            rule,
            edited(rule, Field::Height, 5.0, false),
            page
        ));
        assert!(accepts(rule, edited(rule, Field::Width, 50.0, false), page));
    }

    #[test]
    fn a_length_reads_with_a_point_or_a_comma() {
        assert_eq!(parse_length("12.5"), Some(12.5));
        assert_eq!(parse_length(" 12,5 "), Some(12.5));
        assert_eq!(parse_length("-3"), Some(-3.0));
        assert_eq!(parse_length("1.234,5"), None);
        assert_eq!(parse_length("abc"), None);
        assert_eq!(parse_length(""), None);
        assert_eq!(parse_length("inf"), None);
        assert_eq!(parse_length("NaN"), None);
    }
}

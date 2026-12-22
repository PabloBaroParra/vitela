//! Where to scroll so the current match is on screen: the scroll math, kept
//! free of widgets so it can be tested on its own.

use pdf_render::{line_rects, place_rect, PagePlacement, TextRect};

/// Space kept between a match and the edge of the canvas when a match
/// larger than the viewport has to be aligned to its start.
pub(crate) const MARGIN: f64 = 24.0;

/// One axis of the scrolled canvas, as its `gtk::Adjustment` has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Axis {
    /// The scroll position: the first content pixel on screen.
    pub(crate) value: f64,
    /// How much of the content is on screen.
    pub(crate) page_size: f64,
    /// The length of the content.
    pub(crate) upper: f64,
}

/// A box in canvas content coordinates: what the scrolled window scrolls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Span {
    pub(crate) start: f64,
    pub(crate) end: f64,
}

/// The scroll position that brings `span` into view on `axis`, or `None`
/// when it is already wholly on screen and nothing should move.
///
/// A span that fits is centred, so a jump to a far match lands it in the
/// middle of the view rather than against an edge. One longer than the view
/// is shown from its start, `MARGIN` in. Either way the position stays
/// within the content.
pub(crate) fn reveal(span: Span, axis: Axis) -> Option<f64> {
    let view_end = axis.value + axis.page_size;
    if span.start >= axis.value && span.end <= view_end {
        return None;
    }
    let length = span.end - span.start;
    let wanted = if length + 2.0 * MARGIN > axis.page_size {
        span.start - MARGIN
    } else {
        span.start + length / 2.0 - axis.page_size / 2.0
    };
    let last = (axis.upper - axis.page_size).max(0.0);
    let target = wanted.clamp(0.0, last);
    (target != axis.value).then_some(target)
}

/// Where a match sits on the canvas, horizontally and vertically, in
/// content coordinates.
///
/// Its character rects are placed on the page exactly as the highlight
/// layer paints them (`line_rects`, then `place_rect` through the page's
/// placement — zoom and `/Rotate` included), then moved by the page's own
/// origin on the canvas: `page_left`, `page_top`. `None` for a match with
/// no rect to place.
pub(crate) fn match_box(
    bounds: &[TextRect],
    page: PagePlacement,
    page_left: f64,
    page_top: f64,
) -> Option<(Span, Span)> {
    let placed: Vec<_> = line_rects(bounds)
        .into_iter()
        .map(|rect| place_rect(rect, page))
        .collect();
    let left = placed.iter().map(|rect| rect.left).reduce(f64::min)?;
    let top = placed.iter().map(|rect| rect.top).reduce(f64::min)?;
    let right = placed
        .iter()
        .map(|rect| rect.left + rect.width)
        .reduce(f64::max)?;
    let bottom = placed
        .iter()
        .map(|rect| rect.top + rect.height)
        .reduce(f64::max)?;
    Some((
        Span {
            start: page_left + left,
            end: page_left + right,
        },
        Span {
            start: page_top + top,
            end: page_top + bottom,
        },
    ))
}

/// The left edge of a page `page_width` wide on a canvas `content_width`
/// wide: the page column is centred on the canvas, and each page in it.
pub(crate) fn page_left(content_width: f64, page_width: f64) -> f64 {
    ((content_width - page_width) / 2.0).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_render::PageRotation;

    const VIEW: Axis = Axis {
        value: 1000.0,
        page_size: 500.0,
        upper: 10_000.0,
    };

    fn span(start: f64, end: f64) -> Span {
        Span { start, end }
    }

    #[test]
    fn a_match_already_on_screen_does_not_move_the_view() {
        assert_eq!(reveal(span(1100.0, 1120.0), VIEW), None);
        assert_eq!(reveal(span(1000.0, 1500.0), VIEW), None, "edges count");
    }

    #[test]
    fn a_match_below_the_view_is_centred() {
        assert_eq!(reveal(span(4000.0, 4020.0), VIEW), Some(3760.0));
    }

    #[test]
    fn a_match_above_the_view_is_centred() {
        assert_eq!(reveal(span(200.0, 220.0), VIEW), Some(0.0), "clamped");
        assert_eq!(reveal(span(600.0, 620.0), VIEW), Some(360.0));
    }

    /// Half on screen is not on screen: the user would not see it whole.
    #[test]
    fn a_match_cut_by_the_edge_is_brought_in() {
        assert_eq!(reveal(span(1490.0, 1510.0), VIEW), Some(1250.0));
    }

    #[test]
    fn a_match_longer_than_the_view_starts_a_margin_in() {
        assert_eq!(reveal(span(3000.0, 3600.0), VIEW), Some(3000.0 - MARGIN));
    }

    #[test]
    fn the_view_never_scrolls_past_the_content() {
        assert_eq!(reveal(span(9990.0, 10_000.0), VIEW), Some(9500.0));
        let short = Axis {
            value: 0.0,
            page_size: 500.0,
            upper: 400.0,
        };
        assert_eq!(reveal(span(450.0, 460.0), short), None, "nowhere to go");
    }

    /// The horizontal axis when the page is no wider than the view.
    #[test]
    fn a_canvas_that_fits_does_not_scroll_sideways() {
        let fits = Axis {
            value: 0.0,
            page_size: 800.0,
            upper: 800.0,
        };
        assert_eq!(reveal(span(900.0, 950.0), fits), None);
    }

    #[test]
    fn a_page_is_centred_on_a_wider_canvas() {
        assert_eq!(page_left(800.0, 600.0), 100.0);
        assert_eq!(page_left(600.0, 600.0), 0.0);
        assert_eq!(page_left(500.0, 600.0), 0.0);
    }

    fn rect(x_pt: f32, y_pt: f32, width_pt: f32, height_pt: f32) -> TextRect {
        TextRect {
            x_pt,
            y_pt,
            width_pt,
            height_pt,
        }
    }

    /// The box is the highlight's: PDF space flipped and zoomed, then moved
    /// to where the page sits on the canvas.
    #[test]
    fn a_match_box_is_placed_like_its_highlight() {
        let page = PagePlacement::upright(600.0, 800.0, 2.0);
        let bounds = [
            rect(100.0, 700.0, 10.0, 20.0),
            rect(110.0, 700.0, 10.0, 20.0),
        ];

        let (horizontal, vertical) = match_box(&bounds, page, 50.0, 3000.0).expect("a box");

        assert_eq!(horizontal, span(50.0 + 200.0, 50.0 + 240.0));
        // Top of the rect: (800 - 720) * 2 = 160 below the page top.
        assert_eq!(vertical, span(3000.0 + 160.0, 3000.0 + 200.0));
    }

    /// On a page turned a quarter, a match near the PDF bottom-left sits
    /// near the drawn page's top-left — the turn the highlight takes too.
    #[test]
    fn a_match_box_follows_the_pages_turn() {
        // Drawn dims are swapped for a quarter turn: 800 wide, 600 tall.
        let page = PagePlacement {
            width_pt: 800.0,
            height_pt: 600.0,
            rotation: PageRotation::Clockwise90,
            scale: 1.0,
            origin_x_pt: 0.0,
            origin_y_pt: 0.0,
        };
        let bounds = [rect(10.0, 20.0, 30.0, 5.0)];

        let (horizontal, vertical) = match_box(&bounds, page, 0.0, 0.0).expect("a box");
        let placed = place_rect(bounds[0], page);

        assert_eq!(
            horizontal,
            span(placed.left, placed.left + placed.width),
            "the placed rect, not the PDF one"
        );
        assert_eq!(vertical, span(placed.top, placed.top + placed.height));
        assert_eq!((placed.width, placed.height), (5.0, 30.0), "turned");
    }

    #[test]
    fn a_match_without_rects_has_no_box() {
        let page = PagePlacement::upright(600.0, 800.0, 1.0);
        assert_eq!(match_box(&[], page, 0.0, 0.0), None);
    }
}

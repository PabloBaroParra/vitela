//! The arithmetic of a flatten: rects, the §12.5.5 placement matrix and
//! number formatting for content streams.

use lopdf::Object;

/// A normalised rectangle: `x0 <= x1`, `y0 <= y1`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Bounds {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Bounds {
    /// Reads a four-number rect array in either corner order. `None` for
    /// anything else.
    pub fn from_object(object: &Object) -> Option<Self> {
        let values = numbers(object)?;
        let [a, b, c, d] = values.as_slice() else {
            return None;
        };
        Some(Bounds {
            x0: a.min(*c),
            y0: b.min(*d),
            x1: a.max(*c),
            y1: b.max(*d),
        })
    }

    pub fn width(&self) -> f64 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> f64 {
        self.y1 - self.y0
    }

    /// Shrunk by `by` on every side, never past its own centre.
    pub fn inset(&self, by: f64) -> Self {
        let by = by.min(self.width() / 2.0).min(self.height() / 2.0).max(0.0);
        Bounds {
            x0: self.x0 + by,
            y0: self.y0 + by,
            x1: self.x1 - by,
            y1: self.y1 - by,
        }
    }

    /// The smallest bounds holding every corner of `self` after `matrix`.
    fn transformed(&self, matrix: [f64; 6]) -> Self {
        let [a, b, c, d, e, f] = matrix;
        let corners = [
            (self.x0, self.y0),
            (self.x1, self.y0),
            (self.x0, self.y1),
            (self.x1, self.y1),
        ]
        .map(|(x, y)| (a * x + c * y + e, b * x + d * y + f));
        let xs = corners.map(|corner| corner.0);
        let ys = corners.map(|corner| corner.1);
        Bounds {
            x0: xs.iter().copied().fold(f64::INFINITY, f64::min),
            y0: ys.iter().copied().fold(f64::INFINITY, f64::min),
            x1: xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            y1: ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        }
    }
}

/// Every element of a numeric array, or `None` when the object is not an
/// array or holds a non-number.
pub(super) fn numbers(object: &Object) -> Option<Vec<f64>> {
    object
        .as_array()
        .ok()?
        .iter()
        .map(|value| value.as_float().ok().map(f64::from))
        .collect()
}

/// The matrix `A` of PDF 32000-1 §12.5.5: the appearance's `/BBox`, taken
/// through its own `/Matrix`, scaled and translated onto the annotation's
/// `/Rect`. `Do` applies the form's `/Matrix` itself, so `A` is all the
/// page's `cm` has to add. `None` when either box is degenerate.
pub(super) fn placement(bbox: Bounds, form_matrix: [f64; 6], rect: Bounds) -> Option<[f64; 6]> {
    let shown = bbox.transformed(form_matrix);
    if shown.width() <= 0.0 || shown.height() <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0
    {
        return None;
    }
    let sx = rect.width() / shown.width();
    let sy = rect.height() / shown.height();
    Some([
        sx,
        0.0,
        0.0,
        sy,
        rect.x0 - shown.x0 * sx,
        rect.y0 - shown.y0 * sy,
    ])
}

/// A form's `/Matrix`, the identity when absent or malformed.
pub(super) fn form_matrix(object: Option<&Object>) -> [f64; 6] {
    const IDENTITY: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    object
        .and_then(numbers)
        .and_then(|values| <[f64; 6]>::try_from(values).ok())
        .unwrap_or(IDENTITY)
}

/// A content-stream number: at most four decimals, no trailing zeros, no
/// exponent (which content streams do not allow).
pub(super) fn num(value: f64) -> String {
    let value = if value.is_finite() { value } else { 0.0 };
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    match text {
        "" | "-0" => "0".to_string(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(x0: f64, y0: f64, x1: f64, y1: f64) -> Bounds {
        Bounds { x0, y0, x1, y1 }
    }

    #[test]
    fn a_bbox_at_the_origin_is_moved_onto_the_rect() {
        let matrix = placement(
            bounds(0.0, 0.0, 10.0, 20.0),
            [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            bounds(100.0, 200.0, 110.0, 220.0),
        );
        assert_eq!(matrix, Some([1.0, 0.0, 0.0, 1.0, 100.0, 200.0]));
    }

    #[test]
    fn a_bbox_of_another_size_is_scaled_to_the_rect() {
        let matrix = placement(
            bounds(0.0, 0.0, 10.0, 10.0),
            [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            bounds(0.0, 0.0, 20.0, 5.0),
        );
        assert_eq!(matrix, Some([2.0, 0.0, 0.0, 0.5, 0.0, 0.0]));
    }

    #[test]
    fn a_rotated_form_matrix_is_fitted_by_its_transformed_box() {
        // A quarter turn takes the 10x20 box to x in [-20, 0], y in [0, 10].
        let matrix = placement(
            bounds(0.0, 0.0, 10.0, 20.0),
            [0.0, 1.0, -1.0, 0.0, 0.0, 0.0],
            bounds(50.0, 50.0, 70.0, 60.0),
        )
        .unwrap();
        assert_eq!(matrix, [1.0, 0.0, 0.0, 1.0, 70.0, 50.0]);
    }

    #[test]
    fn a_degenerate_box_has_no_placement() {
        let identity = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        let rect = bounds(0.0, 0.0, 10.0, 10.0);
        assert_eq!(placement(bounds(0.0, 0.0, 0.0, 10.0), identity, rect), None);
        assert_eq!(placement(rect, identity, bounds(5.0, 5.0, 5.0, 9.0)), None);
    }

    #[test]
    fn a_rect_reads_in_either_corner_order() {
        let rect = Object::Array(vec![10.into(), 20.into(), 0.into(), Object::Real(5.0)]);
        assert_eq!(
            Bounds::from_object(&rect),
            Some(bounds(0.0, 5.0, 10.0, 20.0))
        );
    }

    #[test]
    fn numbers_are_written_without_exponents_or_trailing_zeros() {
        assert_eq!(num(1.0), "1");
        assert_eq!(num(0.5), "0.5");
        assert_eq!(num(-0.000_01), "0");
        assert_eq!(num(1e20), "100000000000000000000");
        assert_eq!(num(f64::NAN), "0");
        assert_eq!(num(2.123_456), "2.1235");
    }
}

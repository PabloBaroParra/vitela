//! How an image lies on its page: which way it is turned, and whether its box
//! can be stretched without skewing it (#948).
//!
//! Read off the matrix that paints it, never off its box or off what a
//! session did to it: a picture turned in the file it came from is as turned
//! as one turned a minute ago.

use crate::parse::matrix::Matrix;

/// How far, relative to its length, a side may lean and still run along the
/// page: 0.005 degrees, under which an angle given to two decimals reads as
/// a whole quarter. An image shown at 0 is one whose box can be stretched.
const UPRIGHT: f64 = 0.005 * std::f64::consts::PI / 180.0;

/// The way an image is painted, whatever its size and place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageTurn(Matrix);

impl ImageTurn {
    pub(crate) fn of(placed: Matrix) -> Self {
        Self(placed)
    }

    /// The image's angle in degrees, clockwise as the reader sees it on a
    /// page turned clockwise by `page` degrees, over -180 and up to 180.
    ///
    /// It is the angle of the image's bottom edge, from its left end to its
    /// right one as the picture is seen. One that is mirrored is seen from
    /// the back, where its own left end is the right one: mirrored left to
    /// right an upright image still reads 0. Mirrored top to bottom it reads
    /// 180, being the same picture as that one turned upside down. Turning
    /// an image does not change the side it is seen from, so one turned to
    /// an angle always reads that angle.
    pub fn clockwise(self, page: f64) -> f64 {
        let Matrix { a, b, c, d, .. } = self.0;
        let seen = if a * d - b * c < 0.0 { -1.0 } else { 1.0 };
        let turn = page - (seen * b).atan2(seen * a).to_degrees();
        // Rounded well under what is shown, so that a half turn is one
        // number and not 180 or -180 by the last bit.
        let turn = ((turn * 1e9).round() / 1e9).rem_euclid(360.0);
        if turn > 180.0 {
            turn - 360.0
        } else {
            turn
        }
    }

    /// Whether the image's sides do not both run along the page's: one turned
    /// by anything but whole quarters, or slanted. Its box taken to other
    /// proportions slants the image in it, or changes how it is slanted.
    pub fn is_oblique(self) -> bool {
        let Matrix { a, b, c, d, .. } = self.0;
        let (across, up) = (a.hypot(b) * UPRIGHT, c.hypot(d) * UPRIGHT);
        let upright = b.abs() <= across && c.abs() <= up;
        let on_its_side = a.abs() <= across && d.abs() <= up;
        !(upright || on_its_side)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::rotate_selection;
    use pdf_document::Command;

    fn turn(numbers: [f64; 4]) -> ImageTurn {
        let [a, b, c, d] = numbers;
        ImageTurn::of(Matrix::new(a, b, c, d, 7.0, 9.0))
    }

    #[test]
    fn an_angle_is_clockwise_as_the_page_is_seen() {
        let upright = [100.0, 0.0, 0.0, 50.0];
        // Turned a quarter to the right on the page: its bottom edge runs
        // down.
        let right = [0.0, -100.0, 50.0, 0.0];
        let upside_down = [-100.0, 0.0, 0.0, -50.0];
        for (numbers, page, seen) in [
            (upright, 0.0, 0.0),
            (upright, 90.0, 90.0),
            (upright, 180.0, 180.0),
            (upright, 270.0, -90.0),
            (right, 0.0, 90.0),
            (right, 90.0, 180.0),
            (right, 270.0, 0.0),
            (upside_down, 0.0, 180.0),
            (upside_down, 180.0, 0.0),
        ] {
            assert_eq!(turn(numbers).clockwise(page), seen, "{numbers:?} on {page}");
        }
        let half = 0.5f64.sqrt();
        let leaning = turn([half, -half, half, half]);
        assert!((leaning.clockwise(0.0) - 45.0).abs() < 1e-9);
        assert!((leaning.clockwise(180.0) + 135.0).abs() < 1e-9);
        // Rounding on either side of the half turn reads as one number.
        for noise in [1e-13, -1e-13] {
            assert_eq!(turn([-1.0, noise, 0.0, -1.0]).clockwise(0.0), 180.0);
        }
    }

    /// Turned by what is missing to an angle, an image reads that angle:
    /// upright, mirrored either way, or skewed, on any page.
    #[test]
    fn an_image_turned_to_an_angle_reads_it() {
        for numbers in [
            [100.0, 0.0, 0.0, 50.0],
            [-100.0, 0.0, 0.0, 50.0],
            [100.0, 0.0, 0.0, -50.0],
            [100.0, 20.0, 30.0, 50.0],
        ] {
            for page in [0.0, 90.0, 180.0, 270.0] {
                for wanted in [0.0, 12.34, 90.0, -45.0, 179.5, 180.0] {
                    let [a, b, c, d] = numbers;
                    let placed = Matrix::new(a, b, c, d, 7.0, 9.0);
                    let mut selection = crate::Selection::default();
                    selection.images.push(pdf_document::ImageItem {
                        id: pdf_document::ContentItemId(0),
                        page: pdf_document::PageId(0),
                        bbox: placed.bounding_box(0.0, 0.0, 1.0, 1.0),
                        source: pdf_document::ImageSource::Inline,
                    });
                    let missing = wanted - ImageTurn::of(placed).clockwise(page);
                    let Some(Command::TransformContent { by, .. }) =
                        rotate_selection(&selection, missing)
                    else {
                        panic!("an image turns");
                    };
                    let now = ImageTurn::of(placed.then(by.into())).clockwise(page);
                    assert!(
                        (now - wanted).abs() < 1e-8,
                        "{numbers:?} {page} {wanted}: {now}"
                    );
                }
            }
        }
    }

    /// An image that looks upright reads 0, seen from the front or from the
    /// back.
    #[test]
    fn a_mirrored_image_reads_as_it_looks() {
        for (numbers, seen) in [
            ([-100.0, 0.0, 0.0, 50.0], 0.0),
            ([100.0, 0.0, 0.0, -50.0], 180.0),
            ([0.0, 100.0, 50.0, 0.0], 90.0),
        ] {
            assert_eq!(turn(numbers).clockwise(0.0), seen, "{numbers:?}");
        }
    }

    /// What reads as a whole quarter to two decimals has straight sides.
    #[test]
    fn a_lean_too_small_to_be_shown_is_none() {
        for (degrees, oblique) in [(0.003, false), (0.0049, false), (0.0051, true)] {
            for quarter in [0.0, 90.0, 180.0, -90.0] {
                let (sin, cos) = f64::to_radians(quarter + degrees).sin_cos();
                let leaning = turn([100.0 * cos, 100.0 * sin, -50.0 * sin, 50.0 * cos]);
                assert_eq!(leaning.is_oblique(), oblique, "{degrees} off {quarter}");
            }
        }
    }

    #[test]
    fn an_image_leans_when_a_side_does_not_run_along_the_page() {
        for upright in [
            [100.0, 0.0, 0.0, 50.0],
            [0.0, -100.0, -50.0, 0.0],
            [100.0, 1e-9, -1e-9, 50.0],
        ] {
            assert!(!turn(upright).is_oblique(), "{upright:?}");
        }
        for leaning in [
            [80.0, 60.0, -30.0, 40.0],
            [100.0, 0.0, 10.0, 50.0],
            [100.0, 0.1, -0.05, 50.0],
        ] {
            assert!(turn(leaning).is_oblique(), "{leaning:?}");
        }
    }
}

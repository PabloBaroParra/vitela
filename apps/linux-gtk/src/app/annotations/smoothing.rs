//! "Smooth strokes" (issue #843): the pure maths that turns a freehand ink
//! stroke's raw pointer samples into a calmer, shorter polyline.
//!
//! Two steps, both in PDF page space — so the tolerance is in points and does
//! not change with the zoom the stroke was drawn at:
//!
//! 1. **Smooth.** Two passes of a 1-2-1 moving average take out pointer
//!    jitter and round corners gently. Each smoothed point is then pulled
//!    back to within [`TOLERANCE_PT`]` / 2` of the raw sample it came from,
//!    so a sparse stroke (a fast flick, a few samples far apart) cannot have
//!    its corners cut by more than that.
//! 2. **Simplify.** Ramer–Douglas–Peucker with the other half of the
//!    tolerance drops the points the eye cannot miss.
//!
//! Together: every raw sample lies within [`TOLERANCE_PT`] of the returned
//! polyline, and the first and last points are the raw ones exactly — a
//! stroke still starts and ends where the pen went down and up, and a closed
//! loop stays closed.
//!
//! Deterministic: no randomness, no state, the same samples always give the
//! same stroke. The live preview and the committed annotation both call
//! [`smooth_stroke`] on the same samples, which is what makes them equal.

/// How far, in PDF points, a smoothed stroke may stray from any raw sample.
/// About two screen pixels at 100% zoom: enough to swallow hand and pointer
/// jitter, too little to change what was written or drawn.
pub(crate) const TOLERANCE_PT: f64 = 1.5;

/// Smoothing passes. Each one widens the averaging window; two round corners
/// visibly without turning a scribble into a blob.
const PASSES: usize = 2;

/// Two samples closer than this are the same point.
const SAME_POINT_PT: f64 = 1e-9;

type Point = (f64, f64);

/// The smoothed, simplified version of `samples`. Fewer than three distinct
/// samples are returned unchanged: there is no curve to smooth.
pub(crate) fn smooth_stroke(samples: &[Point]) -> Vec<Point> {
    let distinct = without_repeats(samples);
    if distinct.len() < 3 {
        return samples.to_vec();
    }
    let smoothed = smooth(&distinct, TOLERANCE_PT / 2.0);
    simplify(&smoothed, TOLERANCE_PT / 2.0)
}

/// `samples` with consecutive repeats dropped — a pointer that rests still
/// reports the same position over and over.
fn without_repeats(samples: &[Point]) -> Vec<Point> {
    let mut kept: Vec<Point> = Vec::with_capacity(samples.len());
    for &point in samples {
        if kept
            .last()
            .is_none_or(|&last| distance(last, point) > SAME_POINT_PT)
        {
            kept.push(point);
        }
    }
    kept
}

/// [`PASSES`] passes of a 1-2-1 average, endpoints pinned, each point kept
/// within `reach` of its raw sample.
fn smooth(raw: &[Point], reach: f64) -> Vec<Point> {
    let mut current = raw.to_vec();
    for _ in 0..PASSES {
        let mut next = current.clone();
        for index in 1..current.len() - 1 {
            let (a, b, c) = (current[index - 1], current[index], current[index + 1]);
            let averaged = ((a.0 + 2.0 * b.0 + c.0) / 4.0, (a.1 + 2.0 * b.1 + c.1) / 4.0);
            next[index] = within(raw[index], averaged, reach);
        }
        current = next;
    }
    current
}

/// `point`, moved toward `anchor` until it is at most `reach` away.
fn within(anchor: Point, point: Point, reach: f64) -> Point {
    let moved = distance(anchor, point);
    if moved <= reach {
        return point;
    }
    let scale = reach / moved;
    (
        anchor.0 + (point.0 - anchor.0) * scale,
        anchor.1 + (point.1 - anchor.1) * scale,
    )
}

/// Ramer–Douglas–Peucker: the subset of `points`, first and last always
/// included, such that every dropped point lies within `epsilon` of the
/// resulting polyline. Iterative, so a very long stroke cannot overflow the
/// stack.
fn simplify(points: &[Point], epsilon: f64) -> Vec<Point> {
    let last = points.len() - 1;
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[last] = true;
    let mut spans = vec![(0, last)];
    while let Some((start, end)) = spans.pop() {
        let farthest = (start + 1..end)
            .map(|index| {
                (
                    index,
                    segment_distance(points[index], points[start], points[end]),
                )
            })
            // The first of equally far points, so ties resolve the same way
            // every time.
            .fold(None::<(usize, f64)>, |best, candidate| match best {
                Some((_, far)) if far >= candidate.1 => best,
                _ => Some(candidate),
            });
        if let Some((index, far)) = farthest {
            if far > epsilon {
                keep[index] = true;
                spans.push((start, index));
                spans.push((index, end));
            }
        }
    }
    points
        .iter()
        .zip(keep)
        .filter_map(|(&point, kept)| kept.then_some(point))
        .collect()
}

fn distance(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The distance from `point` to the segment `a`–`b`. A segment of no length
/// — a closed loop's two ends — is the point `a`.
pub(crate) fn segment_distance(point: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length_squared = dx * dx + dy * dy;
    if length_squared <= SAME_POINT_PT * SAME_POINT_PT {
        return distance(point, a);
    }
    let t = (((point.0 - a.0) * dx + (point.1 - a.1) * dy) / length_squared).clamp(0.0, 1.0);
    distance(point, (a.0 + t * dx, a.1 + t * dy))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far `point` is from the polyline `line`.
    fn polyline_distance(point: Point, line: &[Point]) -> f64 {
        line.windows(2)
            .map(|pair| segment_distance(point, pair[0], pair[1]))
            .fold(f64::INFINITY, f64::min)
    }

    /// The farthest any raw sample strays from the smoothed stroke.
    fn deviation(samples: &[Point], stroke: &[Point]) -> f64 {
        samples
            .iter()
            .map(|&sample| polyline_distance(sample, stroke))
            .fold(0.0, f64::max)
    }

    /// A deterministic wobble in [-amplitude, amplitude].
    fn wobble(index: usize, amplitude: f64) -> f64 {
        const PATTERN: [f64; 7] = [0.0, 0.8, -0.5, 1.0, -1.0, 0.3, -0.7];
        PATTERN[index % PATTERN.len()] * amplitude
    }

    fn jittery_line() -> Vec<Point> {
        (0..=200)
            .map(|i| (10.0 + f64::from(i as u32), 300.0 + wobble(i, 0.4)))
            .collect()
    }

    fn l_corner() -> Vec<Point> {
        let mut points: Vec<Point> = (0..=100).map(|i| (f64::from(i), 0.0)).collect();
        points.extend((1..=100).map(|i| (100.0, f64::from(i))));
        points
    }

    #[test]
    fn the_stroke_starts_and_ends_on_the_raw_samples() {
        for samples in [jittery_line(), l_corner()] {
            let stroke = smooth_stroke(&samples);

            assert_eq!(stroke.first(), samples.first());
            assert_eq!(stroke.last(), samples.last());
        }
    }

    #[test]
    fn a_jittery_straight_line_becomes_a_few_points_within_tolerance() {
        let samples = jittery_line();

        let stroke = smooth_stroke(&samples);

        assert!(stroke.len() <= 4, "{} points: {stroke:?}", stroke.len());
        assert!(deviation(&samples, &stroke) <= TOLERANCE_PT);
    }

    #[test]
    fn a_sharp_corner_stays_recognizable() {
        let samples = l_corner();

        let stroke = smooth_stroke(&samples);

        assert!(stroke.len() < samples.len() / 10, "{stroke:?}");
        assert!(deviation(&samples, &stroke) <= TOLERANCE_PT);
        assert!(
            polyline_distance((100.0, 0.0), &stroke) <= TOLERANCE_PT,
            "the corner was cut: {stroke:?}"
        );
    }

    /// A fast flick leaves few samples far apart; the averaging must not
    /// cut its corner by more than the tolerance either.
    #[test]
    fn a_sparse_corner_is_not_cut_beyond_the_tolerance() {
        let samples = [
            (0.0, 0.0),
            (50.0, 0.0),
            (100.0, 0.0),
            (100.0, 50.0),
            (100.0, 100.0),
        ];

        let stroke = smooth_stroke(&samples);

        assert!(deviation(&samples, &stroke) <= TOLERANCE_PT);
        assert!(polyline_distance((100.0, 0.0), &stroke) <= TOLERANCE_PT);
    }

    #[test]
    fn fewer_than_three_points_are_returned_unchanged() {
        for samples in [
            vec![],
            vec![(1.0, 2.0)],
            vec![(1.0, 2.0), (30.0, 40.0)],
            // Three samples, two distinct.
            vec![(1.0, 2.0), (1.0, 2.0), (30.0, 40.0)],
        ] {
            assert_eq!(smooth_stroke(&samples), samples);
        }
    }

    #[test]
    fn repeated_samples_do_not_survive() {
        let mut samples = Vec::new();
        for point in l_corner() {
            samples.push(point);
            samples.push(point);
        }

        let stroke = smooth_stroke(&samples);

        assert!(
            stroke.windows(2).all(|pair| pair[0] != pair[1]),
            "{stroke:?}"
        );
        assert!(deviation(&samples, &stroke) <= TOLERANCE_PT);
    }

    #[test]
    fn a_closed_loop_stays_closed() {
        let samples: Vec<Point> = (0..=72)
            .map(|step| {
                let angle = f64::from(step as u32) * std::f64::consts::TAU / 72.0;
                if step == 72 {
                    (150.0, 100.0)
                } else {
                    (100.0 + 50.0 * angle.cos(), 100.0 + 50.0 * angle.sin())
                }
            })
            .collect();

        let stroke = smooth_stroke(&samples);

        assert_eq!(stroke.first(), stroke.last());
        assert!(stroke.len() >= 4, "a loop is not a line: {stroke:?}");
        assert!(stroke.len() < samples.len());
        assert!(deviation(&samples, &stroke) <= TOLERANCE_PT);
    }

    #[test]
    fn the_same_samples_always_give_the_same_stroke() {
        let samples = jittery_line();

        assert_eq!(smooth_stroke(&samples), smooth_stroke(&samples));
    }
}

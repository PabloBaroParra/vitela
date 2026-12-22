//! Where the runs of a text go when its size changes.
//!
//! The runs of a line follow one another, so each starts where the one
//! before it now ends; the line keeps the edge the text is aligned by; and
//! every baseline after the first is as many ems below the one above as it
//! was. No word changes line.
//!
//! All of it is measured along the text's own baseline, whichever way that
//! runs on the page. Runs that only look like lines — the boxes of text
//! turned a quarter stack up side by side — follow no baseline, and then each
//! grows where it stands.

use pdf_document::LineAnchor;

use crate::parse::Matrix;

/// A run before the change, and how much it changes.
#[derive(Debug, Clone, Copy)]
pub(super) struct Placed {
    /// Its text space on the page.
    pub(super) transform: Matrix,
    /// How far it reaches along its baseline, in text space.
    pub(super) advance: f64,
    /// The same, once it has its new size.
    pub(super) grown: f64,
    /// Its size on the page.
    pub(super) size: f64,
    /// Its new size over that.
    pub(super) factor: f64,
}

type Vector = (f64, f64);

/// How far each run of `lines` moves on the page.
pub(super) fn shifts(lines: &[Vec<Placed>], anchor: LineAnchor) -> Vec<Vec<Vector>> {
    follow_the_baselines(lines, anchor).unwrap_or_else(|| {
        lines
            .iter()
            .map(|line| vec![(0.0, 0.0); line.len()])
            .collect()
    })
}

fn follow_the_baselines(lines: &[Vec<Placed>], anchor: LineAnchor) -> Option<Vec<Vec<Vector>>> {
    let along = lines.iter().flatten().next()?.direction()?;
    let straight = lines
        .iter()
        .flatten()
        .all(|run| (run.direction()).is_some_and(|other| dot(other, along) > 1.0 - 1e-6));
    if !straight {
        return None;
    }
    let across = (-along.1, along.0);
    let mut shifts = Vec::with_capacity(lines.len());
    // How far the baselines have been pushed apart so far, and which way they
    // go: lines that do not all lie on one side of the one before are none.
    let (mut spread, mut side) = (0.0, 0.0);
    let mut above: Option<&Placed> = None;
    for line in lines {
        let first = line.first()?;
        if let Some(above) = above {
            let step = dot(minus(first.start(), above.start()), across);
            if step.abs() < 0.3 * first.size || step * side < 0.0 {
                return None;
            }
            side = step;
            spread += step * (first.factor - 1.0);
        }
        above = Some(first);

        let (mut had, mut has) = (0.0, 0.0);
        let mut starts = Vec::with_capacity(line.len());
        for (at, run) in line.iter().enumerate() {
            if at > 0 {
                let before = &line[at - 1];
                let gap = minus(run.start(), before.end());
                let (forward, aside) = (dot(gap, along), dot(gap, across));
                if forward < -0.5 * run.size || aside.abs() > 0.5 * run.size {
                    return None;
                }
                had += forward;
                has += forward * before.factor;
            }
            starts.push(has - had);
            had += run.length(run.advance);
            has += run.length(run.grown);
        }
        let back = match anchor {
            LineAnchor::Left => 0.0,
            LineAnchor::Center => (has - had) / 2.0,
            LineAnchor::Right => has - had,
        };
        let shift = |start: f64| {
            let forward = start - back;
            (
                along.0 * forward + across.0 * spread,
                along.1 * forward + across.1 * spread,
            )
        };
        shifts.push(starts.into_iter().map(shift).collect());
    }
    Some(shifts)
}

impl Placed {
    /// The way it reads on the page, as a unit vector.
    fn direction(&self) -> Option<Vector> {
        let (x, y) = (self.transform.a, self.transform.b);
        let length = x.hypot(y);
        let forward = if self.advance < 0.0 { -1.0 } else { 1.0 };
        (length > 1e-9).then(|| (forward * x / length, forward * y / length))
    }

    fn start(&self) -> Vector {
        self.transform.apply(0.0, 0.0)
    }

    fn end(&self) -> Vector {
        self.transform.apply(self.advance, 0.0)
    }

    /// `advance` of its text space on the page.
    fn length(&self, advance: f64) -> f64 {
        advance.abs() * self.transform.a.hypot(self.transform.b)
    }
}

fn dot(a: Vector, b: Vector) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

fn minus(a: Vector, b: Vector) -> Vector {
    (a.0 - b.0, a.1 - b.1)
}

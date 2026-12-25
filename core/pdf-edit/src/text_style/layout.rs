//! Where the runs of a text go when its size or the space between its letters
//! changes, or its lines are put to another edge or another distance.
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

use pdf_document::{Arrange, LineAlign, LineAnchor};

use crate::parse::Matrix;

/// A run before the change, and how much it changes.
#[derive(Debug, Clone, Copy)]
pub(super) struct Placed {
    /// Its text space on the page.
    pub(super) transform: Matrix,
    /// How far it reaches along its baseline, in text space.
    pub(super) advance: f64,
    /// The same, once it has its new size and spacing.
    pub(super) grown: f64,
    /// What of each is before its first letter and after its last; `None`
    /// when it has none.
    pub(super) blanks: Option<[f64; 2]>,
    pub(super) grown_blanks: Option<[f64; 2]>,
    /// Its size on the page.
    pub(super) size: f64,
    /// Its new size over that.
    pub(super) factor: f64,
}

type Vector = (f64, f64);

/// How far each run of `lines` moves on the page.
pub(super) fn shifts(lines: &[Vec<Placed>], anchor: LineAnchor) -> Vec<Vec<Vector>> {
    follow_the_baselines(lines, anchor, Arrange::default(), None).unwrap_or_else(|| {
        lines
            .iter()
            .map(|line| vec![(0.0, 0.0); line.len()])
            .collect()
    })
}

/// [`shifts`], and then as `arrange` says: the letters of each line to that
/// edge of all of them together, the spaces around them left out, and the
/// first baseline staying, each other one as many spacings below it as there
/// are lines in between. The edges are those of `within` where given, for
/// lines whose spaces change as well. `None` where the runs are no lines,
/// because to leave them where they are would be no answer.
pub(super) fn arranged(
    lines: &[Vec<Placed>],
    anchor: LineAnchor,
    arrange: Arrange,
    within: Option<(f64, f64)>,
) -> Option<Vec<Vec<Vector>>> {
    follow_the_baselines(lines, anchor, arrange, within)
}

/// From the first letter to the last one of each of `lines` along their
/// baseline, once they are followed to where [`shifts`] puts them; `None` for
/// one without any. `None` altogether where they are no lines.
pub(super) fn letters_along(
    lines: &[Vec<Placed>],
    anchor: LineAnchor,
) -> Option<Vec<Option<(f64, f64)>>> {
    let followed = follow(lines, anchor)?;
    Some(
        followed
            .lines
            .into_iter()
            .map(|line| line.letters)
            .collect(),
    )
}

/// From the first letter to the last of all of `lines` ([`letters_along`]).
pub(super) fn width_of(lines: &[Option<(f64, f64)>]) -> Option<(f64, f64)> {
    let join = |a: (f64, f64), b: (f64, f64)| (a.0.min(b.0), a.1.max(b.1));
    lines.iter().copied().flatten().reduce(join)
}

/// A line at its new size, before it is arranged.
struct Line {
    /// How far each of its runs moves along it.
    starts: Vec<f64>,
    /// From where to where along the baselines it is, spaces and all, and
    /// from its first letter to its last.
    whole: (f64, f64),
    letters: Option<(f64, f64)>,
    /// How far its baseline is across from the first one, as it was.
    offset: f64,
    /// How far it moves across.
    spread: f64,
}

/// Lines that follow one another down the page, at their new size.
struct Followed {
    lines: Vec<Line>,
    /// The way they read, and which way across that the next one is.
    along: Vector,
    side: f64,
}

fn follow(lines: &[Vec<Placed>], anchor: LineAnchor) -> Option<Followed> {
    let along = lines.iter().flatten().next()?.direction()?;
    let straight = lines
        .iter()
        .flatten()
        .all(|run| (run.direction()).is_some_and(|other| dot(other, along) > 1.0 - 1e-6));
    if !straight {
        return None;
    }
    let across = (-along.1, along.0);
    let mut placed: Vec<Line> = Vec::with_capacity(lines.len());
    let origin = lines.first()?.first()?.start();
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
        let mut letters: Option<(f64, f64)> = None;
        // The same before the change.
        let mut had_letters: Option<(f64, f64)> = None;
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
            if let (Some(blanks), Some(grown_blanks)) = (run.blanks, run.grown_blanks) {
                let reach = |start: f64, advance: f64, [before, after]: [f64; 2]| {
                    let from = start + run.signed(before);
                    (from, start + run.signed(advance - after))
                };
                let join = |all: Option<(f64, f64)>, (from, to): (f64, f64)| {
                    Some((all.map_or(from, |(first, _)| first), to))
                };
                letters = join(letters, reach(has, run.grown, grown_blanks));
                had_letters = join(had_letters, reach(had, run.advance, blanks));
            }
            had += run.length(run.advance);
            has += run.length(run.grown);
        }
        // The edge it keeps is that of its letters. On the left that is where
        // its first run starts, spaces and all: they may be its indent.
        let back = match (anchor, had_letters.zip(letters)) {
            (LineAnchor::Left, _) => 0.0,
            (LineAnchor::Center, Some((had, has))) => (has.0 + has.1 - had.0 - had.1) / 2.0,
            (LineAnchor::Right, Some((had, has))) => has.1 - had.1,
            (_, None) => part(anchor) * (has - had),
        };
        let from = dot(first.start(), along) - back;
        placed.push(Line {
            starts: starts.into_iter().map(|start| start - back).collect(),
            whole: (from, from + has),
            letters: letters.map(|(first, last)| (from + first, from + last)),
            offset: dot(minus(first.start(), origin), across),
            spread,
        });
    }
    Some(Followed {
        lines: placed,
        along,
        side,
    })
}

fn follow_the_baselines(
    lines: &[Vec<Placed>],
    anchor: LineAnchor,
    arrange: Arrange,
    within: Option<(f64, f64)>,
) -> Option<Vec<Vec<Vector>>> {
    let Followed {
        lines: mut placed,
        along,
        side,
    } = follow(lines, anchor)?;
    let across = (-along.1, along.0);
    if let Some(align) = arrange.align {
        // A line of spaces goes along, and says nothing of where the edge is.
        let lettered: Vec<_> = placed.iter().map(|line| line.letters).collect();
        let whole: Vec<_> = placed.iter().map(|line| Some(line.whole)).collect();
        let (from, to) = (within.or_else(|| width_of(&lettered))).or_else(|| width_of(&whole))?;
        for line in &mut placed {
            let (starts, ends) = line.letters.unwrap_or(line.whole);
            let part = match align {
                LineAlign::To(edge) => part(edge),
                LineAlign::Justified => 0.0,
            };
            let forward = (1.0 - part) * (from - starts) + part * (to - ends);
            for start in &mut line.starts {
                *start += forward;
            }
        }
    }
    if let Some(leading) = arrange.leading {
        for (index, line) in placed.iter_mut().enumerate() {
            line.spread = side.signum() * leading * index as f64 - line.offset;
        }
    }
    let shifts = placed.into_iter().map(|line| {
        let shift = |forward: f64| {
            (
                along.0 * forward + across.0 * line.spread,
                along.1 * forward + across.1 * line.spread,
            )
        };
        line.starts.into_iter().map(shift).collect()
    });
    Some(shifts.collect())
}

/// How much of the room a line leaves goes before it.
fn part(anchor: LineAnchor) -> f64 {
    match anchor {
        LineAnchor::Left => 0.0,
        LineAnchor::Center => 0.5,
        LineAnchor::Right => 1.0,
    }
}

impl Placed {
    /// Has it be as it was.
    pub(super) fn undo(&mut self) {
        (self.factor, self.grown, self.grown_blanks) = (1.0, self.advance, self.blanks);
    }

    /// The way it reads on the page, as a unit vector.
    fn direction(&self) -> Option<Vector> {
        let (x, y) = (self.transform.a, self.transform.b);
        let length = x.hypot(y);
        let forward = if self.advance < 0.0 { -1.0 } else { 1.0 };
        (length > 1e-9).then_some((forward * x / length, forward * y / length))
    }

    fn start(&self) -> Vector {
        self.transform.apply(0.0, 0.0)
    }

    fn end(&self) -> Vector {
        self.transform.apply(self.advance, 0.0)
    }

    /// The same, less than nothing for a step back.
    fn signed(&self, advance: f64) -> f64 {
        advance * self.advance.signum() * self.transform.a.hypot(self.transform.b)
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

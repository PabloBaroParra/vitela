//! The underline and strikethrough of a run while the edits of it wait in
//! the queue.
//!
//! Each is a shape of the page, listed like any other, and the save takes it
//! along with its run ([`crate::remove_text_run`], [`crate::move_text_run`])
//! or off it ([`crate::restyle_text_run`]). The page has to be shown the same
//! way, or a line that is not there any more can still be picked.

use pdf_document::{ContentItemId, PageContent, PathItem, Rect, TextRun};

use crate::parse::LocatedContent;
use crate::restyle::decoration::{self, Line};

/// A line the file has. One that is not where a run has it was dragged away or
/// resized on its own, and is a shape like any other until it is put back.
struct FileLine {
    path: ContentItemId,
    line: Line,
    /// The run it is under in the file.
    of: Option<ContentItemId>,
    /// The shape, and the run an edit took it off with the box that had.
    off: Option<(PathItem, ContentItemId, Rect)>,
}

/// Where a run has `line` from its own box.
struct Place {
    run: ContentItemId,
    line: Line,
    /// What to add to each side of the run's box.
    from_run: [f64; 4],
}

/// The underlines and strikes of a page at one point of the queue.
#[derive(Default)]
pub struct PageLines {
    of_file: Vec<ShownLine>,
    /// The runs the queue draws one for.
    drawn: Vec<(ContentItemId, Line)>,
}

/// A line of the file.
struct ShownLine {
    path: ContentItemId,
    /// Where it is by then, unless it was taken off.
    at: Option<Rect>,
    /// Which line it is of the run it was under in the file, while it is there.
    of: Option<(ContentItemId, Line)>,
}

impl PageLines {
    /// Whether the file has any line.
    pub fn any_of_file(&self) -> bool {
        !self.of_file.is_empty()
    }

    /// Whether `id` is a line the file has.
    pub fn has(&self, id: ContentItemId) -> bool {
        self.of_file.iter().any(|line| line.path == id)
    }

    /// Whether these are the lines of `in_order`, the same page with its last
    /// edit not folded into an earlier one.
    ///
    /// A line taken off and given back is drawn anew there, as long as the text
    /// is by now; folded, the two are nothing, and the one of the file is left
    /// as it was. That is as good.
    pub fn matches(&self, in_order: &Self) -> bool {
        let mut drawn = in_order.drawn.clone();
        let mut same = |now: &ShownLine, then: &ShownLine| match (now.at, then.at) {
            (Some(now), Some(then)) => crate::edit::same_rect(now, then),
            (Some(_), None) => now.of.is_some_and(|line| {
                let at = drawn.iter().position(|drawn| *drawn == line);
                at.map(|at| drawn.remove(at)).is_some()
            }),
            (None, then) => then.is_none(),
        };
        self.of_file.len() == in_order.of_file.len()
            && (self.of_file.iter().zip(&in_order.of_file)).all(|(now, then)| same(now, then))
            && self.drawn.len() == drawn.len()
            && self.drawn.iter().all(|line| drawn.contains(line))
    }
}

/// The lines of the runs of one page.
#[derive(Default)]
pub(super) struct RunLines {
    /// Those of the file.
    of_file: Vec<FileLine>,
    /// Of every run, when the file has any line.
    places: Vec<Place>,
    /// Those a restyle in the queue draws anew, which are no shape of the page
    /// until they are written.
    drawn: Vec<(ContentItemId, Line)>,
}

impl RunLines {
    pub(super) fn read(page: &LocatedContent) -> Self {
        let lines = decoration::find(page).into_iter().map(|found| {
            let mut runs = page.text_runs.iter();
            let over =
                |run: &&_| decoration::lies_at(found.bbox, decoration::expected(found.kind, run));
            FileLine {
                path: found.path,
                line: found.kind,
                of: runs.find(over).map(|located| located.run.id),
                off: None,
            }
        });
        let runs = page.text_runs.iter();
        let places = runs.flat_map(|located| {
            Line::ALL.map(|line| Place {
                run: located.run.id,
                line,
                from_run: from_run(decoration::expected(line, located), located.run.bbox),
            })
        });
        Self {
            of_file: lines.collect(),
            places: places.collect(),
            drawn: Vec::new(),
        }
    }

    /// Every line, under a run or not, as `content` shows them.
    pub(super) fn on(&self, content: &PageContent) -> PageLines {
        let of_file = self.of_file.iter().map(|line| {
            let run = line.of.and_then(|of| content.text_run(of));
            let has = |run: &&TextRun| {
                (self.of(content, run, |other| other == line.line)).contains(&line.path)
            };
            ShownLine {
                path: line.path,
                at: content.path(line.path).map(|path| path.bbox),
                of: run.filter(has).map(|run| (run.id, line.line)),
            }
        });
        // One drawn for a run that is removed since goes with it.
        let drawn = (self.drawn.iter()).filter(|(run, _)| content.text_run(*run).is_some());
        PageLines {
            of_file: of_file.collect(),
            drawn: drawn.copied().collect(),
        }
    }

    /// Whether `run` has `line` as `content` shows both, or once it is written.
    pub(super) fn has(&self, content: &PageContent, run: &TextRun, line: Line) -> bool {
        self.drawn.contains(&(run.id, line))
            || !self.of(content, run, |other| other == line).is_empty()
    }

    /// The shapes of `content` that are lines of `run`, of the kinds `which`
    /// picks, as both are shown now.
    pub(super) fn of(
        &self,
        content: &PageContent,
        run: &TextRun,
        which: impl Fn(Line) -> bool,
    ) -> Vec<ContentItemId> {
        let Some(run) = content.text_run(run.id) else {
            return Vec::new();
        };
        let places = (self.places.iter()).filter(|place| place.run == run.id && which(place.line));
        places
            .flat_map(|place| {
                let expected = Rect {
                    x: run.bbox.x + place.from_run[0],
                    y: run.bbox.y + place.from_run[1],
                    width: run.bbox.width + place.from_run[2],
                    height: run.bbox.height + place.from_run[3],
                };
                let same = (self.of_file.iter()).filter(|line| line.line == place.line);
                same.filter(move |line| {
                    let path = content.path(line.path);
                    path.is_some_and(|path| decoration::lies_at(path.bbox, expected))
                })
            })
            .map(|line| line.path)
            .collect()
    }

    /// Takes the lines `run` is not to have (`wants`) off `content`, and gives
    /// back those it is to have again: a format takes a line off the runs that
    /// a bolder one pushes along, and draws it anew once they are in place.
    /// For a run that is not as it was, or a line that is not as long as the
    /// run's, the save draws another, which is listed once it is written, like
    /// any new one.
    pub(super) fn restyled(
        &mut self,
        content: &mut PageContent,
        run: &TextRun,
        wants: impl Fn(Line) -> bool,
    ) {
        let goes = self.of(content, run, |line| !wants(line));
        let Some(now) = content.text_run(run.id).map(|run| run.bbox) else {
            return;
        };
        // One dragged here from another run, or left as it was by a retype, can
        // be longer or shorter than the one drawn for this run.
        let drawn_as = |path: &PathItem, line: Line| {
            let mut places = self.places.iter();
            let place = places.find(|place| place.run == run.id && place.line == line);
            place.is_some_and(|place| {
                let (width, height) = (
                    now.width + place.from_run[2],
                    now.height + place.from_run[3],
                );
                (path.bbox.width - width).abs() < 0.01 && (path.bbox.height - height).abs() < 0.01
            })
        };
        for line in &mut self.of_file {
            if goes.contains(&line.path) {
                let at = content.paths.iter().position(|path| path.id == line.path);
                line.off = at.map(|at| (content.paths.remove(at), run.id, now));
            } else if wants(line.line) {
                let own = line.off.take_if(|(_, of, _)| *of == run.id);
                if let Some((path, ..)) =
                    own.filter(|(path, _, was)| *was == now && drawn_as(path, line.line))
                {
                    // Those of the file are listed by their ids.
                    let after = |other: &PathItem| other.id.0 > path.id.0;
                    let at = content.paths.iter().position(after);
                    content
                        .paths
                        .insert(at.unwrap_or(content.paths.len()), path);
                }
            }
        }
        for line in Line::ALL {
            if !wants(line) {
                self.drawn.retain(|drawn| *drawn != (run.id, line));
            } else if !self.has(content, run, line) {
                self.drawn.push((run.id, line));
            }
        }
    }

    /// `run` was given another size, which took it from the box `was` to `now`:
    /// a line it does not have at the moment goes further down too.
    pub(super) fn resized(&mut self, run: ContentItemId, was: Rect, now: Rect) {
        // The shorter side is the height of the letters, whichever way they run.
        let by = now.width.min(now.height) / was.width.min(was.height);
        if by.is_finite() {
            for place in self.places.iter_mut().filter(|place| place.run == run) {
                place.from_run = place.from_run.map(|side| side * by);
            }
        }
    }

    /// Each run of `moved` has the line it is with where `content` shows both:
    /// a larger text has its line further down.
    pub(super) fn redrawn(
        &mut self,
        content: &PageContent,
        moved: &[(ContentItemId, ContentItemId)],
    ) {
        for (run, path) in moved {
            let Some(line) = self.of_file.iter().find(|line| line.path == *path) else {
                continue;
            };
            let mut places = self.places.iter_mut();
            let place = places.find(|place| place.run == *run && place.line == line.line);
            let (path, run) = (content.path(*path), content.text_run(*run));
            if let (Some(place), Some(path), Some(run)) = (place, path, run) {
                place.from_run = from_run(path.bbox, run.bbox);
            }
        }
    }
}

fn from_run(line: Rect, run: Rect) -> [f64; 4] {
    [
        line.x - run.x,
        line.y - run.y,
        line.width - run.width,
        line.height - run.height,
    ]
}

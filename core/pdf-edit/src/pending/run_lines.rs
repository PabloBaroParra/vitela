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

/// A line the file has, and where its run has it from its own box. One that
/// is not there any more was dragged away or resized on its own, and is a
/// shape like any other.
struct RunLine {
    run: ContentItemId,
    path: ContentItemId,
    line: Line,
    /// What to add to each side of the run's box.
    from_run: [f64; 4],
    /// The shape, and its run's box, when an edit took it off the run.
    off: Option<(PathItem, Rect)>,
}

/// The lines of the runs of one page.
#[derive(Default)]
pub(super) struct RunLines(Vec<RunLine>);

impl RunLines {
    pub(super) fn read(page: &LocatedContent) -> Self {
        let found = decoration::find(page);
        let mut lines = Vec::new();
        for located in &page.text_runs {
            let own = decoration::of_run(&found, located).into_iter();
            lines.extend(own.map(|line| RunLine {
                run: located.run.id,
                path: line.path,
                line: line.line,
                from_run: from_run(decoration::expected(line.line, located), located.run.bbox),
                off: None,
            }));
        }
        Self(lines)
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
        let own = (self.0.iter()).filter(|line| line.run == run.id && which(line.line));
        own.filter(|line| {
            let expected = Rect {
                x: run.bbox.x + line.from_run[0],
                y: run.bbox.y + line.from_run[1],
                width: run.bbox.width + line.from_run[2],
                height: run.bbox.height + line.from_run[3],
            };
            let path = content.path(line.path);
            path.is_some_and(|path| decoration::lies_at(path.bbox, expected))
        })
        .map(|line| line.path)
        .collect()
    }

    /// Takes the lines `run` is not to have (`wants`) off `content`, and gives
    /// back those it is to have again: a format takes a line off the runs that
    /// a bolder one pushes along, and draws it anew once they are in place.
    /// For a run that is not as it was the save draws another line, which is
    /// listed once it is written, like any new one.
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
        for line in self.0.iter_mut().filter(|line| line.run == run.id) {
            if goes.contains(&line.path) {
                let at = content.paths.iter().position(|path| path.id == line.path);
                line.off = at.map(|at| (content.paths.remove(at), now));
            } else if wants(line.line) {
                if let Some((path, _)) = line.off.take().filter(|(_, was)| *was == now) {
                    // Those of the file are listed by their ids.
                    let after = |other: &PathItem| other.id.0 > path.id.0;
                    let at = content.paths.iter().position(after);
                    content
                        .paths
                        .insert(at.unwrap_or(content.paths.len()), path);
                }
            }
        }
    }

    /// The lines `redrawn` are where their runs, which are of `runs`, have
    /// them as `content` shows both: a larger text has its line further down.
    pub(super) fn redrawn(
        &mut self,
        content: &PageContent,
        runs: &[ContentItemId],
        redrawn: &[ContentItemId],
    ) {
        let lines = self.0.iter_mut();
        for line in lines.filter(|line| runs.contains(&line.run) && redrawn.contains(&line.path)) {
            if let (Some(path), Some(run)) = (content.path(line.path), content.text_run(line.run)) {
                line.from_run = from_run(path.bbox, run.bbox);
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

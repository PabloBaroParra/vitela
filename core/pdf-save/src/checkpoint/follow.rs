//! Following a set of items across a rewrite of the page, for a shell that
//! remembers items no command names — the members of a group, say.
//!
//! Close to the rebinding a checkpoint gives an edit's targets
//! ([`super::rebind_item`]), for the whole set at once and all or nothing: an
//! item that is not there, or that two candidates could be, answers `None`
//! for the set rather than a guess.
//!
//! Unlike there, an item's size counts too. The two pages compared are the
//! same page before and after it was written, so an item has its size on
//! both — and the rules of a table, all of one paint, meet at its corners.

use std::collections::HashSet;

use pdf_document::{ContentItemId, ImageItem, ImageSource, PageContent, PathItem, Rect, TextRun};
use pdf_edit::Selection;

use super::{near, split, REBIND_TOLERANCE};

/// What each member of a selection is on the other side of a rewrite, in
/// the selection's own order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Followed {
    /// Several runs where a line was written in more than one font.
    pub runs: Vec<Vec<TextRun>>,
    pub images: Vec<ImageItem>,
    pub paths: Vec<PathItem>,
}

/// The items `page`, a page just written and read back, holds for every
/// member of `held`, which names them as the pending read showed them
/// before the write. `None` unless each is found with certainty and no two
/// are the same item. The page ids of the two sides are not compared, so a
/// file reopened under new ones can be asked too.
pub fn follow_selection(held: &Selection, page: &PageContent) -> Option<Followed> {
    let followed = Followed {
        runs: held
            .runs
            .iter()
            .map(|run| follow_run(run, page))
            .collect::<Option<_>>()?,
        images: held
            .images
            .iter()
            .map(|image| follow_image(image, page))
            .collect::<Option<_>>()?,
        paths: held
            .paths
            .iter()
            .map(|path| follow_path(path, page))
            .collect::<Option<_>>()?,
    };
    let distinct = all_distinct(followed.runs.iter().flatten().map(|run| run.id))
        && all_distinct(followed.images.iter().map(|image| image.id))
        && all_distinct(followed.paths.iter().map(|path| path.id));
    distinct.then_some(followed)
}

/// [`follow_selection`] the other way: the items of `old`, the pending read
/// before a write, that became the members of `held`, which `new`, the page
/// written from it, holds. `None` unless each came from exactly one item. A
/// run written as several is answered for each of its pieces, and only when
/// `held` has all of them.
pub fn trace_selection(held: &Selection, old: &PageContent, new: &PageContent) -> Option<Followed> {
    let run_ids: HashSet<ContentItemId> = held.runs.iter().map(|run| run.id).collect();
    let on_a_held_line = |old: &&TextRun| {
        let reach = old.bbox.height.max(REBIND_TOLERANCE);
        (held.runs.iter()).any(|run| (old.bbox.y - run.bbox.y).abs() <= reach)
    };
    // What each run that may be one of them was written as.
    let written: Vec<(&TextRun, Vec<TextRun>)> = (old.text_runs.iter())
        .filter(on_a_held_line)
        .filter_map(|old| Some((old, follow_run(old, new)?)))
        .collect();
    let trace_run = |run: &TextRun| {
        let from =
            |(_, pieces): &&(&TextRun, Vec<TextRun>)| pieces.iter().any(|piece| piece.id == run.id);
        let (from, pieces) = only(written.iter().filter(from))?;
        (pieces.iter())
            .all(|piece| run_ids.contains(&piece.id))
            .then(|| vec![(*from).clone()])
    };
    let trace_image = |image: &ImageItem| {
        only(old.images.iter().filter(|old| {
            near(old.bbox, image.bbox)
                && follow_image(old, new).is_some_and(|written| written.id == image.id)
        }))
        .cloned()
    };
    let trace_path = |path: &PathItem| {
        only(old.paths.iter().filter(|old| {
            near(old.bbox, path.bbox)
                && follow_path(old, new).is_some_and(|written| written.id == path.id)
        }))
        .cloned()
    };
    Some(Followed {
        runs: held.runs.iter().map(trace_run).collect::<Option<_>>()?,
        images: held.images.iter().map(trace_image).collect::<Option<_>>()?,
        paths: held.paths.iter().map(trace_path).collect::<Option<_>>()?,
    })
}

fn follow_run(run: &TextRun, page: &PageContent) -> Option<Vec<TextRun>> {
    // Of any size when it is the only one: the pending read estimates a
    // retyped run's width.
    let same = |candidate: &&TextRun| candidate.text == run.text;
    let found = the_one(page.text_runs.iter().filter(same), run.bbox, |run| run.bbox);
    match found {
        Some(found) => Some(vec![found.clone()]),
        None => split::split_line(&page.text_runs, run),
    }
}

fn follow_image(image: &ImageItem, page: &PageContent) -> Option<ImageItem> {
    // An image still pending goes by the name its edit has for it, and an
    // inline one that was replaced had none: the write names both. Whatever
    // else is there under that name proves nothing, so the box alone says.
    let renamed =
        pdf_edit::pending_log_index(image.id).is_some() || image.source == ImageSource::Inline;
    let same = |candidate: &&ImageItem| {
        (renamed || candidate.source == image.source) && about_the_size(candidate.bbox, image.bbox)
    };
    the_one(page.images.iter().filter(same), image.bbox, |image| {
        image.bbox
    })
    .cloned()
}

fn follow_path(path: &PathItem, page: &PageContent) -> Option<PathItem> {
    let same = |candidate: &&PathItem| {
        candidate.paint == path.paint && about_the_size(candidate.bbox, path.bbox)
    };
    the_one(page.paths.iter().filter(same), path.bbox, |path| path.bbox).cloned()
}

/// The one of `candidates` at the origin of `held` — by its size, where
/// there are several. `None` when that leaves none, or more than one.
fn the_one<'a, T>(
    candidates: impl Iterator<Item = &'a T>,
    held: Rect,
    bbox: impl Fn(&T) -> Rect,
) -> Option<&'a T> {
    let close: Vec<&T> = candidates
        .filter(|candidate| near(bbox(candidate), held))
        .collect();
    match close[..] {
        [one] => Some(one),
        _ => only(
            close
                .into_iter()
                .filter(|candidate| same_size(bbox(candidate), held, SIZE_ROUNDING)),
        ),
    }
}

/// How far a written side may be from the pending one by rounding alone, on
/// top of a thousandth of its length.
const SIZE_ROUNDING: f64 = 0.05;

/// Whether an item of box `a` could be the one of box `b`, no other being
/// there to choose from.
fn about_the_size(a: Rect, b: Rect) -> bool {
    same_size(a, b, REBIND_TOLERANCE)
}

/// Whether two boxes have the same size, within `tolerance` and a
/// thousandth of the side.
fn same_size(a: Rect, b: Rect, tolerance: f64) -> bool {
    let same = |a: f64, b: f64| (a - b).abs() <= tolerance + a.max(b) / 1000.0;
    same(a.width, b.width) && same(a.height, b.height)
}

/// The one item of `candidates`, when there is exactly one.
fn only<T>(mut candidates: impl Iterator<Item = T>) -> Option<T> {
    let first = candidates.next()?;
    candidates.next().is_none().then_some(first)
}

fn all_distinct(ids: impl Iterator<Item = ContentItemId>) -> bool {
    let mut seen = HashSet::new();
    ids.into_iter().all(|id| seen.insert(id))
}

#[cfg(test)]
#[path = "follow_tests.rs"]
mod tests;

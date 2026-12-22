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

use std::collections::{HashMap, HashSet};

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

/// What each member of a selection is on the other side of a rewrite, each
/// on its own: `None` for one that is not there, or cannot be told for
/// certain. In the selection's own order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FollowedItems {
    pub runs: Vec<Option<Vec<TextRun>>>,
    pub images: Vec<Option<ImageItem>>,
    pub paths: Vec<Option<PathItem>>,
}

impl FollowedItems {
    /// The answers as one, when there is one for every item.
    fn all(self) -> Option<Followed> {
        Some(Followed {
            runs: self.runs.into_iter().collect::<Option<_>>()?,
            images: self.images.into_iter().collect::<Option<_>>()?,
            paths: self.paths.into_iter().collect::<Option<_>>()?,
        })
    }
}

/// The items `page`, a page just written and read back, holds for every
/// member of `held`, which names them as the pending read showed them
/// before the write. `None` unless each is found with certainty and no two
/// are the same item. The page ids of the two sides are not compared, so a
/// file reopened under new ones can be asked too.
pub fn follow_selection(held: &Selection, page: &PageContent) -> Option<Followed> {
    follow_items(held, page).all()
}

/// [`follow_selection`] for items that do not stand or fall together, in
/// one pass over the page however many there are. Two that would be the same
/// item are neither.
pub fn follow_items(held: &Selection, page: &PageContent) -> FollowedItems {
    let page = Index::new(page);
    let mut found = FollowedItems {
        runs: held.runs.iter().map(|run| follow_run(run, &page)).collect(),
        images: held
            .images
            .iter()
            .map(|image| follow_image(image, &page))
            .collect(),
        paths: held
            .paths
            .iter()
            .map(|path| follow_path(path, &page))
            .collect(),
    };
    drop_shared(&mut found.runs, |runs| {
        runs.iter().map(|run| run.id).collect()
    });
    drop_shared(&mut found.images, |image| vec![image.id]);
    drop_shared(&mut found.paths, |path| vec![path.id]);
    found
}

/// [`follow_selection`] the other way: the items of `old`, the pending read
/// before a write, that became the members of `held`, which `new`, the page
/// written from it, holds. `None` unless each came from exactly one item. A
/// run written as several is answered for each of its pieces, and only when
/// `held` has all of them.
pub fn trace_selection(held: &Selection, old: &PageContent, new: &PageContent) -> Option<Followed> {
    trace_items(held, old, new).all()
}

/// [`trace_selection`] for items that do not stand or fall together, in one
/// pass over the page however many there are.
pub fn trace_items(held: &Selection, old: &PageContent, new: &PageContent) -> FollowedItems {
    let (before, new) = (Index::new(old), Index::new(new));
    let run_ids: HashSet<ContentItemId> = held.runs.iter().map(|run| run.id).collect();
    let mut lines: Vec<f64> = held.runs.iter().map(|run| run.bbox.y).collect();
    lines.sort_by(f64::total_cmp);
    let on_a_held_line = |old: &&TextRun| {
        let reach = old.bbox.height.max(REBIND_TOLERANCE);
        let above = lines.partition_point(|y| *y < old.bbox.y - reach);
        lines.get(above).is_some_and(|y| *y <= old.bbox.y + reach)
    };
    // What each run that may be one of them was written as, by its pieces.
    let written: Vec<(&TextRun, Vec<TextRun>)> = (old.text_runs.iter())
        .filter(on_a_held_line)
        .filter_map(|old| Some((old, follow_run(old, &new)?)))
        .collect();
    let mut writers: HashMap<ContentItemId, Vec<usize>> = HashMap::new();
    for (index, (_, pieces)) in written.iter().enumerate() {
        for piece in pieces {
            writers.entry(piece.id).or_default().push(index);
        }
    }
    let trace_run = |run: &TextRun| {
        let [index] = writers.get(&run.id)?[..] else {
            return None;
        };
        let (from, pieces) = &written[index];
        (pieces.iter())
            .all(|piece| run_ids.contains(&piece.id))
            .then(|| vec![(*from).clone()])
    };
    let trace_image =
        |image: &ImageItem| {
            only(before.images.near(image.bbox).filter(|old| {
                follow_image(old, &new).is_some_and(|written| written.id == image.id)
            }))
            .cloned()
        };
    let trace_path = |path: &PathItem| {
        only(
            before
                .paths
                .near(path.bbox)
                .filter(|old| follow_path(old, &new).is_some_and(|written| written.id == path.id)),
        )
        .cloned()
    };
    FollowedItems {
        runs: held.runs.iter().map(trace_run).collect(),
        images: held.images.iter().map(trace_image).collect(),
        paths: held.paths.iter().map(trace_path).collect(),
    }
}

/// A page's items by where they start, so that each one looked for costs a
/// look at its neighbours rather than at the page.
struct Index<'a> {
    page: &'a PageContent,
    runs: ByOrigin<'a, TextRun>,
    images: ByOrigin<'a, ImageItem>,
    paths: ByOrigin<'a, PathItem>,
}

impl<'a> Index<'a> {
    fn new(page: &'a PageContent) -> Self {
        Self {
            page,
            runs: ByOrigin::new(&page.text_runs, |run| run.bbox),
            images: ByOrigin::new(&page.images, |image| image.bbox),
            paths: ByOrigin::new(&page.paths, |path| path.bbox),
        }
    }
}

/// Items of one kind with their boxes, from left to right.
struct ByOrigin<'a, T>(Vec<(Rect, &'a T)>);

impl<'a, T> ByOrigin<'a, T> {
    fn new(items: &'a [T], bbox: impl Fn(&T) -> Rect) -> Self {
        let mut items: Vec<_> = items.iter().map(|item| (bbox(item), item)).collect();
        items.sort_by(|(a, _), (b, _)| a.x.total_cmp(&b.x));
        Self(items)
    }

    /// The items that start where `held` does.
    fn near(&self, held: Rect) -> impl Iterator<Item = &'a T> + '_ {
        // A tolerance to spare: `near` is what decides.
        let from = held.x - 2.0 * REBIND_TOLERANCE;
        let to = held.x + 2.0 * REBIND_TOLERANCE;
        let first = self.0.partition_point(|(bbox, _)| bbox.x < from);
        self.0[first..]
            .iter()
            .take_while(move |(bbox, _)| bbox.x <= to)
            .filter(move |(bbox, _)| near(*bbox, held))
            .map(|(_, item)| *item)
    }
}

/// Takes back every answer that shares an item with another.
fn drop_shared<T>(answers: &mut [Option<T>], ids: impl Fn(&T) -> Vec<ContentItemId>) {
    let mut claims: HashMap<ContentItemId, usize> = HashMap::new();
    for id in answers.iter().flatten().flat_map(&ids) {
        *claims.entry(id).or_default() += 1;
    }
    for answer in answers {
        let shared = |found: &T| ids(found).iter().any(|id| claims[id] > 1);
        if answer.as_ref().is_some_and(shared) {
            *answer = None;
        }
    }
}

fn follow_run(run: &TextRun, page: &Index<'_>) -> Option<Vec<TextRun>> {
    // Of any size when it is the only one: the pending read estimates a
    // retyped run's width.
    let same = |candidate: &&TextRun| candidate.text == run.text;
    let found = the_one(page.runs.near(run.bbox).filter(same), run.bbox, |run| {
        run.bbox
    });
    match found {
        Some(found) => Some(vec![found.clone()]),
        None => split::split_line(&page.page.text_runs, run),
    }
}

fn follow_image(image: &ImageItem, page: &Index<'_>) -> Option<ImageItem> {
    // An image still pending goes by the name its edit has for it, and an
    // inline one that was replaced had none: the write names both. Whatever
    // else is there under that name proves nothing, so the box alone says.
    let renamed =
        pdf_edit::pending_log_index(image.id).is_some() || image.source == ImageSource::Inline;
    let same = |candidate: &&ImageItem| {
        (renamed || candidate.source == image.source) && about_the_size(candidate.bbox, image.bbox)
    };
    the_one(
        page.images.near(image.bbox).filter(same),
        image.bbox,
        |image| image.bbox,
    )
    .cloned()
}

fn follow_path(path: &PathItem, page: &Index<'_>) -> Option<PathItem> {
    let same = |candidate: &&PathItem| {
        candidate.paint == path.paint && about_the_size(candidate.bbox, path.bbox)
    };
    the_one(page.paths.near(path.bbox).filter(same), path.bbox, |path| {
        path.bbox
    })
    .cloned()
}

/// The one of `candidates`, which start where `held` does — by its size,
/// where there are several. `None` when that leaves none, or more than one.
fn the_one<'a, T>(
    candidates: impl Iterator<Item = &'a T>,
    held: Rect,
    bbox: impl Fn(&T) -> Rect,
) -> Option<&'a T> {
    let close: Vec<&T> = candidates.collect();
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

#[cfg(test)]
#[path = "follow_tests.rs"]
mod tests;

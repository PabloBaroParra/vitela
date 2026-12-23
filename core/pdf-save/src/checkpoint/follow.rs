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
//!
//! Items alike in all of that are told by their order, where the caller has
//! it: a paste is painted after what was there, before the write and after
//! ([`Ranks`]).

use std::collections::{HashMap, HashSet};

use pdf_document::{ContentItemId, ImageItem, ImageSource, PageContent, PathItem, Rect, TextRun};
use pdf_edit::Selection;

use super::{near, split, PaintOrder, REBIND_TOLERANCE};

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

/// The place of an item among those alike in one spot, in paint order.
///
/// Counted from the last painted: what the queue adds to a page comes after
/// all the file has there, which not every reading of it includes.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rank {
    after: usize,
    of: usize,
    /// Whether the page was read whole, and there were no others.
    whole: bool,
}

/// Which each member of a selection is of the items alike in its spot,
/// before a write. By default none is known: two alike are then not told
/// apart.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ranks {
    runs: Vec<Option<Rank>>,
    images: Vec<Option<Rank>>,
    paths: Vec<Option<Rank>>,
}

impl Ranks {
    /// The ranks of `held` on `old`, the pending read before a write, for
    /// those `order` tells from their twins. `whole` unless `old` is only what the
    /// queue adds to the page (`PendingReader::read_added`).
    pub fn of(held: &Selection, old: &PageContent, whole: bool, order: &PaintOrder) -> Self {
        let old = Index::new(old);
        let runs = held
            .runs
            .iter()
            .map(|run| rank_run(run, &old, whole, order));
        let images = (held.images.iter()).map(|image| rank_image(image, &old, whole, order));
        let paths = held
            .paths
            .iter()
            .map(|path| rank_path(path, &old, whole, order));
        Self {
            runs: runs.collect(),
            images: images.collect(),
            paths: paths.collect(),
        }
    }
}

/// The items `page`, a page just written and read back, holds for every
/// member of `held`, which names them as the pending read showed them
/// before the write. `None` unless each is found with certainty and no two
/// are the same item. The page ids of the two sides are not compared, so a
/// file reopened under new ones can be asked too.
pub fn follow_selection(held: &Selection, page: &PageContent) -> Option<Followed> {
    follow_items(held, &Ranks::default(), page).all()
}

/// [`follow_selection`] for items that do not stand or fall together, in
/// one pass over the page however many there are. Two that would be the same
/// item are neither. `ranks` are those `held` had, and tell twins apart.
pub fn follow_items(held: &Selection, ranks: &Ranks, page: &PageContent) -> FollowedItems {
    let page = Index::new(page);
    let rank = |ranks: &[Option<Rank>], at: usize| ranks.get(at).copied().flatten();
    let mut found = FollowedItems {
        runs: (held.runs.iter().enumerate())
            .map(|(at, run)| follow_run(run, &page, || rank(&ranks.runs, at)))
            .collect(),
        images: (held.images.iter().enumerate())
            .map(|(at, image)| follow_image(image, &page, || rank(&ranks.images, at)))
            .collect(),
        paths: (held.paths.iter().enumerate())
            .map(|(at, path)| follow_path(path, &page, || rank(&ranks.paths, at)))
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
    trace_items(held, old, new, &PaintOrder::default()).all()
}

/// [`trace_selection`] for items that do not stand or fall together, in one
/// pass over the page however many there are. Twins are told by `order`,
/// what the write kept of the order of `old`.
pub fn trace_items(
    held: &Selection,
    old: &PageContent,
    new: &PageContent,
    order: &PaintOrder,
) -> FollowedItems {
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
        .filter_map(|old| {
            let rank = || rank_run(old, &before, true, order);
            Some((old, follow_run(old, &new, rank)?))
        })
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
    let trace_image = |image: &ImageItem| {
        only(before.images.near(image.bbox).filter(|(_, old)| {
            let rank = || rank_image(old, &before, true, order);
            follow_image(old, &new, rank).is_some_and(|written| written.id == image.id)
        }))
        .map(|(_, old)| old.clone())
    };
    let trace_path = |path: &PathItem| {
        only(before.paths.near(path.bbox).filter(|(_, old)| {
            let rank = || rank_path(old, &before, true, order);
            follow_path(old, &new, rank).is_some_and(|written| written.id == path.id)
        }))
        .map(|(_, old)| old.clone())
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

/// Items of one kind with their boxes and places in paint order, from left to
/// right.
struct ByOrigin<'a, T>(Vec<(Rect, usize, &'a T)>);

impl<'a, T> ByOrigin<'a, T> {
    fn new(items: &'a [T], bbox: impl Fn(&T) -> Rect) -> Self {
        let items = items.iter().enumerate();
        let mut items: Vec<_> = items.map(|(at, item)| (bbox(item), at, item)).collect();
        items.sort_by(|(a, ..), (b, ..)| a.x.total_cmp(&b.x));
        Self(items)
    }

    /// The items that start where `held` does, each with its place in paint
    /// order.
    fn near(&self, held: Rect) -> impl Iterator<Item = (usize, &'a T)> + '_ {
        // A tolerance to spare: `near` is what decides.
        let from = held.x - 2.0 * REBIND_TOLERANCE;
        let to = held.x + 2.0 * REBIND_TOLERANCE;
        let first = self.0.partition_point(|(bbox, ..)| bbox.x < from);
        self.0[first..]
            .iter()
            .take_while(move |(bbox, ..)| bbox.x <= to)
            .filter(move |(bbox, ..)| near(*bbox, held))
            .map(|(_, at, item)| (*at, *item))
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

fn follow_run(
    run: &TextRun,
    page: &Index<'_>,
    rank: impl FnOnce() -> Option<Rank>,
) -> Option<Vec<TextRun>> {
    // Of any size when it is the only one: the pending read estimates a
    // retyped run's width.
    let same = |(_, candidate): &(usize, &TextRun)| candidate.text == run.text;
    let close = page.runs.near(run.bbox).filter(same);
    match the_one(close, run.bbox, |run| run.bbox, rank) {
        Some(found) => Some(vec![found.clone()]),
        None => split::split_line(&page.page.text_runs, run),
    }
}

fn follow_image(
    image: &ImageItem,
    page: &Index<'_>,
    rank: impl FnOnce() -> Option<Rank>,
) -> Option<ImageItem> {
    let same = |(_, candidate): &(usize, &ImageItem)| {
        (renamed(image) || candidate.source == image.source)
            && about_the_size(candidate.bbox, image.bbox)
    };
    let close = page.images.near(image.bbox).filter(same);
    the_one(close, image.bbox, |image| image.bbox, rank).cloned()
}

fn follow_path(
    path: &PathItem,
    page: &Index<'_>,
    rank: impl FnOnce() -> Option<Rank>,
) -> Option<PathItem> {
    let same = |(_, candidate): &(usize, &PathItem)| {
        candidate.paint == path.paint && about_the_size(candidate.bbox, path.bbox)
    };
    let close = page.paths.near(path.bbox).filter(same);
    the_one(close, path.bbox, |path| path.bbox, rank).cloned()
}

/// Whether the write gives `image` another name.
///
/// An image still pending goes by the name its edit has for it, and an
/// inline one that was replaced had none: the write names both. Whatever
/// else is there under that name proves nothing, so the box alone says.
fn renamed(image: &ImageItem) -> bool {
    pdf_edit::pending_log_index(image.id).is_some() || image.source == ImageSource::Inline
}

fn rank_run(run: &TextRun, old: &Index<'_>, whole: bool, order: &PaintOrder) -> Option<Rank> {
    if !order.tells_run(run.bbox) {
        return None;
    }
    let same = |(_, other): &(usize, &TextRun)| other.text == run.text;
    let close = old.runs.near(run.bbox).filter(same);
    rank(close, run.bbox, |run| (run.id, run.bbox), run.id, whole)
}

fn rank_image(image: &ImageItem, old: &Index<'_>, whole: bool, order: &PaintOrder) -> Option<Rank> {
    if !order.tells_images() {
        return None;
    }
    // Counted among what will have its name, as `follow_image` looks for it.
    let same = |(_, other): &(usize, &ImageItem)| {
        renamed(image) || other.source == image.source && !renamed(other)
    };
    let close = old.images.near(image.bbox).filter(same);
    let of = |image: &ImageItem| (image.id, image.bbox);
    rank(close, image.bbox, of, image.id, whole)
}

fn rank_path(path: &PathItem, old: &Index<'_>, whole: bool, order: &PaintOrder) -> Option<Rank> {
    if !order.tells_paths() {
        return None;
    }
    let same = |(_, other): &(usize, &PathItem)| other.paint == path.paint;
    let close = old.paths.near(path.bbox).filter(same);
    rank(
        close,
        path.bbox,
        |path| (path.id, path.bbox),
        path.id,
        whole,
    )
}

/// The rank of the item `id` among `candidates`, which start where it does,
/// of its size.
fn rank<'a, T: 'a>(
    candidates: impl Iterator<Item = (usize, &'a T)>,
    held: Rect,
    of: impl Fn(&T) -> (ContentItemId, Rect),
    id: ContentItemId,
    whole: bool,
) -> Option<Rank> {
    let alike = in_paint_order(candidates.filter(|(_, item)| alike_in_size(of(item).1, held)));
    let nth = alike.iter().position(|item| of(item).0 == id)?;
    Some(Rank {
        after: alike.len() - 1 - nth,
        of: alike.len(),
        whole,
    })
}

/// The one of `candidates`, which start where `held` does — by its size,
/// where there are several, and by its `rank` among those of its size.
/// `None` when that leaves none, or more than one.
fn the_one<'a, T>(
    candidates: impl Iterator<Item = (usize, &'a T)>,
    held: Rect,
    bbox: impl Fn(&T) -> Rect,
    rank: impl FnOnce() -> Option<Rank>,
) -> Option<&'a T> {
    let close: Vec<(usize, &T)> = candidates.collect();
    if let [(_, one)] = close[..] {
        return Some(one);
    }
    let close = close.into_iter();
    let alike = in_paint_order(close.filter(|(_, item)| alike_in_size(bbox(item), held)));
    if let [one] = alike[..] {
        return Some(one);
    }
    let rank = rank()?;
    let all_there = if rank.whole {
        alike.len() == rank.of
    } else {
        alike.len() >= rank.of
    };
    let from_last = alike.iter().rev();
    all_there.then(|| from_last.copied().nth(rank.after))?
}

fn in_paint_order<'a, T>(items: impl Iterator<Item = (usize, &'a T)>) -> Vec<&'a T> {
    let mut items: Vec<_> = items.collect();
    items.sort_by_key(|(at, _)| *at);
    items.into_iter().map(|(_, item)| item).collect()
}

/// Whether two boxes have one size but for rounding.
fn alike_in_size(a: Rect, b: Rect) -> bool {
    same_size(a, b, SIZE_ROUNDING)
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

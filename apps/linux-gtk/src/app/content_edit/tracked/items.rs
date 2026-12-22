//! A selection's items as keys, and back.

use std::collections::{HashMap, HashSet};

use pdf_document::{ImageItem, PageContent, PageId, PathItem, Rect, TextRun};
use pdf_edit::Selection;

use super::model::{Key, Kind};

/// An item as a page has it: where it is, and which it is there.
pub(crate) struct Placed {
    pub(crate) page: PageId,
    pub(crate) key: Key,
    pub(crate) bbox: Rect,
}

/// Every item of `selection`, by reference: nothing of it is copied.
pub(crate) fn placed(selection: &Selection) -> impl Iterator<Item = Placed> + '_ {
    placed_items(&selection.runs, &selection.images, &selection.paths)
}

fn placed_items<'a>(
    runs: &'a [TextRun],
    images: &'a [ImageItem],
    paths: &'a [PathItem],
) -> impl Iterator<Item = Placed> + 'a {
    let of = |page, key, bbox| Placed { page, key, bbox };
    let runs = runs.iter();
    let runs = runs.map(move |run| of(run.page, (Kind::Run, run.id), run.bbox));
    let images = images.iter();
    let images = images.map(move |image| of(image.page, (Kind::Image, image.id), image.bbox));
    let paths = paths.iter();
    let paths = paths.map(move |path| of(path.page, (Kind::Path, path.id), path.bbox));
    runs.chain(images).chain(paths)
}

/// The page `selection`'s items are on.
pub(crate) fn page_of(selection: &Selection) -> Option<PageId> {
    placed(selection).next().map(|item| item.page)
}

pub(crate) fn keys(selection: &Selection) -> HashSet<Key> {
    placed(selection).map(|item| item.key).collect()
}

/// Whether `content` shows every item of `selection`, each under its id and
/// where the selection has it.
pub(crate) fn shows(content: &PageContent, selection: &Selection) -> bool {
    let shown = placed_items(&content.text_runs, &content.images, &content.paths);
    let shown: HashMap<Key, Rect> = shown.map(|item| (item.key, item.bbox)).collect();
    placed(selection).all(|item| {
        shown.get(&item.key).is_some_and(|bbox| {
            (bbox.x - item.bbox.x).abs() < 1.0 && (bbox.y - item.bbox.y).abs() < 1.0
        })
    })
}

/// What `content` shows of each of `sets`, no two of which share an item,
/// in one pass over the page.
pub(crate) fn shown_of(content: &PageContent, sets: &[HashSet<Key>]) -> Vec<Selection> {
    let mut of: HashMap<Key, usize> = HashMap::new();
    for (index, set) in sets.iter().enumerate() {
        for item in set {
            of.entry(*item).or_insert(index);
        }
    }
    let mut shown = vec![Selection::default(); sets.len()];
    for run in &content.text_runs {
        if let Some(index) = of.get(&(Kind::Run, run.id)) {
            shown[*index].runs.push(run.clone());
        }
    }
    for image in &content.images {
        if let Some(index) = of.get(&(Kind::Image, image.id)) {
            shown[*index].images.push(image.clone());
        }
    }
    for path in &content.paths {
        if let Some(index) = of.get(&(Kind::Path, path.id)) {
            shown[*index].paths.push(path.clone());
        }
    }
    shown
}

pub(crate) fn all_of(content: &PageContent) -> Selection {
    Selection {
        runs: content.text_runs.clone(),
        images: content.images.clone(),
        paths: content.paths.clone(),
    }
}

pub(crate) fn subset(selection: &Selection, items: &HashSet<Key>) -> Selection {
    let mut part = selection.clone();
    part.runs.retain(|run| items.contains(&(Kind::Run, run.id)));
    part.images
        .retain(|image| items.contains(&(Kind::Image, image.id)));
    part.paths
        .retain(|path| items.contains(&(Kind::Path, path.id)));
    part
}

/// Adds what `more` has that `selection` does not.
pub(crate) fn add_missing(selection: &mut Selection, more: Selection) {
    let held = keys(selection);
    selection.runs.extend(
        more.runs
            .into_iter()
            .filter(|run| !held.contains(&(Kind::Run, run.id))),
    );
    selection.images.extend(
        more.images
            .into_iter()
            .filter(|image| !held.contains(&(Kind::Image, image.id))),
    );
    selection.paths.extend(
        more.paths
            .into_iter()
            .filter(|path| !held.contains(&(Kind::Path, path.id))),
    );
}

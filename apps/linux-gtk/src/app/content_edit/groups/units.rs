//! What Align and Distribute count as one thing: a text block, an image, a
//! shape — or a whole group, whatever it holds. Match size resizes only what
//! is [`loose`].

use std::collections::HashSet;

use pdf_document::Rect;
use pdf_edit::Selection;

use crate::app::content_edit::multi;
use crate::app::content_edit::tracked::{keys, subset, Key, Kind};

pub(crate) struct Unit {
    items: HashSet<Key>,
    pub(crate) bbox: Rect,
}

impl Unit {
    pub(crate) fn items(&self) -> impl Iterator<Item = Key> + '_ {
        self.items.iter().copied()
    }
}

/// The items of `selection` in none of `groups`.
pub(crate) fn loose(selection: &Selection, groups: &[Selection]) -> Selection {
    let mut items = keys(selection);
    for grouped in groups.iter().flat_map(keys) {
        items.remove(&grouped);
    }
    subset(selection, &items)
}

/// `selection` as units: its loose text blocks, images and shapes, then
/// each of `groups`.
pub(crate) fn units(selection: &Selection, groups: &[Selection]) -> Vec<Unit> {
    let one = |item, bbox| Unit {
        items: HashSet::from([item]),
        bbox,
    };
    let loose = loose(selection, groups);
    let blocks = pdf_edit::group_text_runs(&loose.runs)
        .into_iter()
        .map(|block| Unit {
            items: block.runs.iter().map(|id| (Kind::Run, *id)).collect(),
            bbox: block.bbox,
        });
    let images = loose.images.iter();
    let images = images.map(|image| one((Kind::Image, image.id), image.bbox));
    let paths = loose.paths.iter();
    let paths = paths.map(|path| one((Kind::Path, path.id), path.bbox));
    let groups = groups.iter().filter_map(|group| {
        Some(Unit {
            items: keys(group),
            bbox: multi::union(group)?,
        })
    });
    blocks.chain(images).chain(paths).chain(groups).collect()
}

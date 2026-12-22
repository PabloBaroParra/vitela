//! Reading the groups off a page: which of a selection's items are grouped,
//! and what else their groups hold.

use std::collections::HashSet;

use pdf_document::{EditLog, PageContent, PageId};
use pdf_edit::Selection;

use super::model::{Groups, Key, Kind};
use crate::app::content_edit::multi;

/// The groups as the live queue leaves them, to ask about a page's items.
#[derive(Clone, Copy)]
pub(crate) struct View<'a> {
    pub(super) groups: &'a Groups,
    pub(super) log: &'a EditLog,
}

impl View<'_> {
    /// The groups in `selection`, each as the part of it that is grouped.
    /// One left with a single item is no group while it is.
    pub(crate) fn partition(&self, selection: &Selection) -> Vec<Selection> {
        let Some(page) = page_of(selection).filter(|_| !self.groups.is_empty()) else {
            return Vec::new();
        };
        self.groups
            .on_page(page, self.log)
            .iter()
            .map(|items| subset(selection, items))
            .filter(is_group)
            .collect()
    }

    /// `selection` with the rest of every group it touches, from `content`,
    /// the page it is on.
    pub(crate) fn whole(&self, content: &PageContent, mut selection: Selection) -> Selection {
        let Some(page) = page_of(&selection).filter(|_| !self.groups.is_empty()) else {
            return selection;
        };
        let touched = keys(&selection);
        let shown = all_of(content);
        for items in self.groups.on_page(page, self.log) {
            if items.is_disjoint(&touched) {
                continue;
            }
            let group = subset(&shown, &items);
            if is_group(&group) {
                add_missing(&mut selection, group);
            }
        }
        selection
    }
}

fn is_group(items: &Selection) -> bool {
    multi::item_count(items) >= 2
}

/// The page `selection`'s items are on.
pub(super) fn page_of(selection: &Selection) -> Option<PageId> {
    let runs = selection.runs.iter().map(|run| run.page);
    let images = selection.images.iter().map(|image| image.page);
    let paths = selection.paths.iter().map(|path| path.page);
    runs.chain(images).chain(paths).next()
}

pub(super) fn keys(selection: &Selection) -> HashSet<Key> {
    let runs = selection.runs.iter().map(|run| (Kind::Run, run.id));
    let images = selection.images.iter().map(|image| (Kind::Image, image.id));
    let paths = selection.paths.iter().map(|path| (Kind::Path, path.id));
    runs.chain(images).chain(paths).collect()
}

pub(super) fn all_of(content: &PageContent) -> Selection {
    Selection {
        runs: content.text_runs.clone(),
        images: content.images.clone(),
        paths: content.paths.clone(),
    }
}

pub(super) fn subset(selection: &Selection, items: &HashSet<Key>) -> Selection {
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

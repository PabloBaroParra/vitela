//! Reading the groups off a page: which of a selection's items are grouped,
//! and what else their groups hold.

use pdf_document::{EditLog, PageContent};
use pdf_edit::Selection;

use crate::app::content_edit::multi;
use crate::app::content_edit::tracked::{add_missing, all_of, keys, page_of, subset, Tracked};

/// The groups as the live queue leaves them, to ask about a page's items.
#[derive(Clone, Copy)]
pub(crate) struct View<'a> {
    pub(super) tracked: &'a Tracked,
    pub(super) log: &'a EditLog,
}

impl View<'_> {
    /// The groups in `selection`, each as the part of it that is grouped.
    /// One left with a single item is no group while it is.
    pub(crate) fn partition(&self, selection: &Selection) -> Vec<Selection> {
        let Some(page) = page_of(selection).filter(|_| self.tracked.has_groups()) else {
            return Vec::new();
        };
        self.tracked
            .groups_on(page, self.log)
            .iter()
            .map(|items| subset(selection, items))
            .filter(is_group)
            .collect()
    }

    /// `selection` with the rest of every group it touches, from `content`,
    /// the page it is on.
    pub(crate) fn whole(&self, content: &PageContent, mut selection: Selection) -> Selection {
        let Some(page) = page_of(&selection).filter(|_| self.tracked.has_groups()) else {
            return selection;
        };
        let touched = keys(&selection);
        let shown = all_of(content);
        for items in self.tracked.groups_on(page, self.log) {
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

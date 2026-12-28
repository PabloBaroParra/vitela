//! Groups of page items (#940): `pdf_save::tracked` over this session.
//!
//! A group is session state. Making or breaking one changes no byte, is no
//! undo step and leaves nothing to save. It lasts as long as the handle,
//! through every edit, undo, redo and checkpoint, and
//! [`carry_tracked_items`] takes it to the handle of a file reopened after a
//! save.

use std::collections::HashSet;

use pdf_document::PageId;
use pdf_edit::Selection;
use pdf_save::tracked::{self, Key, View};

use crate::content_selection::{core_selection, FfiContentSelection};
use crate::document::{DocumentHandle, DocumentState};
use crate::error::FfiError;

/// The items of one group, by the ids the page has for them now.
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct FfiContentGroup {
    pub runs: Vec<u64>,
    pub images: Vec<u64>,
    pub paths: Vec<u64>,
}

/// Makes one group of `selection`, taking in every group it touches: groups
/// do not nest. Refused for fewer than two items, a text block being one,
/// and for items the page does not show where the selection has them.
#[uniffi::export]
pub fn group_content_selection(
    handle: &DocumentHandle,
    selection: FfiContentSelection,
) -> Result<(), FfiError> {
    let mut state = handle.lock();
    let selection = shown_selection(&state, selection)?;
    if tracked::item_count(&selection) < 2 {
        return Err(unsupported("Grouping needs two or more items on one page."));
    }
    let (page, items) = page_items(&selection)?;
    state.tracked_now().group(page, &items);
    Ok(())
}

/// Releases every group `selection` has an item of. With none of its items
/// grouped, nothing changes.
#[uniffi::export]
pub fn ungroup_content_selection(
    handle: &DocumentHandle,
    selection: FfiContentSelection,
) -> Result<(), FfiError> {
    let mut state = handle.lock();
    let selection = shown_selection(&state, selection)?;
    let (page, items) = page_items(&selection)?;
    state.tracked_now().ungroup(page, &items);
    Ok(())
}

/// The groups on `page`, pending edits included, in no particular order. One
/// with a single item left on the page is not among them while it is.
///
/// Asked with every read of a page's content, whose ids these are. It reads
/// the page only while the document has a group.
#[uniffi::export]
pub fn read_page_groups(
    handle: &DocumentHandle,
    page: u32,
) -> Result<Vec<FfiContentGroup>, FfiError> {
    let mut state = handle.lock();
    state.ensure_text_extraction_allowed()?;
    let id = state.page_id(page)?;
    if !state.tracked_now().has_groups() {
        return Ok(Vec::new());
    }
    let shown = tracked::all_of(&page_content(&state, id)?);
    let groups = View::new(state.tracked(), &state.document().pending_edits).partition(&shown);
    Ok(groups.into_iter().map(Into::into).collect())
}

/// Puts the groups of `from` on `to`, opened from the file a save of `from`
/// wrote. One with an item that cannot be told there is dissolved. What only
/// an undo in `from` could bring back is let go of.
#[uniffi::export]
pub fn carry_tracked_items(from: &DocumentHandle, to: &DocumentHandle) {
    // Locked in turn, never together.
    let saved = {
        let mut state = from.lock();
        if state.tracked_now().is_empty() {
            return;
        }
        let mut tracked = std::mem::take(state.tracked_now());
        let saved = state.with_imported_sources(|sources| {
            tracked::take_saved(state.document(), state.base(), sources, &mut tracked)
        });
        *state.tracked_now() = tracked;
        saved
    };
    let mut state = to.lock();
    let mut tracked = std::mem::take(state.tracked_now());
    state.with_imported_sources(|sources| {
        tracked::restore_saved(saved, state.document(), state.base(), sources, &mut tracked);
    });
    *state.tracked_now() = tracked;
}

/// `selection` as the core names it, refused unless its page shows it just
/// so: an id from an earlier read may be another item's by now.
fn shown_selection(
    state: &DocumentState,
    selection: FfiContentSelection,
) -> Result<Selection, FfiError> {
    pdf_save::ensure_content_editing(state.document().security.as_ref())?;
    let selection = core_selection(state, selection)?;
    let (page, _) = page_items(&selection)?;
    if !tracked::shows(&page_content(state, page)?, &selection) {
        return Err(unsupported(
            "The page has changed since the selection was made.",
        ));
    }
    Ok(selection)
}

fn page_content(
    state: &DocumentState,
    page: PageId,
) -> Result<pdf_document::PageContent, FfiError> {
    let content = state.with_imported_sources(|sources| {
        pdf_save::read_pending_page_content_of(state.document(), page, state.base(), sources)
    })?;
    Ok(content)
}

fn page_items(selection: &Selection) -> Result<(PageId, HashSet<Key>), FfiError> {
    let page = tracked::page_of(selection).ok_or_else(|| unsupported("The selection is empty."))?;
    Ok((page, tracked::keys(selection)))
}

fn unsupported(detail: &str) -> FfiError {
    FfiError::UnsupportedOperation {
        detail: detail.to_string(),
    }
}

impl From<Selection> for FfiContentGroup {
    fn from(items: Selection) -> Self {
        Self {
            runs: items.runs.iter().map(|run| run.id.0).collect(),
            images: items.images.iter().map(|image| image.id.0).collect(),
            paths: items.paths.iter().map(|path| path.id.0).collect(),
        }
    }
}

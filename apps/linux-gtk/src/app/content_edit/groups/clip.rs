//! Groups on the content clipboard: a copy of a group is a group of its own.
//!
//! The clip is a page the core built, and says nothing of groups. Which of
//! its items belong together is worked out once, when it is copied, as
//! positions in the clip: a paste numbers its items by those positions, so
//! every paste of the clip, in any document, gets groups of its own.

use pdf_document::{Command, ContentClip, PageId};
use pdf_edit::Selection;

use crate::app::content_edit::tracked::{all_of, found_keys, note_edits, page_of, Kind};
use crate::app::state::DocumentSession;

/// Which items of a clip are grouped: each group as positions in the order
/// a paste numbers them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ClipGroups(Vec<Vec<(Kind, usize)>>);

/// What Ctrl+C holds: the clip and the groups in it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HeldClip {
    pub(crate) clip: ContentClip,
    pub(crate) groups: ClipGroups,
}

/// A clip of items that are not grouped.
#[cfg(test)]
impl From<ContentClip> for HeldClip {
    fn from(clip: ContentClip) -> Self {
        Self {
            clip,
            groups: ClipGroups::default(),
        }
    }
}

/// The groups of `members` in `clip`, a copy just made of them. A group
/// whose copy cannot be told apart there is copied loose.
pub(crate) fn in_clip(
    session: &DocumentSession,
    members: &Selection,
    clip: &ContentClip,
) -> ClipGroups {
    let groups = super::partition(session, members);
    let Some(page) = page_of(members).filter(|_| !groups.is_empty()) else {
        return ClipGroups::default();
    };
    // Pasted where it was copied from, so the boxes are the members' own.
    let Ok(content) = pdf_edit::pasted_content(clip, clip.bbox, page) else {
        return ClipGroups::default();
    };
    let items = all_of(&content);
    let runs = items.runs.iter().map(|run| (Kind::Run, run.id));
    let images = items.images.iter().map(|image| (Kind::Image, image.id));
    let paths = items.paths.iter().map(|path| (Kind::Path, path.id));
    let order: Vec<_> = runs.chain(images).chain(paths).collect();
    ClipGroups(
        groups
            .iter()
            .filter_map(|group| pdf_save::checkpoint::follow_selection(group, &content))
            .map(|found| {
                let found = found_keys(found);
                let positions = order.iter().enumerate();
                positions
                    .filter(|(_, key)| found.contains(key))
                    .map(|(part, (kind, _))| (*kind, part))
                    .collect()
            })
            .collect(),
    )
}

/// Groups what the paste just recorded added, as `groups` has it: on every
/// page, when it was a repeat on many.
pub(crate) fn group_pasted(session: &mut DocumentSession, groups: &ClipGroups) {
    note_edits(session);
    let entries = session
        .document_model
        .as_ref()
        .map_or(&[][..], |document| document.pending_edits.entries());
    let Some((recorded, before)) = entries.split_last() else {
        return;
    };
    let pages: Vec<PageId> = match recorded {
        Command::PasteContent { page, .. } => vec![*page],
        Command::RepeatContent { places, .. } => places.iter().map(|(page, _)| *page).collect(),
        _ => return,
    };
    let index = before.len();
    for group in &groups.0 {
        let items = group
            .iter()
            .map(|&(kind, part)| (kind, pdf_edit::pending_item_id(index, part)))
            .collect();
        for page in &pages {
            session.content_tracked.group(*page, &items);
        }
    }
}

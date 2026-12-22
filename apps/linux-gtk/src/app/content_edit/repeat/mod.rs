//! "Repeat on other pages…" (#951): the selected text, images and shapes
//! copied to the same spot of other pages, as one undo step.
//!
//! The selection is copied into a clip as Ctrl+D copies it, before the
//! dialog opens, so content that cannot be copied is refused before the
//! reader picks any page. `pdf_save::record_repeat` decides where each copy
//! goes and which page cannot take one; one that cannot stops them all, and
//! the dialog stays open saying which.
//!
//! The copies are content like any other: each is edited on its own, none is
//! locked, and a group is a group again on every page. The selection stays on
//! the original.
//!
//! `options` has the rules, `dialog` the widgets, and this file the gates and
//! the recording.

mod dialog;
mod options;
#[cfg(test)]
mod tests;

use pdf_document::{ContentClip, PageId};

use options::Pages;

use super::{clipboard, command, content_page, groups};
use crate::app::i18n::{tr, tr_args};
use crate::app::selection;
use crate::app::state::{DocumentSession, Viewer};
use crate::app::tabs::bind_active;
use crate::app::update_content_edit_controls;
use crate::app::write::refresh_preview;

/// Why the menu greys the entry when copying and editing are both allowed.
pub(super) fn refusal(viewer: &Viewer) -> Option<String> {
    let state = viewer.state.borrow();
    let document = state.session.as_ref()?.document_model.as_ref()?;
    (document.pages.len() < 2).then(|| tr("edit-menu-repeat-needs"))
}

/// What is repeated: the selection as it was when the dialog opened.
#[derive(Clone)]
struct Original {
    page: PageId,
    clip: ContentClip,
    groups: groups::ClipGroups,
    /// The session's `edit_revision` then.
    revision: u64,
}

/// Copies the selection and asks which pages it goes on, or says why not.
pub(crate) fn begin(viewer: &Viewer) {
    let Some(window) = viewer.window() else {
        return;
    };
    let refusal = viewer
        .text_extraction_refusal()
        .or_else(|| viewer.content_edit_refusal())
        .or_else(|| refusal(viewer));
    if let Some(refusal) = refusal {
        viewer.refuse(&refusal);
        return;
    }
    let taken = {
        let mut state = viewer.state.borrow_mut();
        state
            .session
            .as_mut()
            .and_then(|session| take(session).transpose())
    };
    let (original, pages) = match taken {
        None => return,
        Some(Err(message)) => {
            viewer.refuse(&message);
            return;
        }
        Some(Ok(taken)) => taken,
    };
    let tab = bind_active(viewer);
    dialog::prompt_for_pages(
        &window,
        pages,
        {
            let viewer = viewer.clone();
            move || viewer.info(&tr("edit-repeat-cancelled"))
        },
        {
            let viewer = viewer.clone();
            move |positions| {
                if !tab.ensure_active_or_report(&viewer) {
                    return Err(tr("edit-repeat-changed"));
                }
                repeat(&viewer, &original, &positions)
            }
        },
    );
}

/// The selection copied, and the document's pages. `Ok(None)` when nothing
/// is selected.
fn take(session: &mut DocumentSession) -> Result<Option<(Original, Pages)>, String> {
    let Some((page_index, members)) = clipboard::current_selection(session) else {
        return Ok(None);
    };
    let page =
        content_page(session, page_index).ok_or_else(|| tr("edit-clipboard-paste-off-page"))?;
    let clip = command::copy(session, &members)?;
    let groups = groups::in_clip(session, &members, &clip);
    let document = session.document_model.as_ref();
    let pages = document.and_then(|document| {
        Some(Pages {
            total: document.pages.len() as u32,
            source: document.render_index(page)? as u32,
        })
    });
    let original = Original {
        page,
        clip,
        groups,
        revision: session.edit_revision,
    };
    Ok(pages.map(|pages| (original, pages)))
}

/// Records the copies and shows them, or answers why there are none.
fn repeat(viewer: &Viewer, original: &Original, positions: &[u32]) -> Result<(), String> {
    if let Some(refusal) = viewer.content_edit_refusal() {
        return Err(refusal);
    }
    let count = {
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut();
        record(
            session.ok_or_else(|| tr("edit-repeat-changed"))?,
            original,
            positions,
        )?
    };
    refresh_preview(
        viewer,
        tr_args("edit-repeat-did", &[("count", count.into())]),
    );
    update_content_edit_controls(viewer);
    selection::redraw(viewer);
    Ok(())
}

fn record(
    session: &mut DocumentSession,
    original: &Original,
    positions: &[u32],
) -> Result<usize, String> {
    // The dialog is modal, but a clip of what is no longer there, or page
    // numbers that moved, would not be what the reader chose.
    let document = session
        .document_model
        .as_ref()
        .filter(|_| session.edit_revision == original.revision)
        .ok_or_else(|| tr("edit-repeat-changed"))?;
    let pages = positions
        .iter()
        .map(|&position| document.page_id_at(position as usize))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| tr("edit-repeat-changed"))?;
    let count = command::repeat(session, original.page, original.clip.clone(), &pages).map_err(
        |refused| {
            let number_of = |page| {
                let document = session.document_model.as_ref()?;
                Some(document.render_index(page)? + 1)
            };
            refused.map_or_else(|message| message, |why| options::refused(why, number_of))
        },
    )?;
    groups::group_pasted(session, &original.groups);
    // What each page showed before is not what it shows now.
    for index in 0..session.pages.len() {
        if session
            .backend_page_id(index)
            .is_some_and(|page| pages.contains(&page))
        {
            session.pages[index].content = None;
        }
    }
    Ok(count)
}

//! Mirroring the Edit PDF selection (#946): images and shapes turned over
//! left to right or top to bottom, about the middle of the box they cover
//! together.
//!
//! The core does the work (`pdf_edit::transform_content`, replayed at save
//! time like every content edit). It is one queued
//! `Command::TransformContent`, however many items there are, so one undo
//! step. The items keep their ids and the selection stays on them: a single
//! one does not move at all, and pressing the button again puts it back.
//!
//! "Horizontally" is what the reader sees swap sides. On a page turned by a
//! quarter that is the file's other axis (`inspector::align::pdf_axis`).
//!
//! Whether the page can take it is asked before it is offered, with what the
//! Order row asks (`offers`): an item of a form the page draws twice has one
//! stream for both, and is refused.
//!
//! Text is refused, alone or among other items: mirroring the rest of a
//! selection and not its text would take it apart.

use pdf_document::{Command, TransformItem};
use pdf_edit::{MirrorAxis, Selection, TransformRefusal};
use pdf_render::PageRotation;

use crate::app::i18n::tr;
use crate::app::selection;
use crate::app::state::{ContentSelection, DocumentSession, Viewer};
use crate::app::update_content_edit_controls;
use crate::app::write::refresh_preview;

use super::inspector::align::{pdf_axis, Axis};
use super::{clipboard, command, image, locks, path};

/// Said for a selection with text in it.
const TEXT: &str = "mirror-text";
/// Said for a several-item selection spread over pages.
const ONE_PAGE: &str = "mirror-one-page";
/// Said for an item of a form the page draws more than once.
const DRAWN_AGAIN: &str = "mirror-drawn-again";
/// Said when the selection's box is not one there is a middle of.
const COLLAPSES: &str = "mirror-collapses";

/// Which way the reader sees the selection turned over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    /// Left and right change places.
    Horizontal,
    /// Top and bottom change places.
    Vertical,
}

impl Direction {
    pub(crate) const ALL: [Self; 2] = [Self::Horizontal, Self::Vertical];

    /// The menu entry, and the button's tooltip and accessible name.
    pub(crate) fn name_key(self) -> &'static str {
        match self {
            Self::Horizontal => "mirror-horizontal",
            Self::Vertical => "mirror-vertical",
        }
    }

    fn done_key(self) -> &'static str {
        match self {
            Self::Horizontal => "mirror-done-horizontal",
            Self::Vertical => "mirror-done-vertical",
        }
    }

    /// The file's axis it runs along on a page turned by `rotation`.
    fn axis(self, rotation: PageRotation) -> MirrorAxis {
        match pdf_axis(self == Self::Horizontal, rotation).0 {
            Axis::X => MirrorAxis::X,
            Axis::Y => MirrorAxis::Y,
        }
    }
}

/// The selection and its page, unless the retype box owns the page.
fn chosen(session: &DocumentSession) -> Option<(usize, Selection)> {
    if session.content_editor.is_some() {
        return None;
    }
    clipboard::current_selection(session)
}

/// Why `members` cannot be mirrored, whatever their page says. A lock comes
/// first: it holds whatever is in the selection.
pub(super) fn refusal(session: &DocumentSession, members: &Selection) -> Option<String> {
    if let Some(locked) = locks::refusal(session, members) {
        return Some(locked);
    }
    if !members.is_on_one_page() {
        return Some(tr(ONE_PAGE));
    }
    (!members.runs.is_empty()).then(|| tr(TEXT))
}

/// Why the page cannot take the mirror, in the reader's words. `None` when it
/// can, and when the core cannot tell without recording.
pub(super) fn reason(offer: Option<Result<(), TransformRefusal>>) -> Option<String> {
    offer?.err().map(|refusal| tr(refusal_key(refusal)))
}

fn refusal_key(refusal: TransformRefusal) -> &'static str {
    match refusal {
        TransformRefusal::Collapses => COLLAPSES,
        TransformRefusal::DrawnAgain => DRAWN_AGAIN,
    }
}

/// Whether mirroring has a selection to act on (`None` when it has not), and
/// what refuses it short of asking the page, which recording it does.
fn offered(viewer: &Viewer) -> Option<Option<String>> {
    let document = viewer.content_edit_refusal();
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let (_, members) = chosen(session)?;
    Some(document.or_else(|| refusal(session, &members)))
}

/// Mirrors the selection as one undo step, or says why not. Does nothing
/// outside content-edit mode, without a selection, or while a retype box is
/// open.
pub(crate) fn mirror(viewer: &Viewer, direction: Direction) {
    if !super::mode_is_active(viewer) {
        return;
    }
    match offered(viewer) {
        None => return,
        Some(Some(reason)) => {
            viewer.refuse(&reason);
            return;
        }
        Some(None) => {}
    }
    let result = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        queue(session, direction)
    };
    match result {
        Ok(()) => refresh_preview(viewer, tr(direction.done_key())),
        Err(reason) => viewer.refuse(&reason),
    }
    update_content_edit_controls(viewer);
    selection::redraw(viewer);
}

fn queue(session: &mut DocumentSession, direction: Direction) -> Result<(), String> {
    let nothing = || tr("edit-menu-selection-gone");
    let (page_index, members) = chosen(session).ok_or_else(nothing)?;
    let rotation = session
        .pages
        .get(page_index)
        .ok_or_else(nothing)?
        .rotation();
    let command =
        pdf_edit::mirror_selection(&members, direction.axis(rotation)).ok_or_else(|| tr(TEXT))?;
    let several = session.content_selection.is_some();
    command::record_mirror(session, command).map_err(|failure| match failure {
        Ok(refusal) => tr(refusal_key(refusal)),
        Err(message) => message,
    })?;
    if several {
        session.content_selection = mirrored_now(session).map(|members| ContentSelection {
            page_index,
            members,
        });
    } else {
        image::reread_selected(session);
        path::reread_selected(session);
    }
    Ok(())
}

/// The items the mirror just queued names, as the page shows them after it.
///
/// Read off the queue and not off the selection: where recording took a
/// checkpoint, the items have the new base's ids, and the queued command is
/// what knows which became which. `None` if one of them is not there.
fn mirrored_now(session: &DocumentSession) -> Option<Selection> {
    let document = session.document_model.as_ref()?;
    let Command::TransformContent { items, .. } = document.pending_edits.entries().last()? else {
        return None;
    };
    let content = image::pending_content(session, items.first()?.page())?;
    let mut members = Selection::default();
    for item in items {
        match item {
            TransformItem::Image(item) => members.images.push(content.image(item.id)?.clone()),
            TransformItem::Path(item) => members.paths.push(content.path(item.id)?.clone()),
        }
    }
    Some(members)
}

/// Every message this module may say.
#[cfg(test)]
pub(crate) const MESSAGE_KEYS: [&str; 8] = [
    TEXT,
    ONE_PAGE,
    DRAWN_AGAIN,
    COLLAPSES,
    "mirror-horizontal",
    "mirror-vertical",
    "mirror-done-horizontal",
    "mirror-done-vertical",
];

#[cfg(test)]
#[path = "mirror_tests.rs"]
mod tests;

//! Mirroring (#946) and turning (#948) the Edit PDF selection: images and
//! shapes turned over left to right or top to bottom, or round by any angle,
//! about the middle of the box they cover together.
//!
//! The core does the work (`pdf_edit::transform_content`, replayed at save
//! time like every content edit). It is one queued
//! `Command::TransformContent`, however many items there are, so one undo
//! step. The items keep their ids and the selection stays on them, where
//! they are after it.
//!
//! Both are the reader's. "Horizontally" is what the reader sees swap sides:
//! on a page turned by a quarter that is the file's other axis
//! (`inspector::align::pdf_axis`). Clockwise is clockwise on screen, which
//! no turn of the page changes; the page's turn only counts in what an image
//! is said to be at ([`image_turn`]).
//!
//! Whether the page can take it is asked before it is offered, with what the
//! Order row asks (`offers`): an item of a form the page draws twice has one
//! stream for both, and is refused.
//!
//! Text is refused, alone or among other items: turning the rest of a
//! selection and not its text would take it apart.

use pdf_document::{Command, ContentItemId, ImageItem, TransformItem};
use pdf_edit::{ImageTurn, MirrorAxis, Selection, TransformRefusal};
use pdf_render::PageRotation;

use crate::app::i18n::tr;
use crate::app::selection;
use crate::app::state::{ContentSelection, DocumentSession, Viewer};
use crate::app::update_content_edit_controls;
use crate::app::write::refresh_preview;

use super::inspector::align::{pdf_axis, Axis};
use super::{clipboard, command, image, locks, offers, path};

/// What is done to the selection. Each has its own words for a refusal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Change {
    Mirror(Direction),
    /// By so many degrees, clockwise as the reader sees it.
    Rotate(f64),
}

impl Change {
    fn kind(self) -> Kind {
        match self {
            Self::Mirror(_) => Kind::Mirror,
            Self::Rotate(_) => Kind::Rotate,
        }
    }

    fn done_key(self) -> &'static str {
        match self {
            Self::Mirror(Direction::Horizontal) => "mirror-done-horizontal",
            Self::Mirror(Direction::Vertical) => "mirror-done-vertical",
            Self::Rotate(_) => "rotate-done",
        }
    }

    fn command(self, members: &Selection, rotation: PageRotation) -> Option<Command> {
        match self {
            Self::Mirror(direction) => {
                pdf_edit::mirror_selection(members, direction.axis(rotation))
            }
            Self::Rotate(degrees) => pdf_edit::rotate_selection(members, degrees),
        }
    }
}

/// [`Change`] without its amount: what a refusal is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Mirror,
    Rotate,
}

/// Why a selection cannot be mirrored or turned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reason {
    /// There is text in it.
    Text,
    /// It is spread over pages.
    OnePage,
    /// An item is of a form the page draws more than once.
    DrawnAgain,
    /// Its box is not one there is a middle of.
    Collapses,
    /// Where it would be after a turn by anything but quarters cannot be
    /// told.
    Unmeasured,
}

impl Kind {
    fn reason_key(self, reason: Reason) -> &'static str {
        match (self, reason) {
            (Self::Mirror, Reason::Text) => "mirror-text",
            (Self::Mirror, Reason::OnePage) => "mirror-one-page",
            (Self::Mirror, Reason::DrawnAgain) => "mirror-drawn-again",
            (Self::Mirror, Reason::Collapses | Reason::Unmeasured) => "mirror-collapses",
            (Self::Rotate, Reason::Text) => "rotate-text",
            (Self::Rotate, Reason::OnePage) => "rotate-one-page",
            (Self::Rotate, Reason::DrawnAgain) => "rotate-drawn-again",
            (Self::Rotate, Reason::Collapses) => "rotate-collapses",
            (Self::Rotate, Reason::Unmeasured) => "rotate-unmeasured",
        }
    }
}

impl From<TransformRefusal> for Reason {
    fn from(refusal: TransformRefusal) -> Self {
        match refusal {
            TransformRefusal::Collapses => Self::Collapses,
            TransformRefusal::DrawnAgain => Self::DrawnAgain,
            TransformRefusal::Unmeasured => Self::Unmeasured,
        }
    }
}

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

    /// The file's axis it runs along on a page turned by `rotation`.
    fn axis(self, rotation: PageRotation) -> MirrorAxis {
        match pdf_axis(self == Self::Horizontal, rotation).0 {
            Axis::X => MirrorAxis::X,
            Axis::Y => MirrorAxis::Y,
        }
    }
}

/// A quarter turn, as the menu offers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Quarter {
    Left,
    Right,
}

impl Quarter {
    pub(crate) const ALL: [Self; 2] = [Self::Left, Self::Right];

    pub(crate) fn name_key(self) -> &'static str {
        match self {
            Self::Left => "rotate-left",
            Self::Right => "rotate-right",
        }
    }

    pub(crate) fn change(self) -> Change {
        Change::Rotate(match self {
            Self::Left => -90.0,
            Self::Right => 90.0,
        })
    }
}

/// The selection and its page, unless the retype box owns the page.
fn chosen(session: &DocumentSession) -> Option<(usize, Selection)> {
    if session.content_editor.is_some() {
        return None;
    }
    clipboard::current_selection(session)
}

/// Why `members` cannot be mirrored or turned, whatever their page says. A
/// lock comes first: it holds whatever is in the selection.
pub(super) fn refusal(
    session: &DocumentSession,
    members: &Selection,
    kind: Kind,
) -> Option<String> {
    if let Some(locked) = locks::refusal(session, members) {
        return Some(locked);
    }
    kind_refusal(members, kind)
}

/// [`refusal`] for what `members` are, locked or not.
pub(super) fn kind_refusal(members: &Selection, kind: Kind) -> Option<String> {
    let reason = if !members.is_on_one_page() {
        Reason::OnePage
    } else if !members.runs.is_empty() {
        Reason::Text
    } else {
        return None;
    };
    Some(tr(kind.reason_key(reason)))
}

/// Why the page cannot take it, in the reader's words. `None` when it can,
/// and when the core cannot tell without recording.
pub(super) fn reason(offer: Option<Result<(), TransformRefusal>>, kind: Kind) -> Option<String> {
    offer?
        .err()
        .map(|refusal| tr(kind.reason_key(refusal.into())))
}

/// How `image` lies on its page, or `None` where that cannot be read.
pub(super) fn image_turn(session: &DocumentSession, image: &ImageItem) -> Option<ImageTurn> {
    offers::with_page_sources(session, |document, base, sources| {
        pdf_save::image_turns_of(document, image.page, base, sources).ok()
    })??
    .remove(&image.id)
}

/// The images of `members` at an odd angle to their page, which other
/// proportions would skew.
pub(super) fn oblique_images(session: &DocumentSession, members: &Selection) -> Vec<ContentItemId> {
    let Some(page) = members.images.first().map(|image| image.page) else {
        return Vec::new();
    };
    let turns = offers::with_page_sources(session, |document, base, sources| {
        pdf_save::image_turns_of(document, page, base, sources).unwrap_or_default()
    })
    .unwrap_or_default();
    let ids = members.images.iter().map(|image| image.id);
    ids.filter(|id| turns.get(id).is_some_and(|turn| turn.is_oblique()))
        .collect()
}

/// Whether there is a selection to act on (`None` when there is not), and
/// what refuses it short of asking the page, which recording it does.
fn offered(viewer: &Viewer, kind: Kind) -> Option<Option<String>> {
    let document = viewer.content_edit_refusal();
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let (_, members) = chosen(session)?;
    Some(document.or_else(|| refusal(session, &members, kind)))
}

/// Mirrors or turns the selection as one undo step, or says why not. Does nothing
/// outside content-edit mode, without a selection, or while a retype box is
/// open.
pub(crate) fn transform(viewer: &Viewer, change: Change) {
    if !super::mode_is_active(viewer) {
        return;
    }
    match offered(viewer, change.kind()) {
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
        queue(session, change)
    };
    match result {
        Ok(()) => refresh_preview(viewer, tr(change.done_key())),
        Err(reason) => viewer.refuse(&reason),
    }
    update_content_edit_controls(viewer);
    selection::redraw(viewer);
}

fn queue(session: &mut DocumentSession, change: Change) -> Result<(), String> {
    let nothing = || tr("edit-menu-selection-gone");
    let (page_index, members) = chosen(session).ok_or_else(nothing)?;
    let rotation = session
        .pages
        .get(page_index)
        .ok_or_else(nothing)?
        .rotation();
    let reason = |reason| tr(change.kind().reason_key(reason));
    let command = change
        .command(&members, rotation)
        .ok_or_else(|| reason(Reason::Text))?;
    let several = session.content_selection.is_some();
    command::record_transform(session, command).map_err(|failure| match failure {
        Ok(refusal) => reason(refusal.into()),
        Err(message) => message,
    })?;
    if several {
        session.content_selection = shown_now(session).map(|members| ContentSelection {
            page_index,
            members,
        });
    } else {
        image::reread_selected(session);
        path::reread_selected(session);
    }
    Ok(())
}

/// The items the edit just queued names, as the page shows them after it.
///
/// Read off the queue and not off the selection: where recording took a
/// checkpoint, the items have the new base's ids, and the queued command is
/// what knows which became which. `None` if one of them is not there.
fn shown_now(session: &DocumentSession) -> Option<Selection> {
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
pub(crate) fn message_keys() -> Vec<&'static str> {
    let reasons = [
        Reason::Text,
        Reason::OnePage,
        Reason::DrawnAgain,
        Reason::Collapses,
        Reason::Unmeasured,
    ];
    let kinds = [Kind::Mirror, Kind::Rotate].into_iter();
    let refused = kinds.flat_map(|kind| reasons.map(|reason| kind.reason_key(reason)));
    let names = Direction::ALL
        .map(Direction::name_key)
        .into_iter()
        .chain(Quarter::ALL.map(Quarter::name_key));
    let done = Direction::ALL.map(|direction| Change::Mirror(direction).done_key());
    let mut keys: Vec<_> = refused.chain(names).chain(done).collect();
    keys.push(Change::Rotate(1.0).done_key());
    keys
}

#[cfg(test)]
#[path = "transform_tests/mirror.rs"]
pub(super) mod mirror_tests;
#[cfg(test)]
#[path = "transform_tests/rotate.rs"]
mod rotate_tests;

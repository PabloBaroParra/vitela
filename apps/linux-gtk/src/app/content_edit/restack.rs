//! Restacking the Edit PDF selection (#935): a text block, an image, a shape
//! or several items moved up or down the page's paint order.
//!
//! The core does the work (`pdf_edit::restack_selection`, replayed at save
//! time like every content edit): the selected items' operators are taken
//! out of the page's content and painted again further up or down it, each
//! with its own transform, clips and graphics state, so only the order
//! changes. A multi-selection keeps its members' order among themselves.
//! It is one queued `Command::RestackContent`, so one undo step, and the
//! selection stays as it was so the key can be pressed again.
//!
//! Which directions are offered is asked of the page as the reader sees it
//! (`pdf_save::restack_offer_of`, pending edits written first): a direction
//! that would change nothing, or a member the core cannot repaint — inside
//! a form XObject, inside marked content, under a text clip, or shown with
//! the `"` operator — is greyed with its reason, and refused the same way
//! when its key is pressed.

use pdf_document::{Command, Restack};
use pdf_edit::{RestackRefusal, Selection};

use crate::app::i18n::tr;
use crate::app::selection;
use crate::app::state::{DocumentSession, Viewer};
use crate::app::update_content_edit_controls;
use crate::app::write::refresh_preview;
use crate::app::z_order;

use super::{clipboard, command, locks};

/// Said for a several-item selection spread over pages.
const ONE_PAGE: &str = "restack-one-page";

/// The selection the keys restack, unless the retype box owns the page.
fn held(session: &DocumentSession) -> Option<Selection> {
    if session.content_editor.is_some() {
        return None;
    }
    clipboard::current_selection(session).map(|(_, members)| members)
}

/// Whether the keys have content to restack: something is selected and no
/// retype box is open.
pub(crate) fn can_restack(session: &DocumentSession) -> bool {
    held(session).is_some()
}

/// What each of [`Restack::ALL`] would do to `members` on their page as the
/// reader sees it, or `None` when the core cannot tell without recording.
pub(crate) fn offer(session: &DocumentSession, members: &Selection) -> Option<[Option<String>; 4]> {
    if !members.is_on_one_page() {
        return Some([(); 4].map(|_| Some(tr(ONE_PAGE))));
    }
    if let Some(locked) = locks::refusal(session, members) {
        return Some([(); 4].map(|_| Some(locked.clone())));
    }
    let document = session.document_model.as_ref()?;
    let backing = session.save_backing.as_ref()?;
    let sources: Vec<_> = session
        .imported_sources
        .iter()
        .map(|source| (source.id, &source.document))
        .collect();
    let offer = pdf_save::restack_offer_of(
        document,
        &backing.base,
        pdf_save::ImportedSources::new(&sources),
        members,
    )?;
    let mut reasons = [None, None, None, None];
    for ((reason, result), to) in reasons.iter_mut().zip(offer).zip(Restack::ALL) {
        *reason = result.err().map(|refusal| tr(refusal_key(refusal, to)));
    }
    Some(reasons)
}

/// The reason each direction is greyed for the current selection, with the
/// document's own refusal of content edits first; every direction offered
/// when the core cannot tell. `None` without a selection.
pub(crate) fn refusals(viewer: &Viewer) -> Option<[Option<String>; 4]> {
    let refusal = viewer.content_edit_refusal();
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let members = held(session)?;
    if let Some(refusal) = refusal {
        return Some([(); 4].map(|_| Some(refusal.clone())));
    }
    Some(offer(session, &members).unwrap_or_default())
}

/// The message for `refusal` of `to`.
pub(crate) fn refusal_key(refusal: RestackRefusal, to: Restack) -> &'static str {
    match refusal {
        RestackRefusal::NothingAbove
        | RestackRefusal::NothingBelow
        | RestackRefusal::AlreadyFront
        | RestackRefusal::AlreadyBack => z_order::no_op_key(to),
        RestackRefusal::InForm => "restack-in-form",
        RestackRefusal::MarkedContent => "restack-marked-content",
        RestackRefusal::TextClip => "restack-text-clip",
        RestackRefusal::SpacingOperator => "restack-spacing-operator",
    }
}

/// Every message this module may say.
#[cfg(test)]
pub(crate) fn refusal_keys() -> Vec<&'static str> {
    vec![
        ONE_PAGE,
        "restack-in-form",
        "restack-marked-content",
        "restack-text-clip",
        "restack-spacing-operator",
    ]
}

/// Restacks the selected content to `to` as one undo step, or says why
/// not. Does nothing outside content-edit mode, without a selection, or
/// while a retype box is open.
pub(crate) fn restack(viewer: &Viewer, to: Restack) {
    if !super::mode_is_active(viewer) {
        return;
    }
    if let Some(refusal) = viewer.content_edit_refusal() {
        viewer.refuse(&refusal);
        return;
    }
    let index = Restack::ALL
        .iter()
        .position(|candidate| *candidate == to)
        .unwrap_or_default();
    let result = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        let Some(members) = held(session) else {
            return;
        };
        // Asked first: a restack that changes nothing must not cost the
        // checkpoint a refusal from the queue would try.
        match offer(session, &members).and_then(|reasons| reasons[index].clone()) {
            Some(reason) => Err(reason),
            None => command::record_restack(
                session,
                Command::RestackContent {
                    runs: members.runs,
                    images: members.images,
                    paths: members.paths,
                    to,
                },
            )
            .map_err(|failure| match failure {
                Ok(refusal) => tr(refusal_key(refusal, to)),
                Err(message) => message,
            }),
        }
    };
    match result {
        Ok(()) => refresh_preview(viewer, tr(z_order::done_key(to))),
        Err(reason) => viewer.refuse(&reason),
    }
    update_content_edit_controls(viewer);
    selection::redraw(viewer);
}

#[cfg(test)]
#[path = "restack_tests.rs"]
mod tests;

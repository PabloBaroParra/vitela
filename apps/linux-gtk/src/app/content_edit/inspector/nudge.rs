//! The arrow keys on the Edit PDF selection (#898): a text block, an image,
//! a shape or a several-item selection on one page, moved by a step on the
//! displayed page.
//!
//! The step is turned into a new box the way a typed X or Y is
//! (`frame::to_pdf`), and recorded through the same door (`apply`): the
//! item's own move command, or one batch moving every member of a
//! multi-selection by the same distance — refused whole, never applied in
//! part. What can move is what centering can move (`center::can_center`).

use super::center::can_center;
use super::frame::{self, Shown};
use super::{apply, selected};
use crate::app::content_edit::locks;
use crate::app::i18n::tr;
use crate::app::nudge::OFF_PAGE;
use crate::app::state::Viewer;

/// Moves the selection `step` points (right, down as drawn) as one undo
/// step, or says why not. Returns whether there was a selection to move.
pub(crate) fn nudge(viewer: &Viewer, (right, down): (f64, f64)) -> bool {
    let found = {
        let Ok(state) = viewer.state.try_borrow() else {
            return false;
        };
        state.session.as_ref().and_then(|session| {
            let target = selected(session).filter(|&target| can_center(session, target))?;
            let page = session.pages.get(target.page_index)?.placement();
            Some((target, page))
        })
    };
    let Some((target, page)) = found else {
        return false;
    };
    if let Some(refusal) = viewer.content_edit_refusal() {
        viewer.refuse(&refusal);
        return true;
    }
    if locks::refuse_selected(viewer) {
        return true;
    }
    let was = frame::shown(target.rect, page);
    let now = Shown {
        left: was.left + right,
        top: was.top + down,
        ..was
    };
    if !frame::accepts(was, now, page) {
        viewer.refuse(&tr(OFF_PAGE));
        return true;
    }
    apply::apply(
        viewer,
        target,
        frame::to_pdf(target.rect, was, now, page.rotation),
    );
    // As after a typed value: the fields read the session again.
    viewer.edit_panel.inspector.written.target.set(None);
    super::refresh(viewer);
    true
}

#[cfg(test)]
mod tests;

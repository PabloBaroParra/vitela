//! Keeping a block selected across the preview refresh a toggle starts, so
//! Bold and then Italic stack without the reader clicking the text again.
//!
//! Every refresh drops the selected block (`write::preview::swap`): the
//! block is a snapshot of a parse the refresh throws away, and after a
//! checkpoint its ids may name other runs. That stays true for every other
//! edit. A toggle remembers which runs the block was made of, and once the
//! refresh has read the pages again those same runs are selected, as the new
//! parse has them: each has to be there under its id, saying what it said and
//! starting where it did, so no stale or aliased run can reach the next
//! command. It is not grouped again either: a heading made as large as the
//! text under it reads as part of that, and is still all that was selected.
//!
//! Where one of them is not to be found, a toggle and the inspector's X and Y
//! fields (#884) select the block at the middle of the box it had or was
//! moved to. A new size (#958) does not: the text may cover another by then,
//! and the next size typed would go to that.
//!
//! The memory is spent once, and only when nothing happened in between: an
//! edit recorded since the toggle (the session's `edit_revision` moved on),
//! or anything the reader selected or opened meanwhile — each wins over it.

use std::cell::RefCell;
use std::rc::Rc;

use pdf_document::TextRun;

use crate::app::content_edit::{block, content_page, image, model, text_look};
use crate::app::state::{DocumentSession, Viewer};

/// What a toggled block was, and the edit it was toggled by.
#[derive(Debug, Clone, PartialEq)]
struct Marker {
    page_index: usize,
    /// The block's runs; none when only its place is known.
    runs: Vec<TextRun>,
    /// Where to look when they are not found: the middle of the block's box,
    /// in PDF page space.
    point: Option<(f64, f64)>,
    edit_revision: u64,
}

impl Marker {
    /// Whether nothing happened to `session` since that wins over it.
    fn still_counts(&self, session: &DocumentSession) -> bool {
        session.edit_revision == self.edit_revision
            && session.selected_text_block.is_none()
            && session.selected_image.is_none()
            && session.selected_path.is_none()
            && session.content_editor.is_none()
            && session.content_selection.is_none()
    }
}

/// The block to select again once the refresh lands, if any. Shared by every
/// clone of the toggles.
#[derive(Clone, Default)]
pub(crate) struct Pending(Rc<RefCell<Option<Marker>>>);

impl Pending {
    /// Remembers the block `session` has selected, after an edit of it was
    /// recorded. Anything else (an editor, a multi-selection) is not
    /// remembered: the editor survives the refresh, and a multi-selection is
    /// not dropped by it.
    pub(crate) fn remember(&self, session: &DocumentSession) {
        let marker = session.selected_text_block.as_ref().map(|selected| Marker {
            page_index: selected.page_index,
            runs: super::runs_of(&selected.run, &selected.block),
            point: Some((
                selected.run.bbox.x + selected.run.bbox.width / 2.0,
                selected.run.bbox.y + selected.run.bbox.height / 2.0,
            )),
            edit_revision: session.edit_revision,
        });
        *self.0.borrow_mut() = marker;
    }

    /// Whether [`restore`] would look for a block, were it called now.
    pub(super) fn is_due(&self, session: &DocumentSession) -> bool {
        (self.0.borrow().as_ref()).is_some_and(|marker| marker.still_counts(session))
    }

    /// Remembers whatever block will be at `point` on `page_index` once the
    /// refresh of the edit that made `edit_revision` lands.
    pub(crate) fn remember_at(&self, page_index: usize, point: (f64, f64), edit_revision: u64) {
        *self.0.borrow_mut() = Some(Marker {
            page_index,
            runs: Vec::new(),
            point: Some(point),
            edit_revision,
        });
    }

    /// Remembers exactly the runs `session` has selected as a block, after an
    /// edit that changed where they are. If they are gone by then nothing is
    /// selected.
    pub(crate) fn remember_only(&self, session: &DocumentSession) {
        self.remember(session);
        if let Some(marker) = self.0.borrow_mut().as_mut() {
            marker.point = None;
        }
    }
}

/// Selects the remembered block again, from the pages as the refresh left
/// them. Called once the refresh has read them (`reload_after_refresh`).
pub(crate) fn restore(viewer: &Viewer) {
    let Some(marker) = viewer.style_toggles.reselect.0.borrow_mut().take() else {
        return;
    };
    let current = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .is_some_and(|session| marker.still_counts(session));
    if !current {
        return;
    }
    let found = the_same(viewer, &marker).or_else(|| {
        match block::text_block_at(viewer, marker.page_index, marker.point?) {
            block::TextHit::Block(run, runs) => Some((run, runs)),
            _ => None,
        }
    });
    if let Some((run, runs)) = found {
        block::select_again(viewer, marker.page_index, run, runs);
    }
    // The size field waited for this; it goes if there was nothing.
    text_look::refresh(viewer);
}

/// The runs of `marker` as their page has them now, with their stand-in: all
/// of them, or nothing.
fn the_same(viewer: &Viewer, marker: &Marker) -> Option<(TextRun, Vec<TextRun>)> {
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let page = content_page(session, marker.page_index)?;
    if marker.runs.is_empty() || marker.runs.iter().any(|run| run.page != page) {
        return None;
    }
    let content = image::pending_content(session, page)?;
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    let same = |run: &TextRun| {
        let now = content.text_run(run.id)?;
        (now.text == run.text && near(now.bbox.x, run.bbox.x) && near(now.bbox.y, run.bbox.y))
            .then(|| now.clone())
    };
    let runs = marker.runs.iter().map(same).collect::<Option<Vec<_>>>()?;
    Some(model::as_block(runs))
}

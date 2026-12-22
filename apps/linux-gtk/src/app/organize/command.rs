//! The Organize screen's edits: the permission funnels every page op goes
//! through, and the `Command::MovePage`/`RemovePage`/`RotatePage` recordings
//! themselves — with their block twins for the Documents view.
//!
//! The twin of [`super::grid`] — that half owns the widgets, this one owns
//! what reaches `Document.pages`. Mirrors `annotations::command` and
//! `forms::command`, which split the same way for the same reason.
//!
//! ## Why there are two funnels and not one
//!
//! Every operation here needs the PDF document-assembly permission, and every
//! operation here ends the same way — record, mark dirty, re-materialize the
//! preview. What differs is the *middle*: [`command`] serves the operations
//! that change which pages the document has or what order they are in, and
//! those force `pdf-save`'s full-rewrite writer; [`rotation_command`] serves
//! the two that do neither — a page's quarter-turn and a whole block's.
//!
//! That difference is a permission, not a nicety. A quarter-turn stays on the
//! incremental writer, which re-encrypts from lopdf's own retained state and
//! needs no password of ours, so asking [`Viewer::full_rewrite_refusal`] there
//! would refuse a rotation that saves perfectly — see that method's own doc
//! and `docs/batch-pdf-assembly.md` section 5. It is also why a rotation does
//! not ask `content_edit_refusal`: `pdf_manip::document_assembly_is_allowed`
//! already accepts *either* `/P` bit 11 or the modify-contents bit, so asking
//! the narrower question first would invent a restriction on a document that
//! granted assembly alone.

use pdf_document::{Command, Document, PageId};

use crate::app::i18n::{tr, tr_args};
use crate::app::state::{content_model_unavailable, DocumentSession, Viewer};

use super::NO_DOCUMENT;

pub(super) fn command(
    viewer: &Viewer,
    operation: impl FnOnce(&mut DocumentSession) -> Result<String, String>,
) -> bool {
    if let Some(refusal) = page_list_refusal(viewer) {
        viewer.refuse(&refusal);
        return false;
    }
    commit(viewer, &[], operation)
}

/// Why a move or a delete is refused right now, or `None` when it may run:
/// the gates [`command`] asks, in its order. Shared with the cards' context
/// menus, which grey out what this funnel would refuse.
pub(super) fn page_list_refusal(viewer: &Viewer) -> Option<String> {
    viewer
        .content_edit_refusal()
        // Every operation that reaches this funnel changes the page list,
        // which is the PDF document-assembly permission (`/P` bit 11) and not
        // the modify-contents bit checked just above. A document can grant
        // one and withhold the other, so asking only the first would
        // repaginate a file that forbids exactly that — see
        // `pdf_manip::document_assembly_is_allowed`.
        .or_else(|| viewer.page_assembly_refusal())
        // Permission granted is not the same as result writable. Moving or
        // deleting a page changes the page set, which puts the save on the
        // full-rewrite writer, and an encrypted document opened with only one
        // of its two passwords cannot be re-encrypted at all. Asked here
        // rather than at the save it would fail: the refresh below saves a
        // snapshot the same way, so an edit that can never be written would
        // not merely wait to fail — it would take the preview down with it on
        // the very next operation.
        .or_else(|| viewer.full_rewrite_refusal())
}

/// The narrower funnel: the assembly permission and nothing else, for the
/// operations that change a page's angle without changing the page list. See
/// this module's header for why the other two gates are deliberately absent.
///
/// `turned` are the pages the operation turns: their thumbnails are
/// invalidated once it succeeds, before the refresh it starts — see
/// [`commit`].
fn rotation_command(
    viewer: &Viewer,
    turned: &[PageId],
    operation: impl FnOnce(&mut DocumentSession) -> Result<String, String>,
) -> bool {
    if let Some(refusal) = rotation_refusal(viewer) {
        viewer.refuse(&refusal);
        return false;
    }
    commit(viewer, turned, operation)
}

/// Why a page turn is refused right now, or `None` when it may run: the one
/// gate [`rotation_command`] asks. Public so the command palette shows the
/// rotate buttons' own refusal instead of deciding a permission itself.
pub(crate) fn rotation_refusal(viewer: &Viewer) -> Option<String> {
    viewer.page_assembly_refusal()
}

/// What both funnels do once their gates are clear: run `operation` against
/// the session, and on success mark the document edited and re-materialize
/// the preview from the model.
fn commit(
    viewer: &Viewer,
    turned: &[PageId],
    operation: impl FnOnce(&mut DocumentSession) -> Result<String, String>,
) -> bool {
    let result = {
        let mut state = viewer.state.borrow_mut();
        match state.session.as_mut() {
            Some(session) => operation(session),
            None => Err(tr(NO_DOCUMENT)),
        }
    };
    match result {
        Ok(message) => {
            if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
                session.edit_revision += 1;
                session.unsaved_to_disk = true;
            }
            // Not left to the refresh below, which may fail: a content
            // selection outlives this.
            crate::app::update_content_edit_controls(viewer);
            viewer.info(&message);
            crate::app::annotations::update_annotation_controls(viewer);
            // A page op moves `Document.pages` out from under the open pdfium
            // handle, which still holds the pre-op order. Materializing it now
            // — the same in-memory save+reopen a content edit runs — is what
            // puts the two back in agreement; without it every page index the
            // canvas produces would keep naming the old page, and every id
            // resolved through `DocumentSession::backend_pages` would name the
            // new one. Bails out on its own (leaving the message above intact)
            // when there is no `save_backing` to replay against.
            //
            // `PagesOnly`: every operation through this funnel moves, adds,
            // drops or turns whole pages. The turned pages' thumbnails are
            // invalidated just below, before the refresh starts, so the
            // refresh counts the turn among the ones its bytes hold
            // (`organize::turns::TurnMark`) and its reopen repaints those
            // cards; every other picture the Organize grid holds is kept.
            // Invalidated after, the reopen would leave them waiting for one
            // that never comes.
            super::invalidate_turned_pages(viewer, turned);
            crate::app::write::refresh_preview_with(
                viewer,
                message,
                crate::app::write::PreviewChange::PagesOnly,
            );
            true
        }
        Err(error) => {
            viewer.refuse(&error);
            false
        }
    }
}

pub(super) fn model(session: &mut DocumentSession) -> Result<&mut Document, String> {
    session
        .document_model
        .as_mut()
        .ok_or_else(content_model_unavailable)
}

/// Returns `false` when `EditLog::apply` rejected the command, leaving both
/// the document and the log untouched. Every caller turns that into an `Err`
/// rather than dropping it: a rejected command records nothing, so reporting
/// success would leave the status line — and the undo stack — describing an
/// edit that never happened.
pub(super) fn apply_command(document: &mut Document, command: Command) -> bool {
    let mut log = std::mem::take(&mut document.pending_edits);
    let applied = log.apply(document, command);
    document.pending_edits = log;
    applied
}

pub(super) fn move_page(viewer: &Viewer, from: usize, to: usize) -> bool {
    if from == to {
        return false;
    }
    command(viewer, |session| {
        let document = model(session)?;
        if from >= document.pages.len() || to >= document.pages.len() {
            return Err(tr("organize-invalid-position"));
        }
        if !apply_command(document, Command::MovePage { from, to }) {
            return Err(tr("organize-move-page-failed"));
        }
        Ok(tr_args(
            "organize-moved-page",
            &[("from", (from + 1).into()), ("to", (to + 1).into())],
        ))
    })
}

/// Moves the `count` pages starting at `from` so the run begins at `to`,
/// recording one `Command::MovePages` — the Documents view's drag, and its
/// Move up/Move down buttons.
///
/// One command, not `count` `MovePage`s: the checklist asks a block move to
/// be a single undo step, and a run of per-page moves would also leave the
/// document in an interleaved half-moved state if one of them were rejected
/// partway through.
pub(super) fn move_block(viewer: &Viewer, from: usize, count: usize, to: usize) -> bool {
    if from == to || count == 0 {
        return false;
    }
    command(viewer, |session| {
        let document = model(session)?;
        if !apply_command(document, Command::MovePages { from, count, to }) {
            return Err(tr("organize-move-document-failed"));
        }
        Ok(tr_args(
            "organize-moved-pages",
            &[("count", count.into()), ("to", (to + 1).into())],
        ))
    })
}

/// Deletes the `count` pages starting at `index` as one undoable step.
pub(super) fn delete_block(viewer: &Viewer, index: usize, count: usize) -> bool {
    command(viewer, |session| {
        let document = model(session)?;
        // `Command::remove_pages` for the same reason `delete_page` uses
        // `Command::remove_page`: it captures the annotations and form fields
        // anchored to *every* page of the run, so undo brings the block back
        // with what was drawn on it and the removal cannot strand an
        // annotation on a page id `pdf-save` would then refuse to write.
        let removal = Command::remove_pages(document, index, count)
            .ok_or_else(|| tr("organize-pages-gone"))?;
        if !apply_command(document, removal) {
            return Err(tr("organize-delete-document-failed"));
        }
        Ok(tr_args(
            "organize-deleted-pages",
            &[("count", count.into())],
        ))
    })
}

/// A quarter-turn in either direction: `-90` anticlockwise, `90` clockwise.
///
/// Takes the page's **id** and not its grid position, for the same reason the
/// drag payload does (see `super::grid`'s header): a card's position is only
/// current until something else moves, and the Undo and Redo buttons sit in
/// this screen's own header.
///
/// The angle in `Document.pages` is absolute and the command carries a delta,
/// so this records the user's gesture rather than a computed target — which is
/// what lets four clockwise clicks undo back through 270, 180 and 90 instead
/// of collapsing into one step at zero.
pub(super) fn rotate_page(viewer: &Viewer, page: PageId, delta_degrees: i32) -> bool {
    let rotated = rotation_command(viewer, &[page], |session| {
        let document = model(session)?;
        // Validated here rather than left to `EditLog::apply`, which is the
        // one command that cannot report this for itself: `RotatePage` on an
        // id the document does not hold applies cleanly to nothing at all and
        // returns `true`, so recording it would put a step in the undo stack
        // that changes nothing and a message on the status line that lies.
        let position = document
            .pages
            .iter()
            .position(|candidate| candidate.id == page)
            .ok_or_else(|| tr("organize-page-gone"))?;
        if !apply_command(
            document,
            Command::RotatePage {
                page,
                delta_degrees,
            },
        ) {
            return Err(tr("organize-rotate-page-failed"));
        }
        let key = if delta_degrees < 0 {
            "organize-rotated-page-left"
        } else {
            "organize-rotated-page-right"
        };
        Ok(tr_args(key, &[("page", (position + 1).into())]))
    });
    // Only this page's thumbnails are invalidated (by `commit`, before the
    // refresh it starts): a turn changes what one page *looks like* without
    // changing which page it is. See `super::invalidate_turned_pages`.
    rotated
}

/// The same quarter-turn, applied to every page of one block as a single
/// undoable step — the Documents view's two rotate buttons.
///
/// Takes the block's `start` and `count` and resolves them to `PageId`s here,
/// rather than letting the command carry positions the way `move_block` and
/// `delete_block` do. The two really are different questions: a move or a
/// delete *is* about where the run sits, while a rotation is about the pages
/// themselves and must survive a later reorder of exactly those pages. It is
/// also what [`Command::RotatePages`] asks for.
///
/// One command and not `count` `RotatePage`s, for the reason `move_block`
/// gives: turning a twelve-page document with one click must cost one press
/// of Undo, not twelve — and a run of single rotations would leave the
/// document half-turned if one of them were rejected partway through.
pub(super) fn rotate_block(
    viewer: &Viewer,
    start: usize,
    count: usize,
    delta_degrees: i32,
) -> bool {
    let Some(pages) = block_page_ids(viewer, start, count) else {
        viewer.refuse(&tr("organize-pages-gone"));
        return false;
    };
    // Every page of the block is invalidated, not just the cover: the
    // block's pages are cached under their own ids for the *Pages* view too.
    // The narrow invalidation is still the right one — a ten-page block on a
    // four-hundred-page assembly forgets ten entries, not four hundred.
    rotation_command(viewer, &pages, {
        let pages = pages.clone();
        move |session| {
            let document = model(session)?;
            if !apply_command(
                document,
                Command::RotatePages {
                    pages,
                    delta_degrees,
                },
            ) {
                return Err(tr("organize-rotate-document-failed"));
            }
            let key = if delta_degrees < 0 {
                "organize-rotated-pages-left"
            } else {
                "organize-rotated-pages-right"
            };
            Ok(tr_args(key, &[("count", count.into())]))
        }
    })
}

/// Every page of the document turned `delta_degrees` as one undoable step —
/// the command palette's Rotate all pages right and left.
///
/// Not a path of its own: the whole document is one run of pages, so this is
/// [`rotate_block`] over `0..len` — the Documents view buttons' funnel, its
/// single `Command::RotatePages`, its messages and its per-page thumbnail
/// invalidation. A missing model or an empty document reaches `rotate_block`
/// as an empty run, which it refuses without recording anything.
///
/// Asks [`super::open_refusal`] first, before `rotate_block`'s own assembly
/// gate: by user decision (2026-11-13) turning the whole document needs what
/// opening Organize needs, as if the user had gone there to do it. The
/// palette's availability asks the same two gates in the same order.
pub(crate) fn rotate_all_pages(viewer: &Viewer, delta_degrees: i32) -> bool {
    if let Some(refusal) = super::open_refusal(viewer) {
        viewer.refuse(&refusal);
        return false;
    }
    // Measured and dropped before `rotate_block` borrows the state again.
    let count = {
        let state = viewer.state.borrow();
        state
            .session
            .as_ref()
            .and_then(|session| session.document_model.as_ref())
            .map_or(0, |model| model.pages.len())
    };
    rotate_block(viewer, 0, count, delta_degrees)
}

/// Why turning one page from outside Organize — the page's own context menu
/// on the canvas — is refused right now: what opening Organize asks, then
/// the rotate buttons' own gate, in the order [`rotate_all_pages`] asks them.
pub(crate) fn page_turn_refusal(viewer: &Viewer) -> Option<String> {
    super::open_refusal(viewer).or_else(|| rotation_refusal(viewer))
}

/// Turns the page pdfium shows at `page_index` a quarter, as one undoable
/// step: the page's context menu on the canvas.
///
/// The Pages view's card buttons' own [`rotate_page`], asked through
/// [`page_turn_refusal`] first — by the same user decision that has Rotate
/// all pages need what opening Organize needs. The index is resolved to the
/// page's id through the open handle's order, the way every canvas position
/// is (`DocumentSession::backend_page_id`).
pub(crate) fn rotate_shown_page(viewer: &Viewer, page_index: usize, delta_degrees: i32) -> bool {
    if let Some(refusal) = super::open_refusal(viewer) {
        viewer.refuse(&refusal);
        return false;
    }
    let page = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.backend_page_id(page_index));
    let Some(page) = page else {
        viewer.refuse(&tr("organize-page-gone"));
        return false;
    };
    rotate_page(viewer, page, delta_degrees)
}

/// The ids of the `count` pages starting at `start`, or `None` when the model
/// is gone or does not hold that run.
///
/// Takes and drops its borrow before returning: the funnel it feeds borrows
/// the same state mutably.
fn block_page_ids(viewer: &Viewer, start: usize, count: usize) -> Option<Vec<PageId>> {
    let state = viewer.state.borrow();
    let model = state.session.as_ref()?.document_model.as_ref()?;
    let end = start.checked_add(count)?;
    let pages = model.pages.get(start..end)?;
    (!pages.is_empty()).then(|| pages.iter().map(|page| page.id).collect())
}

pub(super) fn delete_page(viewer: &Viewer, index: usize) -> bool {
    command(viewer, |session| {
        let document = model(session)?;
        // `Command::remove_page`, not a `RemovePage` literal: it captures the
        // annotations and form fields anchored to the page as well, so undo
        // brings the page back with what was drawn on it, and the removal
        // cannot strand an annotation on a page id `pdf-save` will refuse to
        // write (which would leave the document unsaveable, not just untidy).
        let removal =
            Command::remove_page(document, index).ok_or_else(|| tr("organize-page-gone"))?;
        if !apply_command(document, removal) {
            return Err(tr("organize-delete-page-failed"));
        }
        Ok(tr_args(
            "organize-deleted-page",
            &[("page", (index + 1).into())],
        ))
    })
}

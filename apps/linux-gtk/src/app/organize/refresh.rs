//! Keeping the Organize screen in step with the document under it: an undo
//! that moved pages behind the cards, an edit that repainted pages, a
//! preview refresh that swapped the pdfium handle, and a session that became
//! another document altogether.
//!
//! Split from [`super`], which builds the screen and opens it; everything
//! here runs after it is built, when something else has changed what it
//! shows.

use pdf_document::PageId;

use crate::app::state::Viewer;
use crate::app::write::PreviewChange;

use super::turns::TurnMark;

use super::grid::{self, fill_grid};
use super::views::{organize_on_show, populate_visible, showing_documents};
use super::{documents, import};

/// Brings the view on show in line with the page list when this screen is
/// the one on show, and does nothing otherwise: the Documents view is
/// rebuilt, the Pages grid reorders, adds and drops cards by page
/// (`grid::fill_grid`). Called from `annotations::command::history` after an
/// undo or redo that moved a page-structure command: those change
/// `Document.pages` behind the cards' backs, so what is left on screen would
/// keep the order the log has just reversed.
///
/// Gated on visibility rather than run unconditionally because [`super::show`]
/// populates on the way in — a hidden view has nothing to keep current.
pub(crate) fn refresh_if_visible(viewer: &Viewer) {
    if organize_on_show(viewer) {
        populate_visible(viewer);
    }
}

/// Marks every card's thumbnail as no longer trustworthy, so the next time
/// the grid is filled it empties every card's picture for the render pass to
/// paint again, instead of keeping the pixels already on it. The cards
/// themselves stay: they are still the right pages.
///
/// Called from [`refresh_after_reopen`] when the refresh that landed carried
/// a content or form-field edit (`PreviewChange::Content`): such an edit can
/// change what any page looks like, and this screen's own header carries
/// Undo/Redo, so it can happen without the user ever leaving the grid.
/// Page-structure steps do not need it — they shuffle, add or drop whole
/// pages, and never touch what a surviving page looks like.
pub(crate) fn invalidate_thumbnails(viewer: &Viewer) {
    viewer.organize.thumbnails_stale.set(true);
    // The cache is keyed on page identity, and a content edit changes what a
    // page *looks like* without changing which page it is — so every entry
    // for it is now a picture of a page that no longer exists, under a key
    // that still matches. Emptying the cache is the only honest answer, and
    // the generation bump that comes with it retires the renders already in
    // flight against the pixels being replaced.
    viewer.organize.thumbnails.invalidate();
}

/// Marks some pages' thumbnails as no longer trustworthy — the narrow twin
/// of [`invalidate_thumbnails`], for a rotation.
///
/// A quarter-turn is the one edit that repaints exactly the pages it names:
/// every other card on the grid is still a picture of the page it names, at
/// the angle it still has. So this empties those pages' cache entries
/// ([`super::cache::Thumbnails::forget_page`] explains why the generation stays put)
/// and clears the cards' own `Picture`s, which is what puts them back in the
/// set the render pass paints once the reopen behind the rotation lands.
/// Without the second half a card keeps painting the `Pixbuf` it already
/// owns and the grid shows the page at its old angle for ever.
///
/// Takes `PageId`s and touches every card carrying one, rather than grid
/// positions: the callers are a card's own button and an undo/redo step, and
/// the second has only the ids the command recorded. One walk of the grid
/// for all of them — turning a 1600-page document used to walk it once per
/// page.
///
/// The pages are also remembered until the reopen that holds their new angle
/// lands, which forgets them once more: a render pass between the two paints
/// them from the old handle (see [`refresh_after_reopen`]).
pub(crate) fn invalidate_turned_pages(viewer: &Viewer, pages: &[PageId]) {
    for &page in pages {
        viewer.organize.turns.record(page);
    }
    forget_pages(viewer, pages);
}

/// Empties `pages`' cache entries and their cards' pictures.
fn forget_pages(viewer: &Viewer, pages: &[PageId]) {
    for &page in pages {
        viewer.organize.thumbnails.forget_page(page);
    }
    let pages: std::collections::HashSet<_> = pages.iter().copied().collect();
    for card in viewer.organize.cards.snapshot() {
        if pages.contains(&card.id) {
            grid::forget_picture(&card);
        }
    }
}

/// What the Organize screen needs after `write::refresh_preview`'s in-memory
/// save-and-reopen lands, which for the Pages grid is usually only the
/// thumbnails nobody has asked for yet.
///
/// `change` is the refresh's own answer to "can any page look different
/// now?". [`PreviewChange::Content`] empties the cache and every card's
/// picture. [`PreviewChange::PagesOnly`] — a page op that moved, added,
/// dropped or turned pages — keeps them: the reopen swaps the pdfium handle
/// every thumbnail was rendered against, but a rendered thumbnail is a
/// `Pixbuf` the card already owns, and the new handle does not make it
/// wrong. Except for the pages turned before this refresh started (`turns`):
/// a render pass that ran between the turn and now painted them from an
/// older handle, at the old angle, so they are forgotten again here, where
/// the new angle is finally in the handle. A page turned while this refresh
/// was already running is not in its bytes, and waits for the reopen that
/// is.
///
/// The cards are kept when the document is the same one, which is what a
/// preview refresh reinstalls ([`SameDocument`] kept [`document_changed`]
/// from saying otherwise): the grid is brought in line with the page list
/// card by card — see `grid::fill_grid`. Renders in flight against the old
/// handle are dropped when they land, so their cards are asked again.
pub(crate) fn refresh_after_reopen(viewer: &Viewer, change: PreviewChange, turns: TurnMark) {
    if change == PreviewChange::Content {
        invalidate_thumbnails(viewer);
    }
    let turned = viewer.organize.turns.landed(turns);
    forget_pages(viewer, &turned);
    grid::forget_dropped_requests(viewer);
    if !organize_on_show(viewer) {
        return;
    }
    // The Documents view has no thumbnail-preserving path to take: a move or
    // a delete can merge, split or drop whole blocks, so its cards are
    // rebuilt from the new page order either way. It is one render per
    // document rather than per page, which is what makes that affordable.
    if showing_documents(viewer) {
        documents::populate(viewer);
        return;
    }
    fill_grid(viewer);
}

/// The [`TurnMark`] for a refresh starting now — see [`super::turns`].
pub(crate) fn turn_mark(viewer: &Viewer) -> TurnMark {
    viewer.organize.turns.mark_now()
}

/// Holds [`document_changed`] off for the life of the guard: the document
/// being installed is the one already on screen, reopened by a preview
/// refresh, with the same model and the same `PageId`s. The install path a
/// preview refresh shares with a real open calls `document_changed`, and
/// without this every page op on a 1600-page grid threw away 1600 cards and
/// every thumbnail.
pub(crate) struct SameDocument<'a>(&'a Viewer);

impl<'a> SameDocument<'a> {
    pub(crate) fn hold(viewer: &'a Viewer) -> Self {
        viewer.organize.same_document.set(true);
        Self(viewer)
    }
}

impl Drop for SameDocument<'_> {
    fn drop(&mut self) {
        self.0.organize.same_document.set(false);
    }
}

/// The session on screen is now another document: its cards and its cached
/// thumbnails belong to the one being left. Not while a [`SameDocument`]
/// guard is held — a preview refresh reinstalling the same document — when
/// only the import in progress is let go, as on any reinstall.
pub(crate) fn document_changed(viewer: &Viewer) {
    if !viewer.organize.same_document.get() {
        // Before anything else: `PageId`s are unique within one model and
        // start over at 0 in the next, so a surviving entry would hand the
        // new document's first page the old document's first page's picture.
        viewer.organize.thumbnails.clear();
        // The cards on the grid are pictures of the document being left, and
        // the `PageId`s that start over are exactly what stops
        // `grid::fill_grid` from seeing that: two documents of the same
        // length present the same ids in the same order, so the cheap check
        // would call the old grid current and reuse it — thumbnails and all —
        // for a document it has never rendered.
        viewer.organize.cards_stale.set(true);
        viewer.organize.turns.clear();
        grid::cancel_build(viewer);
    }
    import::document_changed(viewer);
}

//! The "Organize pages" screen: a thumbnail grid the user can drag to
//! reorder, delete from, and save — the third page of the window's view
//! `Stack`, alongside `home::HOME_PAGE`/`home::EDITOR_PAGE`.
//!
//! ## Why a third stack page rather than a tools-panel tab
//!
//! Every other document-properties surface in this shell (`metadata`,
//! `sign`, forms) is a permanent tab inside the editor's tools panel — it
//! sits *beside* the page canvas. Organizing pages needs the opposite: the
//! canvas itself replaced by a grid, so there is room to lay out every page
//! at once. `home::show_home`/`home::show_editor` already establish the
//! pattern for a top-level view swap; this module is the third case of it.
//!
//! ## The two views
//!
//! The screen shows the same page order either as one card per *document
//! block* ([`documents`]) or as one card per *page* ([`grid`]), and
//! [`views`] owns which of the two is on show. They are deliberately unlike
//! each other: a block list is one pdfium render per document and is rebuilt
//! whole on every change, while the page grid renders only the pages near
//! the viewport and is never rebuilt for a move — see [`reorder_cards`] for
//! the GTK4 bug that rules out the obvious alternative there.
//!
//! ## Why `Command::MovePage`/`RemovePage`, not a direct `pdf_manip` call
//!
//! `pdf_manip::reorder_pages`/`delete_pages` operate on the whole lopdf
//! object directly and know nothing about undo. Recording a `Command`
//! instead keeps this feature on the same undo/redo log as every other edit
//! (Ctrl+Z from the editor undoes the last move/delete here) — `pdf-save`'s
//! `replay_page_ops` already knows how to turn the resulting `Document.pages`
//! order into the right `pdf_manip` calls at save time, so this module never
//! calls `pdf_manip` itself.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{
    ApplicationWindow, Box as GtkBox, FlowBox, Orientation, PolicyType, ScrolledWindow,
    SelectionMode, Stack,
};

use crate::app::state::{Cards, OrganizePanel, Viewer};

use documents::{DOCUMENTS_VIEW, PAGES_VIEW};
use grid::sort_position;

pub(crate) const ORGANIZE_PAGE: &str = "organize";

pub(crate) use documents::ORGANIZE_CSS;

/// Fluent key for the refusal when no document is open.
const NO_DOCUMENT: &str = "organize-no-document";
mod autoscroll;
mod command;
mod documents;
mod grid;
mod header;
mod import;
mod motion;
mod refresh;
mod shown_page;
mod turns;
mod views;

pub(crate) use command::{
    page_turn_refusal, rotate_all_pages, rotate_shown_page, rotation_refusal,
};
pub(crate) use grid::nudge::{
    EARLIER_KEYS as MOVE_PAGE_EARLIER_KEYS, LATER_KEYS as MOVE_PAGE_LATER_KEYS,
};
pub(crate) use grid::{CardRenders, PendingCards, ThumbnailRequest};
pub(crate) use import::{import_refusal, show_chooser as show_import_chooser};
/// The screen's tests repaint the grid the way a content edit's reopen does.
#[cfg(test)]
use refresh::invalidate_thumbnails;
pub(crate) use refresh::{
    document_changed, invalidate_turned_pages, refresh_after_reopen, refresh_if_visible, turn_mark,
    SameDocument,
};
pub(crate) use shown_page::{
    delete_refusal as delete_shown_page_refusal, delete_shown_page, duplicate_refusal,
    duplicate_shown_page, insert_blank_beside_shown_page, page_edit_refusal, shown_page_position,
    Side,
};
pub(crate) use turns::Turns;

const CARDS_PER_ROW: u32 = 5;

/// Builds the screen's static chrome — no signal wiring beyond the grid's
/// own drop target, which needs no `&Viewer` any more than the drop target
/// in `home::hero::build_drop_zone` does. [`connect_organize_panel`] wires
/// the rest once `Viewer` exists, mirroring
/// `metadata::build_metadata_panel`/`connect_metadata_panel`'s own split.
///
/// Returns the panel (for `Viewer::organize`) and its container (for
/// `build_ui` to add to `view_stack`).
pub(crate) fn build_organize_panel() -> (OrganizePanel, GtkBox) {
    let root = GtkBox::new(Orientation::Vertical, 12);
    root.add_css_class("organize-page");
    root.set_margin_top(16);
    root.set_margin_bottom(16);
    root.set_margin_start(16);
    root.set_margin_end(16);

    let (header, controls) = header::build();
    root.append(&header);

    let (switch, documents_toggle, pages_toggle) = views::build_switch();
    root.append(&switch);

    let hint = views::build_hint();
    root.append(&hint);

    let grid = FlowBox::new();
    grid.set_selection_mode(SelectionMode::None);
    grid.set_homogeneous(true);
    grid.set_row_spacing(16);
    grid.set_column_spacing(16);
    grid.set_max_children_per_line(CARDS_PER_ROW);
    grid.set_min_children_per_line(2);
    grid.set_valign(gtk::Align::Start);

    let cards = Cards::new();

    // The grid's order is a *sort*, not an insertion order: `cards` is the
    // running truth for "which page is at which position", and this reads it.
    // Reordering that way is what lets [`reorder_cards`] move a page without
    // touching a single widget — see its own doc for why the obvious
    // remove/insert is not available here.
    grid.set_sort_func({
        let cards = cards.clone();
        move |a, b| {
            sort_position(&cards, a)
                .cmp(&sort_position(&cards, b))
                .into()
        }
    });

    let pages_scroll = ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(PolicyType::Never)
        .child(&grid)
        .build();
    autoscroll::connect(&pages_scroll);

    let documents_list = GtkBox::new(Orientation::Vertical, 0);
    documents_list.set_valign(gtk::Align::Start);
    let documents_scroll = ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(PolicyType::Never)
        .child(&documents_list)
        .build();
    autoscroll::connect(&documents_scroll);

    let views = Stack::new();
    views.add_named(&documents_scroll, Some(DOCUMENTS_VIEW));
    views.add_named(&pages_scroll, Some(PAGES_VIEW));
    views.set_visible_child_name(DOCUMENTS_VIEW);
    motion::configure(&views);
    root.append(&views);

    (
        OrganizePanel {
            views,
            documents_toggle,
            pages_toggle,
            hint,
            documents_list,
            grid,
            pages_scroll,
            cards,
            pending: PendingCards::new(),
            // A grid that has never been filled holds no document's cards.
            cards_stale: Rc::new(Cell::new(true)),
            thumbnails_stale: Rc::new(Cell::new(false)),
            render_pass_scheduled: Rc::new(Cell::new(false)),
            same_document: Rc::new(Cell::new(false)),
            card_renders: CardRenders::new(),
            turns: Turns::new(),
            add_pdfs_button: controls.add_pdfs,
            import_progress: controls.import_progress,
            cancel_import_button: controls.cancel_import,
            extract_button: controls.extract,
            split_button: controls.split,
            save_button: controls.save,
        },
        root,
    )
}

/// Wires the screen's signals. Called once from `build_ui`, right after the
/// `Viewer` struct (and so `viewer.organize`) exists — the organize twin of
/// `metadata::connect_metadata_panel`. Needs `window`, unlike that one,
/// because the header's buttons open choosers that are transient for it.
pub(crate) fn connect_organize_panel(window: &ApplicationWindow, viewer: &Viewer) {
    views::connect(viewer);
    header::connect(window, viewer);
    grid::connect_drop(viewer);
    grid::connect_menu(viewer);
    grid::connect_keys(viewer);
    grid::viewport::connect(viewer);
}

/// Why the Organize screen cannot open right now, or `None` when it can: the
/// one gate [`show`] asks. The command palette asks it too — for the Organize
/// entry and, by user decision (2026-11-13), for Rotate all pages — so every
/// door to a whole-document page edit refuses with this same sentence.
pub(crate) fn open_refusal(viewer: &Viewer) -> Option<String> {
    viewer.content_edit_refusal()
}

/// Switches to the Organize screen and populates it for the current session.
/// Called from `home::tools::apply`'s `HomeTool::Organize` arm — which, like
/// every other tool, only runs once a document is open.
pub(crate) fn show(viewer: &Viewer) {
    if let Some(refusal) = open_refusal(viewer) {
        viewer.refuse(&refusal);
        return;
    }
    // Opens on Documents every time, not on whichever view was left behind:
    // the blocks are the shape of the assembled document, and the per-page
    // grid is the detail a user descends into from there.
    viewer.organize.documents_toggle.set_active(true);
    views::show(viewer, DOCUMENTS_VIEW);
    viewer.view_stack.set_visible_child_name(ORGANIZE_PAGE);
}

#[cfg(test)]
mod tests;

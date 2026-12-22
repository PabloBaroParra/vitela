//! The cheap way to show a preview refresh: swap the pdfium handle under the
//! page widgets already on screen instead of rebuilding them.
//!
//! `document::show_document` tears down and recreates a picture, an overlay,
//! a highlight layer and a navigation button for *every* page. That is the
//! right cost for opening a document and the wrong one for re-showing the
//! same document after one retyped run: on a 1619-page PDF it is thousands
//! of widgets destroyed and built on the main thread per commit, long enough
//! for GNOME to offer "Force Quit". A content edit leaves every page the
//! size it was, so the slots — and with them the zoom, the scroll position
//! and everything the user had edited — can stay exactly where they are.
//!
//! A turn changes the shape of the pages it turned and nothing else: the
//! same pages, in the same order. Those slots are laid out again where they
//! stand ([`reshape`]) and the rest are kept. The rebuild would have reused
//! the widgets too, but it also takes the view stack to the editor and back
//! (`show_editor`, then `restore_screen`), and on a long document that round
//! trip is most of what a turn made from Organize costs.

use gtk::prelude::*;
use pdf_render::PageGeometry;

use crate::app::document::{
    backend_page_order, close_document_in_background, rendered_field_values,
};
use crate::app::layout::{refit_page, Zoom};
use crate::app::page_stack::PageStack;
use crate::app::state::{
    FitRequest, OpenedDocument, PageFrame, PageSlot, PageState, PageTurn, Viewer, Viewport,
};

/// Installs `reopened`'s handle into the session on screen, keeping its page
/// widgets, its edit state and its view. Hands `reopened` back untouched
/// (`Some`) when its pages are not the slots' pages any more — pages were
/// added or removed, or moved while their sizes changed — and only
/// `show_document` lays that out ([`compare_layout`]).
///
/// Drops exactly what `show_document` would have dropped because it is keyed
/// to the replaced handle (see `edits::EditState`'s invalidation rule): every
/// page's render, tiles and pdfium text, the text selection and the search
/// matches. A render or text load still in flight against the old handle is
/// discarded by its own `session.document` guard once the handle changes.
///
/// The model-side fields are *not* reinstalled from `reopened`: the session
/// still holds the model, backing and counters the reopen was written from,
/// which is what `edits::restore_edit_state` would have put back anyway.
pub(super) fn swap_in_place(viewer: &Viewer, reopened: OpenedDocument) -> Option<OpenedDocument> {
    // Read before the pages move, so a page turned above the one being read
    // does not scroll the reader somewhere else.
    let reading = super::view::take_view_state(viewer);
    let restore = {
        let mut state = viewer.state.borrow_mut();
        let generation = state.generation;
        let Some(session) = state.session.as_mut() else {
            return Some(reopened);
        };
        // The order the slots were laid out in, against the one the reopened
        // bytes were written in.
        let same_order =
            session.backend_pages == backend_page_order(session.document_model.as_ref());
        let reshaped = match compare_layout(&session.pages, &reopened.page_geometry, same_order) {
            Layout::Different => return Some(reopened),
            Layout::Same => Vec::new(),
            Layout::Reshaped(pages) => pages,
        };

        for active in session.active.values() {
            active.cancellation.cancel();
        }
        session.active.clear();
        for active in session.active_tiles.values() {
            active.cancellation.cancel();
        }
        session.active_tiles.clear();
        for page in &mut session.pages {
            reset_slot(page);
        }
        // A drag or placement in flight was measured in the frame of the
        // turn it started under; finished under the new one it would land
        // somewhere else. Dropped, as a rebuild drops it.
        if !reshaped.is_empty() {
            session.forget_gestures();
        }
        // Fitted into the viewport every other slot was fitted into, so a
        // turned page sits at the zoom its neighbours are at.
        let viewport = FitRequest {
            available_width: session.physical_width,
            available_height: session.physical_height,
            scale_factor: session.scale_factor,
        }
        .viewport();
        reshape(
            &mut session.pages,
            &mut session.page_stack,
            &reopened.page_geometry,
            &reshaped,
            session.zoom,
            viewport,
        );

        // The turns are the reopened handle's from here on: the new one of
        // every page reshaped above, and for the rest the same turn read
        // from the handle the slots now show rather than the one being
        // closed — or, where the old one was never read, the first known.
        for (page, page_index) in session.pages.iter().zip(0..) {
            page.turn.set(reopened.turn(page_index));
        }
        let previous = std::mem::replace(&mut session.document, reopened.document);
        close_document_in_background(previous);
        session.text_access = reopened.text_access;
        session.annotation_access = reopened.annotation_access;
        session.content_edit_access = reopened.content_edit_access;
        session.page_assembly_access = reopened.page_assembly_access;
        session.print_access = reopened.print_access;
        // The pdfium pages are in the order the session's own model was
        // written in, and pdfium paints the field values the reopened model
        // read back out of them — the same split `show_document` +
        // `restore_edit_state` make.
        session.backend_pages = backend_page_order(session.document_model.as_ref());
        session.rendered_field_values = rendered_field_values(reopened.document_model.as_ref());
        session.selection = None;
        session.search = None;
        // A selected text block is a snapshot of the page content every slot
        // has just dropped (`reset_slot`), as on Windows, where any block
        // edit lets go of the selection.
        session.selected_text_block = None;
        // So is the hover: once the page is parsed again its ids may name
        // other items.
        crate::app::content_edit::hover::forget(session);
        session.unsaved_to_disk = true;
        session.last_visible = None;
        (!reshaped.is_empty()).then_some(generation)
    };

    // What `show_document` runs for a new session, minus what only a
    // different document needs (metadata, the Home tool hand-off).
    crate::app::organize::document_changed(viewer);
    crate::app::search::update_search_controls(viewer);
    crate::app::annotations::update_annotation_controls(viewer);
    crate::app::content_edit::update_controls(viewer);
    crate::app::update_content_edit_controls(viewer);
    crate::app::forms::update_forms_controls(viewer);
    crate::app::sign::update_sign_controls(viewer);
    // Back to the page and the point in it the reader was at, now the pages
    // above it may be taller or shorter — resolved against them when the
    // scroller can take it, which with the editor not on show is once it is
    // shown again (`view::PendingView`). Before the viewport update, so it
    // renders what will be on screen.
    if let Some(generation) = restore {
        super::view::restore_view_state(viewer, generation, reading);
    }
    crate::app::render::update_viewport(viewer);
    None
}

/// How the reopened document's pages stand against the slots on screen.
#[derive(Debug, PartialEq)]
enum Layout {
    /// Every page is drawn at the size and turn of the slot holding it.
    Same,
    /// The same pages in the same order, these ones at a new size or turn —
    /// a turn, in practice. Only they need laying out again.
    Reshaped(Vec<usize>),
    /// Pages were added or removed, or moved while their shapes changed: the
    /// slots no longer stand for the pages they showed, and only a rebuild
    /// lays that out.
    Different,
}

/// Compares the slots with the reopened `geometry`, `same_order` saying
/// whether the reopened bytes hold their pages in the order the slots were
/// laid out in.
///
/// A slot whose turn the open has not read yet is not read to answer this:
/// that would be a pdfium read on the main thread, of every unread page at
/// once, while the background read of the open is doing the same. The
/// reopened handle knows every turn and replaces the slot's either way, so
/// the only question is whether the slot shows a bitmap that may be at the
/// old angle — and one that does is laid out again, as for a known turn.
fn compare_layout(pages: &[PageSlot], geometry: &[PageGeometry], same_order: bool) -> Layout {
    if pages.len() != geometry.len() {
        return Layout::Different;
    }
    let reshaped: Vec<usize> = pages
        .iter()
        .zip(geometry)
        .enumerate()
        .filter(|(_, (page, geometry))| changed_shape(page, geometry))
        .map(|(index, _)| index)
        .collect();
    match (reshaped.is_empty(), same_order) {
        (true, _) => Layout::Same,
        (false, true) => Layout::Reshaped(reshaped),
        (false, false) => Layout::Different,
    }
}

/// Whether `page`'s slot no longer fits `geometry`: another size, or a turn
/// or start in page space that differs or, unread, may differ under a bitmap
/// on screen.
fn changed_shape(page: &PageSlot, geometry: &PageGeometry) -> bool {
    if page.width_pt != geometry.width_pt || page.height_pt != geometry.height_pt {
        return true;
    }
    match page.turn.get() {
        PageTurn::Known(frame) => frame != PageFrame::from(*geometry),
        PageTurn::Unread { .. } => page.picture.paintable().is_some(),
    }
}

/// Lays the `reshaped` slots out again at their page's new size in
/// `geometry`, fitted to `zoom` in `viewport`, and re-stacks `page_stack`
/// once for all of them. Their turns are the caller's to set, with every
/// other slot's.
///
/// Their bitmaps are dropped rather than kept as a stand-in the way
/// [`reset_slot`] keeps the others': a picture of the page at its old shape,
/// stretched into the new box, is wrong rather than merely stale.
fn reshape(
    pages: &mut [PageSlot],
    page_stack: &mut PageStack,
    geometry: &[PageGeometry],
    reshaped: &[usize],
    zoom: Zoom,
    viewport: Viewport,
) {
    let heights: Vec<(usize, i32)> = reshaped
        .iter()
        .map(|&index| {
            let page = &mut pages[index];
            let shape = geometry[index];
            page.width_pt = shape.width_pt;
            page.height_pt = shape.height_pt;
            // Only where there is one: clearing an empty picture still queues
            // a resize (`page_column::release_pixels`).
            if page.picture.paintable().is_some() {
                page.picture.set_paintable(gtk::gdk::Paintable::NONE);
            }
            // Every outline on the page is placed by its turn and by where the
            // page starts — a half turn or a moved box changes no size, so
            // nothing else would ask for this.
            page.highlights.queue_draw();
            page.overlay.queue_draw();
            (index, refit_page(page, zoom, viewport))
        })
        .collect();
    page_stack.set_heights(heights);
}

/// Forgets everything a slot learned from the old handle.
///
/// The rendered bitmap is *kept* on screen and the page marked `Idle`, so
/// `update_viewport` re-renders it from the new handle and the old picture
/// stands in until then — clearing it first would flash every visible page
/// blank on each commit. `update_viewport` evicts a kept bitmap the same way
/// it evicts a rendered one once its page leaves the cache window.
fn reset_slot(page: &mut PageSlot) {
    if matches!(page.state, PageState::Rendered | PageState::Failed) {
        page.state = PageState::Idle;
    }
    for tile in std::mem::take(&mut page.tiles).into_values() {
        page.overlay.remove_overlay(&tile);
    }
    page.tile_dpi = 0;
    page.tile_generation += 1;
    page.tile_failed_dpi = 0;
    page.characters = None;
    page.characters_requested = false;
    page.content = None;
}

#[cfg(test)]
mod tests {
    use super::{compare_layout, reset_slot, reshape, Layout};
    use crate::app::state::{PageSlot, PageState, PageTurn};
    use gtk::prelude::*;
    use gtk::{gdk_pixbuf, Overlay, Picture};
    use pdf_document::PageContent;
    use pdf_render::PdfiumRenderer;
    use pdf_render::{PageGeometry, PageRotation};

    fn slot(width_pt: f32, height_pt: f32) -> PageSlot {
        let picture = Picture::new();
        let overlay = Overlay::new();
        overlay.set_child(Some(&picture));
        PageSlot {
            overlay,
            picture,
            highlights: gtk::DrawingArea::new(),
            characters: None,
            characters_requested: false,
            content: None,
            width_pt,
            height_pt,
            turn: std::cell::Cell::new(PageTurn::at_zero(PageRotation::None)),
            state: PageState::Idle,
            target_dpi: 72,
            budget: crate::app::layout::TileBudget {
                factor: 1.0,
                base_dpi: 72,
            },
            tiles: Default::default(),
            tile_dpi: 0,
            tile_generation: 0,
            tile_failed_dpi: 0,
        }
    }

    fn geometry(width_pt: f32, height_pt: f32) -> PageGeometry {
        PageGeometry {
            width_pt,
            height_pt,
            rotation: PageRotation::None,
            origin_x_pt: 0.0,
            origin_y_pt: 0.0,
        }
    }

    fn turned(geometry: PageGeometry, rotation: PageRotation) -> PageGeometry {
        PageGeometry {
            rotation,
            ..geometry
        }
    }

    /// A page box moved without a change of size: the same page drawn from
    /// another place, so neither its bitmap nor its outlines stand.
    #[gtk::test]
    fn gtk_ui_a_page_that_starts_elsewhere_is_laid_out_again() {
        let pages = [slot(595.0, 842.0), slot(595.0, 842.0)];
        let moved = PageGeometry {
            origin_y_pt: 7.83,
            ..geometry(595.0, 842.0)
        };

        assert_eq!(
            compare_layout(&pages, &[geometry(595.0, 842.0), moved], true),
            Layout::Reshaped(vec![1])
        );
    }

    #[gtk::test]
    fn gtk_ui_the_slots_are_kept_as_they_are_when_every_page_keeps_its_shape() {
        let pages = [slot(595.0, 842.0), slot(842.0, 595.0)];

        assert_eq!(
            compare_layout(
                &pages,
                &[geometry(595.0, 842.0), geometry(842.0, 595.0)],
                true
            ),
            Layout::Same
        );
        assert_eq!(
            compare_layout(
                &pages,
                &[geometry(595.0, 842.0), geometry(842.0, 595.0)],
                false
            ),
            Layout::Same,
            "pages of one shape moved among themselves: nothing to lay out"
        );
    }

    /// A quarter turn swaps one page's width and height. The pages are still
    /// the same pages in the same places, so only that slot is laid out again
    /// — not the whole document.
    #[gtk::test]
    fn gtk_ui_a_page_turned_in_place_is_the_only_one_laid_out_again() {
        let pages = [slot(612.0, 792.0), slot(612.0, 792.0), slot(612.0, 792.0)];
        let quarter = turned(geometry(792.0, 612.0), PageRotation::Clockwise90);

        assert_eq!(
            compare_layout(
                &pages,
                &[geometry(612.0, 792.0), quarter, geometry(612.0, 792.0)],
                true
            ),
            Layout::Reshaped(vec![1])
        );
        let half = turned(geometry(612.0, 792.0), PageRotation::Clockwise180);
        assert_eq!(
            compare_layout(&pages, &[half, geometry(612.0, 792.0), half], true),
            Layout::Reshaped(vec![0, 2]),
            "a half turn keeps the size but not the picture"
        );
    }

    /// What only a rebuild lays out: pages added or removed, or pages that
    /// moved while sizes changed — the slots no longer stand for the pages
    /// they did.
    #[gtk::test]
    fn gtk_ui_pages_added_removed_or_moved_into_other_sizes_need_a_rebuild() {
        let pages = [slot(595.0, 842.0), slot(842.0, 595.0)];

        assert_eq!(
            compare_layout(&pages, &[geometry(595.0, 842.0)], true),
            Layout::Different,
            "a page was removed"
        );
        assert_eq!(
            compare_layout(
                &pages,
                &[
                    geometry(595.0, 842.0),
                    geometry(842.0, 595.0),
                    geometry(595.0, 842.0)
                ],
                true
            ),
            Layout::Different,
            "a page was added"
        );
        assert_eq!(
            compare_layout(
                &pages,
                &[geometry(842.0, 595.0), geometry(595.0, 842.0)],
                false
            ),
            Layout::Different,
            "the two pages swapped places"
        );
        let half = turned(geometry(595.0, 842.0), PageRotation::Clockwise180);
        assert_eq!(
            compare_layout(&pages, &[half, geometry(842.0, 595.0)], false),
            Layout::Different,
            "a page turned while the order changed"
        );
    }

    /// A slot whose turn the open has not read yet is never read to be
    /// compared: that would be a pdfium read on the main thread, for every
    /// unread page at once. The reopened turn replaces it either way; what
    /// matters is only whether a bitmap at a possibly wrong angle is on
    /// screen — one is dropped, as for a page known to have turned.
    #[gtk::test]
    fn gtk_ui_a_slot_whose_turn_is_unread_is_compared_without_reading_it() {
        use crate::app::document::rotations_tests::on_demand_reads;
        let renderer = PdfiumRenderer::new();
        let document = renderer
            .open_document_from_bytes(crate::app::document::rotations_tests::turned_pdf(), None)
            .expect("the fixture opens");
        // Page 2 of the fixture: Letter, turned half round.
        let unread = PageTurn::Unread {
            document,
            page_index: 2,
        };
        let blank = [slot(612.0, 792.0)];
        blank[0].turn.set(unread);
        let shown = [slot(612.0, 792.0)];
        shown[0].turn.set(unread);
        let pixbuf = gdk_pixbuf::Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, true, 8, 1, 1)
            .expect("a 1x1 pixbuf is always creatable");
        shown[0].picture.set_pixbuf(Some(&pixbuf));
        let reads = on_demand_reads();

        let upright = geometry(612.0, 792.0);
        let half = turned(geometry(612.0, 792.0), PageRotation::Clockwise180);
        let blank_layouts = [
            compare_layout(&blank, &[upright], true),
            compare_layout(&blank, &[half], true),
        ];
        let shown_layouts = [
            compare_layout(&shown, &[upright], true),
            compare_layout(&shown, &[half], false),
        ];
        let _ = renderer.close_document(document);

        assert_eq!(on_demand_reads(), reads, "no turn was read");
        assert!(blank[0].turn.get() == unread && shown[0].turn.get() == unread);
        assert_eq!(blank_layouts, [Layout::Same, Layout::Same]);
        assert_eq!(
            shown_layouts,
            [Layout::Reshaped(vec![0]), Layout::Different],
            "a bitmap that may be at the old angle is not kept"
        );
    }

    /// A reshaped slot takes its page's new size, its height in the
    /// stack, and drops the bitmap of the shape it had — a portrait picture
    /// letterboxed in a landscape box is not a stand-in worth showing. Its
    /// neighbours keep theirs.
    #[gtk::test]
    fn gtk_ui_a_reshaped_slot_is_refitted_and_its_old_bitmap_dropped() {
        let pixbuf = gdk_pixbuf::Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, true, 8, 1, 1)
            .expect("a 1x1 pixbuf is always creatable");
        let mut pages = vec![slot(612.0, 792.0), slot(612.0, 792.0)];
        for page in &pages {
            page.picture.set_pixbuf(Some(&pixbuf));
        }
        let viewport = crate::app::state::Viewport {
            logical_width: 612.0,
            logical_height: 800.0,
            scale_factor: 1.0,
        };
        let mut stack = crate::app::page_stack::PageStack::from_heights(vec![792, 792]);
        let quarter = turned(geometry(792.0, 612.0), PageRotation::Clockwise90);

        reshape(
            &mut pages,
            &mut stack,
            &[geometry(612.0, 792.0), quarter],
            &[1],
            crate::app::layout::Zoom::FitWidth,
            viewport,
        );

        assert_eq!((pages[1].width_pt, pages[1].height_pt), (792.0, 612.0));
        assert!(pages[1].picture.paintable().is_none());
        assert_eq!(pages[1].picture.width_request(), 612);
        assert_eq!(stack.height(1), Some(473), "792x612 fitted to 612 wide");
        assert_eq!(stack.height(0), Some(792));
        assert!(pages[0].picture.paintable().is_some(), "untouched");
    }

    /// The swap's whole point: the bitmap stays up so the page does not flash
    /// blank, but everything read from the old handle is forgotten and the
    /// page is queued for a fresh render.
    #[gtk::test]
    fn gtk_ui_a_reset_slot_keeps_its_picture_and_forgets_the_old_handle() {
        let mut page = slot(595.0, 842.0);
        let pixbuf = gdk_pixbuf::Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, true, 8, 1, 1)
            .expect("a 1x1 pixbuf is always creatable");
        page.picture.set_pixbuf(Some(&pixbuf));
        page.state = PageState::Rendered;
        page.characters_requested = true;
        page.content = Some(PageContent::default());
        page.tile_dpi = 300;

        reset_slot(&mut page);

        assert!(page.state == PageState::Idle);
        assert!(page.picture.paintable().is_some());
        assert!(page.content.is_none());
        assert!(page.characters.is_none());
        assert!(!page.characters_requested);
        assert_eq!(page.tile_dpi, 0);
        assert_eq!(page.tile_generation, 1);
    }
}

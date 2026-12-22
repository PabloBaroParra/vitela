//! Putting a document session on screen — and taking the last one off.
//!
//! Two ways in share one tail. [`show_document`] turns a freshly opened (or
//! reopened) pdfium handle into a new session, laying its pages out over the
//! page widgets already on screen (`page_column`); a tab switch
//! (`tabs::park`) re-installs a session that was parked with its handle and
//! its page widgets. Both hand the session over through [`install_session`],
//! which is the one place the window's controls are brought in line with
//! whichever document is now active.

use std::collections::HashMap;

use gtk::prelude::*;

use super::page_column::{lay_out_pages, PageColumn};
use super::{
    backend_page_order, close_document_in_background, is_current, next_form_field_id,
    rendered_field_values,
};
use crate::app::i18n::tr;
use crate::app::page_stack::PageStack;
use crate::app::render::update_viewport;
use crate::app::search::update_search_controls;
use crate::app::state::{DocumentSession, FitRequest, OpenedDocument, PageSlot, PageTurn, Viewer};

/// A page's drawn size and turn — all the page widgets are built from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PageShape {
    pub(crate) width_pt: f32,
    pub(crate) height_pt: f32,
    pub(crate) turn: PageTurn,
}

pub(crate) fn show_document(viewer: &Viewer, generation: u64, document: OpenedDocument) {
    if !is_current(viewer, generation) {
        close_document_in_background(document.document);
        return;
    }

    // Before the measuring below, not after: a document on screen means the
    // editor page, whichever view the open was started from (Home's drop
    // zone, a recents card, Ctrl+O, a file-manager launch), and `FitRequest::
    // measure` reads an allocation the stack only gives a page it is showing.
    // A first open still measures one frame early — `refresh_layout`, wired
    // to the scroller's page-size change, refits as soon as the real
    // allocation lands.
    crate::app::home::show_editor(viewer);

    // The new document opened successfully: only now replace the previous
    // one. Cancel its in-flight renders and close it, then clear its page
    // widgets before building the new layout. A document in another tab is
    // not "the previous one": opening into a new tab parks it first
    // (`tabs::land_in_new_tab`), so there is nothing here to replace.
    //
    // Its page widgets are kept, though: whatever the new document is — the
    // same one reopened after a save or a preview refresh, a reload, another
    // file — its pages are laid out over them (`page_column`).
    let (column, previous) = take_page_widgets(viewer);
    retire_active_session(viewer);
    clear_page_widgets_except(viewer, column.as_ref());

    let shapes = shapes_of(&document);
    super::rotations::read_in_background(viewer, &document);
    let built = lay_out_pages(
        viewer,
        column.unwrap_or_else(PageColumn::new),
        previous,
        &shapes,
    );
    let session = new_session(
        document,
        Some(built.column),
        built.slots,
        built.page_stack,
        built.fit,
    );
    install_session(viewer, session);
    // Last, so a tool armed on Home before there was a document to apply it
    // to lands on controls whose sensitivity `install_session` has already
    // settled for *this* document.
    crate::app::home::apply_pending_tool(viewer);
}

/// A session over `document` with no page widgets yet, and the page shapes
/// to build them from — for a document opened into a tab in the background
/// (`tabs::park`), whose widgets are built when it is first shown.
pub(crate) fn parked_session(
    viewer: &Viewer,
    document: OpenedDocument,
) -> (DocumentSession, Vec<PageShape>) {
    let shapes = shapes_of(&document);
    super::rotations::read_in_background(viewer, &document);
    let fit = FitRequest::measure(viewer);
    (
        new_session(document, None, Vec::new(), PageStack::default(), fit),
        shapes,
    )
}

fn shapes_of(document: &OpenedDocument) -> Vec<PageShape> {
    document
        .page_geometry
        .iter()
        .zip(0..)
        .map(|(geometry, page_index)| PageShape {
            width_pt: geometry.width_pt,
            height_pt: geometry.height_pt,
            turn: document.turn(page_index),
        })
        .collect()
}

/// Takes the active session out of the window, cancels its renders and
/// closes its pdfium handle. The page widgets are left to the caller.
pub(crate) fn retire_active_session(viewer: &Viewer) {
    let session = viewer.state.borrow_mut().session.take();
    if let Some(session) = session {
        cancel_renders(&session);
        close_document_in_background(session.document);
    }
}

/// Cancels every page and tile render `session` has in flight.
pub(crate) fn cancel_renders(session: &DocumentSession) {
    for active in session.active.values() {
        active.cancellation.cancel();
    }
    for active in session.active_tiles.values() {
        active.cancellation.cancel();
    }
}

/// The active session's page column and slots, taken out of it so they
/// outlive the session. Nothing when there is no session or it has no
/// column of its own.
fn take_page_widgets(viewer: &Viewer) -> (Option<PageColumn>, Vec<PageSlot>) {
    let mut state = viewer.state.borrow_mut();
    let Some(session) = state.session.as_mut() else {
        return (None, Vec::new());
    };
    match session.page_column.take() {
        Some(column) => (Some(column), std::mem::take(&mut session.pages)),
        None => (None, Vec::new()),
    }
}

/// Takes every page widget and page-navigation button off the window. A
/// parked session keeps its own (`DocumentSession::page_column`).
pub(crate) fn clear_page_widgets(viewer: &Viewer) {
    clear_page_widgets_except(viewer, None);
}

/// [`clear_page_widgets`], leaving `kept` where it is.
fn clear_page_widgets_except(viewer: &Viewer, kept: Option<&PageColumn>) {
    crate::app::selection_toolbar::dismiss(viewer);
    viewer.footer_page.set_text("");
    viewer.footer_page.set_visible(false);
    viewer.page_dimensions.set_text("");
    viewer.page_dimensions.set_visible(false);
    viewer.footer_zoom.set_visible(false);
    viewer.pointer_coordinates.set_text("");
    viewer.pointer_coordinates.set_visible(false);
    viewer.edit_panel.inspector.root.set_visible(false);
    let mut child = viewer.pages.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if kept.is_none_or(|kept| widget != *kept.pages.upcast_ref::<gtk::Widget>()) {
            viewer.pages.remove(&widget);
        }
    }
    let mut child = viewer.page_navigation.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if kept.is_none_or(|kept| widget != *kept.navigation.upcast_ref::<gtk::Widget>()) {
            viewer.page_navigation.remove(&widget);
        }
    }
}

/// A fresh session over `document`, laid out on `slots` in `page_column`.
fn new_session(
    document: OpenedDocument,
    page_column: Option<PageColumn>,
    slots: Vec<PageSlot>,
    page_stack: PageStack,
    fit: FitRequest,
) -> DocumentSession {
    let next_form_field_id = next_form_field_id(document.document_model.as_ref());
    // Past the comments the file carried: they are lifted into the model on
    // open, with ids of their own.
    let next_annotation_id = document
        .document_model
        .as_ref()
        .map_or(0, |model| model.next_annotation_id().0);
    // The handle installed below and the model beside it were read from the
    // same bytes, so pdfium's page order *is* this model's page order. A
    // preview refresh reopens with a model that is thrown away again a moment
    // later, so it re-installs this from the preserved one — see
    // `restore_edit_state`.
    let backend_pages = backend_page_order(document.document_model.as_ref());
    // Same "the model beside the handle describes the handle" reasoning as
    // `backend_pages` — but unlike it, this one is deliberately *not*
    // re-installed by `restore_edit_state`. See its field doc.
    let rendered_field_values = rendered_field_values(document.document_model.as_ref());
    DocumentSession {
        document: document.document,
        base_name: document.name,
        origin_path: document.origin_path,
        origin_stamp: document.origin_stamp,
        text_access: document.text_access,
        annotation_access: document.annotation_access,
        content_edit_access: document.content_edit_access,
        page_assembly_access: document.page_assembly_access,
        print_access: document.print_access,
        document_model: document.document_model,
        backend_pages,
        rendered_field_values,
        save_backing: document.save_backing,
        imported_sources: Vec::new(),
        base_copy_source: None,
        content_checkpoints: Default::default(),
        content_tracked: Default::default(),
        preview_content_pending: false,
        import_warning_revision: None,
        // Freshly shown: whatever is on screen right now is exactly what
        // this session's bytes came from, which for an ordinary open or a
        // disk-save reopen means it matches disk. A T-163 preview refresh
        // shows bytes that were never written anywhere, so it restores
        // this to `true` right after — see `restore_edit_state`.
        unsaved_to_disk: false,
        unsaved_base: false,
        base_breaks_signatures: false,
        edit_revision: 0,
        next_annotation_id,
        selected_annotation: None,
        next_form_field_id,
        selected_form_field: None,
        form_placement: None,
        form_field_drag: None,
        stamp_surfaces: HashMap::new(),
        placement: None,
        annotation_drag: None,
        drag_copy: Default::default(),
        content_editor: None,
        selected_image: None,
        image_drag: None,
        selected_text_block: None,
        selected_path: None,
        path_drag: None,
        content_selection: None,
        selection_gesture: None,
        rotation_drag: None,
        content_pointer: None,
        content_hover: None,
        content_hover_pointer: None,
        content_hover_turn: None,
        text_drag: None,
        physical_width: fit.available_width,
        physical_height: fit.available_height,
        scale_factor: fit.scale_factor,
        page_column,
        pages: slots,
        page_stack,
        resident: Default::default(),
        last_visible: None,
        search: None,
        next_search_id: 0,
        selection: None,
        active: HashMap::new(),
        next_render_id: 0,
        zoom: crate::app::layout::Zoom::FitWidth,
        zoom_generation: 0,
        drawing_scale: 1.0,
        guides: Default::default(),
        active_tiles: HashMap::new(),
    }
}

/// Makes `session` the active document and brings every control in line
/// with it. The page widgets must already be `session.pages`' own. A tool a
/// Home card armed is left to the caller, once the screen it lands on is
/// settled.
///
/// Bumps `session_id`, so anything captured against the previous session —
/// a note dialog, an armed signature, a drop target — is refused when it
/// lands.
pub(crate) fn install_session(viewer: &Viewer, session: DocumentSession) {
    let started = crate::app::perf::now();
    // The Organize thumbnails are pictures of the document being left — see
    // `organize::document_changed` for why a same-length document would
    // otherwise inherit them.
    crate::app::organize::document_changed(viewer);
    let page_count = session.pages.len();
    {
        let mut state = viewer.state.borrow_mut();
        state.session_id += 1;
        state.session = Some(session);
    }
    crate::app::tabs::session_installed(viewer);
    crate::app::metadata::refresh(viewer);
    // A new document invalidates the previous document's matches.
    update_search_controls(viewer);
    crate::app::annotations::update_annotation_controls(viewer);
    crate::app::content_edit::update_controls(viewer);
    crate::app::update_content_edit_controls(viewer);
    crate::app::forms::update_forms_controls(viewer);
    crate::app::sign::update_sign_controls(viewer);
    // The mode outlives the document it was armed on, so a session installed
    // while it is on has to be given the same start `set_mode` would have —
    // see `content_edit::rearm_for_session`.
    crate::app::content_edit::rearm_for_session(viewer);
    // Pages to print, and a document that permits printing them.
    crate::app::print::update_print_button(viewer, page_count > 0);
    // `save_button` was wired to the save chain from the start (see
    // `mod.rs`'s `connect_clicked`) but never got the other half of the pair
    // its own comment already describes: nothing ever flipped it back on
    // after `editor_toolbar::build_editor_toolbar`'s initial `set_sensitive
    // (false)`, so the toolbar's Save button stayed permanently greyed out —
    // saving only ever worked through the `Ctrl+S` accelerator. Same page
    // gate as `print_button` right above: there is nothing to save or print
    // with no pages on screen.
    viewer.save_button.set_sensitive(page_count > 0);
    // Same gate again: there are no pages to rasterize into images
    // either. The permission question the export also asks is left to
    // `export::begin_export`, so a restricted document still offers the
    // button and explains itself, rather than greying out in silence.
    viewer.export_button.set_sensitive(page_count > 0);
    // A document with no pages leaves the page area empty, so the mark stays
    // up — the same call the WinUI shell makes when it re-shows its empty
    // state for a pageless document.
    viewer.app_mark.set_visible(page_count == 0);
    if page_count == 0 {
        viewer.info(&tr("open-no-pages"));
    } else {
        update_viewport(viewer);
    }
    // The rail's thumbnails, after the canvas has asked for its pages: the
    // cache was emptied for another document above, or the rows are another
    // tab's coming back.
    super::rail::schedule(viewer);
    crate::app::perf::finish("session.install", started, &[("pages", page_count.into())]);
}

/// The window with no document at all: what closing the last tab leaves.
///
/// The caller has already retired the session and moved `generation` and
/// `session_id` on (`tabs::close`). This puts the page area and every
/// control back where a freshly built window has them — no annotation tool
/// or selection command, nothing to print, save, export, undo or redo — and
/// the mark back over the empty canvas.
pub(crate) fn show_no_document(viewer: &Viewer) {
    clear_page_widgets(viewer);
    crate::app::organize::document_changed(viewer);
    crate::app::annotations::update_annotation_controls(viewer);
    crate::app::metadata::refresh(viewer);
    update_search_controls(viewer);
    crate::app::content_edit::update_controls(viewer);
    crate::app::update_content_edit_controls(viewer);
    crate::app::forms::update_forms_controls(viewer);
    crate::app::sign::update_sign_controls(viewer);
    crate::app::print::update_print_button(viewer, false);
    viewer.save_button.set_sensitive(false);
    viewer.export_button.set_sensitive(false);
    viewer.undo_action.set_enabled(false);
    viewer.redo_action.set_enabled(false);
    viewer.app_mark.set_visible(true);
}

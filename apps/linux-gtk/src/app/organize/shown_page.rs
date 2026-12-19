//! Page-list edits for the page the canvas shows at an index: the page's
//! context menu's Insert blank page, Duplicate page and Delete page (issue
//! #926).
//!
//! Every one goes through [`super::command::command`], Organize's own
//! page-list funnel, so the canvas refuses exactly what the Organize grid
//! refuses, records one command (one undo step) and re-materializes the
//! preview the same way. What this module adds is the canvas's addressing:
//! a canvas index names a page through the open pdfium handle's order
//! (`DocumentSession::backend_page_id`), which a recorded page op leaves
//! behind until the refresh lands, so each operation resolves the index to
//! a `PageId` first and the id to a model position inside the funnel.
//!
//! ## How a page is copied
//!
//! The model has no copy command, and `pdf-save`'s replay writes a base page
//! once: a second page naming the same `PageOrigin::Base` is refused at the
//! save. What the save does know how to do is graft a page from a registered
//! source, which is how Add PDFs works. So a copy of a base page is recorded
//! as `ImportPages` of one page from a registered copy of the document's own
//! live base; a copy of an imported page names that page's own source; a
//! copy of a blank page is another blank page. Each keeps the page's size,
//! orientation and turn.
//!
//! The copy is of the page as the live base holds it. Unsaved content,
//! annotation and form edits live in the edit queue, keyed by the original
//! page's id, and would not come along, so [`duplicate_refusal`] asks for a
//! save first rather than produce a copy that differs from what is shown.

use std::sync::Arc;

use pdf_document::{Command, Document, ImportedDocumentId, Page, PageId, PageOrigin};

use crate::app::i18n::{tr, tr_args};
use crate::app::state::{DocumentSession, ImportedSource, Viewer};

use super::command::{apply_command, command, delete_page, model, page_list_refusal};

/// Which side of the shown page a blank page goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Before,
    After,
}

/// Why the page list cannot change from the canvas right now: Organize's
/// page-list funnel, which asks what opening Organize asks first. Insert
/// blank page asks only this.
pub(crate) fn page_edit_refusal(viewer: &Viewer) -> Option<String> {
    page_list_refusal(viewer)
}

/// Why Duplicate page is greyed: [`page_edit_refusal`], then an edit queue
/// holding anything a copy would leave out — see this module's header.
pub(crate) fn duplicate_refusal(viewer: &Viewer) -> Option<String> {
    page_edit_refusal(viewer).or_else(|| {
        let state = viewer.state.borrow();
        let model = state.session.as_ref()?.document_model.as_ref()?;
        holds_unsaved_page_edits(model).then(|| tr("page-menu-duplicate-unsaved"))
    })
}

/// Why Delete page is greyed: [`page_edit_refusal`], then the document's
/// last page.
pub(crate) fn delete_refusal(viewer: &Viewer) -> Option<String> {
    page_edit_refusal(viewer).or_else(|| {
        let state = viewer.state.borrow();
        let model = state.session.as_ref()?.document_model.as_ref()?;
        (model.pages.len() <= 1).then(|| tr("page-menu-delete-last-page"))
    })
}

/// Whether the edit queue holds an edit drawn on some page — content,
/// annotation, form field, watermark — rather than one that only adds,
/// removes, moves or turns whole pages or edits the document's metadata.
fn holds_unsaved_page_edits(model: &Document) -> bool {
    model.pending_edits.entries().iter().any(|entry| {
        !(entry.is_document_assembly_edit() || matches!(entry, Command::SetDocumentInfo { .. }))
    })
}

/// The id of the page the canvas shows at `page_index`, or a refusal.
fn shown_page_id(viewer: &Viewer, page_index: usize) -> Option<PageId> {
    let page = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.backend_page_id(page_index));
    if page.is_none() {
        viewer.refuse(&tr("organize-page-gone"));
    }
    page
}

fn position_of(document: &Document, page: PageId) -> Result<usize, String> {
    document
        .pages
        .iter()
        .position(|candidate| candidate.id == page)
        .ok_or_else(|| tr("organize-page-gone"))
}

/// Inserts a blank page with the shown page's size, orientation and turn on
/// `side` of it, as one undoable step.
pub(crate) fn insert_blank_beside_shown_page(
    viewer: &Viewer,
    page_index: usize,
    side: Side,
) -> bool {
    if let Some(refusal) = page_edit_refusal(viewer) {
        viewer.refuse(&refusal);
        return false;
    }
    let Some(page) = shown_page_id(viewer, page_index) else {
        return false;
    };
    command(viewer, |session| {
        let document = model(session)?;
        let position = position_of(document, page)?;
        let shown = document.pages[position].clone();
        let index = match side {
            Side::Before => position,
            Side::After => position + 1,
        };
        let mut insert = Command::insert_blank_page(document, index, shown.size, shown.orientation)
            .ok_or_else(|| tr("page-menu-page-ids-exhausted"))?;
        if let Command::InsertPage { page, .. } = &mut insert {
            page.rotation = shown.rotation;
        }
        if !apply_command(document, insert) {
            return Err(tr("page-menu-insert-blank-failed"));
        }
        let key = match side {
            Side::Before => "page-menu-inserted-blank-before",
            Side::After => "page-menu-inserted-blank-after",
        };
        // The shown page's number once the blank one is in.
        let number = match side {
            Side::Before => position + 2,
            Side::After => position + 1,
        };
        Ok(tr_args(key, &[("page", number.into())]))
    })
}

/// Puts a copy of the shown page right after it, as one undoable step.
pub(crate) fn duplicate_shown_page(viewer: &Viewer, page_index: usize) -> bool {
    if let Some(refusal) = duplicate_refusal(viewer) {
        viewer.refuse(&refusal);
        return false;
    }
    let Some(page) = shown_page_id(viewer, page_index) else {
        return false;
    };
    command(viewer, |session| duplicate_page(session, page))
}

/// Records the copy of `page` in `session`: the command, and the source it
/// is grafted from when the page is the document's own. See this module's
/// header.
pub(crate) fn duplicate_page(
    session: &mut DocumentSession,
    page: PageId,
) -> Result<String, String> {
    let (position, shown) = {
        let document = model(session)?;
        let position = position_of(document, page)?;
        (position, document.pages[position].clone())
    };
    let (origin, new_source) = match shown.origin {
        PageOrigin::Blank => (PageOrigin::Blank, None),
        PageOrigin::Imported { source, page_index } => {
            let document = &session
                .imported_sources
                .iter()
                .find(|candidate| candidate.id == source)
                .ok_or_else(|| tr("page-menu-duplicate-no-source"))?
                .document;
            copyable(document, page_index)?;
            (shown.origin, None)
        }
        PageOrigin::Base { page_index } => {
            let base = session
                .save_backing
                .as_ref()
                .map(|backing| Arc::clone(&backing.base))
                .ok_or_else(|| tr("write-no-save-backing"))?;
            copyable(&base, page_index)?;
            let (source, new_source) = base_copy(session, base);
            (PageOrigin::Imported { source, page_index }, new_source)
        }
    };
    let document = model(session)?;
    let id = document
        .allocate_page_id()
        .ok_or_else(|| tr("page-menu-page-ids-exhausted"))?;
    let copy = Page {
        id,
        origin,
        ..shown
    };
    let index = position + 1;
    let duplicate = if copy.origin == PageOrigin::Blank {
        Command::InsertPage {
            index,
            page: copy,
            annotations: Vec::new(),
            form_fields: Vec::new(),
        }
    } else {
        Command::ImportPages {
            index,
            pages: vec![copy],
        }
    };
    if !apply_command(document, duplicate) {
        return Err(tr("page-menu-duplicate-failed"));
    }
    if let Some((source, base)) = new_source {
        session.base_copy_source = Some((source.id, base));
        session.imported_sources.push(source);
    }
    Ok(tr_args(
        "page-menu-duplicated-page",
        &[("page", (position + 1).into())],
    ))
}

/// Refuses a page the save could not graft — a signature widget, an XFA
/// form — before anything is recorded, with the core's own reason.
fn copyable(document: &pdf_manip::LopdfDocument, page_index: u32) -> Result<(), String> {
    pdf_manip::graft_report(document, &[page_index as usize])
        .map(|_| ())
        .map_err(|error| {
            tr_args(
                "page-menu-duplicate-refused",
                &[("reason", error.to_string().into())],
            )
        })
}

/// The registered copy of `base` a duplicated base page names: the one made
/// for an earlier duplicate while `base` is still the live base, or a new
/// one, returned for the caller to register once the command has applied.
fn base_copy(
    session: &DocumentSession,
    base: Arc<pdf_manip::LopdfDocument>,
) -> (
    ImportedDocumentId,
    Option<(ImportedSource, Arc<pdf_manip::LopdfDocument>)>,
) {
    if let Some((id, copied)) = &session.base_copy_source {
        if Arc::ptr_eq(copied, &base)
            && session
                .imported_sources
                .iter()
                .any(|source| source.id == *id)
        {
            return (*id, None);
        }
    }
    let id = ImportedDocumentId(
        session
            .imported_sources
            .iter()
            .map(|source| source.id.0)
            .max()
            .map_or(0, |id| id.saturating_add(1)),
    );
    let source = ImportedSource {
        id,
        document: (*base).clone(),
        name: session.base_name.clone(),
    };
    (id, Some((source, base)))
}

/// Deletes the shown page with what is drawn on it, as one undoable step.
pub(crate) fn delete_shown_page(viewer: &Viewer, page_index: usize) -> bool {
    if let Some(refusal) = delete_refusal(viewer) {
        viewer.refuse(&refusal);
        return false;
    }
    let Some(page) = shown_page_id(viewer, page_index) else {
        return false;
    };
    let position = {
        let state = viewer.state.borrow();
        state
            .session
            .as_ref()
            .and_then(|session| session.document_model.as_ref())
            .map(|document| position_of(document, page))
    };
    match position {
        Some(Ok(position)) => delete_page(viewer, position),
        Some(Err(refusal)) => {
            viewer.refuse(&refusal);
            false
        }
        None => {
            viewer.refuse(&tr("organize-page-gone"));
            false
        }
    }
}

/// The model position of the page the canvas shows at `page_index`: what
/// Extract page… writes.
pub(crate) fn shown_page_position(viewer: &Viewer, page_index: usize) -> Option<usize> {
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let page = session.backend_page_id(page_index)?;
    position_of(session.document_model.as_ref()?, page).ok()
}

#[cfg(test)]
mod tests;

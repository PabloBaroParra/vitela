//! Extract: pulling a subset of the open document's pages out into a new PDF.
//!
//! The Organize screen's "Extract" button lands here. It is a write chain —
//! it asks for a destination, guards the overwrite, and puts PDF bytes on
//! disk through the same [`chooser`](super::chooser) and
//! [`worker`](super::worker) the other three use — with one deliberate
//! difference: **nothing is installed afterwards**. Save, Sign and Protect all
//! mean "this file is now the document you are editing", and each folds its
//! result back into the session. An extraction means the opposite. The open
//! document is untouched, the user stays on the Organize screen looking at
//! the same pages, and a new file appears somewhere else.
//!
//! ## The permission gate
//!
//! [`Viewer::text_extraction_refusal`] — `/P` bit 5, whose text in PDF 1.7
//! table 22 is "copy or otherwise extract text **and graphics** from the
//! document". Lifting a page's content into another file is exactly that, and
//! this repository has already settled the question in that direction twice:
//! `pdf_manip::open_import_source_from_bytes` gates an *import* on the same
//! bit (`docs/batch-pdf-assembly.md`, "Progreso de las fuentes cifradas"),
//! and `export` gates a page raster on it. The bit's name says *text* because
//! text extraction was its first caller, not because it is narrower than the
//! operation.
//!
//! Deliberately **not** `page_assembly_refusal`. Bit 11 governs assembling
//! *this* document — inserting, rotating or deleting its pages — and an
//! extraction changes nothing about the open document at all. Asking it would
//! invent a restriction on a file that granted copying and withheld assembly,
//! which is a perfectly ordinary combination.
//!
//! [`Viewer::full_rewrite_refusal`] is asked as well, and for a reason that is
//! not about permission: a new file with a different page set can only come
//! from the full-rewrite writer, and an encrypted document opened with one of
//! its two passwords cannot be re-encrypted at all. Asked here rather than
//! discovered by the worker, so the user meets it before choosing a
//! destination rather than after.
//!
//! ## How this splits
//!
//! The cut `export` makes, for the same reason. This file owns the chain —
//! the gates, the request, the destination. [`options`] owns the rules the
//! dialog enforces, as plain functions with no widget in sight. [`dialog`]
//! owns the widgets that ask. [`worker`] owns everything after the
//! destination is settled.

mod dialog;
mod options;
mod worker;

use std::path::PathBuf;
use std::rc::Rc;

use gtk::ApplicationWindow;
use pdf_document::Document;

use super::chooser::choose_destination;
use super::EXTRACT;
use crate::app::i18n::tr;
use crate::app::state::{ImportedSource, SaveBacking, Viewer};

/// The snapshot an extraction carries from the live session onto the worker
/// thread.
///
/// Every field is owned: the worker outlives the borrow it was built from,
/// and `document` is a **clone** of the session's model precisely so that
/// pruning it to the chosen pages cannot touch what the user is still
/// editing — including their undo history, which the pruning writes to.
struct ExtractRequest {
    document: Document,
    backing: SaveBacking,
    sources: Vec<ImportedSource>,
    /// Zero-based page indices, ascending and deduplicated.
    pages: Vec<u32>,
    /// Whether the document this was extracted from carries a signature — the
    /// one thing the completion message has to add. See
    /// [`options::extract_summary`] for why it is a sentence afterwards
    /// rather than a modal before.
    signed: bool,
}

/// Opens the Extract dialog, or says why it cannot.
pub(crate) fn begin_extract(window: &ApplicationWindow, viewer: &Viewer) {
    if !crate::app::content_edit::editor::commit_open_retype(viewer) {
        return;
    }
    if let Some(refusal) = viewer.text_extraction_refusal() {
        viewer.refuse(&refusal);
        return;
    }
    if let Some(refusal) = viewer.full_rewrite_refusal() {
        viewer.refuse(&refusal);
        return;
    }

    let Some(total_pages) = ({
        let state = viewer.state.borrow();
        state
            .session
            .as_ref()
            .and_then(|session| session.document_model.as_ref())
            .map(|document| document.pages.len() as u32)
    }) else {
        viewer.refuse(&tr("extract-no-document"));
        return;
    };
    if total_pages == 0 {
        viewer.refuse(&tr("extract-no-pages"));
        return;
    }

    // The selection was made against this document; extracting it from
    // whichever tab is active by the time the chooser answers is refused.
    let bound = crate::app::tabs::bind_active(viewer);
    dialog::prompt_for_pages(
        window,
        total_pages,
        {
            let viewer = viewer.clone();
            move || viewer.info(&EXTRACT.cancelled())
        },
        {
            let viewer = viewer.clone();
            move |window, pages| {
                let viewer = viewer.clone();
                choose_destination(
                    window,
                    &viewer.clone(),
                    EXTRACT,
                    Rc::new(move |_window, viewer, destination| {
                        if bound.ensure_active_or_report(viewer) {
                            extract_to(viewer, pages.clone(), destination);
                        }
                    }),
                );
            }
        },
    );
}

/// Why extracting pages is refused right now, or `None` when it may start:
/// the gates [`begin_extract`] asks, in its order. The page's context menu
/// greys its Extract page… with this.
pub(crate) fn extract_refusal(viewer: &Viewer) -> Option<String> {
    viewer
        .text_extraction_refusal()
        .or_else(|| viewer.full_rewrite_refusal())
}

/// Extracts the one page at model position `page` into a new PDF: the page's
/// context menu. Extract's own chain without its page-range dialog — the
/// page is already chosen — so the same gates, chooser and worker.
pub(crate) fn begin_extract_page(window: &ApplicationWindow, viewer: &Viewer, page: usize) {
    if !crate::app::content_edit::editor::commit_open_retype(viewer) {
        return;
    }
    if let Some(refusal) = extract_refusal(viewer) {
        viewer.refuse(&refusal);
        return;
    }
    let Ok(page) = u32::try_from(page) else {
        viewer.refuse(&tr("extract-document-changed"));
        return;
    };
    let bound = crate::app::tabs::bind_active(viewer);
    choose_destination(
        window,
        viewer,
        EXTRACT,
        Rc::new(move |_window, viewer, destination| {
            if bound.ensure_active_or_report(viewer) {
                extract_to(viewer, vec![page], destination);
            }
        }),
    );
}

/// Bundles what the worker needs out of the live session and hands it over,
/// or reports why the session can no longer answer for it.
///
/// Read under one borrow and cloned out of it, the way `save::save_current_to`
/// does: the dialog and the file chooser are both asynchronous, so everything
/// this reads may have been replaced since the user pressed Extract.
fn extract_to(viewer: &Viewer, pages: Vec<u32>, destination: PathBuf) {
    let request = {
        let state = viewer.state.borrow();
        let Some(session) = state.session.as_ref() else {
            viewer.refuse(&tr("extract-no-document"));
            return;
        };
        let Some(document) = session.document_model.clone() else {
            viewer.refuse(&tr("extract-not-editable"));
            return;
        };
        let Some(backing) = session.save_backing.clone() else {
            viewer.refuse(&tr("write-no-save-backing"));
            return;
        };
        // The selection was parsed against the page count the dialog opened
        // on. A delete landing while the chooser was up would leave it naming
        // a page that is gone, and `Command::remove_pages` would refuse
        // mid-prune with a message about runs rather than about pages.
        if pages
            .iter()
            .any(|&page| page as usize >= document.pages.len())
        {
            viewer.refuse(&tr("extract-document-changed"));
            return;
        }
        ExtractRequest {
            signed: pdf_manip::document_has_signatures(&backing.base),
            document,
            backing,
            sources: session.imported_sources.clone(),
            pages,
        }
    };

    worker::spawn_extract(viewer, request, destination);
}

#[cfg(test)]
mod tests {
    use gtk::prelude::*;
    use pdf_document::{Document, Orientation, Page, PageId, PageSize};

    use super::begin_extract;
    use crate::app::state::TextAccess;
    use crate::app::test_fixtures::{model_session, one_password_security};
    use crate::app::ui_tests::built_ui;

    fn a_document_of(pages: u32) -> Document {
        Document::with_pages(
            (0..pages)
                .map(|id| Page::blank(PageId(id), PageSize::A4, Orientation::Portrait))
                .collect(),
        )
    }

    /// The gate a cold start hits. The path through `begin_extract` must say
    /// so rather than open a dialog offering to extract from nothing.
    #[gtk::test]
    fn gtk_ui_extracting_without_an_open_document_is_refused() {
        let built = built_ui();

        begin_extract(&built.window, &built.viewer);

        assert_eq!(
            built.viewer.last_said().as_str(),
            "Open a PDF before extracting pages from it."
        );

        built.window.close();
    }

    /// `/P` bit 5 withheld: refused with the same sentence search, the
    /// selection clipboard and the image export use, before a dialog exists.
    #[gtk::test]
    fn gtk_ui_a_document_that_forbids_extraction_has_no_pages_pulled_out_of_it() {
        let built = built_ui();
        let mut session = model_session(a_document_of(3));
        session.text_access = TextAccess::Forbidden;
        built.viewer.state.borrow_mut().session = Some(session);

        begin_extract(&built.window, &built.viewer);

        assert_eq!(
            built.viewer.last_said().as_str(),
            TextAccess::Forbidden
                .refusal()
                .expect("a forbidden document refuses")
        );

        built.window.close();
    }

    /// The second gate, and a different question: this document permits
    /// copying, but it was opened with one of its two passwords, so the
    /// rewrite an extraction needs could never reproduce its encryption.
    /// Asked before the dialog rather than discovered by the worker.
    #[gtk::test]
    fn gtk_ui_a_document_that_cannot_be_rewritten_is_refused_before_the_dialog() {
        let built = built_ui();
        let mut document = a_document_of(3);
        document.security = Some(one_password_security());
        built.viewer.state.borrow_mut().session = Some(model_session(document));

        let refusal = built
            .viewer
            .full_rewrite_refusal()
            .expect("a one-password document cannot be rewritten");
        begin_extract(&built.window, &built.viewer);

        assert_eq!(built.viewer.last_said().as_str(), refusal);

        built.window.close();
    }

    /// An open document with no pages has nothing to pull out, and the
    /// refusal has to distinguish that from "no document at all".
    #[gtk::test]
    fn gtk_ui_a_document_with_no_pages_says_so_rather_than_asking_for_a_destination() {
        let built = built_ui();
        built.viewer.state.borrow_mut().session = Some(model_session(Document::blank()));

        begin_extract(&built.window, &built.viewer);

        assert_eq!(
            built.viewer.last_said().as_str(),
            "This document has no pages to extract."
        );

        built.window.close();
    }
}

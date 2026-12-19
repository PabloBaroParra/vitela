//! Flatten annotations into a copy (#916): a new PDF in which the open
//! session's annotations are part of the page content.
//!
//! A write chain shaped like [`extract`](super::extract): it names a
//! destination through the shared [`chooser`](super::chooser), guards the
//! overwrite, and writes a **new** file while the session the user is
//! looking at stays exactly as it was — no undo step, no unsaved mark, the
//! tab on the same file. What is flattened is the live session, unsaved
//! edits included (`pdf_save::flattened_copy`).
//!
//! ## The gates
//!
//! [`pdf_save::flatten_refusal`] is the core's own, cheap enough to ask
//! before the chooser opens: `/P` bits 4 and 6 (the copy changes both the
//! page content and the annotations, and keeps the document's protection),
//! then the full-rewrite blocker Extract and Split also ask. Its answer is
//! spoken in words the viewer already uses for those gates
//! ([`options::refusal_text`]).
//!
//! A document with nothing to flatten is not refused: whether there is
//! anything is only known once the core has read the pages, so the copy is
//! written and the status line says it held no annotations to flatten.
//!
//! ## How this splits
//!
//! This file owns the chain — gates, destination, the snapshot. [`options`]
//! owns what it says, as plain functions. [`worker`] owns everything after
//! the destination is settled.

mod options;
mod worker;

use std::path::PathBuf;
use std::rc::Rc;

use gtk::ApplicationWindow;
use pdf_document::Document;

use super::chooser::choose_destination_named;
use super::FLATTEN;
use crate::app::i18n::tr;
use crate::app::state::{ImportedSource, SaveBacking, Viewer};

/// The snapshot a flatten carries from the live session onto the worker
/// thread. Every field is owned: the worker outlives the borrow it was built
/// from.
struct FlattenRequest {
    document: Document,
    backing: SaveBacking,
    sources: Vec<ImportedSource>,
}

/// Why the open document cannot be flattened, or `None` when it can (or
/// when no document is open — each caller says that in its own words).
pub(crate) fn flatten_refusal(viewer: &Viewer) -> Option<String> {
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let Some(document) = session.document_model.as_ref() else {
        return Some(tr("flatten-not-editable"));
    };
    pdf_save::flatten_refusal(document)
        .map(|error| options::refusal_text(&error, document.security.as_ref()))
}

/// Asks where to write the flattened copy, or says why it cannot.
pub(crate) fn begin_flatten(window: &ApplicationWindow, viewer: &Viewer) {
    if !crate::app::content_edit::editor::commit_open_retype(viewer) {
        return;
    }
    let Some((folder, name)) = suggestion(viewer) else {
        viewer.refuse(&tr("flatten-no-document"));
        return;
    };
    if let Some(refusal) = flatten_refusal(viewer) {
        viewer.refuse(&refusal);
        return;
    }

    // The copy is of this document; flattening whichever tab is active by
    // the time the chooser answers is refused.
    let bound = crate::app::tabs::bind_active(viewer);
    choose_destination_named(
        window,
        viewer,
        FLATTEN,
        folder.as_deref(),
        &name,
        Rc::new(move |_window, viewer, destination| {
            if bound.ensure_active_or_report(viewer) {
                flatten_to(viewer, destination);
            }
        }),
    );
}

/// The folder the document came from, if any, and the copy's suggested name.
fn suggestion(viewer: &Viewer) -> Option<(Option<PathBuf>, String)> {
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let folder = session
        .origin_path
        .as_deref()
        .and_then(|path| path.parent())
        .map(std::path::Path::to_path_buf);
    let stem = pdf_save::document_file_stem(&session.base_name);
    Some((folder, options::suggested_file_name(stem)))
}

/// Bundles what the worker needs out of the live session and hands it over,
/// or reports why the session can no longer answer for it.
///
/// Read under one borrow and cloned out of it, as `extract::extract_to`
/// does: the chooser is asynchronous, so anything this reads may have been
/// replaced since the user asked.
fn flatten_to(viewer: &Viewer, destination: PathBuf) {
    let request = {
        let state = viewer.state.borrow();
        let Some(session) = state.session.as_ref() else {
            viewer.refuse(&tr("flatten-no-document"));
            return;
        };
        let Some(document) = session.document_model.clone() else {
            viewer.refuse(&tr("flatten-not-editable"));
            return;
        };
        let Some(backing) = session.save_backing.clone() else {
            viewer.refuse(&tr("write-no-save-backing"));
            return;
        };
        FlattenRequest {
            document,
            backing,
            sources: session.imported_sources.clone(),
        }
    };
    worker::spawn_flatten(viewer, request, destination);
}

#[cfg(test)]
mod tests {
    use pdf_document::{Credential, Document, Orientation, Page, PageId, PageSize, Permissions};

    use super::begin_flatten;
    use crate::app::test_fixtures::{model_session, one_password_security};
    use crate::app::ui_tests::built_ui;

    fn one_page() -> Document {
        Document::with_pages(vec![Page::blank(
            PageId(0),
            PageSize::A4,
            Orientation::Portrait,
        )])
    }

    /// The refusal `begin_flatten` says for a session over `document`, with
    /// no chooser opened.
    fn refused(document: Option<Document>) -> String {
        let built = built_ui();
        if let Some(document) = document {
            built.viewer.state.borrow_mut().session = Some(model_session(document));
        }
        begin_flatten(&built.window, &built.viewer);
        let said = built.viewer.last_said().to_string();
        assert_eq!(built.viewer.blocking_prompts.get(), 0, "no chooser opened");
        built.viewer.state.borrow_mut().session = None;
        gtk::prelude::GtkWindowExt::close(&built.window);
        said
    }

    #[gtk::test]
    fn gtk_ui_flattening_without_an_open_document_is_refused() {
        assert_eq!(
            refused(None),
            "Open a PDF before flattening its annotations."
        );
    }

    /// Opened with one of its two passwords: the rewrite could never
    /// reproduce the encryption, refused in Extract's words before a chooser.
    #[gtk::test]
    fn gtk_ui_a_document_that_cannot_be_rewritten_is_refused_before_the_chooser() {
        let mut document = one_page();
        document.security = Some(one_password_security());
        assert_eq!(
            refused(Some(document)),
            crate::app::state::rewrite_refusal(pdf_save::RewriteBlocker::IncompleteCredentials)
        );
    }

    /// `/P` bit 6 withheld: the copy would change the annotations.
    #[gtk::test]
    fn gtk_ui_a_document_that_forbids_annotation_changes_is_refused() {
        let mut document = one_page();
        document.security = Some(pdf_document::SecurityContext {
            permissions: Permissions(0xFFFF_FFFC & !(1 << 5)),
            credential: Credential::User,
            ..one_password_security()
        });
        assert_eq!(
            refused(Some(document)),
            "This document does not permit annotation changes."
        );
    }
}

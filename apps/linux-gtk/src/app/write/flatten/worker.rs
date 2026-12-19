//! Everything a flatten does once the destination is settled: the core's
//! flattened copy, the same written-bytes check a Save runs, and the write.
//!
//! Like [`extract`](super::super::extract)'s worker, and for its reason, this
//! borrows the byte machinery of `write::worker` and none of its installing:
//! the copy is a second file, and the session the user is looking at stays
//! as it was — no reopen, no undo step, no unsaved mark. Nor is there a
//! staleness guard: nothing is installed, so the result — the file, or why
//! it could not be written — is always reported. The tab itself is held
//! while it runs (`tabs::JobGuard`).

use std::path::{Path, PathBuf};

use gtk::{gio, glib};
use pdf_save::FlattenReport;

use super::super::worker::{atomic_write, save_worker_result, validate_written_bytes};
use super::super::{imported_sources, FLATTEN};
use super::options;
use super::FlattenRequest;
use crate::app::state::Viewer;

/// What a finished flatten has to say.
struct Written {
    report: FlattenReport,
    signed: bool,
}

/// Writes the flattened copy on a worker thread and reports the result.
pub(super) fn spawn_flatten(viewer: &Viewer, request: FlattenRequest, destination: PathBuf) {
    viewer.info(&FLATTEN.busy());
    let shown = destination.clone();
    let job = crate::app::tabs::JobGuard::hold(viewer);
    glib::spawn_future_local({
        let viewer = viewer.clone();
        async move {
            let result = gio::spawn_blocking(move || write_flattened(request, &destination)).await;
            drop(job);
            match save_worker_result(result) {
                Ok(written) => viewer.success(&options::flatten_summary(
                    &written.report,
                    &shown,
                    written.signed,
                )),
                Err(error) => viewer.fail(&FLATTEN.failed(&error)),
            }
        }
    });
}

/// Builds the copy from the snapshot, checks it opens with the session's
/// pages, and puts it on disk.
///
/// The copy keeps the document's protection (`pdf_save::flattened_copy`
/// saves with `SaveIntent::Default`), so it is checked with the password the
/// session was opened with.
fn write_flattened(request: FlattenRequest, destination: &Path) -> Result<Written, String> {
    let FlattenRequest {
        document,
        backing,
        sources,
    } = request;
    let source_refs = imported_sources(&sources);
    let copy = pdf_save::flattened_copy(pdf_save::SaveSource {
        document: &document,
        base: &backing.base,
        original_bytes: Some(&backing.original_bytes),
        imported_sources: pdf_save::ImportedSources::new(&source_refs),
    })
    .map_err(|error| error.to_string())?;
    validate_written_bytes(&copy.bytes, backing.password.as_deref(), &document)?;
    atomic_write(destination, &copy.bytes)?;
    Ok(Written {
        report: copy.report,
        signed: copy.signed,
    })
}

#[cfg(test)]
mod tests {
    use pdf_document::Command;

    use super::super::flatten_to;
    use crate::app::document::SAMPLE_PDF;
    use crate::app::test_fixtures::a_highlight;
    use crate::app::test_support::{wait_until, FileDocument};

    /// The `/Subtype` of every annotation left on every page of `path`.
    fn annotation_subtypes(path: &std::path::Path) -> Vec<String> {
        let document = lopdf::Document::load(path).expect("the copy must load");
        let mut subtypes = Vec::new();
        for page in document.get_pages().into_values() {
            for annotation in document.get_page_annotations(page).unwrap_or_default() {
                if let Ok(subtype) = annotation.get(b"Subtype").and_then(|s| s.as_name()) {
                    subtypes.push(String::from_utf8_lossy(subtype).into_owned());
                }
            }
        }
        subtypes
    }

    /// End to end: an unsaved highlight in the live session is flattened
    /// into a new file, and the session — its pending edit, its unsaved mark,
    /// its file — is exactly as it was.
    #[gtk::test]
    fn gtk_ui_a_flattened_copy_is_written_and_the_session_is_left_alone() {
        let file = FileDocument::new("flatten");
        let source = file.open_file();
        let viewer = &file.built.viewer;
        let pending = {
            let mut state = viewer.state.borrow_mut();
            let session = state.session.as_mut().expect("a session");
            let document = session.document_model.as_mut().expect("an editable model");
            let page = document.pages[0].id;
            let mut log = std::mem::take(&mut document.pending_edits);
            assert!(log.apply(document, Command::AddAnnotation(a_highlight(9_001, page))));
            document.pending_edits = log;
            session.unsaved_to_disk = true;
            document.pending_edits.undo_depth()
        };
        let destination = file.folder.join("report-flattened.pdf");

        flatten_to(viewer, destination.clone());
        let busy = super::super::super::FLATTEN.busy();
        assert!(wait_until(|| file.status() != busy), "the flatten finished");

        assert!(file.said("Flattened "), "said: {}", file.status());
        assert!(
            !annotation_subtypes(&destination).contains(&"Highlight".to_owned()),
            "the highlight is part of the page, not an annotation"
        );
        assert_eq!(std::fs::read(&source).expect("read the source"), SAMPLE_PDF);
        let state = viewer.state.borrow();
        let session = state.session.as_ref().expect("still open");
        assert_eq!(session.origin_path.as_deref(), Some(source.as_path()));
        assert!(
            session.unsaved_to_disk,
            "the session keeps its own unsaved mark"
        );
        assert_eq!(
            session
                .document_model
                .as_ref()
                .map(|document| document.pending_edits.undo_depth()),
            Some(pending),
            "no step is recorded"
        );
        drop(state);
        assert_eq!(file.tab_count(), 1);
    }
}

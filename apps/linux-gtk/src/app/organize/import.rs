use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use gtk::prelude::*;
use gtk::{
    gio, glib, AlertDialog, ApplicationWindow, Box as GtkBox, Button, FileDialog, FileFilter,
    Label, Orientation, PasswordEntry, Window,
};
use pdf_document::{Command, ImportedDocumentId, Page, PageId};

use crate::app::dialog::{action_row, close_on_escape, Primary};
use crate::app::i18n::{tr, tr_args};
use crate::app::state::{ImportedSource, SessionToken, Viewer};

use super::command::{apply_command, command, model};
use super::grid::fill_grid;
use super::NO_DOCUMENT;

const IMPORT_CANCELLED: &str = "organize-import-cancelled";

#[derive(Clone)]
struct PreparedImport {
    sources: Vec<ImportedSource>,
    pages: Vec<Page>,
    warnings: Vec<String>,
}

struct ImportRequest {
    paths: Vec<PathBuf>,
    passwords: HashMap<PathBuf, String>,
    token: SessionToken,
    first_source_id: u64,
    first_page_id: PageId,
    cancellation: Arc<AtomicBool>,
}

enum PrepareError {
    Cancelled,
    PasswordRequired { path: PathBuf, name: String },
    Failed(String),
}

#[derive(Clone, Copy)]
struct ImportProgress {
    completed: usize,
    total: usize,
}

pub(crate) fn show_chooser(window: &ApplicationWindow, viewer: &Viewer) {
    if let Some(refusal) = import_refusal(viewer) {
        viewer.refuse(&refusal);
        return;
    }
    let filter = FileFilter::new();
    filter.set_name(Some(&tr("organize-import-filter")));
    filter.add_mime_type("application/pdf");
    filter.add_pattern("*.pdf");
    filter.add_pattern("*.PDF");
    let chooser = FileDialog::builder()
        .title(tr("organize-import-chooser-title"))
        .accept_label(tr("organize-import-accept"))
        .default_filter(&filter)
        .build();
    // Held until the answer is in, and bound to the tab it is for —
    // see `tabs::ChooserScope`.
    let scope = crate::app::tabs::ChooserScope::for_active(viewer);
    chooser.open_multiple(Some(window), None::<&gio::Cancellable>, {
        let window = window.clone();
        let viewer = viewer.clone();
        move |result| {
            if !scope.settle(&viewer) {
                return;
            }
            let Ok(files) = result else {
                viewer.info(&tr(IMPORT_CANCELLED));
                return;
            };
            let paths: Result<Vec<_>, _> = (0..files.n_items())
                .map(|index| {
                    files
                        .item(index)
                        .and_then(|item| item.downcast::<gio::File>().ok())
                        .and_then(|file| file.path())
                        .ok_or("organize-import-not-local")
                })
                .collect();
            match paths {
                Ok(paths) if !paths.is_empty() => start(window.clone(), viewer.clone(), paths),
                Ok(_) => viewer.info(&tr(IMPORT_CANCELLED)),
                Err(key) => viewer.refuse(&tr(key)),
            }
        }
    });
}

pub(super) fn cancel(viewer: &Viewer) {
    let (cancellation, dialog) = {
        let mut state = viewer.state.borrow_mut();
        (
            state.import_cancellation.take(),
            state.import_password_dialog.take(),
        )
    };
    if let Some(cancellation) = cancellation {
        cancellation.store(true, Ordering::Release);
    }
    if let Some(dialog) = dialog {
        dialog.destroy();
    }
    finish(viewer);
    viewer.info(&tr(IMPORT_CANCELLED));
}

pub(crate) fn import_refusal(viewer: &Viewer) -> Option<String> {
    viewer
        .content_edit_refusal()
        .or_else(|| viewer.page_assembly_refusal())
        .or_else(|| viewer.full_rewrite_refusal())
}

fn start(window: ApplicationWindow, viewer: Viewer, paths: Vec<PathBuf>) {
    let Some((token, first_source_id, first_page_id)) = import_ids(&viewer) else {
        viewer.refuse(&tr(NO_DOCUMENT));
        return;
    };
    let cancellation = Arc::new(AtomicBool::new(false));
    let (previous, previous_dialog) = {
        let mut state = viewer.state.borrow_mut();
        (
            state.import_cancellation.replace(cancellation.clone()),
            state.import_password_dialog.take(),
        )
    };
    if let Some(previous) = previous {
        previous.store(true, Ordering::Release);
    }
    if let Some(dialog) = previous_dialog {
        dialog.destroy();
    }
    set_running(&viewer, paths.len());
    run(
        window,
        viewer,
        ImportRequest {
            paths,
            passwords: HashMap::new(),
            token,
            first_source_id,
            first_page_id,
            cancellation,
        },
    );
}

fn run(window: ApplicationWindow, viewer: Viewer, request: ImportRequest) {
    let (sender, receiver) = std::sync::mpsc::channel();
    let paths = request.paths.clone();
    let passwords = request.passwords.clone();
    let first_source_id = request.first_source_id;
    let first_page_id = request.first_page_id;
    let cancellation = request.cancellation.clone();
    let worker = gio::spawn_blocking(move || {
        prepare(
            paths,
            &passwords,
            first_source_id,
            first_page_id,
            &cancellation,
            |progress| {
                let _ = sender.send(progress);
            },
        )
    });
    let progress_source = glib::timeout_add_local(std::time::Duration::from_millis(50), {
        let viewer = viewer.clone();
        move || {
            for progress in receiver.try_iter() {
                update_progress(&viewer, progress);
            }
            if viewer.state.borrow().import_cancellation.is_some() {
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        }
    });
    glib::spawn_future_local(async move {
        let result = worker.await;
        progress_source.remove();
        match result {
            Ok(Ok(prepared)) if current(&viewer, &request) => {
                finish(&viewer);
                if prepared.warnings.is_empty() {
                    apply(&viewer, request.token, prepared);
                } else {
                    confirm(&window, &viewer, request.token, prepared);
                }
            }
            Ok(Err(PrepareError::PasswordRequired { path, name }))
                if current(&viewer, &request) =>
            {
                prompt_for_password(&window, &viewer, request, path, name);
            }
            Ok(Err(PrepareError::Cancelled)) => cancelled(&viewer),
            Ok(Err(PrepareError::Failed(error))) if current(&viewer, &request) => {
                finish(&viewer);
                viewer.fail(&error);
            }
            Err(_) if current(&viewer, &request) => {
                finish(&viewer);
                viewer.fail(&tr("organize-import-worker-stopped"));
            }
            _ => finish_if_owned(&viewer, &request.cancellation),
        }
    });
}

fn import_ids(viewer: &Viewer) -> Option<(SessionToken, u64, PageId)> {
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    // A session with no editable model has nothing to import into, and
    // `start` turns the `None` into the "open a PDF first" refusal.
    let document = session.document_model.as_ref()?;
    let next_source_id = session
        .imported_sources
        .iter()
        .map(|source| source.id.0)
        .max()
        .map_or(0, |id| id.saturating_add(1));
    // The model's own cursor, NOT one past the highest id in `document.pages`.
    // After a delete that maximum drops below ids `save_backing.base` still
    // owns, and an imported page wearing one of them makes every later save
    // fail with "page origin changed for an existing PageId". The document is
    // asked rather than told because it is the only thing that knows which
    // ids are already spent — see `Document::allocate_page_ids`.
    //
    // Read, not taken: the pages are minted on the worker thread below, out
    // of the document's reach. Applying the resulting `ImportPages` is what
    // spends the run.
    let next_page_id = document.next_page_id()?;
    Some((
        SessionToken {
            generation: state.generation,
            edit_revision: session.edit_revision,
        },
        next_source_id,
        next_page_id,
    ))
}

fn prepare(
    paths: Vec<PathBuf>,
    passwords: &HashMap<PathBuf, String>,
    first_source_id: u64,
    first_page_id: PageId,
    cancellation: &AtomicBool,
    mut report: impl FnMut(ImportProgress),
) -> Result<PreparedImport, PrepareError> {
    let total = paths.len();
    let mut sources = Vec::with_capacity(total);
    let mut pages = Vec::new();
    let mut warnings = Vec::new();
    let mut next_page_id = first_page_id.0;

    report(ImportProgress {
        completed: 0,
        total,
    });
    for (offset, path) in paths.into_iter().enumerate() {
        check_cancelled(cancellation)?;
        let source_id = first_source_id
            .checked_add(offset as u64)
            .ok_or_else(|| failed("organize-import-source-ids-exhausted"))?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .map_or_else(|| tr("organize-import-unnamed"), str::to_owned);
        let bytes = std::fs::read(&path).map_err(|error| source_failed(&name, error))?;
        check_cancelled(cancellation)?;
        let password = passwords.get(&path).map(String::as_str);
        // The source's own copy permission is the core's rule, not this
        // shell's: `open_import_source_from_bytes` refuses a PDF that forbids
        // extracting its content before it decrypts a single page.
        let (document, _) = match pdf_manip::open_import_source_from_bytes(&bytes, password) {
            Ok(opened) => opened,
            Err(pdf_manip::ManipError::WrongPassword | pdf_manip::ManipError::PasswordRequired) => {
                return Err(PrepareError::PasswordRequired { path, name });
            }
            Err(pdf_manip::ManipError::SourceForbidsCopying) => {
                return Err(named_failure("organize-import-no-copying", &name));
            }
            Err(error) => return Err(source_failed(&name, error)),
        };
        check_cancelled(cancellation)?;
        let selected: Vec<usize> = (0..document.page_count()).collect();
        if selected.is_empty() {
            return Err(named_failure("organize-import-no-pages", &name));
        }
        let graft = pdf_manip::graft_report(&document, &selected)
            .map_err(|error| source_failed(&name, error))?;
        warnings.extend(
            graft
                .warnings()
                .iter()
                .map(|warning| format!("{name}: {warning}")),
        );
        check_cancelled(cancellation)?;
        let imported = pdf_save::imported_pages_from_lopdf(
            &document,
            ImportedDocumentId(source_id),
            PageId(next_page_id),
        )
        .map_err(|error| source_failed(&name, error))?;
        let imported_count =
            u32::try_from(imported.len()).map_err(|_| failed("organize-import-too-many-pages"))?;
        next_page_id = next_page_id
            .checked_add(imported_count)
            .ok_or_else(|| failed("organize-import-page-ids-exhausted"))?;
        pages.extend(imported);
        sources.push(ImportedSource {
            id: ImportedDocumentId(source_id),
            document,
            name,
        });
        report(ImportProgress {
            completed: offset + 1,
            total,
        });
    }
    Ok(PreparedImport {
        sources,
        pages,
        warnings,
    })
}

fn check_cancelled(cancellation: &AtomicBool) -> Result<(), PrepareError> {
    if cancellation.load(Ordering::Acquire) {
        Err(PrepareError::Cancelled)
    } else {
        Ok(())
    }
}

// The three below render on the import worker, not the GTK thread. That is
// the same language: each thread picks it from the same locale environment
// (`i18n` module doc), and tests speak English on every thread.

/// A failure that names no source: message `key`.
fn failed(key: &str) -> PrepareError {
    PrepareError::Failed(tr(key))
}

/// A failure about source `name`: message `key`.
fn named_failure(key: &str, name: &str) -> PrepareError {
    PrepareError::Failed(tr_args(key, &[("name", name.into())]))
}

/// Source `name` could not be read or converted; `error` stays verbatim.
fn source_failed(name: &str, error: impl std::fmt::Display) -> PrepareError {
    PrepareError::Failed(tr_args(
        "organize-import-failed",
        &[("name", name.into()), ("error", error.to_string().into())],
    ))
}

fn current(viewer: &Viewer, request: &ImportRequest) -> bool {
    !request.cancellation.load(Ordering::Acquire)
        && viewer
            .state
            .borrow()
            .import_cancellation
            .as_ref()
            .is_some_and(|active| Arc::ptr_eq(active, &request.cancellation))
        && token_matches(viewer, request.token)
}

fn set_running(viewer: &Viewer, total: usize) {
    viewer.organize.add_pdfs_button.set_sensitive(false);
    viewer.organize.import_progress.set_fraction(0.0);
    viewer
        .organize
        .import_progress
        .set_text(Some(&progress_text(ImportProgress {
            completed: 0,
            total,
        })));
    viewer.organize.import_progress.set_show_text(true);
    viewer.organize.import_progress.set_visible(true);
    viewer.organize.cancel_import_button.set_visible(true);
    viewer.info(&tr("organize-import-checking"));
}

fn update_progress(viewer: &Viewer, progress: ImportProgress) {
    if viewer.state.borrow().import_cancellation.is_none() {
        return;
    }
    let fraction = if progress.total == 0 {
        0.0
    } else {
        progress.completed as f64 / progress.total as f64
    };
    viewer.organize.import_progress.set_fraction(fraction);
    viewer
        .organize
        .import_progress
        .set_text(Some(&progress_text(progress)));
}

fn progress_text(progress: ImportProgress) -> String {
    tr_args(
        "organize-import-progress",
        &[
            ("completed", progress.completed.into()),
            ("total", progress.total.into()),
        ],
    )
}

fn finish(viewer: &Viewer) {
    viewer.state.borrow_mut().import_cancellation = None;
    viewer.organize.add_pdfs_button.set_sensitive(true);
    viewer.organize.import_progress.set_visible(false);
    viewer.organize.cancel_import_button.set_visible(false);
}

pub(super) fn document_changed(viewer: &Viewer) {
    let (cancellation, dialog) = {
        let mut state = viewer.state.borrow_mut();
        (
            state.import_cancellation.take(),
            state.import_password_dialog.take(),
        )
    };
    if let Some(cancellation) = cancellation {
        cancellation.store(true, Ordering::Release);
    }
    if let Some(dialog) = dialog {
        dialog.destroy();
    }
    viewer.organize.add_pdfs_button.set_sensitive(true);
    viewer.organize.import_progress.set_visible(false);
    viewer.organize.cancel_import_button.set_visible(false);
}

fn finish_if_owned(viewer: &Viewer, cancellation: &Arc<AtomicBool>) {
    let owned = viewer
        .state
        .borrow()
        .import_cancellation
        .as_ref()
        .is_some_and(|active| Arc::ptr_eq(active, cancellation));
    if owned {
        finish(viewer);
    }
}

fn cancelled(viewer: &Viewer) {
    finish(viewer);
    viewer.info(&tr(IMPORT_CANCELLED));
}

fn prompt_for_password(
    window: &ApplicationWindow,
    viewer: &Viewer,
    request: ImportRequest,
    path: PathBuf,
    name: String,
) {
    let content = GtkBox::new(Orientation::Vertical, 8);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.set_margin_start(12);
    content.set_margin_end(12);
    let dialog = Window::builder()
        .transient_for(window)
        .modal(true)
        .title(tr("organize-import-password-title"))
        .child(&content)
        .build();
    let prompt = Label::new(Some(&tr_args(
        "organize-import-password-prompt",
        &[("name", name.as_str().into())],
    )));
    prompt.set_xalign(0.0);
    let password_entry = PasswordEntry::builder().show_peek_icon(true).build();
    let error = Label::new(None);
    error.set_xalign(0.0);
    if request.passwords.contains_key(&path) {
        error.set_text(&tr("organize-import-password-wrong"));
    }
    let cancel_button = Button::with_label(&tr("organize-import-password-cancel"));
    let unlock = Button::with_label(&tr("organize-import-unlock"));
    let buttons = action_row(&dialog, &[], &cancel_button, &unlock, Primary::Suggested);
    content.append(&prompt);
    content.append(&password_entry);
    content.append(&error);
    content.append(&buttons);
    password_entry.grab_focus();
    viewer.state.borrow_mut().import_password_dialog = Some(dialog.clone());
    viewer.info(&tr_args(
        "organize-import-password-waiting",
        &[("name", name.as_str().into())],
    ));

    let request = Rc::new(std::cell::RefCell::new(Some(request)));
    let submit: Rc<dyn Fn()> = Rc::new({
        let dialog = dialog.clone();
        let window = window.clone();
        let viewer = viewer.clone();
        let password_entry = password_entry.clone();
        let request = request.clone();
        move || {
            let Some(mut request) = request.borrow_mut().take() else {
                return;
            };
            request
                .passwords
                .insert(path.clone(), password_entry.text().to_string());
            dismiss_password_dialog(&viewer, &dialog);
            viewer.info(&tr("organize-import-checking"));
            run(window.clone(), viewer.clone(), request);
        }
    });
    unlock.connect_clicked({
        let submit = submit.clone();
        move |_| submit()
    });
    password_entry.connect_activate(move |_| submit());
    cancel_button.connect_clicked({
        let viewer = viewer.clone();
        move |_| cancel(&viewer)
    });
    // The title bar's close is a cancel as well: the import must not be left
    // running — `import_cancellation` holds the tab while it is set
    // (`tabs::busy_refusal`) — nor its slot left holding a closed window.
    dialog.connect_close_request({
        let viewer = viewer.clone();
        move |dialog| {
            let current = viewer.state.borrow().import_password_dialog.as_ref() == Some(dialog);
            if current {
                cancel(&viewer);
            } else {
                dialog.destroy();
            }
            glib::Propagation::Stop
        }
    });
    // Escape is the title bar's close: the handler above cancels the import.
    close_on_escape(&dialog);
    dialog.present();
}

fn dismiss_password_dialog(viewer: &Viewer, dialog: &Window) {
    let mut state = viewer.state.borrow_mut();
    if state.import_password_dialog.as_ref() == Some(dialog) {
        state.import_password_dialog = None;
    }
    drop(state);
    dialog.destroy();
}

fn confirm(
    window: &ApplicationWindow,
    viewer: &Viewer,
    token: SessionToken,
    prepared: PreparedImport,
) {
    let detail = prepared.warnings.join("\n");
    let dialog = AlertDialog::builder()
        .message(tr("organize-import-warning-title"))
        .detail(&detail)
        .buttons(vec![
            tr("organize-import-warning-cancel"),
            tr("organize-import-anyway"),
        ])
        .cancel_button(0)
        .default_button(0)
        .modal(true)
        .build();
    // The pages go into the active tab's document: it stays the active one
    // until the question is answered (`tabs::busy_refusal`).
    let guard = crate::app::tabs::PromptGuard::hold(viewer);
    dialog.choose(Some(window), None::<&gio::Cancellable>, {
        let viewer = viewer.clone();
        move |response| {
            drop(guard);
            if response == Ok(1) {
                apply(&viewer, token, prepared.clone());
            } else {
                viewer.info(&tr(IMPORT_CANCELLED));
            }
        }
    });
}

fn token_matches(viewer: &Viewer, token: SessionToken) -> bool {
    let state = viewer.state.borrow();
    state
        .session
        .as_ref()
        .is_some_and(|session| token.matches(state.generation, session.edit_revision))
}

fn apply(viewer: &Viewer, token: SessionToken, prepared: PreparedImport) {
    if !token_matches(viewer, token) {
        viewer.refuse(&tr("organize-import-changed"));
        return;
    }
    let count = prepared.pages.len();
    let result = command(viewer, |session| {
        let index = model(session)?.pages.len();
        if !apply_command(
            model(session)?,
            Command::ImportPages {
                index,
                pages: prepared.pages,
            },
        ) {
            return Err(tr("organize-import-apply-failed"));
        }
        session.imported_sources.extend(prepared.sources);
        // Nothing to bump: applying `ImportPages` claimed every id it
        // carried, so the model's counter is already past the batch — and
        // past it whether or not this shell counted the pages correctly.
        session.import_warning_revision = Some(session.edit_revision.saturating_add(1));
        Ok(tr_args(
            "organize-imported-pages",
            &[("count", count.into())],
        ))
    });
    if result {
        // The pages already on the grid keep their cards and thumbnails; the
        // imported ones get cards of their own at the end.
        fill_grid(viewer);
    }
}

/// The ids [`start`] would mint right now, for the tests that need to assert
/// what an import is about to claim without driving a file chooser.
#[cfg(test)]
pub(super) fn ids_for_test(viewer: &Viewer) -> Option<(u64, PageId)> {
    import_ids(viewer).map(|(_, source, page)| (source, page))
}

#[cfg(test)]
pub(super) fn apply_prepared(
    viewer: &Viewer,
    token: SessionToken,
    sources: Vec<ImportedSource>,
    pages: Vec<Page>,
) {
    apply(
        viewer,
        token,
        PreparedImport {
            sources,
            pages,
            warnings: Vec::new(),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const AES128: &[u8] = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/encrypted/aes_128_user_and_owner.pdf"
    ));
    const RC4_128: &[u8] = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/encrypted/rc4_128_user_and_owner.pdf"
    ));

    fn fixture(name: &str, bytes: &[u8]) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("pdf-import-{}-{name}.pdf", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    /// Closing the source-password prompt from its title bar cancels the
    /// import, as its Cancel button does — the slot, the worker's
    /// cancellation and the running import all let go.
    #[gtk::test]
    fn gtk_ui_closing_the_source_password_prompt_cancels_the_import() {
        let built = crate::app::ui_tests::built_ui();
        let cancellation = Arc::new(AtomicBool::new(false));
        built.viewer.state.borrow_mut().import_cancellation = Some(cancellation.clone());
        let request = ImportRequest {
            paths: vec![PathBuf::from("locked.pdf")],
            passwords: HashMap::new(),
            token: SessionToken {
                generation: 0,
                edit_revision: 0,
            },
            first_source_id: 0,
            first_page_id: PageId(0),
            cancellation: cancellation.clone(),
        };
        prompt_for_password(
            &built.window,
            &built.viewer,
            request,
            PathBuf::from("locked.pdf"),
            "locked.pdf".to_owned(),
        );
        let dialog = built
            .viewer
            .state
            .borrow()
            .import_password_dialog
            .clone()
            .expect("the prompt is tracked");

        dialog.close();

        assert!(built.viewer.state.borrow().import_password_dialog.is_none());
        assert!(built.viewer.state.borrow().import_cancellation.is_none());
        assert!(cancellation.load(Ordering::Acquire), "the worker is told");
        assert_eq!(built.viewer.last_said(), tr(IMPORT_CANCELLED));
        built.window.close();
    }

    #[test]
    fn cancelled_prepare_stops_before_reading_a_source() {
        let cancellation = AtomicBool::new(true);
        let result = prepare(
            vec![PathBuf::from("missing.pdf")],
            &HashMap::new(),
            0,
            PageId(0),
            &cancellation,
            |_| {},
        );

        assert!(matches!(result, Err(PrepareError::Cancelled)));
    }

    #[test]
    fn prepare_reports_the_specific_source_that_needs_a_password() {
        let path = fixture("password-required", AES128);
        let result = prepare(
            vec![path.clone()],
            &HashMap::new(),
            0,
            PageId(0),
            &AtomicBool::new(false),
            |_| {},
        );
        std::fs::remove_file(&path).unwrap();

        assert!(matches!(
            result,
            Err(PrepareError::PasswordRequired { path: blocked, .. }) if blocked == path
        ));
    }

    #[test]
    fn prepare_uses_an_independent_password_for_each_source() {
        let aes = fixture("aes", AES128);
        let rc4 = fixture("rc4", RC4_128);
        let passwords = HashMap::from([
            (aes.clone(), "user-aes-pass".to_string()),
            (rc4.clone(), "user-rc4-pass".to_string()),
        ]);
        let mut progress = Vec::new();
        let result = prepare(
            vec![aes.clone(), rc4.clone()],
            &passwords,
            0,
            PageId(0),
            &AtomicBool::new(false),
            |update| progress.push((update.completed, update.total)),
        );
        std::fs::remove_file(aes).unwrap();
        std::fs::remove_file(rc4).unwrap();

        assert!(
            result.is_ok(),
            "independent source passwords must unlock both PDFs"
        );
        assert_eq!(progress, vec![(0, 2), (1, 2), (2, 2)]);
    }

    #[test]
    fn prepare_rejects_a_wrong_password_for_only_its_source() {
        let aes = fixture("wrong-aes", AES128);
        let rc4 = fixture("right-rc4", RC4_128);
        let passwords = HashMap::from([
            (aes.clone(), "wrong".to_string()),
            (rc4.clone(), "user-rc4-pass".to_string()),
        ]);
        let result = prepare(
            vec![aes.clone(), rc4.clone()],
            &passwords,
            0,
            PageId(0),
            &AtomicBool::new(false),
            |_| {},
        );
        std::fs::remove_file(&aes).unwrap();
        std::fs::remove_file(rc4).unwrap();

        assert!(matches!(
            result,
            Err(PrepareError::PasswordRequired { path: blocked, .. }) if blocked == aes
        ));
    }

    #[test]
    fn failed_prepare_leaves_the_open_session_untouched() {
        let valid = fixture("valid-before-failure", RC4_128);
        let missing = std::env::temp_dir().join(format!(
            "pdf-import-{}-missing-after-valid.pdf",
            std::process::id()
        ));
        let passwords = HashMap::from([(valid.clone(), "user-rc4-pass".to_string())]);
        let result = prepare(
            vec![valid.clone(), missing],
            &passwords,
            7,
            PageId(3),
            &AtomicBool::new(false),
            |_| {},
        );
        std::fs::remove_file(valid).unwrap();

        assert!(matches!(result, Err(PrepareError::Failed(_))));
    }

    #[test]
    fn progress_text_names_completed_and_total_sources() {
        assert_eq!(
            progress_text(ImportProgress {
                completed: 3,
                total: 5
            }),
            "3 of 5 PDFs"
        );
    }
}

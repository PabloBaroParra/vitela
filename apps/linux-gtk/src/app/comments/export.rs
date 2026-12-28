//! Exporting a review summary of the comments (issue #911): the header's
//! "Export summary" menu and the two palette entries land here.
//!
//! The chain: the gate, which comments (the shown ones or all of them),
//! where to write, whether to replace a file already there, then the
//! write and a status line. What the file says is [`super::summary`]'s.
//!
//! ## The permission gate
//!
//! [`Viewer::text_extraction_refusal`] — `/P` bit 5, "copy or otherwise
//! extract text". A summary carries every comment's text out of the
//! document, which is what a card's "Copy text" does one thread at a time,
//! and that button asks the same bit.
//!
//! ## Which comments
//!
//! "Shown" means what the column's search and filter leave on screen, as
//! for the batch delete; it only means something while the column is on
//! screen. When they hide nothing every comment goes without a question.
//! When they do, a question asks, and Enter answers "Shown".
//!
//! ## Which format
//!
//! The menu entry picked names one, and the chooser opens on a name with
//! its extension. A name the user types ending in `.md`, `.markdown` or
//! `.csv` decides instead; any other gets the picked format's extension
//! appended (`gtk::FileDialog` does not say which filter was showing).

use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gio, AlertDialog, ApplicationWindow, FileDialog, FileFilter};

use super::model::CardModel;
pub(crate) use super::summary::Format;
use super::summary::Summary;
use crate::app::i18n::{tr, tr_args};
use crate::app::state::Viewer;

/// One export, settled up to its destination.
pub(super) struct Request {
    pub(super) format: Format,
    pub(super) summary: Summary,
    /// The name the chooser opens on, extension included.
    pub(super) file_name: String,
}

/// Why the summary cannot be exported now, if it cannot: no document, a
/// document that withholds text extraction, or no comments.
pub(crate) fn refusal(viewer: &Viewer) -> Option<String> {
    if viewer.state.borrow().session.is_none() {
        return Some(tr("comments-export-no-document"));
    }
    if let Some(refusal) = viewer.text_extraction_refusal() {
        return Some(refusal);
    }
    viewer
        .comments
        .state
        .borrow()
        .cards
        .is_empty()
        .then(|| tr("comments-export-none"))
}

/// Exports the summary in `format`: asks which comments when the column
/// hides some, then where to write.
pub(crate) fn export_summary(viewer: &Viewer, format: Format) {
    begin(viewer, format, choose_file);
}

/// [`export_summary`], handing the settled request to `choose` instead of
/// the file chooser.
pub(super) fn begin(
    viewer: &Viewer,
    format: Format,
    choose: impl FnOnce(&ApplicationWindow, &Viewer, Request) + 'static,
) {
    if let Some(refusal) = refusal(viewer) {
        viewer.refuse(&refusal);
        return;
    }
    let Some(window) = viewer.window() else {
        return;
    };
    let (all, shown) = threads(viewer);
    let Some((document, stem)) = names(viewer) else {
        return;
    };
    let file_name = format!(
        "{}.{}",
        tr_args("comments-export-file-name", &[("stem", stem.into())]),
        format.extension()
    );
    let request = move |threads: Vec<CardModel>, total: usize| Request {
        format,
        summary: Summary {
            document,
            threads,
            total,
        },
        file_name,
    };
    let total = all.len();
    let Some(shown) = shown else {
        choose(&window, viewer, request(all, total));
        return;
    };
    let dialog = scope_dialog(shown.len(), total);
    let guard = crate::app::tabs::PromptGuard::hold(viewer);
    dialog.choose(Some(&window), None::<&gio::Cancellable>, {
        let viewer = viewer.clone();
        let window = window.clone();
        move |response| {
            drop(guard);
            match response {
                Ok(1) => choose(&window, &viewer, request(all, total)),
                Ok(2) => choose(&window, &viewer, request(shown, total)),
                _ => viewer.info(&tr("comments-export-cancelled")),
            }
        }
    });
}

/// "Export which comments?": Cancel (`0`, also Escape), All (`1`) and,
/// when the column shows any, Shown (`2`) — the default, so Enter takes
/// what the user narrowed to, as the batch delete does.
pub(super) fn scope_dialog(shown: usize, total: usize) -> AlertDialog {
    let mut buttons = vec![
        tr("comments-cancel"),
        tr_args(
            "comments-export-scope-all",
            &[("count", (total as i64).into())],
        ),
    ];
    if shown > 0 {
        buttons.push(tr_args(
            "comments-export-scope-shown",
            &[("shown", (shown as i64).into())],
        ));
    }
    AlertDialog::builder()
        .message(tr("comments-export-scope-title"))
        .detail(tr_args(
            "comments-export-scope-detail",
            &[
                ("shown", (shown as i64).into()),
                ("count", (total as i64).into()),
            ],
        ))
        .cancel_button(0)
        .default_button(buttons.len() as i32 - 1)
        .buttons(buttons)
        .modal(true)
        .build()
}

/// Every card's thread, and the shown ones when the column is on screen
/// and its search or filter hides some.
fn threads(viewer: &Viewer) -> (Vec<CardModel>, Option<Vec<CardModel>>) {
    let state = viewer.comments.state.borrow();
    let all: Vec<CardModel> = state.cards.iter().map(|card| card.model.clone()).collect();
    let narrowing = viewer.comments.root.is_visible()
        && state.narrowed()
        && state.cards.iter().any(|card| !card.shown);
    let shown = narrowing.then(|| {
        state
            .cards
            .iter()
            .filter(|card| card.shown)
            .map(|card| card.model.clone())
            .collect()
    });
    (all, shown)
}

/// The document's file name and the stem its summary is named after.
fn names(viewer: &Viewer) -> Option<(String, String)> {
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let stem = pdf_save::document_file_stem(&session.base_name).to_owned();
    Some((session.base_name.clone(), stem))
}

/// Asks where to write `request`'s summary.
fn choose_file(window: &ApplicationWindow, viewer: &Viewer, request: Request) {
    let filters = gio::ListStore::new::<FileFilter>();
    let markdown = filter("comments-export-filter-markdown", &["md", "markdown"]);
    let csv = filter("comments-export-filter-csv", &["csv"]);
    filters.append(&markdown);
    filters.append(&csv);
    let chooser = FileDialog::builder()
        .title(tr("comments-export-chooser-title"))
        .accept_label(tr("comments-export-accept"))
        .initial_name(request.file_name.as_str())
        .filters(&filters)
        .default_filter(match request.format {
            Format::Markdown => &markdown,
            Format::Csv => &csv,
        })
        .modal(true)
        .build();
    let scope = crate::app::tabs::ChooserScope::for_active(viewer);
    chooser.save(Some(window), None::<&gio::Cancellable>, {
        let window = window.clone();
        let viewer = viewer.clone();
        move |result| {
            if !scope.settle(&viewer) {
                return;
            }
            let Ok(file) = result else {
                viewer.info(&tr("comments-export-cancelled"));
                return;
            };
            let Some(path) = file.path() else {
                viewer.refuse(&tr("write-not-local-file"));
                return;
            };
            let (path, format) = destination(path, request.format);
            confirm_and_write(&window, &viewer, path, format, request.summary);
        }
    });
}

fn filter(name_key: &str, extensions: &[&str]) -> FileFilter {
    let filter = FileFilter::new();
    filter.set_name(Some(&tr(name_key)));
    for extension in extensions {
        filter.add_suffix(extension);
    }
    filter
}

/// Where to write and in which format, for the `picked` path: its own
/// extension when it names a format, else `format`'s appended.
pub(super) fn destination(picked: PathBuf, format: Format) -> (PathBuf, Format) {
    let named = picked
        .extension()
        .and_then(|extension| extension.to_str())
        .and_then(Format::of_extension);
    match named {
        Some(named) => (picked, named),
        None => {
            let mut name = picked.into_os_string();
            name.push(".");
            name.push(format.extension());
            (PathBuf::from(name), format)
        }
    }
}

/// Writes the summary to `path`, asking first when a file is there: Cancel
/// is the default answer, as for every write that replaces a file.
pub(super) fn confirm_and_write(
    window: &ApplicationWindow,
    viewer: &Viewer,
    path: PathBuf,
    format: Format,
    summary: Summary,
) {
    match path.try_exists() {
        Ok(false) => write(viewer, &path, format, &summary),
        Err(error) => viewer.fail(&failed(&path, &error.to_string())),
        Ok(true) => {
            let dialog = crate::app::write::replace_dialog(&tr("comments-export-replace-title"));
            let guard = crate::app::tabs::PromptGuard::hold(viewer);
            dialog.choose(Some(window), None::<&gio::Cancellable>, {
                let viewer = viewer.clone();
                move |response| {
                    drop(guard);
                    if response == Ok(1) {
                        write(&viewer, &path, format, &summary);
                    } else {
                        viewer.info(&tr("comments-export-cancelled"));
                    }
                }
            });
        }
    }
}

/// All of the summary or none of it: a write that fails leaves the file
/// that was there.
fn write(viewer: &Viewer, path: &Path, format: Format, summary: &Summary) {
    match crate::app::write::atomic_write(path, format.write(summary).as_bytes()) {
        Ok(()) => viewer.info(&tr_args(
            "comments-export-did",
            &[
                ("count", (summary.threads.len() as i64).into()),
                ("file", file_name(path).into()),
            ],
        )),
        Err(error) => viewer.fail(&failed(path, &error)),
    }
}

fn failed(path: &Path, error: &str) -> String {
    tr_args(
        "comments-export-failed",
        &[("file", file_name(path).into()), ("error", error.into())],
    )
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

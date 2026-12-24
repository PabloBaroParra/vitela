//! Running a write on a worker thread, and deciding whether its result may
//! still be installed.
//!
//! Everything the three destination-taking chains do *after* the destination
//! is settled — and, for the validating reopen and the session guards, what
//! [`super::preview`] does too, which has no destination to settle.
//!
//! The session guards are the reason a slow write cannot clobber a newer
//! one: a finished write installs its reopened document only while the
//! [`SessionToken`] it started under still describes the live session, and is
//! discarded otherwise.

mod create_new;
mod replace;
mod validate;

use std::any::Any;
use std::path::Path;
use std::rc::Rc;

use gtk::{gio, glib};

use super::super::document::{close_document_in_background, show_document};
use super::super::perf;
use super::super::state::{FileStamp, OpenedDocument, SessionToken, Viewer};
use super::preview::{restore_view_state, take_view_state};
use super::WriteOperation;

pub(super) use create_new::{create_new_file, CreateFailure};
pub(super) use replace::atomic_write;
#[cfg(test)]
pub(crate) use replace::temporary_beside;
pub(super) use validate::{reopened_matches_model, validate_written_bytes};

/// Runs `write` on a worker thread and folds its reopened document back into
/// the session.
///
/// The tail of all three destination-taking chains, and the reason they
/// report identically: a stale result is discarded rather than installed
/// (see [`prepare_reopened_session`]), a failure is reported only while the
/// session it belongs to is still the current one, and what is said comes
/// from `operation` rather than from three copies of the same `match`.
///
/// `after` is the continuation an ordinary Save may carry — how the
/// unsaved-changes prompt's Save button gets from "keep this work" to the
/// open it was blocking. Signing and protecting pass `None`: neither is ever
/// something another action is waiting on.
pub(super) fn spawn_write<W, E>(
    viewer: &Viewer,
    operation: WriteOperation,
    token: SessionToken,
    destination: &std::path::Path,
    after: Option<Rc<dyn Fn()>>,
    write: W,
) where
    W: FnOnce() -> Result<OpenedDocument, E> + Send + 'static,
    E: Into<WriteFailure> + Send + 'static,
{
    // The footer says "Saving…" until the result is in. Set before the busy
    // message, whose redraw (`tabs::sync`) is what reads it.
    viewer.writing.set(true);
    viewer.info(&operation.busy());
    // Holds the tabs still (`tabs::busy_refusal`) until the result is in:
    // the reopen below must land on the document it was written from.
    let job = crate::app::tabs::JobGuard::hold(viewer);
    // The file is half written until the worker is done: no tab may open it
    // meanwhile.
    let claim = crate::app::tabs::claim_destination(viewer, destination);
    let started = perf::now();
    glib::spawn_future_local({
        let viewer = viewer.clone();
        async move {
            // A worker that panicked is a failure like any other.
            let written = gio::spawn_blocking(move || {
                Ok::<Result<OpenedDocument, WriteFailure>, String>(write().map_err(Into::into))
            })
            .await;
            let result = save_worker_result(written)
                .map_err(WriteFailure::Failed)
                .and_then(|written| written);
            perf::finish("save.worker", started, &[("ok", result.is_ok().into())]);
            // Let go before anything below runs: the continuation may close
            // this very tab, which the job would refuse.
            drop(job);
            drop(claim);
            // Before the outcome is said: its message redraws the footer,
            // which then reads the document the write left — saved once the
            // reopen is installed, still unsaved after a failure.
            viewer.writing.set(false);
            match result {
                Ok(reopened) if let Some(generation) = prepare_reopened_session(&viewer, token) => {
                    let rebuilding = perf::now();
                    let page_count = reopened.page_geometry.len();
                    // The file just written is the document already on
                    // screen. `show_document` installs it as it would any
                    // other — fit-width, top of page 1 — so where the user
                    // was reading is lifted over it, as a preview refresh
                    // and a tab switch lift it.
                    let view = take_view_state(&viewer);
                    let guides = crate::app::guides::take(&viewer);
                    let tracked = crate::app::content_edit::tracked::take_saved(&viewer);
                    let painting = crate::app::content_edit::format_painter::hold(&viewer);
                    show_document(&viewer, generation, reopened);
                    crate::app::guides::restore(&viewer, guides);
                    crate::app::content_edit::tracked::restore_saved(&viewer, tracked);
                    restore_view_state(&viewer, generation, view);
                    crate::app::content_edit::format_painter::carry_over(&viewer, painting);
                    crate::app::comments::saved(&viewer);
                    perf::finish("save.rebuild", rebuilding, &[("pages", page_count.into())]);
                    perf::finish("save.total", started, &[("pages", page_count.into())]);
                    // The work the recovery entry protected is on disk now.
                    crate::app::recovery::forget(&viewer);
                    viewer.success(&operation.done());
                    // Last: the continuation may replace this document, and
                    // its own status text should be what remains on screen.
                    if let Some(after) = after {
                        after();
                    }
                }
                // The bytes are on disk, so the write succeeded; only the
                // reopen is not installed, over a document that changed
                // under it.
                Ok(reopened) => {
                    adopt_written_stamp(&viewer, &reopened);
                    close_document_in_background(reopened.document);
                    viewer.success(&operation.done());
                }
                Err(WriteFailure::Failed(error)) => viewer.fail(&operation.failed(&error)),
                Err(WriteFailure::Refused(refusal)) => viewer.refuse(&refusal.text()),
            }
        }
    });
}

/// Why a write [`spawn_write`] ran did not land.
pub(super) enum WriteFailure {
    /// It was tried and went wrong: said as the operation's failure, with
    /// the error verbatim.
    Failed(String),
    /// It stood down before replacing anything, for a reason the user can
    /// act on: said as a refusal.
    Refused(Refusal),
}

impl From<String> for WriteFailure {
    fn from(error: String) -> Self {
        Self::Failed(error)
    }
}

/// A refusal decided on the worker thread and worded on the main one: the
/// active language is the main thread's (`i18n`), so the worker hands back
/// the message's key and arguments rather than its text.
pub(super) struct Refusal {
    pub(super) key: &'static str,
    pub(super) args: Vec<(&'static str, String)>,
}

impl Refusal {
    fn text(&self) -> String {
        let args: Vec<_> = self
            .args
            .iter()
            .map(|(name, value)| (*name, value.clone().into()))
            .collect();
        crate::app::i18n::tr_args(self.key, &args)
    }
}

/// Tells the session a write overtook that its file is the one that write
/// left: see [`stamp_after_own_write`].
fn adopt_written_stamp(viewer: &Viewer, written: &OpenedDocument) {
    let mut state = viewer.state.borrow_mut();
    let Some(session) = state.session.as_mut() else {
        return;
    };
    session.origin_stamp = stamp_after_own_write(
        (session.origin_path.as_deref(), session.origin_stamp),
        (written.origin_path.as_deref(), written.origin_stamp),
    );
}

/// The stamp a session keeps once a write it started has landed without
/// being installed over it — the user went on editing while the worker
/// wrote.
///
/// `session` and `written` are each the path a document goes by and the
/// stamp of the file behind it. When the two go by the same path, the file
/// on disk is this session's own save and is stamped as such: left with the
/// stamp from before the write, the next Save would find a file "something
/// else has written" (`in_place::changed_since`) and ask whether to replace
/// the user's own work. A write that went anywhere else says nothing about
/// the session's file, and the stamp stays as it was.
pub(super) fn stamp_after_own_write(
    session: (Option<&Path>, Option<FileStamp>),
    written: (Option<&Path>, Option<FileStamp>),
) -> Option<FileStamp> {
    match (session.0, written.0) {
        (Some(origin), Some(destination)) if origin == destination => written.1,
        _ => session.1,
    }
}

pub(super) fn prepare_reopened_session(viewer: &Viewer, token: SessionToken) -> Option<u64> {
    let mut state = viewer.state.borrow_mut();
    let edit_revision = state.session.as_ref()?.edit_revision;
    let generation = next_generation_if_current(token, state.generation, edit_revision)?;
    state.generation = generation;
    Some(generation)
}

pub(super) fn next_generation_if_current(
    token: SessionToken,
    generation: u64,
    edit_revision: u64,
) -> Option<u64> {
    token
        .matches(generation, edit_revision)
        .then(|| generation.saturating_add(1))
}

pub(super) fn save_worker_result<T>(
    result: Result<Result<T, String>, Box<dyn Any + Send>>,
) -> Result<T, String> {
    result.map_err(|_| "Save worker stopped unexpectedly.".to_owned())?
}

/// Test helpers shared by the file-writing submodules' tests.
#[cfg(test)]
mod test_support {
    use std::fs;

    /// A folder of one case's own, removed on drop.
    pub(super) struct Folder(pub(super) std::path::PathBuf);

    impl Folder {
        pub(super) fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "linux-gtk-atomic-write-{name}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir(&path).expect("create isolated temporary directory");
            Self(path)
        }

        pub(super) fn names(&self) -> Vec<String> {
            let mut names: Vec<String> = fs::read_dir(&self.0)
                .expect("read the folder")
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub(super) fn mode_of(path: &std::path::Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path).expect("the file").permissions().mode() & 0o7777
    }
}

#[cfg(test)]
mod tests {
    use std::any::Any;

    use super::{next_generation_if_current, save_worker_result};
    use crate::app::state::SessionToken;

    #[test]
    fn a_panicked_save_worker_returns_a_typed_save_error() {
        let worker_failure: Box<dyn Any + Send> = Box::new("save worker panic");

        assert_eq!(
            save_worker_result::<()>(Err(worker_failure)),
            Err("Save worker stopped unexpectedly.".to_owned())
        );
    }

    #[test]
    fn a_save_snapshot_error_is_preserved() {
        assert_eq!(
            save_worker_result::<()>(Ok(Err("destination is read-only".to_owned()))),
            Err("destination is read-only".to_owned())
        );
    }

    #[test]
    fn a_matching_save_token_can_install_the_reopened_session_at_the_next_generation() {
        let token = SessionToken {
            generation: 4,
            edit_revision: 2,
        };

        assert_eq!(next_generation_if_current(token, 4, 2), Some(5));
    }

    #[test]
    fn a_stale_save_token_cannot_install_a_reopened_session() {
        let token = SessionToken {
            generation: 4,
            edit_revision: 2,
        };

        assert_eq!(next_generation_if_current(token, 4, 3), None);
    }

    mod own_write {
        use std::path::Path;

        use super::super::stamp_after_own_write;
        use crate::app::state::FileStamp;

        fn stamps() -> (Option<FileStamp>, Option<FileStamp>) {
            let folder = std::env::temp_dir().join(format!(
                "linux-gtk-own-write-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir(&folder).expect("create the test folder");
            let file = folder.join("report.pdf");
            std::fs::write(&file, b"before").expect("write the file");
            let before = FileStamp::of(&file);
            std::fs::write(&file, b"after, and longer").expect("rewrite the file");
            let after = FileStamp::of(&file);
            let _ = std::fs::remove_dir_all(&folder);
            assert!(before.is_some() && before != after);
            (before, after)
        }

        #[test]
        fn a_write_to_the_session_s_own_path_restamps_it() {
            let (before, after) = stamps();
            let path = Path::new("/home/user/report.pdf");

            assert_eq!(
                stamp_after_own_write((Some(path), before), (Some(path), after)),
                after
            );
        }

        #[test]
        fn a_write_somewhere_else_leaves_the_stamp_alone() {
            let (before, after) = stamps();

            assert_eq!(
                stamp_after_own_write(
                    (Some(Path::new("/home/user/report.pdf")), before),
                    (Some(Path::new("/home/user/copy.pdf")), after)
                ),
                before
            );
        }

        #[test]
        fn a_session_with_no_file_is_not_given_one_s_stamp() {
            let (_, after) = stamps();

            assert_eq!(
                stamp_after_own_write((None, None), (Some(Path::new("/tmp/a.pdf")), after)),
                None
            );
        }
    }
}

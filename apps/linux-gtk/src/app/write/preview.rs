//! The content-edit preview refresh: the write chain with no destination.
//!
//! Every content-edit commit needs pdfium to re-rasterize what it changed, and
//! the only way to get that is a real save and a real reopen. This one saves
//! to an in-memory buffer instead of a file, reopens *that*, and hands the
//! halves of the session a document-open would reset — what the user had
//! edited ([`edits`]) and where they were looking ([`view`]) — to put back
//! afterwards.
//!
//! Here rather than in `document` because it *is* a write: it reaches
//! `pdf_save` through the same session guards as its three destination-taking
//! twins in [`super`], and a stale one is discarded exactly the way a stale
//! disk save is.

mod change;
mod edits;
mod swap;
mod view;

use gtk::{gio, glib};
use pdf_document::Document;
use pdf_render::{PdfiumRenderer, Priority};

pub(crate) use change::PreviewChange;
use edits::{restore_edit_state, take_edit_state};
pub(crate) use view::{
    connect_pending_view, restore_view_state, take_view_state, PendingView, ViewState,
};
use view::{restore_screen, take_screen};

use super::super::document::{close_document_in_background, show_document};
use super::super::perf;
use super::super::state::{
    AnnotationAccess, ContentEditAccess, ImportedSource, OpenedDocument, PageAssemblyAccess,
    PrintAccess, SaveBacking, SessionToken, TextAccess, Viewer,
};
use super::imported_sources;
use super::worker::{prepare_reopened_session, reopened_matches_model, save_worker_result};
use crate::app::i18n::{tr, tr_args};

/// Runs the save→reopen→re-render cycle every content-edit commit needs
/// (batch decision 6, `docs/batch-content-edit.md`) — the no-destination
/// twin of `save::spawn_save`. T-161/T-162 deferred this: their commits left the
/// canvas showing pdfium's stale bitmap behind a "Changes are pending save"
/// status, because for an *annotation* the overlay already painted the
/// truth. A content edit changes what pdfium itself renders, so nothing
/// short of a real reopen shows the actual result — that gap stops being
/// deferrable exactly here.
///
/// Modeled closely on `save::save_current_to`/`save::spawn_save`/
/// `save::save_snapshot_and_reopen`, with two deliberate differences:
///
/// - **No destination path, no file dialog.** Nothing is written to disk;
///   the reopened handle is built from an in-memory `save_document` buffer
///   only (see [`refresh_snapshot_and_reopen`]).
/// - **No `confirm_signature_loss` prompt.** A content edit that would
///   invalidate an existing signature proceeds silently
///   (`pdf_save::SignatureAcknowledgement::ProceedAndInvalidate`). Nothing
///   here is written anywhere durable, so there is nothing irreversible for
///   the user to consent to yet. This only holds because the edit state
///   carried across the reopen ([`EditState`](edits::EditState)) keeps the *original*
///   `SaveBacking`: the real disk save therefore still replays a document
///   that `has_content_edits`, still takes the full-rewrite path, and still
///   reaches `confirm_signature_loss` before writing a byte. Installing the
///   reopened session's own backing instead would fold the invalidated
///   signature into the base with an empty edit log, and
///   `will_invalidate_signatures` would then answer `false` for a file whose
///   signature this very function had already broken.
///
/// **This is a preview refresh, not a document open.** `document::show_document` is
/// built to install a *different* document, so it resets everything a new
/// document should reset — including `document_model` (and with it the whole
/// `EditLog`), `save_backing`, the zoom, and the scroll position. Letting it
/// do that here would silently destroy the undo history the user still owns,
/// re-base future saves on bytes that were never written anywhere, and throw
/// the user back to the top of page 1 at fit-width after every single edit.
/// So both halves are lifted out before the call and put back after it
/// ([`take_edit_state`]/[`restore_edit_state`] and
/// [`take_view_state`]/[`restore_view_state`]); only the pdfium handle and
/// the page widgets it feeds are actually replaced.
///
/// Reuses [`prepare_reopened_session`]/[`close_document_in_background`]/
/// [`save_worker_result`] exactly as
/// `spawn_save` does, so a second content edit landing before this one's
/// background save+reopen completes is coalesced the same way a second disk
/// save would be: the stale result's `SessionToken` no longer matches the
/// session's current `(generation, edit_revision)`, so
/// [`prepare_reopened_session`] refuses to install it and it is discarded
/// via [`close_document_in_background`] instead.
///
/// `message` is the status text shown once the refresh lands (e.g. "Text
/// updated.", "Image moved.", "Edit undone.") — no "pending save" suffix,
/// because once this call has run that is no longer true of the *canvas*.
/// The file on disk is still behind, which is what `unsaved_to_disk` tracks.
///
/// Defaults to [`PreviewChange::Content`], which costs the Organize grid
/// every thumbnail when the reopen lands. An edit that only moves, adds,
/// drops or turns pages calls [`refresh_preview_with`] with
/// [`PreviewChange::PagesOnly`] instead.
pub(crate) fn refresh_preview(viewer: &Viewer, message: impl Into<String>) {
    refresh_preview_with(viewer, message, PreviewChange::Content);
}

/// [`refresh_preview`] for an edit that says what it changed — see
/// [`change`] for how that travels to the reopen.
pub(crate) fn refresh_preview_with(
    viewer: &Viewer,
    message: impl Into<String>,
    change: PreviewChange,
) {
    let message = message.into();
    let (token, document, backing, sources, carried) = {
        let mut state = viewer.state.borrow_mut();
        // Two independent sites can each ask for a refresh off the same
        // click — `content_edit::editor::commit` (retyping a run) and
        // `content_edit::text::finish_text_drag` (dragging one) never
        // coordinate with each other. Starting a second `show_document`
        // teardown/rebuild while the first is still running would race both
        // on the same `viewer.pages` `GtkBox`; deferring the second one
        // until the first finishes (see the tail of the spawned future
        // below) keeps exactly one rebuild in flight at a time.
        if state.preview_refresh_in_flight {
            state.preview_refresh_pending = Some(message);
            drop(state);
            // Carried by the replay, whatever message ends up on it.
            change::defer(viewer, change);
            return;
        }
        let Some(session) = state.session.as_ref() else {
            return;
        };
        let Some(document) = session.document_model.clone() else {
            return;
        };
        let Some(backing) = session.save_backing.clone() else {
            return;
        };
        let token = SessionToken {
            generation: state.generation,
            edit_revision: session.edit_revision,
        };
        let sources = session.imported_sources.clone();
        let carried = CarriedSession {
            name: session.base_name.clone(),
            origin_path: session.origin_path.clone(),
            origin_stamp: session.origin_stamp,
            text_access: session.text_access,
            annotation_access: session.annotation_access,
            content_edit_access: session.content_edit_access,
            page_assembly_access: session.page_assembly_access,
            print_access: session.print_access,
        };
        state.preview_refresh_in_flight = true;
        (token, document, backing, sources, carried)
    };
    // Taken by the refresh that will write the bytes holding the edit; put
    // back below if those bytes never reach the screen.
    let change = change::take(viewer, change);
    // Which page turns these bytes will hold, for the Organize grid to tell
    // them from turns made while this refresh runs.
    let turns = crate::app::organize::turn_mark(viewer);

    viewer.info(&tr("preview-refreshing"));
    let started = perf::now();
    glib::spawn_future_local({
        let viewer = viewer.clone();
        async move {
            let result = gio::spawn_blocking(move || {
                refresh_snapshot_and_reopen(document, &backing, &sources, carried)
            })
            .await;
            let result = save_worker_result(result);
            perf::finish("preview.worker", started, &[("ok", result.is_ok().into())]);
            match result {
                Ok((reopened, warnings))
                    if let Some(generation) = prepare_reopened_session(&viewer, token) =>
                {
                    let installing = perf::now();
                    let page_count = reopened.page_geometry.len();
                    perf::mark(perf::Mark::Preview(reopened.document), started);
                    // The common case — the same pages in the same places,
                    // at most some of them turned — keeps the page widgets
                    // and only swaps the handle under them; see `swap` for
                    // why a full rebuild froze large documents. A page op
                    // that added, removed or reordered pages of different
                    // sizes falls through to the rebuild.
                    // The document being reinstalled is the one on screen:
                    // the Organize grid keeps its cards across the install
                    // path a real open shares with this one.
                    let same_document = crate::app::organize::SameDocument::hold(&viewer);
                    let swapped = swap::swap_in_place(&viewer, reopened);
                    let swapped_in_place = swapped.is_none();
                    let still_editing = match swapped {
                        None => crate::app::content_edit::mode_is_active(&viewer),
                        Some(reopened) => {
                            // Lifted out *before* `show_document` drops the
                            // session it belongs to, and put back after — see
                            // this function's own doc for why a preview
                            // refresh must not let a document-open path reset
                            // either half.
                            let preserved_edits = take_edit_state(&viewer);
                            let preserved_view = take_view_state(&viewer);
                            let preserved_screen = take_screen(&viewer);
                            let painting = crate::app::content_edit::format_painter::hold(&viewer);
                            show_document(&viewer, generation, reopened);
                            crate::app::comments::same_document_again(&viewer);
                            let still_editing = restore_edit_state(&viewer, preserved_edits);
                            // `show_document` filled the metadata panel while
                            // the session had no backing yet (the reopen
                            // carries none); read it again now it does.
                            crate::app::metadata::refresh(&viewer);
                            restore_view_state(&viewer, generation, preserved_view);
                            restore_screen(&viewer, preserved_screen);
                            crate::app::content_edit::format_painter::carry_over(&viewer, painting);
                            still_editing
                        }
                    };
                    drop(same_document);
                    // The reopen replaced the handle every thumbnail on the
                    // Organize screen was rendered against, and with it the
                    // backend page order those cards were indexed by. Usually
                    // that costs the grid nothing — see the function's own
                    // doc for what it does and does not repaint. Does nothing
                    // when that screen is not the one on show.
                    crate::app::organize::refresh_after_reopen(&viewer, change, turns);
                    // The page rail checks its rows against the same cache:
                    // a row whose page was repainted, turned, moved or
                    // replaced renders again; the rest are left alone.
                    crate::app::document::rail::schedule(&viewer);
                    // The reopened session's `PageSlot::content` caches start
                    // out empty again (`show_document` builds fresh
                    // `PageSlot`s) — without re-parsing now, the composite-
                    // font/uneditable-run outline would go blank until the
                    // user clicked a run again, the same gap arming the mode
                    // the first time already avoids. Runs after the restore,
                    // so it re-parses the base the restored model's commands
                    // are actually keyed to.
                    if still_editing {
                        crate::app::content_edit::reload_after_refresh(&viewer);
                    }
                    let fields: [perf::Field; 2] = [
                        ("pages", page_count.into()),
                        ("in_place", swapped_in_place.into()),
                    ];
                    perf::finish("preview.install", installing, &fields);
                    perf::finish("preview.refresh", started, &fields);
                    viewer.info(&refresh_status(&viewer, token, &message, &warnings));
                }
                // Valid bytes, but an edit landed on this document while they
                // were written: they no longer show it. Asked again — see
                // `ask_again_if_overtaken`.
                Ok((reopened, _)) => {
                    close_document_in_background(reopened.document);
                    change::keep(&viewer, change, token);
                    ask_again_if_overtaken(&viewer, token, &message);
                }
                // A worker error is a real failure, never a stale token —
                // staleness is only ever decided above, on an `Ok`. Running
                // the same refresh again would fail the same way, so it is
                // reported at once while its document is still the one on
                // screen, even if an overlay-only edit has bumped the
                // revision meanwhile, and never queued to run again.
                //
                // The command that triggered this refresh stays recorded in
                // `pending_edits`: undo can still remove it, and an eventual
                // disk Save will hit the exact same error. Rolling the
                // command back here would silently discard an edit the user
                // already confirmed through validate-before-record — worse
                // than leaving a stale preview up with an explanation.
                //
                // `unsaved_to_disk` needs no correction on this path: every
                // caller sets it when it *records* the command, not when the
                // preview catches up, precisely so a failed refresh still
                // reports the document as dirty.
                //
                // A refresh deferred behind this one is about to run on newer
                // bytes (the undo of the very command that broke this one,
                // say): it reports its own outcome, so this one stays quiet
                // rather than flag an error next to a preview that recovers.
                Err(error) if still_on_screen(&viewer, token) && !refresh_deferred(&viewer) => {
                    change::keep(&viewer, change, token);
                    viewer.fail(&tr_args(
                        "preview-failed",
                        &[("error", error.as_str().into())],
                    ));
                }
                // The user left the document, or the deferred refresh will
                // report: nothing to report or redo here.
                Err(_) => change::keep(&viewer, change, token),
            }

            // Replay a refresh that arrived while this one was running
            // instead of dropping it — its edit is already recorded, only
            // the preview is still stale. Cleared first so the replay does
            // not immediately defer against itself.
            let pending = {
                let mut state = viewer.state.borrow_mut();
                state.preview_refresh_in_flight = false;
                state.preview_refresh_pending.take()
            };
            // `PagesOnly`: a content edit among the deferred ones already
            // waits in `DocumentSession::preview_content_pending`, which the
            // replay takes (`change::take`) — the merged change, Content
            // winning.
            if let Some(pending_message) = pending {
                refresh_preview_with(&viewer, pending_message, PreviewChange::PagesOnly);
            }
        }
    });
}

/// Queues `message`'s refresh to run again when its bytes were written
/// fine but discarded only because an edit landed meanwhile on the same
/// document. A worker error never comes here: it would only fail again.
///
/// An edit that asks for a refresh of its own is deferred behind this one
/// and replayed anyway; an overlay-only annotation edit is not — it bumps
/// `edit_revision` and asks for nothing. Without this, the page would keep
/// showing what this refresh existed to redraw (a file comment's icon taken
/// out of the bitmap, a retyped run) until some later refresh came along.
/// The replay below picks it up; it carries the current revision, so it
/// lands unless yet another edit overtakes it — no loop without new edits.
/// A refresh of a document the user has left asks nothing of the one now on
/// screen.
fn ask_again_if_overtaken(viewer: &Viewer, token: SessionToken, message: &str) {
    if !still_on_screen(viewer, token) {
        return;
    }
    viewer
        .state
        .borrow_mut()
        .preview_refresh_pending
        .get_or_insert_with(|| message.to_owned());
}

/// Whether the document `token`'s refresh was taken from is still the one on
/// screen — whatever edits have landed on it since. Unlike
/// [`prepare_reopened_session`], a newer `edit_revision` does not count
/// against it.
fn still_on_screen(viewer: &Viewer, token: SessionToken) -> bool {
    let state = viewer.state.borrow();
    state.generation == token.generation && state.session.is_some()
}

/// Whether another refresh waits to run once this one ends.
fn refresh_deferred(viewer: &Viewer) -> bool {
    viewer.state.borrow().preview_refresh_pending.is_some()
}

/// The no-destination twin of `save::save_snapshot_and_reopen`: saves to an
/// in-memory buffer and reopens *that*, without ever touching disk. See
/// [`refresh_preview`]'s own doc for why signatures are
/// acknowledged silently here rather than asked about — and why that stays
/// safe only because the caller keeps the original `SaveBacking`.
///
/// `pdf_save::save_preview`, not `save_document`: the bytes here exist only
/// to be rasterized behind `selection::draw_highlights`, which paints every
/// model annotation and form-field value itself (`draw_annotation`'s own doc
/// states that those are *not* in pdfium's raster, and pdfium renders both
/// annotations and form fields when they are present). A full save would bake
/// that layer into the buffer as well and the canvas would show each of them
/// twice — a Highlight darker than it should be, a filled field doubled.
/// `save_preview` writes the page structure and page content this refresh
/// exists for and carries the base document's own annotations through
/// untouched, which is exactly what the overlay assumes it is drawing on top
/// of. The real disk save (`save_current_to`) still calls `save_document`, so
/// nothing the user keeps loses that layer.
///
/// The reopen is pdfium only. A document open also parses the bytes with
/// lopdf twice (permissions, then the editable model), and on a large file
/// that was most of a refresh — for a model the refresh then throws away,
/// since the session keeps the one it already had. What the reopened session
/// does need from it is carried over instead ([`CarriedSession`]), and the
/// model this preview was *written from* stands in for the one it would have
/// read back: it is the record of what those bytes hold.
fn refresh_snapshot_and_reopen(
    document: Document,
    backing: &SaveBacking,
    sources: &[ImportedSource],
    carried: CarriedSession,
) -> Result<(OpenedDocument, Vec<pdf_manip::GraftWarning>), String> {
    let source_refs = imported_sources(sources);
    let started = perf::now();
    let outcome = pdf_save::save_preview_with_report(pdf_save::SaveInput {
        document: &document,
        base: &backing.base,
        original_bytes: Some(&backing.original_bytes),
        intent: pdf_save::SaveIntent::Default,
        signatures: pdf_save::SignatureAcknowledgement::ProceedAndInvalidate,
        imported_sources: pdf_save::ImportedSources::new(&source_refs),
    })
    .map_err(|error| error.to_string())?;
    perf::finish(
        "preview.save",
        started,
        &[("bytes", outcome.bytes.len().into())],
    );
    let started = perf::now();
    let renderer = PdfiumRenderer::new();
    let handle = renderer
        .open_document_from_bytes(outcome.bytes, backing.password.as_deref())
        .map_err(|error| error.to_string())?;
    // The sizes alone, with each page's turn taken from the model these
    // bytes were written from wherever the model settles it — loading every
    // page just to read its `/Rotate` was most of a refresh on a long
    // document. The result is still the whole geometry pdfium would report.
    let page_geometry = pdf_save::preview_page_geometry(
        &renderer,
        handle,
        &document,
        &backing.base,
        pdf_save::ImportedSources::new(&source_refs),
        Priority::Visible,
    );
    perf::finish("preview.reopen", started, &[]);
    let page_geometry = match page_geometry {
        Ok(page_geometry) => page_geometry,
        Err(error) => {
            let _ = renderer.close_document(handle);
            return Err(error.to_string());
        }
    };
    if let Err(error) = reopened_matches_model(&document, page_geometry.len()) {
        // Nothing has installed this handle yet, so closing it is this
        // function's job — the caller only ever closes one it was handed.
        let _ = renderer.close_document(handle);
        return Err(error);
    }
    let reopened = OpenedDocument {
        document: handle,
        name: carried.name,
        origin_path: carried.origin_path,
        origin_stamp: carried.origin_stamp,
        page_geometry,
        // The whole geometry, turns included (`preview_page_geometry` reads
        // from pdfium every turn the model cannot vouch for): a swap compares
        // them to decide whether the slots on screen can stay.
        rotations_read: true,
        text_access: carried.text_access,
        annotation_access: carried.annotation_access,
        content_edit_access: carried.content_edit_access,
        page_assembly_access: carried.page_assembly_access,
        print_access: carried.print_access,
        document_model: Some(document),
        // Restored from the session by every path that installs this handle
        // (`swap` never replaces it, `restore_edit_state` puts it back).
        save_backing: None,
    };
    Ok((reopened, outcome.graft_warnings))
}

/// What a preview reopen takes from the session instead of re-reading it out
/// of the bytes it just wrote — see [`refresh_snapshot_and_reopen`].
///
/// The permissions in particular *must* come from here:
/// `document::read_security_context` documents why they are only ever read
/// from the file the user opened, and the session's are exactly those.
struct CarriedSession {
    name: String,
    origin_path: Option<std::path::PathBuf>,
    origin_stamp: Option<super::super::state::FileStamp>,
    text_access: TextAccess,
    annotation_access: AnnotationAccess,
    content_edit_access: ContentEditAccess,
    page_assembly_access: PageAssemblyAccess,
    print_access: PrintAccess,
}

fn refresh_status(
    viewer: &Viewer,
    token: SessionToken,
    message: &str,
    warnings: &[pdf_manip::GraftWarning],
) -> String {
    let mut state = viewer.state.borrow_mut();
    let Some(session) = state.session.as_mut() else {
        return message.to_owned();
    };
    let show = session.import_warning_revision == Some(token.edit_revision);
    if show {
        session.import_warning_revision = None;
    }
    refresh_status_for_import(message, warnings, show)
}

fn refresh_status_for_import(
    message: &str,
    warnings: &[pdf_manip::GraftWarning],
    show: bool,
) -> String {
    if !show {
        return message.to_owned();
    }
    let mut renames = Vec::new();
    for warning in warnings {
        if matches!(warning, pdf_manip::GraftWarning::FormFieldRenamed { .. }) {
            renames.push(warning.to_string());
        }
    }
    if renames.is_empty() {
        message.to_owned()
    } else {
        format!("{message} {}", renames.join(" "))
    }
}

#[cfg(test)]
mod status_text_tests {
    use crate::app::i18n::{speak, tr, tr_args, Language};

    fn spoken() -> (String, String) {
        (
            tr("preview-refreshing"),
            tr_args("preview-failed", &[("error", "bad {xref}".into())]),
        )
    }

    #[test]
    fn the_refresh_status_keeps_its_english() {
        assert_eq!(
            spoken(),
            (
                "Refreshing preview...".to_owned(),
                "Could not refresh preview: bad {xref}".to_owned()
            )
        );
    }

    #[test]
    fn the_refresh_status_speaks_spanish() {
        let _spanish = speak(Language::Spanish);
        assert_eq!(
            spoken(),
            (
                "Actualizando la vista previa...".to_owned(),
                "No se pudo actualizar la vista previa: bad {xref}".to_owned()
            )
        );
    }
}

#[cfg(test)]
mod refresh_status_tests {
    use super::refresh_status_for_import;
    use pdf_manip::GraftWarning;

    #[test]
    fn a_form_field_rename_is_shown_after_the_preview_refresh() {
        let status = refresh_status_for_import(
            "Imported 1 pages.",
            &[GraftWarning::FormFieldRenamed {
                page: 0,
                from: "Name".into(),
                to: "Name-imported".into(),
            }],
            true,
        );

        assert_eq!(
            status,
            "Imported 1 pages. the form field \"Name\" on page 0 was imported as \"Name-imported\": the document already has a field called \"Name\", and two fields of one name would share a single value"
        );
    }

    #[test]
    fn source_only_warnings_are_not_repeated_after_confirmation() {
        let status = refresh_status_for_import(
            "Imported 1 pages.",
            &[GraftWarning::TaggedStructureNotImported { page: 0 }],
            true,
        );

        assert_eq!(status, "Imported 1 pages.");
    }

    #[test]
    fn a_form_field_rename_is_not_shown_for_a_non_import_refresh() {
        let warning = GraftWarning::FormFieldRenamed {
            page: 0,
            from: "Name".into(),
            to: "Name-imported".into(),
        };

        let first =
            refresh_status_for_import("Imported 1 pages.", std::slice::from_ref(&warning), true);
        let later = refresh_status_for_import("Text updated.", &[warning], false);

        assert!(first.contains("Name-imported"));
        assert_eq!(later, "Text updated.");
    }
}

#[cfg(test)]
mod reopen_tests {
    use super::{refresh_snapshot_and_reopen, CarriedSession};
    use crate::app::document::open_document;
    use crate::app::document::rotations_tests::turned_pdf;
    use crate::app::state::DocumentSource;
    use pdf_document::{Command, PageId};
    use pdf_render::{PdfiumRenderer, Priority};

    /// Four pages, each turned on its own dictionary — the shape a preview
    /// reopen takes every turn of from the model.
    fn own_turns_pdf() -> Vec<u8> {
        let mut doc = gen_fixtures::build_multi_page_document(4, "linux-gtk-own-turns");
        let pages: Vec<_> = doc.get_pages().into_values().collect();
        for (page, degrees) in pages.iter().zip([0, 90, -90, 180]) {
            doc.get_dictionary_mut(*page)
                .expect("page")
                .set("Rotate", degrees);
        }
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).expect("serialize fixture");
        bytes
    }

    /// The reopened handle's geometry is every page's real size and turn —
    /// what loading every page reads — and says so (`rotations_read`), so
    /// every slot a refresh installs or keeps holds a known turn. Checked
    /// with a page turned in the session, on a fixture whose turns are all
    /// the pages' own and on one where a page inherits its turn.
    #[test]
    fn a_preview_reopen_reads_every_turn_pdfium_would() {
        for bytes in [own_turns_pdf(), turned_pdf()] {
            let opened = open_document(&DocumentSource::Bytes(bytes), None).expect("opens");
            let renderer = PdfiumRenderer::new();
            let _ = renderer.close_document(opened.document);
            let mut document = opened.document_model.expect("an editable model");
            let backing = opened.save_backing.expect("a save backing");
            let mut log = std::mem::take(&mut document.pending_edits);
            log.apply(
                &mut document,
                Command::RotatePages {
                    pages: vec![PageId(1), PageId(3)],
                    delta_degrees: 90,
                },
            );
            document.pending_edits = log;
            let carried = CarriedSession {
                name: opened.name,
                origin_path: None,
                origin_stamp: None,
                text_access: opened.text_access,
                annotation_access: opened.annotation_access,
                content_edit_access: opened.content_edit_access,
                page_assembly_access: opened.page_assembly_access,
                print_access: opened.print_access,
            };

            let (reopened, _) = refresh_snapshot_and_reopen(document, &backing, &[], carried)
                .expect("the preview reopens");
            let full = renderer
                .page_geometry(reopened.document, Priority::Visible)
                .wait();
            let _ = renderer.close_document(reopened.document);

            assert!(reopened.rotations_read);
            assert_eq!(reopened.page_geometry, full.expect("every page loads"));
        }
    }
}

#[cfg(test)]
mod stale_refresh_tests {
    use super::refresh_preview;
    use crate::app::test_support::{wait_until, FileDocument};

    /// An overlay-only annotation edit bumps `edit_revision` without asking
    /// for a refresh of its own. When it lands while a refresh is running,
    /// that refresh is discarded as stale — and nothing else would ever
    /// re-render what it carried (a file comment's icon taken out of the
    /// page bitmap, a retyped run). The discard asks again instead.
    #[gtk::test]
    fn gtk_ui_a_refresh_overtaken_by_an_overlay_edit_runs_again() {
        let window = FileDocument::new("stale-refresh-replays");
        window.open_file();
        let viewer = &window.built.viewer;

        refresh_preview(viewer, "Comment deleted.");
        assert!(viewer.state.borrow().preview_refresh_in_flight);
        // What `annotations::command_if` does for an overlay-only edit.
        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .expect("a session")
            .edit_revision += 1;

        assert!(
            wait_until(|| window.said("Comment deleted.")),
            "the edit's refresh must land after all: {}",
            window.status()
        );
        assert!(wait_until(|| !viewer
            .state
            .borrow()
            .preview_refresh_in_flight));
        assert!(
            !viewer
                .state
                .borrow()
                .session
                .as_ref()
                .expect("a session")
                .preview_content_pending,
            "the content change was carried by the replay"
        );
    }

    /// A worker error is a real failure, never a stale token: running the
    /// same refresh again would fail the same way. Overtaken by an
    /// overlay-only edit, it must still report at once and not queue itself
    /// behind every later edit.
    #[gtk::test]
    fn gtk_ui_a_failed_refresh_overtaken_by_an_overlay_edit_reports_and_is_not_queued() {
        let window = FileDocument::new("stale-refresh-fails");
        window.open_file();
        let viewer = &window.built.viewer;
        // A base with no objects: the model's pages point into it, so the
        // preview save cannot resolve them. `FileDocument`'s drop clears the
        // session, and this backing with it.
        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .and_then(|session| session.save_backing.as_mut())
            .expect("a backing")
            .base = pdf_manip::LopdfDocument::from_lopdf(lopdf::Document::new()).into();

        refresh_preview(viewer, "Comment deleted.");
        assert!(viewer.state.borrow().preview_refresh_in_flight);
        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .expect("a session")
            .edit_revision += 1;
        // And says so, as a real one does — which also lets a second
        // "Refreshing preview..." show up in the log, deduplicated otherwise.
        viewer.info("Note moved.");

        assert!(
            wait_until(|| window.said("Could not refresh preview: ")),
            "the failure must be reported: {}",
            window.status()
        );
        assert!(wait_until(|| !viewer
            .state
            .borrow()
            .preview_refresh_in_flight));
        assert!(viewer.state.borrow().preview_refresh_pending.is_none());
        assert_eq!(window.said_times("Note moved."), 1);
        assert_eq!(
            window.said_times("Refreshing preview..."),
            1,
            "a failed refresh must not run again"
        );
    }

    /// A refresh deferred behind a failing one runs on newer bytes and
    /// reports its own outcome, so the overtaken failure stays quiet: one
    /// problem, one message.
    #[gtk::test]
    fn gtk_ui_a_failed_refresh_with_one_deferred_behind_it_reports_once() {
        let window = FileDocument::new("stale-refresh-fails-deferred");
        window.open_file();
        let viewer = &window.built.viewer;
        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .and_then(|session| session.save_backing.as_mut())
            .expect("a backing")
            .base = pdf_manip::LopdfDocument::from_lopdf(lopdf::Document::new()).into();

        refresh_preview(viewer, "Comment deleted.");
        assert!(viewer.state.borrow().preview_refresh_in_flight);
        // What an undo does while the first refresh runs: bump the revision
        // and ask for a refresh of its own, which waits behind this one.
        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .expect("a session")
            .edit_revision += 1;
        refresh_preview(viewer, "Undone.");
        assert!(viewer.state.borrow().preview_refresh_pending.is_some());

        assert!(
            wait_until(|| window.said("Could not refresh preview: ")),
            "the deferred refresh reports its failure: {}",
            window.status()
        );
        assert!(wait_until(|| !viewer
            .state
            .borrow()
            .preview_refresh_in_flight));
        assert_eq!(
            window.said_starting("Could not refresh preview: "),
            1,
            "the overtaken failure must stay quiet"
        );
    }
}

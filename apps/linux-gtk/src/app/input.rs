//! Clipboard and file-drop adapters for image stamps and document opening.

use crate::app::i18n::{tr, tr_args};
use std::path::PathBuf;

use gtk::prelude::*;
use gtk::{gdk, gio, glib, DrawingArea, DropTarget};
use image::ImageFormat;

use super::annotations;
use super::document::{open_file, open_files};
use super::selection;
use super::state::Viewer;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileDropKind {
    Pdf,
    Image,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct PasteTarget {
    session_id: u64,
    page_index: usize,
    point: (f64, f64),
}

/// Wires Ctrl+V as a window action. It requests a texture only; notably, it
/// never reads clipboard text, so a URL cannot become an implicit download.
pub(crate) fn connect_paste(
    application: &gtk::Application,
    window: &gtk::ApplicationWindow,
    viewer: &Viewer,
) {
    let paste = gio::SimpleAction::new(super::shortcuts::PASTE.action, None);
    paste.connect_activate({
        let viewer = viewer.clone();
        // A content clip held in content-edit mode pastes as content (B25
        // T-209); otherwise Ctrl+V pastes a bitmap as a stamp, as before.
        move |_, _| {
            if !crate::app::content_edit::clipboard::try_paste(&viewer) {
                paste_image(&viewer);
            }
        }
    });
    window.add_action(&paste);
    super::shortcuts::PASTE.install(application);
}

/// Makes every page's input layer accept local file drops. Coordinates are
/// passed straight through the existing widget-to-PDF transform.
pub(crate) fn connect_file_drop(area: &DrawingArea, viewer: &Viewer, page_index: usize) {
    let target = DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    target.connect_drop({
        let viewer = viewer.clone();
        move |_, value, x, y| {
            let Ok(list) = value.get::<gdk::FileList>() else {
                return false;
            };
            let mut files = list.files();
            if files.len() > 1 {
                // Several files have no one point to land on: the PDFs open
                // as a drop on the document area opens them, and an image,
                // which needs the point, is refused.
                return accept_files(&viewer, files, IMAGES_ONE_AT_A_TIME);
            }
            let Some(file) = files.pop() else {
                return false;
            };
            drop_file(&viewer, page_index, x, y, file);
            true
        }
    });
    area.add_controller(target);
}

/// The empty document area has no page input layer, so it needs its own target
/// for opening a PDF before the first document exists.
pub(crate) fn connect_window_file_drop(area: &gtk::Overlay, viewer: &Viewer) {
    let target = DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    target.connect_drop({
        let viewer = viewer.clone();
        move |_, value, _, _| accept_window_drop(&viewer, value)
    });
    area.add_controller(target);
}

/// Opens every PDF in a drop on the document area, one tab each, in the
/// order they were dropped. Each file is judged on its own, as a drop of it
/// alone would be: one that is not local, cannot be read or is not a PDF is
/// refused with the message a single drop of it gets, and the rest still
/// open.
pub(in crate::app) fn accept_window_drop(viewer: &Viewer, value: &glib::Value) -> bool {
    let Ok(files) = value.get::<gdk::FileList>() else {
        return false;
    };
    accept_files(viewer, files.files(), IMAGE_ON_PAGE)
}

/// What an image in a drop that opens documents is refused with: on the
/// document area, that it belongs on a page; on a page, among other files,
/// that it has to come alone.
const IMAGE_ON_PAGE: &str = "drop-image-on-page";
const IMAGES_ONE_AT_A_TIME: &str = "drop-images-one-at-a-time";

/// Opens every PDF among `files`, one tab each, in order; refuses the rest
/// one by one, an image with `image_refusal`.
fn accept_files(viewer: &Viewer, files: Vec<gio::File>, image_refusal: &'static str) -> bool {
    if files.is_empty() {
        return false;
    }
    let mut paths = Vec::with_capacity(files.len());
    for file in files {
        match file.path() {
            Some(path) => paths.push(path),
            None => viewer.refuse(&tr("drop-not-local")),
        }
    }
    if !paths.is_empty() {
        load_dropped_files(viewer, paths, image_refusal);
    }
    true
}

fn paste_image(viewer: &Viewer) {
    paste_image_to(viewer, paste_target(viewer));
}

/// Ctrl+V's paste, landing at `point` (PDF page space) on page
/// `page_index` rather than where Ctrl+V would put it: the content clip in
/// content-edit mode, otherwise the clipboard's picture as a stamp. The page
/// menu's Paste.
pub(crate) fn paste_at(viewer: &Viewer, page_index: usize, point: (f64, f64)) {
    let session_id = {
        let mut state = viewer.state.borrow_mut();
        let session_id = state.session_id;
        let in_content_edit = state.content_edit_mode;
        let Some(session) = state.session.as_mut() else {
            drop(state);
            viewer.refuse(&tr("paste-open-first"));
            return;
        };
        // Where `try_paste` lands the clip. Only kept by content-edit mode,
        // which keeps it at the pointer, and the pointer is there anyway.
        if in_content_edit {
            session.content_pointer = Some((page_index, point));
        }
        session_id
    };
    if crate::app::content_edit::clipboard::try_paste(viewer) {
        return;
    }
    paste_image_to(
        viewer,
        Some(PasteTarget {
            session_id,
            page_index,
            point,
        }),
    );
}

/// Whether the clipboard offers a picture, as `paste_image` reads it: a
/// texture copied in this app, or an image type from another. Only the
/// formats are asked for: nothing is read, so one GDK cannot decode still
/// ends in `paste-no-image`.
pub(crate) fn clipboard_has_picture(viewer: &Viewer) -> bool {
    let formats = viewer.scroll.clipboard().formats();
    formats.contains_type(gdk::Texture::static_type())
        || formats
            .mime_types()
            .iter()
            .any(|mime| mime.starts_with("image/"))
}

fn paste_image_to(viewer: &Viewer, target: Option<PasteTarget>) {
    let Some(target) = target else {
        viewer.refuse(&tr("paste-open-first"));
        return;
    };
    let clipboard = viewer.scroll.clipboard();
    clipboard.read_texture_async(None::<&gio::Cancellable>, {
        let viewer = viewer.clone();
        move |result| {
            if !is_current_session(&viewer, target.session_id) {
                return;
            }
            match result.ok().flatten() {
                Some(texture) => annotations::stamp_from_image_bytes(
                    &viewer,
                    target.page_index,
                    target.point,
                    texture.save_to_png_bytes().as_ref().to_vec(),
                ),
                None => viewer.refuse(&tr("paste-no-image")),
            }
        }
    });
}

fn paste_target(viewer: &Viewer) -> Option<PasteTarget> {
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let page_index = session.last_visible.map_or(0, |(first, _)| first);
    let page = session.pages.get(page_index)?;
    Some(PasteTarget {
        session_id: state.session_id,
        page_index,
        point: (
            f64::from(page.width_pt) / 2.0,
            f64::from(page.height_pt) / 2.0,
        ),
    })
}

fn drop_file(viewer: &Viewer, page_index: usize, x: f64, y: f64, file: gio::File) {
    let Some(path) = file.path() else {
        viewer.refuse(&tr("drop-not-local"));
        return;
    };
    let Some(session_id) = current_session_id(viewer) else {
        return;
    };
    let Some(point) = selection::pointer_to_pdf(viewer, page_index, x, y) else {
        viewer.refuse(&tr("drop-page-not-ready"));
        return;
    };
    viewer.info(&tr("drop-loading"));
    glib::spawn_future_local({
        let viewer = viewer.clone();
        async move {
            match read_dropped_file(path).await {
                Ok((path, bytes)) => match classify_file_contents(&bytes) {
                    FileDropKind::Pdf if is_current_session(&viewer, session_id) => {
                        open_file(&viewer, path)
                    }
                    FileDropKind::Pdf => {}
                    FileDropKind::Image if is_current_session(&viewer, session_id) => {
                        annotations::stamp_from_image_bytes(&viewer, page_index, point, bytes)
                    }
                    FileDropKind::Image => {}
                    FileDropKind::Unknown => viewer.refuse(&tr("drop-unsupported")),
                },
                Err(error) => viewer.fail(&tr_args("drop-read-failed", &[("error", error.into())])),
            }
        }
    });
}

/// Reads the dropped files one after another, then opens the PDFs among
/// them together, so they keep the order they were dropped in and the first
/// is the one that comes to the front.
fn load_dropped_files(viewer: &Viewer, paths: Vec<PathBuf>, image_refusal: &'static str) {
    viewer.info(&tr("drop-loading"));
    glib::spawn_future_local({
        let viewer = viewer.clone();
        async move {
            let mut pdfs = Vec::with_capacity(paths.len());
            for path in paths {
                match read_dropped_file(path).await {
                    Ok((path, bytes)) => match classify_file_contents(&bytes) {
                        FileDropKind::Pdf => pdfs.push(path),
                        FileDropKind::Image => viewer.refuse(&tr(image_refusal)),
                        FileDropKind::Unknown => viewer.refuse(&tr("drop-unsupported")),
                    },
                    Err(error) => {
                        viewer.fail(&tr_args("drop-read-failed", &[("error", error.into())]))
                    }
                }
            }
            open_files(&viewer, pdfs);
        }
    });
}

async fn read_dropped_file(path: PathBuf) -> Result<(PathBuf, Vec<u8>), String> {
    let read_path = path.clone();
    gio::spawn_blocking(move || std::fs::read(&read_path))
        .await
        .map_err(|_| "file loading stopped unexpectedly".to_string())?
        .map(|bytes| (path, bytes))
        .map_err(|error| error.to_string())
}

fn current_session_id(viewer: &Viewer) -> Option<u64> {
    let state = viewer.state.borrow();
    state.session.as_ref().map(|_| state.session_id)
}

fn is_current_session(viewer: &Viewer, session_id: u64) -> bool {
    let state = viewer.state.borrow();
    session_matches(session_id, state.session.as_ref().map(|_| state.session_id))
}

fn session_matches(captured: u64, current: Option<u64>) -> bool {
    current == Some(captured)
}

/// Routes dropped bytes by signature alone.
///
/// Deliberately *not* a full decode: this runs back on the main context after
/// the read completes, so decoding a large photo here would stall the UI — and
/// the bytes get decoded again by the core stamp builder anyway. Validity is
/// that builder's answer to give; it decodes once and returns a typed error the
/// shell already reports.
///
/// The accepted formats mirror the ones `pdf-annotate` enables, so anything
/// classified here as an image can actually become a stamp.
fn classify_file_contents(bytes: &[u8]) -> FileDropKind {
    if bytes.starts_with(b"%PDF-") {
        return FileDropKind::Pdf;
    }
    match image::guess_format(bytes) {
        Ok(ImageFormat::Png | ImageFormat::Jpeg) => FileDropKind::Image,
        _ => FileDropKind::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::{classify_file_contents, session_matches, FileDropKind};

    #[test]
    fn pdf_content_routes_to_document_opening_regardless_of_filename() {
        assert_eq!(
            classify_file_contents(b"%PDF-1.7\nexample"),
            FileDropKind::Pdf
        );
    }

    #[test]
    fn known_image_content_routes_to_stamp_placement() {
        const PNG: &[u8] = &[
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1,
            8, 4, 0, 0, 0, 181, 28, 12, 2, 0, 0, 0, 11, 73, 68, 65, 84, 120, 156, 99, 252, 255, 31,
            0, 3, 3, 1, 255, 165, 70, 232, 7, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
        ];

        assert_eq!(classify_file_contents(PNG), FileDropKind::Image);
    }

    #[test]
    fn content_without_a_known_signature_is_rejected_before_decoding() {
        assert_eq!(
            classify_file_contents(b"just some text, not a document"),
            FileDropKind::Unknown
        );
    }

    /// A signature the core stamp builder cannot decode is refused here, so the
    /// user gets "neither a PDF nor a supported image" instead of a decoder
    /// error from a format the shell was never going to support.
    #[test]
    fn an_image_format_the_stamp_builder_lacks_is_refused_up_front() {
        assert_eq!(classify_file_contents(b"GIF89a...."), FileDropKind::Unknown);
    }

    /// Classification stops at the signature: a corrupt PNG still routes to the
    /// stamp path, where the core builder decodes it once and reports why.
    #[test]
    fn a_truncated_image_defers_validation_to_the_stamp_builder() {
        assert_eq!(
            classify_file_contents(b"\x89PNG\r\n\x1a\nnot a complete image"),
            FileDropKind::Image
        );
    }

    #[test]
    fn a_replaced_session_rejects_a_stale_callback() {
        assert!(!session_matches(4, Some(5)));
    }

    #[test]
    fn a_closed_document_rejects_an_in_flight_callback() {
        assert!(!session_matches(4, None));
    }

    #[test]
    fn the_unchanged_session_accepts_its_own_callback() {
        assert!(session_matches(4, Some(4)));
    }
}

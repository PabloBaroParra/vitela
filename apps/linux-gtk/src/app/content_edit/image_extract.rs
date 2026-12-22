//! Extract image… (issue #924): the selected image's own pixels, written to
//! a file the user picks.
//!
//! The picture is read from the page as the file holds it, by
//! `pdf_compress::extract`: a plain JPEG is written byte for byte, anything
//! else decoded and written as PNG (or JPEG, when the name chosen says so).
//! Nothing in the document changes, so nothing is recorded or undone.
//!
//! Every refusal is answered before the save dialog opens, the way Replace
//! image answers before its picker (T-204): the menu greys the entry with
//! the reason, and [`extract_selected`] says it again for any path that
//! reaches it without the menu.

use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gio, ApplicationWindow, FileDialog, FileFilter};
use pdf_compress::{ExtractRefusal, ImageFormat};
use pdf_document::ImageItem;

use super::command;
use crate::app::i18n::{tr, tr_args};
use crate::app::state::{DocumentSession, Viewer};

/// The image the menu was opened over, as the file holds it, with the
/// format that keeps it exactly as stored.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Extractable {
    pub(crate) item: ImageItem,
    pub(crate) native: ImageFormat,
    page_number: usize,
}

/// The selected image, ready to extract — or why it cannot be.
///
/// Reads dictionaries only (`pdf_compress::extractable`), never samples, so
/// it is cheap enough to ask every time the menu opens.
pub(crate) fn extractable(viewer: &Viewer) -> Result<Extractable, String> {
    if let Some(refusal) = viewer.text_extraction_refusal() {
        return Err(refusal);
    }
    let state = viewer.state.borrow();
    let session = state.session.as_ref().ok_or_else(nothing_selected)?;
    of_session(session)
}

fn of_session(session: &DocumentSession) -> Result<Extractable, String> {
    let selected = session
        .selected_image
        .as_ref()
        .ok_or_else(nothing_selected)?;
    let document = session
        .document_model
        .as_ref()
        .ok_or_else(nothing_selected)?;
    // The file does not hold the picture the page shows yet: a move would
    // read the same pixels, but a replacement or an insertion would not, and
    // the refusal is the same sentence either way.
    if command::image_already_edited(document, &selected.item) {
        return Err(tr("edit-menu-extract-image-unsaved"));
    }
    // The image as the last checkpoint rebound it, if one did.
    let item = super::image::dealiased(session, selected.item.clone());
    let base = &session
        .save_backing
        .as_ref()
        .ok_or_else(nothing_selected)?
        .base;
    let probe = super::page_probe(document, base, &session.imported_sources, item.page)
        .ok_or_else(nothing_selected)?;
    let native = pdf_compress::extractable(probe.document, probe.object, &item)
        .map_err(|refusal| refusal_text(&refusal))?;
    Ok(Extractable {
        item,
        native,
        page_number: selected.page_index + 1,
    })
}

fn nothing_selected() -> String {
    tr(super::panel::NO_IMAGE_SELECTED)
}

fn refusal_text(refusal: &ExtractRefusal) -> String {
    match refusal {
        ExtractRefusal::Inline => tr("edit-menu-extract-image-inline"),
        ExtractRefusal::Unsupported => tr("edit-menu-extract-image-unsupported"),
        ExtractRefusal::NotFound(reason) => tr_args(
            "edit-menu-extract-image-not-found",
            &[("reason", reason.clone().into())],
        ),
    }
}

/// Asks where to write the selected image, then writes it.
pub(crate) fn extract_selected(window: &ApplicationWindow, viewer: &Viewer) {
    let target = match extractable(viewer) {
        Ok(target) => target,
        Err(refusal) => {
            viewer.refuse(&refusal);
            return;
        }
    };
    let filters = gio::ListStore::new::<FileFilter>();
    let png = filter("edit-extract-image-filter-png", "image/png", &["png"]);
    let jpeg = filter(
        "edit-extract-image-filter-jpeg",
        "image/jpeg",
        &["jpg", "jpeg"],
    );
    filters.append(&png);
    filters.append(&jpeg);
    let chooser = FileDialog::builder()
        .title(tr("edit-extract-image-title"))
        .accept_label(tr("edit-extract-image-accept"))
        .initial_name(file_name(viewer, &target))
        .filters(&filters)
        .default_filter(match target.native {
            ImageFormat::Png => &png,
            ImageFormat::Jpeg => &jpeg,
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
                return;
            };
            let Some(path) = file.path() else {
                viewer.refuse(&tr("write-not-local-file"));
                return;
            };
            let (path, format) = destination(path, target.native);
            confirm_and_write(&window, &viewer, target, path, format);
        }
    });
}

fn filter(name_key: &str, mime: &str, suffixes: &[&str]) -> FileFilter {
    let filter = FileFilter::new();
    filter.set_name(Some(&tr(name_key)));
    filter.add_mime_type(mime);
    for suffix in suffixes {
        filter.add_suffix(suffix);
    }
    filter
}

/// `report-page3-image.jpg`: the document, the page and the format the
/// image is stored as.
fn file_name(viewer: &Viewer, target: &Extractable) -> String {
    let stem = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .map(|session| pdf_save::document_file_stem(&session.base_name).to_owned())
        .unwrap_or_default();
    tr_args(
        "edit-extract-image-file-name",
        &[
            ("document", stem.into()),
            ("page", (target.page_number as i64).into()),
            ("extension", target.native.extension().into()),
        ],
    )
}

/// Where to write and as what, for the `picked` path: the format its own
/// extension names, else `native`'s extension appended.
pub(crate) fn destination(picked: PathBuf, native: ImageFormat) -> (PathBuf, ImageFormat) {
    let named = picked
        .extension()
        .and_then(|extension| extension.to_str())
        .and_then(ImageFormat::of_extension);
    match named {
        Some(named) => (picked, named),
        None => {
            let mut name = picked.into_os_string();
            name.push(".");
            name.push(native.extension());
            (PathBuf::from(name), native)
        }
    }
}

/// Writes the image to `path`, asking first when a file is there: Cancel is
/// the default answer, as for every write that replaces a file.
fn confirm_and_write(
    window: &ApplicationWindow,
    viewer: &Viewer,
    target: Extractable,
    path: PathBuf,
    format: ImageFormat,
) {
    match path.try_exists() {
        Ok(false) => write_extracted(viewer, &target, &path, format),
        Err(error) => viewer.fail(&failed(&path, &error.to_string())),
        Ok(true) => {
            let dialog = crate::app::write::replace_dialog(&tr("comments-export-replace-title"));
            let guard = crate::app::tabs::PromptGuard::hold(viewer);
            dialog.choose(Some(window), None::<&gio::Cancellable>, {
                let viewer = viewer.clone();
                move |response| {
                    drop(guard);
                    if response == Ok(1) {
                        write_extracted(&viewer, &target, &path, format);
                    }
                }
            });
        }
    }
}

/// Reads `target` out of the page again and writes it to `path` as
/// `format`. Refuses when the selection moved on while the dialog was open.
pub(crate) fn write_extracted(
    viewer: &Viewer,
    target: &Extractable,
    path: &Path,
    format: ImageFormat,
) {
    let (bytes, is_cropped) = {
        let state = viewer.state.borrow();
        let Some(session) = state.session.as_ref() else {
            return;
        };
        let bytes = match of_session(session) {
            Ok(now) if now.item == target.item => extracted(session, &now.item, format),
            Ok(_) => Err(tr("edit-menu-selection-gone")),
            Err(refusal) => Err(refusal),
        };
        (bytes, viewer.edit_panel.inspector.is_cropped(session))
    };
    // More than the reader sees of it, who may be about to pass it on.
    let did = if is_cropped {
        "edit-extract-image-did-whole"
    } else {
        "edit-extract-image-did"
    };
    match bytes.map(|bytes| std::fs::write(path, bytes)) {
        Ok(Ok(())) => {
            viewer.success(&tr_args(did, &[("file", display_name(path).into())]));
        }
        Ok(Err(error)) => viewer.fail(&failed(path, &error.to_string())),
        Err(refusal) => viewer.refuse(&refusal),
    }
}

fn extracted(
    session: &DocumentSession,
    item: &ImageItem,
    format: ImageFormat,
) -> Result<Vec<u8>, String> {
    let document = session
        .document_model
        .as_ref()
        .ok_or_else(nothing_selected)?;
    let base = &session
        .save_backing
        .as_ref()
        .ok_or_else(nothing_selected)?
        .base;
    let probe = super::page_probe(document, base, &session.imported_sources, item.page)
        .ok_or_else(nothing_selected)?;
    pdf_compress::extract_image(probe.document, probe.object, item, format)
        .map_err(|refusal| refusal_text(&refusal))
}

fn failed(path: &Path, error: &str) -> String {
    tr_args(
        "edit-extract-image-failed",
        &[("file", display_name(path).into()), ("error", error.into())],
    )
}

fn display_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_name_without_an_extension_gets_the_native_one() {
        assert_eq!(
            destination(PathBuf::from("/tmp/photo"), ImageFormat::Jpeg),
            (PathBuf::from("/tmp/photo.jpg"), ImageFormat::Jpeg)
        );
    }

    #[test]
    fn a_picked_extension_chooses_the_format() {
        assert_eq!(
            destination(PathBuf::from("/tmp/photo.PNG"), ImageFormat::Jpeg),
            (PathBuf::from("/tmp/photo.PNG"), ImageFormat::Png)
        );
        assert_eq!(
            destination(PathBuf::from("/tmp/photo.jpeg"), ImageFormat::Png),
            (PathBuf::from("/tmp/photo.jpeg"), ImageFormat::Jpeg)
        );
    }

    #[test]
    fn an_unknown_extension_is_kept_and_the_native_one_added() {
        assert_eq!(
            destination(PathBuf::from("/tmp/photo.v2"), ImageFormat::Png),
            (PathBuf::from("/tmp/photo.v2.png"), ImageFormat::Png)
        );
    }
}

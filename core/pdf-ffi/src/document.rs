//! `DocumentHandle` (T-039) and the FFI command surface (T-040): open/
//! create_blank/render_page/apply_edit/insert_image_stamp/save, plus the
//! bytes-based `open_from_bytes`/`save_to_bytes` canonical entrypoints
//! (T-068 DELTA).
//!
//! `DocumentHandle` is a UniFFI interface object (Arc-based). Unlike
//! `BitmapHandle`, its state is genuinely mutable (`apply_edit` mutates the
//! pending `Document`), so it wraps `Mutex<DocumentState>` — every exported
//! method locks internally rather than requiring `&mut self`, matching how
//! every other UniFFI interface-object method receives `&self`.
//!
//! ## Path vs. bytes: which is canonical
//!
//! Per spec delta "FileAccessPort" and design.md §3 ("Android shell"):
//! `open_from_bytes`/`save_to_bytes` are the **canonical** cross-platform
//! contract — Android (Storage Access Framework) and iOS (security-scoped
//! bookmarks) never get a plain filesystem path, only a byte stream. `open`/
//! `save_to_path` remain as thin conveniences layered on top (read/write the
//! file, then delegate) — useful for the GTK4 shell even though it actually
//! bypasses this crate entirely (direct crate dependency, per design.md's
//! "GTK4 FFI bypass" decision) and for any future desktop shell that already
//! has a path in hand.
//!
//! ## Known limitation: `render_page` renders the last-opened/saved bytes
//!
//! The render-side handle (`pdf_render::DocumentHandle`) is opened once, at
//! `open`/`open_from_bytes`/`create_blank_document` time, from a real byte
//! buffer pdfium can parse. It is **not** re-derived after `apply_edit`/
//! `insert_image_stamp` — those mutate the pure `pdf_document::Document`
//! model only. Rendering a page that reflects newly-applied-but-unsaved
//! edits requires `save_to_bytes` followed by opening a *new* `DocumentHandle`
//! from the returned bytes. This mirrors the architecture Batches 3-6 already
//! established (no live pdfium-sync mechanism exists yet) and is deferred as
//! a follow-up, not a Batch 7 regression.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use pdf_document::{
    AnnotationId, AnnotationKind, Command, CommentMeta, Document, ImageItem, PageId, TextRun,
};
use pdf_manip::LopdfDocument;

use crate::error::FfiError;
use crate::form::{self, FfiFormField};
use crate::selection::FfiPageCharacters;
use crate::types::{
    FfiAnnotation, FfiAnnotationKind, FfiContentImageItem, FfiContentPathItem, FfiContentTextRun,
    FfiDocumentInfo, FfiEditCommand, FfiOrientation, FfiPageContent, FfiPageDimensions,
    FfiPageSize, FfiPoint, FfiRect, FfiRenderOptions, FfiRenderTile, FfiSaveIntent,
    FfiSearchResult, FfiSignatureAcknowledgement, FfiTextRun,
};
use crate::BitmapHandle;

mod checkpoint;

pub(crate) struct DocumentState {
    document: Document,
    base: LopdfDocument,
    /// `None` for a freshly created document with nothing yet saved (forces
    /// a full rewrite on first save — mirrors `pdf_save::SaveInput`'s own
    /// contract).
    original_bytes: Option<Vec<u8>>,
    /// `None` when the render-side pdfium document could not be opened
    /// (e.g. a brand-new blank document with zero pages) — `render_page`
    /// reports `FfiError::DocumentNotFound` in that case.
    render_doc: Option<pdf_render::DocumentHandle>,
    /// The password pdfium needs to reopen this document's bytes, kept only
    /// so [`refresh_preview`] can rebuild `render_doc` from an encrypted
    /// snapshot, and [`crate::output_snapshot`] can reopen a save of it.
    /// `None` for an unencrypted or freshly created document.
    ///
    /// Held for the life of the handle because that is exactly as long as the
    /// render side may need to be rebuilt; it never leaves this crate, is
    /// never logged, and dies with the handle.
    render_password: Option<String>,
    /// Hands out the id of each annotation this session adds; the rule is
    /// the core's (`pdf_annotate::session`).
    annotation_ids: pdf_annotate::AnnotationIdCursor,
    /// Each base page's rotation as the file was opened, which
    /// [`DocumentState::page_dimensions`] hands to
    /// `pdf_manip::current_page_dimensions` to tell whether a pending
    /// rotation has put a page on its side since.
    opened_rotations: pdf_manip::OpenedRotations,
    /// Every PDF [`crate::import_pdf`] brought into this session, under the
    /// id its pages' `PageOrigin::Imported` names.
    ///
    /// Kept for the handle's life, not dropped when an undo takes an import's
    /// pages back out: a redo puts them back, and from then on every save,
    /// preview and content read has to be able to materialize them again.
    imported: pdf_save::ImportedSourceRegistry,
    /// The bases this session's edits were written into in memory, so a
    /// second edit of an edited item needs no save and reopen. See
    /// [`checkpoint`].
    checkpoints: pdf_save::Checkpoints<checkpoint::Base>,
}

impl DocumentState {
    fn new(
        document: Document,
        base: pdf_manip::LopdfDocument,
        original_bytes: Option<Vec<u8>>,
        render_doc: Option<pdf_render::DocumentHandle>,
        render_password: Option<String>,
    ) -> Self {
        // Read before any edit exists: at open every page is a base page
        // sitting at its own base index, so position and base index agree.
        let opened_rotations = pdf_manip::OpenedRotations::capture(&document);
        // Past the ids of the comments lifted from the file on open.
        let annotation_ids = pdf_annotate::AnnotationIdCursor::for_document(&document);
        DocumentState {
            document,
            base,
            original_bytes,
            render_doc,
            render_password,
            annotation_ids,
            opened_rotations,
            imported: pdf_save::ImportedSourceRegistry::new(),
            checkpoints: Default::default(),
        }
    }

    /// The page at `position` — the only way a `page` crossing this boundary
    /// becomes a `PageId`.
    ///
    /// Every shell addresses pages by where they are: it renders position
    /// `n`, draws on position `n`, and `render_page` itself takes a position.
    /// Reading that number as an id instead only works while the two
    /// coincide, which they do on open (`populate_document` hands out
    /// `PageId(0..n)`) and stop doing after the first move, removal or
    /// insertion — after which an annotation lands on whichever page owns
    /// that id, wherever it has gone.
    pub(crate) fn page_id(&self, position: u32) -> Result<PageId, FfiError> {
        self.document
            .page_id_at(position as usize)
            .ok_or(FfiError::PageIndexOutOfBounds { index: position })
    }

    fn page_ids(&self, positions: &[u32]) -> Result<Vec<PageId>, FfiError> {
        positions
            .iter()
            .map(|&position| self.page_id(position))
            .collect()
    }

    /// Where the page `id` sits now — the outbound half of [`Self::page_id`].
    /// `None` only for an id no page holds, which an annotation or field
    /// cannot carry: removing a page removes what is anchored to it.
    fn page_position(&self, id: PageId) -> Option<u32> {
        self.document.render_index(id).map(|index| index as u32)
    }

    pub(crate) fn text_run(&self, item: FfiContentTextRun) -> Result<TextRun, FfiError> {
        let page = self.page_id(item.page)?;
        Ok(TextRun {
            page,
            ..item.into()
        })
    }

    pub(crate) fn image_item(&self, item: FfiContentImageItem) -> Result<ImageItem, FfiError> {
        let page = self.page_id(item.page)?;
        Ok(ImageItem {
            page,
            ..item.into()
        })
    }

    pub(crate) fn path_item(
        &self,
        item: FfiContentPathItem,
    ) -> Result<pdf_document::PathItem, FfiError> {
        let page = self.page_id(item.page)?;
        Ok(pdf_document::PathItem {
            page,
            ..item.into()
        })
    }

    /// Every page's size in points, in the order the document has them
    /// **now** — what a shell lays out once `refresh_preview` shows a
    /// reorder, insertion or rotation. The rule lives in
    /// `pdf_manip::current_page_dimensions`.
    fn page_dimensions(&self) -> Vec<FfiPageDimensions> {
        self.with_imported_sources(|sources| {
            pdf_manip::current_page_dimensions(
                &self.document,
                &self.base,
                &self.opened_rotations,
                |id| sources.get(id),
            )
            .into_iter()
            .map(Into::into)
            .collect()
        })
    }

    /// The `AddAnnotation` command for `new` on the page at `position` — the
    /// id and the build are the core's (`pdf_annotate::add_annotation`).
    fn add_annotation(
        &mut self,
        position: u32,
        new: pdf_annotate::NewAnnotation,
    ) -> Result<Command, FfiError> {
        let page = self.page_id(position)?;
        Ok(pdf_annotate::add_annotation(
            &mut self.annotation_ids,
            page,
            new,
        )?)
    }

    /// `change` applied to annotation `annotation_id`, or `None` for a retype
    /// that changes nothing (`pdf_annotate::change_annotation`).
    fn change_annotation(
        &self,
        annotation_id: u64,
        change: pdf_annotate::AnnotationChange,
    ) -> Result<Option<Command>, FfiError> {
        Ok(pdf_annotate::change_annotation(
            &self.document.annotations,
            AnnotationId(annotation_id),
            change,
        )?)
    }

    /// Translates an FFI-facing edit command into the real
    /// `pdf_document::Command`, allocating fresh page/annotation ids and
    /// resolving what an edit of an existing annotation or field has to
    /// carry from the current model.
    ///
    /// `None` when the edit changes nothing and must record no step — today
    /// only a retype to the text a box already has (the core's rule,
    /// `pdf_annotate::change_annotation`).
    fn build_core_command(&mut self, command: FfiEditCommand) -> Result<Option<Command>, FfiError> {
        use pdf_annotate::{AnnotationChange, NewAnnotation};
        Ok(Some(match command {
            FfiEditCommand::RotatePage {
                page,
                delta_degrees,
            } => Command::RotatePage {
                page: self.page_id(page)?,
                delta_degrees,
            },
            FfiEditCommand::InsertBlankPage {
                index,
                size,
                orientation,
            } => {
                // Mirrors `RemovePage` below. The bound is `len`, not
                // `len - 1`: inserting one past the last page appends. The
                // core rejects an out-of-range index too, but only as
                // `false` — this is where the index is still around to name
                // in the error a shell will show.
                if index as usize > self.document.pages.len() {
                    return Err(FfiError::PageIndexOutOfBounds { index });
                }
                // The id comes from the document, which is the only thing
                // that knows which ids are already spent. This crate used to
                // carry its own monotonic counter; two shells independently
                // arriving at the same counter was the signal that the
                // invariant belonged to the model.
                Command::insert_blank_page(
                    &mut self.document,
                    index as usize,
                    size.into(),
                    orientation.into(),
                )
                .ok_or(FfiError::InvalidSaveRequest {
                    detail: "page id space is exhausted".to_string(),
                })?
            }
            FfiEditCommand::RemovePage { index } => {
                // The constructor captures the page *and* the annotations and
                // form fields anchored to it, so undo restores all of it as
                // one step and the removal cannot leave behind an orphan that
                // `pdf-save` would refuse to write.
                Command::remove_page(&self.document, index as usize)
                    .ok_or(FfiError::PageIndexOutOfBounds { index })?
            }
            // The core names which position was out of range; see
            // `pdf_document::page_range`.
            FfiEditCommand::MovePages { from, count, to } => {
                Command::move_pages(&self.document, from as usize, count as usize, to as usize)?
            }
            FfiEditCommand::RemovePages { index, count } => {
                // `remove_pages` for the reason `RemovePage` uses
                // `remove_page`: it captures what is anchored to *every* page
                // of the run. It refuses an empty or out-of-range run itself;
                // the start is what this error can name.
                Command::remove_pages(&self.document, index as usize, count as usize)
                    .ok_or(FfiError::PageIndexOutOfBounds { index })?
            }
            FfiEditCommand::RotatePages {
                from,
                count,
                delta_degrees,
            } => {
                Command::rotate_pages(&self.document, from as usize, count as usize, delta_degrees)?
            }
            FfiEditCommand::AddHighlight { page, rect, color } => self.add_annotation(
                page,
                NewAnnotation::Highlight {
                    rect: rect.into(),
                    color: color.into(),
                },
            )?,
            FfiEditCommand::AddUnderline { page, rect, color } => self.add_annotation(
                page,
                NewAnnotation::Underline {
                    rect: rect.into(),
                    color: color.into(),
                },
            )?,
            FfiEditCommand::AddStrikeout { page, rect, color } => self.add_annotation(
                page,
                NewAnnotation::Strikeout {
                    rect: rect.into(),
                    color: color.into(),
                },
            )?,
            FfiEditCommand::AddShape { page, rect, color } => self.add_annotation(
                page,
                NewAnnotation::Shape {
                    rect: rect.into(),
                    color: color.into(),
                },
            )?,
            FfiEditCommand::AddInk {
                page,
                points,
                color,
            } => self.add_annotation(
                page,
                NewAnnotation::Ink {
                    points: points.into_iter().map(|p| (p.x, p.y)).collect(),
                    color: color.into(),
                },
            )?,
            FfiEditCommand::AddStyledShape {
                page,
                rect,
                color,
                style,
            } => {
                let shape = NewAnnotation::Shape {
                    rect: rect.into(),
                    color: color.into(),
                };
                crate::annotation_style::styled(self.add_annotation(page, shape)?, style)?
            }
            FfiEditCommand::AddStyledInk {
                page,
                points,
                color,
                style,
            } => {
                let ink = NewAnnotation::Ink {
                    points: points.into_iter().map(|p| (p.x, p.y)).collect(),
                    color: color.into(),
                };
                crate::annotation_style::styled(self.add_annotation(page, ink)?, style)?
            }
            FfiEditCommand::AddTextNote {
                page,
                rect,
                contents,
            } => self.add_annotation(
                page,
                NewAnnotation::TextNote {
                    rect: rect.into(),
                    contents,
                },
            )?,
            FfiEditCommand::AddFreeText {
                page,
                rect,
                contents,
            } => self.add_annotation(
                page,
                NewAnnotation::FreeText {
                    rect: rect.into(),
                    contents,
                },
            )?,
            FfiEditCommand::SetAnnotationContents {
                annotation_id,
                contents,
            } => {
                return self
                    .change_annotation(annotation_id, AnnotationChange::SetContents(contents));
            }
            FfiEditCommand::RemoveAnnotation { annotation_id } => pdf_annotate::remove_annotation(
                &self.document.annotations,
                AnnotationId(annotation_id),
            )?,
            FfiEditCommand::MoveAnnotation {
                annotation_id,
                dx,
                dy,
            } => return self.change_annotation(annotation_id, AnnotationChange::Move { dx, dy }),
            FfiEditCommand::DuplicateAnnotation {
                annotation_id,
                dx,
                dy,
            } => pdf_annotate::duplicate_annotation(
                &mut self.annotation_ids,
                &self.document.annotations,
                AnnotationId(annotation_id),
                (dx, dy),
            )?,
            FfiEditCommand::AddCommentReply {
                annotation_id,
                contents,
            } => pdf_annotate::add_reply(
                &mut self.annotation_ids,
                &self.document.annotations,
                AnnotationId(annotation_id),
                contents,
                CommentMeta::default(),
            )?,
            FfiEditCommand::SetCommentResolved {
                annotation_id,
                resolved,
            } => {
                let id = AnnotationId(annotation_id);
                let command = pdf_annotate::set_review_state(
                    &mut self.annotation_ids,
                    &self.document.annotations,
                    id,
                    crate::comments::review_status(resolved),
                    CommentMeta::default(),
                )?;
                // What the thread already is records no step.
                let was = pdf_save::comment_threads(&self.document, &self.base, &self.imported)
                    .into_iter()
                    .find(|thread| thread.root.annotation == Some(id))
                    .and_then(|thread| thread.state)
                    .is_some_and(|state| state.status.is_resolved());
                if was == resolved {
                    return Ok(None);
                }
                command
            }
            FfiEditCommand::SetCommentText {
                annotation_id,
                contents,
            } => {
                let id = AnnotationId(annotation_id);
                return Ok(pdf_annotate::edit_comment_text(
                    &self.document,
                    id,
                    &contents,
                    None,
                )?);
            }
            FfiEditCommand::RemoveCommentThreads { annotation_ids } => {
                let roots: Vec<_> = annotation_ids.into_iter().map(AnnotationId).collect();
                return Ok(pdf_annotate::remove_comment_threads(
                    &self.document.annotations,
                    &roots,
                )?
                .command);
            }
            FfiEditCommand::SetCommentLocked {
                annotation_id,
                locked,
            } => {
                return Ok(pdf_annotate::set_comment_locked(
                    &self.document.annotations,
                    AnnotationId(annotation_id),
                    locked,
                )?)
            }
            FfiEditCommand::ResizeAnnotation {
                annotation_id,
                rect,
            } => {
                return self.change_annotation(annotation_id, AnnotationChange::Resize(rect.into()))
            }
            FfiEditCommand::RestyleAnnotation {
                annotation_id,
                color,
            } => {
                return self
                    .change_annotation(annotation_id, AnnotationChange::Restyle(color.into()))
            }
            FfiEditCommand::SetAnnotationStyle {
                annotation_id,
                style,
            } => {
                return crate::annotation_style::set_style(
                    &self.document.annotations,
                    annotation_id,
                    style,
                )
            }
            FfiEditCommand::ReplaceTextRunContent { item, after } => {
                Command::ReplaceTextRunContent {
                    item: self.text_run(item)?,
                    after,
                }
            }
            FfiEditCommand::ReplaceTextRunWithInsertedFont { item, after } => {
                Command::ReplaceTextRunWithInsertedFont {
                    item: self.text_run(item)?,
                    after,
                }
            }
            FfiEditCommand::InsertTextRun { item } => Command::InsertTextRun(self.text_run(item)?),
            FfiEditCommand::RemoveTextRun { item } => Command::RemoveTextRun(self.text_run(item)?),
            FfiEditCommand::MoveTextRun { item, to } => Command::MoveTextRun {
                item: self.text_run(item)?,
                to: to.into(),
            },
            FfiEditCommand::RestyleTextRun { item, from, to } => Command::RestyleTextRun {
                item: self.text_run(item)?,
                from: from.into(),
                to: to.into(),
            },
            FfiEditCommand::InsertImage { item, source } => Command::InsertImage {
                item: self.image_item(item)?,
                source,
            },
            FfiEditCommand::RemoveImage { item, source } => Command::RemoveImage {
                item: self.image_item(item)?,
                source,
            },
            FfiEditCommand::MoveImage { item, to } => Command::MoveImage {
                item: self.image_item(item)?,
                to: to.into(),
            },
            FfiEditCommand::ResizeImage { item, to } => Command::ResizeImage {
                item: self.image_item(item)?,
                to: to.into(),
            },
            FfiEditCommand::ReplaceImageSource { item, after } => Command::ReplaceImageSource {
                item: self.image_item(item)?,
                after,
            },
            FfiEditCommand::MovePath { item, to } => Command::MovePath {
                item: self.path_item(item)?,
                to: to.into(),
            },
            FfiEditCommand::ResizePath { item, to } => Command::ResizePath {
                item: self.path_item(item)?,
                to: to.into(),
            },
            FfiEditCommand::RemovePath { item } => Command::RemovePath(self.path_item(item)?),
            // A stamp's positions are resolved here, once: the core names its
            // pages by identity, so it stays on them through a later reorder.
            FfiEditCommand::AddWatermark { watermark } => {
                Command::AddWatermark(pdf_document::Watermark {
                    pages: self.page_ids(&watermark.pages)?,
                    mark: pdf_document::WatermarkMark::Text {
                        text: watermark.text,
                        font_size: watermark.font_size,
                        color: watermark.color.into(),
                    },
                    opacity: watermark.opacity,
                    rotation_degrees: watermark.rotation_degrees,
                    layer: watermark.layer.into(),
                })
            }
            FfiEditCommand::AddImageWatermark { watermark } => {
                Command::AddWatermark(pdf_document::Watermark {
                    pages: self.page_ids(&watermark.pages)?,
                    mark: pdf_document::WatermarkMark::Image {
                        bytes: watermark.image,
                        scale: watermark.scale,
                    },
                    opacity: watermark.opacity,
                    rotation_degrees: watermark.rotation_degrees,
                    layer: watermark.layer.into(),
                })
            }
            FfiEditCommand::AddTextField {
                page,
                rect,
                style,
                multiline,
                max_len,
            } => form::add_field(
                &self.document,
                self.page_id(page)?,
                rect,
                style,
                pdf_document::FormFieldKind::Text { multiline, max_len },
            )?,
            FfiEditCommand::AddCheckbox { page, rect, style } => form::add_field(
                &self.document,
                self.page_id(page)?,
                rect,
                style,
                pdf_document::FormFieldKind::Checkbox,
            )?,
            FfiEditCommand::AddRadioGroup {
                page,
                rect,
                style,
                options,
            } => form::add_field(
                &self.document,
                self.page_id(page)?,
                rect,
                style,
                pdf_document::FormFieldKind::RadioGroup {
                    options: options.into_iter().map(Into::into).collect(),
                },
            )?,
            FfiEditCommand::AddDefaultRadioGroup { page, rect, style } => {
                let rect = pdf_document::Rect::from(rect);
                form::add_field(
                    &self.document,
                    self.page_id(page)?,
                    rect.into(),
                    style,
                    pdf_document::FormFieldKind::RadioGroup {
                        options: pdf_form::default_radio_options(rect),
                    },
                )?
            }
            FfiEditCommand::AddDropdown {
                page,
                rect,
                style,
                options,
                editable,
            } => form::add_field(
                &self.document,
                self.page_id(page)?,
                rect,
                style,
                pdf_document::FormFieldKind::Dropdown { options, editable },
            )?,
            FfiEditCommand::RemoveFormField { field_id } => {
                form::remove_field(&self.document, field_id)?
            }
            FfiEditCommand::MoveFormField { field_id, to } => {
                form::move_field(&self.document, field_id, to)?
            }
            FfiEditCommand::ResizeFormField { field_id, to } => {
                form::resize_field(&self.document, field_id, to)?
            }
            FfiEditCommand::RestyleFormField { field_id, style } => {
                form::restyle_field(&self.document, field_id, style)?
            }
            FfiEditCommand::SetFieldValue { field_id, value } => {
                form::set_field_value(&self.document, field_id, value)?
            }
            FfiEditCommand::RenameFormField { field_id, name } => {
                form::rename_field(&self.document, field_id, name)?
            }
            FfiEditCommand::SetDocumentInfo { after } => {
                let before = pdf_save::pending_document_info(&self.document)
                    .cloned()
                    .unwrap_or_else(|| self.base.document_info());
                Command::SetDocumentInfo {
                    before,
                    after: after.into(),
                }
            }
        }))
    }
}

impl Drop for DocumentState {
    fn drop(&mut self) {
        if let Some(doc) = self.render_doc.take() {
            // Best-effort: the pdfium actor may already be shutting down at
            // process exit, in which case there is nothing left to leak.
            let _ = pdf_render::PdfiumRenderer::new().close_document(doc);
        }
    }
}

/// Opaque handle to an open (or freshly created) document. See module docs
/// for the mutability model and the `render_page` staleness limitation.
#[derive(uniffi::Object)]
pub struct DocumentHandle {
    state: Mutex<DocumentState>,
}

impl DocumentHandle {
    fn new(state: DocumentState) -> Arc<Self> {
        Arc::new(DocumentHandle {
            state: Mutex::new(state),
        })
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, DocumentState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl DocumentState {
    /// The save this handle's state describes, in `pdf-save`'s own words,
    /// handed to `f`.
    ///
    /// One constructor rather than a struct literal per entry point: every
    /// save-shaped function here — ordinary, compressed, and the two
    /// questions asked before them — has to describe *the same save*, or the
    /// answer a shell gets stops being about the file it is going to write.
    /// `intent` and `signatures` stay arguments because they are the only
    /// two fields a caller actually decides.
    ///
    /// A closure rather than a returned `SaveInput` because the imported
    /// sources it carries are a borrowed list this call builds: see
    /// [`Self::with_imported_sources`].
    pub(crate) fn with_save_input<R>(
        &self,
        intent: FfiSaveIntent,
        signatures: FfiSignatureAcknowledgement,
        f: impl FnOnce(pdf_save::SaveInput<'_>) -> R,
    ) -> R {
        self.with_save_source(|source| {
            f(source.input_for(source.document, intent.into(), signatures.into()))
        })
    }

    /// This session's model, base, original bytes and imported PDFs as the
    /// [`pdf_save::SaveSource`] the `pdf-save` orchestrations that pick their
    /// own intent and signature policy take — [`protect_to_bytes`] and
    /// [`crate::extract::extract_pages_to_pdf`].
    pub(crate) fn with_save_source<R>(&self, f: impl FnOnce(pdf_save::SaveSource<'_>) -> R) -> R {
        self.with_imported_sources(|imported_sources| {
            f(pdf_save::SaveSource {
                document: &self.document,
                base: &self.base,
                original_bytes: self.original_bytes.as_deref(),
                imported_sources,
            })
        })
    }

    /// This session's imported PDFs as the registry `pdf-save` resolves
    /// imported pages through, handed to `f`.
    ///
    /// `ImportedSources` borrows a list of `(id, &document)` pairs rather
    /// than owning one, so the list is built here and lives exactly as long
    /// as the call. Every save, preview and content read goes through this:
    /// one that passed `ImportedSources::none()` instead would refuse the
    /// first imported page it met.
    pub(crate) fn with_imported_sources<R>(
        &self,
        f: impl FnOnce(pdf_save::ImportedSources<'_, '_>) -> R,
    ) -> R {
        let sources = self.imported.pairs();
        f(pdf_save::ImportedSources::new(&sources))
    }

    /// Runs one of `pdf_save::record`'s entry points over this session's
    /// model, base and imported PDFs — the queue policy every shell shares.
    pub(crate) fn record(
        &mut self,
        f: impl FnOnce(
            &mut Document,
            &LopdfDocument,
            pdf_save::ImportedSources<'_, '_>,
        ) -> Result<(), pdf_save::RecordError>,
    ) -> Result<(), FfiError> {
        let sources = self.imported.pairs();
        f(
            &mut self.document,
            &self.base,
            pdf_save::ImportedSources::new(&sources),
        )
        .map_err(Into::into)
    }

    /// Adds every page of every source in `sources` at `index` as one
    /// undoable `ImportPages` and keeps the sources for every later save —
    /// `pdf_save::import_sources` over this session's model and registry.
    ///
    /// A source is taken out of its slot only once the import applied: a
    /// refused import leaves the caller holding every source.
    pub(crate) fn import_sources(
        &mut self,
        index: usize,
        sources: &mut [&mut Option<LopdfDocument>],
    ) -> Result<pdf_save::ImportOutcome, FfiError> {
        pdf_save::import_sources(&mut self.document, &mut self.imported, index, sources)
            .map_err(Into::into)
    }

    /// A read-only view of the live document model, for callers (like
    /// [`crate::extract`]) that need to clone it before mutating the clone.
    pub(crate) fn document(&self) -> &Document {
        &self.document
    }

    pub(crate) fn document_mut(&mut self) -> &mut Document {
        &mut self.document
    }

    /// Why `document` could not survive a full rewrite, or `None` when it
    /// could — see [`full_rewrite_blocker`], the free function this
    /// delegates to.
    pub(crate) fn full_rewrite_blocker(&self) -> Option<pdf_save::RewriteBlocker> {
        full_rewrite_blocker(&self.document)
    }

    /// Whether the file this handle was opened from carries a digital
    /// signature — read straight off `base`, the same way
    /// `pdf_manip::document_has_signatures` is asked everywhere else in this
    /// workspace, because a signature is a property of the bytes as opened,
    /// not of the pending edit model.
    pub(crate) fn has_signatures(&self) -> bool {
        pdf_manip::document_has_signatures(&self.base)
    }

    /// The file as opened, for callers that read its structure rather than
    /// the pending edit model — [`crate::sign`] naming a new signature field
    /// past the ones the file already carries.
    pub(crate) fn base(&self) -> &LopdfDocument {
        &self.base
    }

    /// The bytes a signature is computed over, and the password that opens
    /// them.
    ///
    /// The file as opened while no edit is applied — so a signature the file
    /// already carries is left byte-for-byte intact under the new revision.
    /// Otherwise the session as the next save would write it: a shell that
    /// saves without reopening keeps its edits applied on this handle, and
    /// the file the user saved is that serialization, not `original_bytes`.
    /// A save that would break an existing signature is refused rather than
    /// signed over.
    pub(crate) fn signing_input(&self) -> Result<(Vec<u8>, Option<String>), FfiError> {
        let bytes = match &self.original_bytes {
            Some(bytes) if !self.document.pending_edits.can_undo() => bytes.clone(),
            _ => self.with_save_input(
                FfiSaveIntent::Default,
                FfiSignatureAcknowledgement::Unacknowledged,
                pdf_save::save_document,
            )?,
        };
        Ok((bytes, self.render_password.clone()))
    }

    /// Records the explicit-strip audit event when `intent` asks for one —
    /// see [`record_strip_consent_if_requested`], which this exists to reach
    /// from the sibling modules that cannot see this struct's fields.
    pub(crate) fn record_strip_consent(&mut self, intent: FfiSaveIntent) {
        record_strip_consent_if_requested(&mut self.document, intent);
    }

    /// The pdfium side of this handle, for sibling modules that render.
    pub(crate) fn render_doc(&self) -> Option<pdf_render::DocumentHandle> {
        self.render_doc
    }

    /// The password [`Self::render_doc`] was opened with, for the one sibling
    /// that reopens a save of this handle: [`crate::output_snapshot`].
    pub(crate) fn render_password(&self) -> Option<&str> {
        self.render_password.as_deref()
    }

    pub(crate) fn text_extraction_allowed(&self) -> bool {
        text_extraction_is_allowed(&self.document)
    }

    /// Refuses unless this document permits text extraction — the gate in
    /// front of every text read, applied by `pdf-manip`.
    pub(crate) fn ensure_text_extraction_allowed(&self) -> Result<(), FfiError> {
        pdf_manip::ensure_text_extraction_allowed(self.document.security.as_ref())
            .map_err(Into::into)
    }

    /// The render-side document a text read runs against, behind the
    /// extraction gate: the permission is checked first, so a restricted
    /// document is refused even when it has nothing to render.
    fn text_render_doc(&self) -> Result<pdf_render::DocumentHandle, FfiError> {
        self.ensure_text_extraction_allowed()?;
        self.render_doc.ok_or(FfiError::DocumentNotFound)
    }
}

/// Applies `pdf-manip`'s permission rule to this handle's document.
///
/// The rule itself lives in `pdf_manip::text_extraction_is_allowed` — the
/// layer that owns `/P` bit semantics — so this boundary and the GTK4 shell,
/// which links the core crates directly instead of crossing UniFFI, refuse
/// the same documents.
pub(crate) fn text_extraction_is_allowed(document: &Document) -> bool {
    pdf_manip::text_extraction_is_allowed(document.security.as_ref())
}

fn annotation_editing_is_allowed(document: &Document) -> bool {
    pdf_manip::annotation_editing_is_allowed(document.security.as_ref())
}

/// The page-content twin of [`annotation_editing_is_allowed`], gated on the
/// modify-contents bit instead of the annotate one, and on whether a full
/// rewrite could keep the document's encryption. The rule is
/// `pdf_save::content_editing_allowed`, shared with every boundary.
pub(crate) fn content_editing_is_allowed(document: &Document) -> bool {
    pdf_save::content_editing_allowed(document.security.as_ref())
}

/// Why a full rewrite of `document` could not reproduce its encryption, or
/// `None` when it could.
///
/// Delegates to `pdf_save::full_rewrite_blocker`, the same function the save
/// encoder consults, rather than restating its rule here: this used to be a
/// local copy that checked only the password half and therefore waved an
/// AES-256 document through to a save that refused it.
fn full_rewrite_blocker(document: &Document) -> Option<pdf_save::RewriteBlocker> {
    pdf_save::full_rewrite_blocker(document.security.as_ref())
}

/// What `command` is, in the terms `pdf_save::check_edit` asks about — read
/// off the FFI command because the gate runs before `build_core_command`.
///
/// Each field is this module's own predicate. Every one of them agrees with
/// `pdf_save::EditClass::of` on the command `build_core_command` turns it
/// into (`the_ffi_classes_match_the_core_classes_of_the_built_commands`), so
/// the two boundaries classify the same edit the same way.
fn edit_class(command: &FfiEditCommand) -> pdf_save::EditClass {
    pdf_save::EditClass {
        annotation: is_annotation_command(command),
        document_assembly: is_document_assembly_command(command),
        structural_form: form::is_structural_form_command(command),
        content: is_content_command(command),
        page_structure: is_page_structure_command(command),
    }
}

/// Whether `command` rewrites a page's own content — text runs and images —
/// as opposed to an annotation drawn over it or the page structure around
/// it. These are the commands `pdf_save::content` replays into the content
/// stream at save time (Batch 21), the watermark stamp among them.
fn is_content_command(command: &FfiEditCommand) -> bool {
    matches!(
        command,
        FfiEditCommand::ReplaceTextRunContent { .. }
            | FfiEditCommand::ReplaceTextRunWithInsertedFont { .. }
            | FfiEditCommand::InsertTextRun { .. }
            | FfiEditCommand::RemoveTextRun { .. }
            | FfiEditCommand::MoveTextRun { .. }
            | FfiEditCommand::RestyleTextRun { .. }
            | FfiEditCommand::InsertImage { .. }
            | FfiEditCommand::RemoveImage { .. }
            | FfiEditCommand::MoveImage { .. }
            | FfiEditCommand::ResizeImage { .. }
            | FfiEditCommand::ReplaceImageSource { .. }
            | FfiEditCommand::MovePath { .. }
            | FfiEditCommand::ResizePath { .. }
            | FfiEditCommand::RemovePath { .. }
            | FfiEditCommand::AddWatermark { .. }
            | FfiEditCommand::AddImageWatermark { .. }
    )
}

/// Whether `command` changes which pages the document has, in what order, or
/// how they are turned — the PDF document-assembly permission (`/P` bit 11),
/// which no command crossing this boundary used to be checked against at all.
///
/// The core twin is `pdf_document::Command::is_document_assembly_edit`; this
/// classifies the FFI command instead because the check has to happen before
/// `build_core_command`, which can allocate ids and read the page model.
fn is_document_assembly_command(command: &FfiEditCommand) -> bool {
    is_page_structure_command(command)
        || matches!(
            command,
            FfiEditCommand::RotatePage { .. } | FfiEditCommand::RotatePages { .. }
        )
}

/// Whether `command` changes which pages the document has or in what order —
/// the FFI twin of `pdf_document::Command::is_page_structure_edit`, and
/// narrower than [`is_document_assembly_command`] by exactly the rotations,
/// `RotatePage` and `RotatePages`.
///
/// The distinction is not cosmetic here: `pdf_save::has_structural_page_changes`
/// compares page identity and origin, so a rotation stays on the incremental
/// writer while everything this predicate names forces a full rewrite. Asking
/// the rewrite question about a rotation would refuse an edit that saves
/// perfectly well.
fn is_page_structure_command(command: &FfiEditCommand) -> bool {
    matches!(
        command,
        FfiEditCommand::InsertBlankPage { .. }
            | FfiEditCommand::RemovePage { .. }
            | FfiEditCommand::RemovePages { .. }
            | FfiEditCommand::MovePages { .. }
    )
}

/// Whether `command` edits an annotation rather than page structure — the
/// annotate permission bit (`/P` bit 6) has no say over `RotatePage`,
/// `InsertBlankPage`, `RemovePage`, or any page-content command (Batch 21):
/// editing a page's text/images is a content-modify operation, not an
/// annotation, the same distinction the PDF permission bits themselves draw.
/// Form commands are in: bit 6 is the floor for every one of them.
fn is_annotation_command(command: &FfiEditCommand) -> bool {
    // Exhaustive on purpose: a new command has to be classified here, not
    // fall into either answer by default. The core twin is
    // `Command::is_annotation_edit || Command::is_form_field_edit`.
    match command {
        FfiEditCommand::AddHighlight { .. }
        | FfiEditCommand::AddUnderline { .. }
        | FfiEditCommand::AddStrikeout { .. }
        | FfiEditCommand::AddShape { .. }
        | FfiEditCommand::AddInk { .. }
        | FfiEditCommand::AddStyledShape { .. }
        | FfiEditCommand::AddStyledInk { .. }
        | FfiEditCommand::AddTextNote { .. }
        | FfiEditCommand::AddFreeText { .. }
        | FfiEditCommand::SetAnnotationContents { .. }
        | FfiEditCommand::RemoveAnnotation { .. }
        | FfiEditCommand::MoveAnnotation { .. }
        | FfiEditCommand::DuplicateAnnotation { .. }
        | FfiEditCommand::AddCommentReply { .. }
        | FfiEditCommand::SetCommentResolved { .. }
        | FfiEditCommand::SetCommentText { .. }
        | FfiEditCommand::RemoveCommentThreads { .. }
        | FfiEditCommand::SetCommentLocked { .. }
        | FfiEditCommand::ResizeAnnotation { .. }
        | FfiEditCommand::RestyleAnnotation { .. }
        | FfiEditCommand::SetAnnotationStyle { .. }
        // Bit 6 is the floor for every form command, filling one in included.
        | FfiEditCommand::AddTextField { .. }
        | FfiEditCommand::AddCheckbox { .. }
        | FfiEditCommand::AddRadioGroup { .. }
        | FfiEditCommand::AddDefaultRadioGroup { .. }
        | FfiEditCommand::AddDropdown { .. }
        | FfiEditCommand::RemoveFormField { .. }
        | FfiEditCommand::MoveFormField { .. }
        | FfiEditCommand::ResizeFormField { .. }
        | FfiEditCommand::RestyleFormField { .. }
        | FfiEditCommand::SetFieldValue { .. }
        | FfiEditCommand::RenameFormField { .. } => true,
        FfiEditCommand::RotatePage { .. }
        | FfiEditCommand::RotatePages { .. }
        | FfiEditCommand::InsertBlankPage { .. }
        | FfiEditCommand::RemovePage { .. }
        | FfiEditCommand::RemovePages { .. }
        | FfiEditCommand::MovePages { .. }
        | FfiEditCommand::ReplaceTextRunContent { .. }
        | FfiEditCommand::ReplaceTextRunWithInsertedFont { .. }
        | FfiEditCommand::InsertTextRun { .. }
        | FfiEditCommand::RemoveTextRun { .. }
        | FfiEditCommand::MoveTextRun { .. }
        | FfiEditCommand::RestyleTextRun { .. }
        | FfiEditCommand::InsertImage { .. }
        | FfiEditCommand::RemoveImage { .. }
        | FfiEditCommand::MoveImage { .. }
        | FfiEditCommand::ResizeImage { .. }
        | FfiEditCommand::ReplaceImageSource { .. }
        | FfiEditCommand::MovePath { .. }
        | FfiEditCommand::ResizePath { .. }
        | FfiEditCommand::RemovePath { .. }
        | FfiEditCommand::AddWatermark { .. }
        | FfiEditCommand::AddImageWatermark { .. }
        | FfiEditCommand::SetDocumentInfo { .. } => false,
    }
}

/// The shell-facing shape of one entry of the core's snapshot
/// (`pdf_annotate::annotation_snapshot`, which owns the page position and
/// the free-text layout), or `None` for a kind this API has no shape for.
///
/// `None` rather than a stand-in: an unknown kind used to come out as an
/// empty `TextNote` at (0, 0), which a shell would happily list, select and
/// draw. Skipping it is the honest answer — it stays in the document and in
/// the saved file, it is just not offered for editing.
fn ffi_annotation(snapshot: pdf_annotate::AnnotationSnapshot<'_>) -> Option<FfiAnnotation> {
    let annotation = snapshot.annotation;
    let kind = match &annotation.kind {
        AnnotationKind::Highlight { rect, color, .. } => FfiAnnotationKind::Highlight {
            rect: (*rect).into(),
            color: (*color).into(),
        },
        AnnotationKind::Underline { rect, color, .. } => FfiAnnotationKind::Underline {
            rect: (*rect).into(),
            color: (*color).into(),
        },
        AnnotationKind::Strikeout { rect, color, .. } => FfiAnnotationKind::Strikeout {
            rect: (*rect).into(),
            color: (*color).into(),
        },
        AnnotationKind::Ink { points, color, .. } => FfiAnnotationKind::Ink {
            points: points.iter().map(|&(x, y)| FfiPoint { x, y }).collect(),
            color: (*color).into(),
        },
        AnnotationKind::Shape { rect, color, .. } => FfiAnnotationKind::Shape {
            rect: (*rect).into(),
            color: (*color).into(),
        },
        AnnotationKind::TextNote { rect, contents, .. } => FfiAnnotationKind::TextNote {
            rect: (*rect).into(),
            contents: contents.clone(),
        },
        AnnotationKind::Stamp { rect, .. } => FfiAnnotationKind::Stamp {
            rect: (*rect).into(),
        },
        AnnotationKind::FreeText { rect, contents, .. } => {
            let layout = snapshot.free_text?;
            FfiAnnotationKind::FreeText {
                rect: (*rect).into(),
                contents: contents.clone(),
                font_size_pt: layout.font_size_pt,
                lines: layout.lines.into_iter().map(Into::into).collect(),
            }
        }
        _ => return None,
    };
    Some(FfiAnnotation {
        id: annotation.id.0,
        page: snapshot.page as u32,
        style: crate::annotation_style::style_of(&annotation.kind),
        kind,
    })
}

#[uniffi::export]
impl DocumentHandle {
    /// Current page count of the in-memory document model (reflects
    /// `apply_edit`'s page-structural commands immediately, unlike
    /// rendering — see module docs).
    pub fn page_count(&self) -> u32 {
        self.lock().document.pages.len() as u32
    }

    /// Per-page layout sizes in PDF points, in page order, read from the
    /// last-opened/saved bytes — the same source `render_page` draws from —
    /// so placeholder sizes always match the rendered output, even while
    /// unsaved edits are pending in the document model.
    pub fn page_dimensions(&self) -> Vec<FfiPageDimensions> {
        self.lock().page_dimensions()
    }

    /// Extracts the text runs for one 0-indexed page. Each run has one
    /// PDF-space rectangle per Unicode scalar in its text.
    pub fn text_runs(&self, page_index: u32) -> Result<Vec<FfiTextRun>, FfiError> {
        let render_doc = self.lock().text_render_doc()?;
        pdf_render::PdfiumRenderer::new()
            .text_runs(render_doc, page_index, pdf_render::Priority::Visible)
            .wait()
            .map(|runs| runs.into_iter().map(Into::into).collect())
            .map_err(Into::into)
    }

    /// Loads and flattens one page's characters for caret hit-testing and
    /// selection-rect queries (`FfiPageCharacters`) — the geometry a
    /// drag-select needs on every pointer-move. Same source and same
    /// permission gate as `text_runs`: this is text extraction with the
    /// paint deferred to the shell, not extraction with the pixels
    /// stripped out. Callers should hold the returned handle for the life
    /// of one drag rather than reloading it per pointer-move.
    pub fn page_characters(&self, page_index: u32) -> Result<Arc<FfiPageCharacters>, FfiError> {
        let render_doc = self.lock().text_render_doc()?;
        let runs = pdf_render::PdfiumRenderer::new()
            .text_runs(render_doc, page_index, pdf_render::Priority::Visible)
            .wait()
            .map_err(FfiError::from)?;
        Ok(Arc::new(FfiPageCharacters::new(
            pdf_render::PageCharacters::from_runs(&runs),
        )))
    }

    /// Finds case-sensitive text matches in render-side page order. Whitespace
    /// in the query matches any whitespace on the page, line breaks included.
    /// Search reflects the last-opened/saved bytes until pending edits are saved.
    ///
    /// The match algorithm itself lives in `pdf_render` (beside the text runs
    /// it reads) so this boundary and the GTK shell — which links the render
    /// core directly — share one implementation. The permission gate is shared
    /// the same way: the rule is `pdf_manip::text_extraction_is_allowed`,
    /// applied here to the lopdf security model the render core has no view
    /// of, and applied by the GTK shell to the context it reads with
    /// `pdf_manip::read_security_context`.
    pub fn search(&self, query: String) -> Result<Vec<FfiSearchResult>, FfiError> {
        if query.is_empty() {
            return Ok(Vec::new());
        }

        let render_doc = self.lock().text_render_doc()?;
        pdf_render::PdfiumRenderer::new()
            .search(render_doc, query, pdf_render::Priority::Visible)
            .wait()
            .map(|found| found.into_iter().map(Into::into).collect())
            .map_err(Into::into)
    }

    /// Annotation snapshots in paint order. Querying is read-only and remains
    /// available when editing permission is withheld.
    ///
    /// The comments lifted from the opened file — thread roots, replies,
    /// review states — are not listed: pdfium draws them from their own
    /// dictionaries, so no shell overlay has a shape for one to draw or
    /// select. [`Self::comments`] names them by the ids an edit takes, so a
    /// shell must not treat a comment's id as a selection unless it is also
    /// listed here.
    pub fn annotations(&self) -> Vec<FfiAnnotation> {
        let state = self.lock();
        pdf_annotate::annotation_snapshot(&state.document)
            .into_iter()
            .filter_map(ffi_annotation)
            .collect()
    }

    /// Saved comments and pending notes in page order. The opened file's
    /// comments carry the ids they were lifted into the model under
    /// (`pdf_save::comments`); reading remains available without edit
    /// permission.
    pub fn comments(&self) -> Vec<crate::FfiComment> {
        let state = self.lock();
        pdf_save::comments(&state.document, &state.base, &state.imported)
            .into_iter()
            .map(|comment| crate::FfiComment {
                page: comment.page as u32,
                rect: comment.rect.into(),
                contents: comment.contents,
                author: comment.author,
                date: comment.date,
                annotation_id: comment.annotation.map(|id| id.0),
            })
            .collect()
    }

    /// [`Self::comments`] with each comment's replies under it, and whether
    /// the thread is resolved and locked (`pdf_save::comment_threads`).
    pub fn comment_threads(&self) -> Vec<crate::FfiCommentThread> {
        let state = self.lock();
        pdf_save::comment_threads(&state.document, &state.base, &state.imported)
            .into_iter()
            .map(|thread| crate::comments::ffi_thread(&state.document, thread))
            .collect()
    }

    /// Reports whether a new annotation edit would be allowed by the PDF's
    /// security context.
    pub fn annotation_editing_allowed(&self) -> bool {
        annotation_editing_is_allowed(&self.lock().document)
    }

    /// Whether the document lets its text and graphics be extracted — `/P`
    /// bit 5. The gate `text_runs`, `search` and
    /// [`crate::export_page_image`] all apply, asked up front so a shell can
    /// disable a command instead of letting it fail.
    pub fn text_extraction_allowed(&self) -> bool {
        self.lock().text_extraction_allowed()
    }

    /// Whether the document lets itself be printed — `/P` bit 3, or the
    /// owner password; an unencrypted document always prints. The rule is
    /// `pdf_manip::printing_is_allowed`, shared with the web.
    ///
    /// No FFI call refuses on it: printing has no core entry point of its
    /// own. A shell prints by rendering [`crate::output_snapshot`], which
    /// image export and other output paths use too, so the shell asks this
    /// before offering Print instead.
    pub fn printing_allowed(&self) -> bool {
        pdf_manip::printing_is_allowed(self.lock().document.security.as_ref())
    }

    /// Every AcroForm field the document holds, in `/Fields` write order —
    /// **the side panel's API** (T-140). Fields the opened file already had
    /// are in here too: `pdf_save::document_from_lopdf` populates the set at
    /// open, unlike annotations, which start empty.
    ///
    /// Read-only, so like [`Self::annotations`] it stays available however
    /// restricted the document is.
    pub fn list_form_fields(&self) -> Vec<FfiFormField> {
        let state = self.lock();
        state
            .document
            .form_fields
            .iter()
            .filter_map(|field| {
                Some(FfiFormField {
                    page: state.page_position(field.page)?,
                    ..form::ffi_form_field(field)
                })
            })
            .collect()
    }

    /// Whether this document could survive a full rewrite — the second gate
    /// [`crate::extract_pages_to_pdf`] applies, beyond `/P` bit 5: a new page
    /// set can only be produced by a full rewrite, and an encrypted document
    /// opened with only one of its two passwords can never be re-encrypted.
    /// Asked up front so a shell can refuse before picking a destination,
    /// the FFI twin of the Linux shell's `Viewer::full_rewrite_refusal`.
    pub fn full_rewrite_allowed(&self) -> bool {
        self.lock().full_rewrite_blocker().is_none()
    }

    /// Reports whether this document permits *creating or modifying* a form
    /// field — placing, removing, moving, resizing, restyling or renaming
    /// one.
    ///
    /// Filling an existing field in is a separate, weaker permission, and
    /// the answer to that one is [`Self::annotation_editing_allowed`]; see
    /// `form::is_structural_form_command` for the spec text that splits
    /// them. A shell must not compose this answer out of
    /// `annotation_editing_allowed() && content_editing_allowed()` either:
    /// the latter also refuses a document whose encryption cannot survive a
    /// full rewrite, which a form edit never asks for.
    pub fn form_field_editing_allowed(&self) -> bool {
        pdf_save::form_field_editing_allowed(self.lock().document.security.as_ref())
    }

    /// Reports whether rewriting this page's own content — retyping a text
    /// run, moving an image — would be allowed by the PDF's security
    /// context. Separate from [`Self::annotation_editing_allowed`]: a
    /// document can grant either permission without the other, so a shell
    /// must ask this before offering content editing rather than reusing the
    /// annotation answer.
    pub fn content_editing_allowed(&self) -> bool {
        content_editing_is_allowed(&self.lock().document)
    }

    /// Whether any part of this session came from an encrypted PDF — the
    /// question a shell asks before writing the session's bytes somewhere
    /// the user never chose, such as a crash-recovery copy.
    ///
    /// Such a copy cannot be re-encrypted: a save only re-applies encryption
    /// when it holds every credential, and the copy would then need a
    /// password the shell never stores to be restored. So any trace of
    /// encryption answers `true`: a security context on the model (which
    /// includes the "opens without a prompt but restricts" kind), a password
    /// pdfium needs, a base that was decrypted on load, an imported page
    /// from a PDF that was, or content copied from one and pasted here. The
    /// rule is `pdf_save::checkpoint::holds_encrypted_content`, shared with
    /// the Linux shell.
    pub fn holds_encrypted_content(&self) -> bool {
        let state = self.lock();
        state.with_imported_sources(|sources| {
            pdf_save::checkpoint::holds_encrypted_content(
                &state.document,
                &state.base,
                sources,
                &state.checkpoints,
                state.render_password.is_some(),
            )
        })
    }

    /// Whether an existing run has an unsaved movement. Retyping such a run
    /// is no longer refused when the session can checkpoint (see
    /// `document::checkpoint`); a shell that still gates on this keeps the
    /// old save-and-reopen rule for sessions that cannot. The rule is
    /// `pdf_save::text_run_has_pending_move`.
    pub fn text_run_has_pending_move(&self, page: u32, id: u64) -> Result<bool, FfiError> {
        let state = self.lock();
        let page = state.page_id(page)?;
        Ok(pdf_save::text_run_has_pending_move(
            &state.document,
            page,
            pdf_document::ContentItemId(id),
        ))
    }

    /// Parses `page`'s content stream on demand and returns its text runs
    /// and images (T-158, Batch 21 decision 2 — never cached on the
    /// document, unlike annotations), **as the reader sees them**: every
    /// page-content edit still pending is layered on top of the parse
    /// (`pdf_edit::overlay_pending_content`), because `refresh_preview`
    /// already paints them. A retyped run comes back with its new text, the
    /// box it now fills and its original id; an item that exists only
    /// because of a pending insertion carries a synthetic id.
    ///
    /// Ids are only valid against the exact parse they came from (decision
    /// 6): re-read after `save_to_bytes` before building another content
    /// edit for the same page.
    pub fn read_page_content(&self, page: u32) -> Result<FfiPageContent, FfiError> {
        let state = self.lock();
        state.ensure_text_extraction_allowed()?;
        // Resolved through the page's origin, not through its position: an
        // imported page is read from the PDF it came from, never from
        // whichever base page happens to sit at that index.
        let page_id = state.page_id(page)?;
        let content: FfiPageContent = state
            .with_imported_sources(|sources| {
                pdf_save::read_pending_page_content_of(
                    &state.document,
                    page_id,
                    &state.base,
                    sources,
                )
            })?
            .into();
        // The items carry the page they were read from; hand it back as the
        // position it was asked by, so the shell can send them straight
        // back into `apply_edit`, which reads it as one.
        Ok(FfiPageContent {
            text_runs: content
                .text_runs
                .into_iter()
                .map(|run| FfiContentTextRun { page, ..run })
                .collect(),
            images: content
                .images
                .into_iter()
                .map(|image| FfiContentImageItem { page, ..image })
                .collect(),
        })
    }

    /// The vector paths `page` paints (B25 T-206) — table borders, rules,
    /// shaded boxes — as the reader sees them, pending moves, resizes and
    /// removals layered on top exactly as [`Self::read_page_content`] does
    /// for text and images.
    ///
    /// A separate read rather than a field on `FfiPageContent`, so every
    /// shell's generated record keeps the shape it was built against until
    /// that shell offers path editing.
    pub fn read_page_paths(&self, page: u32) -> Result<Vec<FfiContentPathItem>, FfiError> {
        let state = self.lock();
        state.ensure_text_extraction_allowed()?;
        let page_id = state.page_id(page)?;
        let content = state.with_imported_sources(|sources| {
            pdf_save::read_pending_page_content_of(&state.document, page_id, &state.base, sources)
        })?;
        Ok(content
            .paths
            .into_iter()
            .map(|path| FfiContentPathItem {
                page,
                ..path.into()
            })
            .collect())
    }

    /// Whether `item` could be replaced now, asked before a shell opens its
    /// file picker. Refuses a document that forbids content changes, an
    /// image that already has an unsaved edit in a session that may not
    /// checkpoint, and an item the page no longer paints. Every encoding is
    /// replaceable: undo restores the original exactly, so nothing about the
    /// old picture is read.
    ///
    /// An image with an unsaved edit, or one a pending edit added, in a
    /// session that may checkpoint is accepted without reading the file: the
    /// file does not hold it as the reader sees it, and `apply_edit` writes
    /// the queue into a new base and validates the replacement against that.
    ///
    /// The policy is `pdf_save::check_image_replacement`.
    pub fn check_image_replacement(&self, item: FfiContentImageItem) -> Result<(), FfiError> {
        let state = self.lock();
        // Asked before the item is resolved, as it always was: a document
        // that forbids the change says so even when the page is also wrong.
        if !content_editing_is_allowed(&state.document) {
            return Err(pdf_save::ContentEditRefusal::ImageReplacement.into());
        }
        let item = state.image_item(item)?;
        let session: &DocumentState = &state;
        session.with_imported_sources(|sources| {
            pdf_save::check_image_replacement::<_, FfiError>(session, sources, &item)
        })
    }

    /// The `/BaseFont` name of each font `page` declares, keyed by the
    /// resource name its text runs report.
    ///
    /// For a shell drawing its own editing overlay: a run says which resource
    /// paints it, not what that resource is, and an overlay in a face the page
    /// does not use lands at the wrong width however carefully it is placed.
    /// The names come back raw — subset prefix and style suffix included — so
    /// each platform can decide which local font stands in for them, which is
    /// a question only it can answer.
    ///
    /// Behind the same permission as `read_page_content`: it describes the
    /// text on the page, and a document that withholds extraction withholds
    /// this too.
    pub fn page_font_families(&self, page: u32) -> Result<HashMap<String, String>, FfiError> {
        let state = self.lock();
        state.ensure_text_extraction_allowed()?;
        let page_id = state.page_id(page)?;
        state
            .with_imported_sources(|sources| {
                pdf_save::page_font_families_of(&state.document, page_id, &state.base, sources)
            })
            .map(|families| families.into_iter().collect())
            .map_err(Into::into)
    }

    /// Current Document Info Dictionary snapshot (T-173, Batch 22): the last
    /// pending `SetDocumentInfo`'s value if one is queued (decision 5's
    /// "last one wins", same rule `pdf_save::pending_document_info` applies
    /// at save time), otherwise the value already in the file's bytes —
    /// `LopdfDocument::document_info`'s lazy read (T-169). Not cached, same
    /// criterion `read_page_content` uses: most sessions never open a
    /// metadata panel, so there is nothing to keep in sync.
    pub fn read_document_info(&self) -> FfiDocumentInfo {
        let state = self.lock();
        pdf_save::pending_document_info(&state.document)
            .cloned()
            .unwrap_or_else(|| state.base.document_info())
            .into()
    }

    pub fn can_undo(&self) -> bool {
        self.lock().can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.lock().can_redo()
    }

    /// Changes whenever the core writes the pending page-content edits into
    /// a new in-memory base, or steps back or forward across one. Every
    /// content item read before the change is stale: re-read the pages
    /// before building another content edit from them.
    pub fn content_base_generation(&self) -> u64 {
        self.lock().content_base_generation()
    }

    /// Whether a page-content edit refused because its item already has an
    /// unsaved edit would instead be written into a new in-memory base and
    /// retried. `false` means the old rule holds: save and reopen first.
    pub fn content_edits_can_checkpoint(&self) -> bool {
        self.lock().may_checkpoint()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_document::{
        Credential, EncryptionCredentials, Permissions, SecurityContext, SecurityHandler,
    };

    /// The rule's own cases live with the rule (`pdf_manip::security`); what
    /// this asserts is that the boundary is actually wired to it.
    #[test]
    fn text_extraction_respects_user_copy_permission_and_owner_bypass() {
        let mut document = Document::blank();
        document.security = Some(SecurityContext {
            handler: SecurityHandler::Rc4_128,
            credential: Credential::User,
            credentials: EncryptionCredentials::default(),
            permissions: Permissions(0),
        });

        assert!(!text_extraction_is_allowed(&document));

        document.security.as_mut().unwrap().credential = Credential::Owner;
        assert!(text_extraction_is_allowed(&document));
    }

    #[test]
    fn annotation_editing_respects_user_annotation_permission_and_owner_bypass() {
        let mut document = Document::blank();
        document.security = Some(SecurityContext {
            handler: SecurityHandler::Rc4_128,
            credential: Credential::User,
            credentials: EncryptionCredentials::default(),
            permissions: Permissions(0),
        });

        assert!(!annotation_editing_is_allowed(&document));

        document.security.as_mut().unwrap().credential = Credential::Owner;
        assert!(annotation_editing_is_allowed(&document));
    }

    /// `/P` bit 6 (annotate) and bit 4 (modify contents), the two the form
    /// gate is built out of. Named here rather than reached for as magic
    /// numbers, because getting either wrong silently widens the gate.
    const ANNOTATE_BIT: u32 = 1 << 5;
    const MODIFY_CONTENTS_BIT: u32 = 1 << 3;

    fn restricted_handle(permissions: u32) -> Arc<DocumentHandle> {
        // One page, because the commands below place things on page 0 and
        // a page position has to name a page that exists.
        let base = pdf_manip::insert_blank_page(
            &pdf_manip::create_blank_document(
                pdf_document::PageSize::A4,
                pdf_document::Orientation::Portrait,
            ),
            0,
            pdf_document::PageSize::A4,
            pdf_document::Orientation::Portrait,
        )
        .expect("one blank page");
        let mut document = pdf_save::document_from_lopdf(&base, None).expect("blank model");
        document.security = Some(SecurityContext {
            handler: SecurityHandler::Rc4_128,
            credential: Credential::User,
            credentials: EncryptionCredentials::default(),
            permissions: Permissions(permissions),
        });
        DocumentHandle::new(DocumentState::new(
            document, base, None, // No pdfium needed: nothing below this line renders.
            None, None,
        ))
    }

    fn a_checkbox() -> FfiEditCommand {
        FfiEditCommand::AddCheckbox {
            page: 0,
            rect: FfiRect {
                x: 0.0,
                y: 0.0,
                width: 20.0,
                height: 20.0,
            },
            style: crate::form::FfiTextStyle {
                font: crate::form::FfiFontFamily::Helvetica,
                size_pt: 12.0,
                color: crate::types::FfiColor { r: 0, g: 0, b: 0 },
            },
        }
    }

    /// `/P` bit 3, print. The rule's own cases live with the rule
    /// (`pdf_manip::security`); this asserts the handle is wired to it.
    const PRINT_BIT: u32 = 1 << 2;

    #[test]
    fn printing_follows_the_print_bit_on_a_user_open() {
        assert!(!restricted_handle(0).printing_allowed());
        assert!(!restricted_handle(!PRINT_BIT).printing_allowed());
        assert!(restricted_handle(PRINT_BIT).printing_allowed());
    }

    #[test]
    fn an_owner_open_may_print_without_the_print_bit() {
        let handle = restricted_handle(0);
        handle
            .lock()
            .document
            .security
            .as_mut()
            .expect("restricted")
            .credential = Credential::Owner;
        assert!(handle.printing_allowed());
    }

    #[test]
    fn an_unencrypted_document_may_print() {
        let handle = restricted_handle(0);
        handle.lock().document.security = None;
        assert!(handle.printing_allowed());
    }

    /// The document that makes the form gate worth having: ISO 32000-1
    /// table 22 lets bit 6 stand without bit 4, and such a document may be
    /// filled in but not restructured. Placing a field has to be refused
    /// even though annotating is allowed.
    #[test]
    fn a_document_granting_only_the_annotate_bit_refuses_a_new_field() {
        let handle = restricted_handle(ANNOTATE_BIT);

        assert!(handle.annotation_editing_allowed());
        assert!(!handle.form_field_editing_allowed());

        let error = apply_edit(&handle, a_checkbox()).expect_err("placing should be refused");
        assert!(
            matches!(error, FfiError::UnsupportedOperation { .. }),
            "unexpected error: {error}"
        );
        assert!(handle.list_form_fields().is_empty());
    }

    #[test]
    fn a_document_granting_both_bits_lets_a_new_field_through() {
        let handle = restricted_handle(ANNOTATE_BIT | MODIFY_CONTENTS_BIT);

        assert!(handle.form_field_editing_allowed());
        apply_edit(&handle, a_checkbox()).expect("placing should be allowed");
        assert_eq!(handle.list_form_fields().len(), 1);
    }

    /// How an annotation is drawn needs the permission to annotate, as its
    /// colour does.
    #[test]
    fn choosing_the_look_of_an_annotation_is_an_annotation_command() {
        let annotation_id = 1;
        let color = crate::types::FfiColor { r: 1, g: 2, b: 3 };
        let style = crate::FfiAnnotationStyle {
            opacity_percent: 50,
            stroke: None,
        };
        for command in [
            FfiEditCommand::RestyleAnnotation {
                annotation_id,
                color,
            },
            FfiEditCommand::SetAnnotationStyle {
                annotation_id,
                style,
            },
            FfiEditCommand::AddStyledShape {
                page: 0,
                rect: FfiRect {
                    x: 1.0,
                    y: 1.0,
                    width: 9.0,
                    height: 9.0,
                },
                color,
                style,
            },
            FfiEditCommand::DuplicateAnnotation {
                annotation_id,
                dx: 1.0,
                dy: 1.0,
            },
            FfiEditCommand::AddCommentReply {
                annotation_id,
                contents: String::new(),
            },
            FfiEditCommand::SetCommentResolved {
                annotation_id,
                resolved: true,
            },
            FfiEditCommand::SetCommentText {
                annotation_id,
                contents: String::new(),
            },
            FfiEditCommand::RemoveCommentThreads {
                annotation_ids: vec![annotation_id],
            },
            FfiEditCommand::SetCommentLocked {
                annotation_id,
                locked: true,
            },
            FfiEditCommand::AddStyledInk {
                page: 0,
                points: vec![],
                color,
                style,
            },
        ] {
            assert!(is_annotation_command(&command), "{command:?}");
        }
    }

    /// The modify-contents bit alone is not enough either: every form
    /// command needs the annotate bit, which is why none of them is
    /// excluded from [`is_annotation_command`].
    #[test]
    fn a_document_withholding_the_annotate_bit_refuses_a_new_field_too() {
        let handle = restricted_handle(MODIFY_CONTENTS_BIT);

        assert!(!handle.form_field_editing_allowed());
        assert!(apply_edit(&handle, a_checkbox()).is_err());
    }

    /// A watermark is painted into the page's content stream, so it answers
    /// to the modify-contents bit like any other content edit — and not to
    /// the annotate bit, which says nothing about page content.
    #[test]
    fn a_watermark_needs_the_modify_contents_bit_not_the_annotate_bit() {
        let watermark = FfiEditCommand::AddWatermark {
            watermark: crate::watermark::default_watermark(vec![0], "DRAFT".to_string()),
        };
        assert!(is_content_command(&watermark));
        assert!(!is_annotation_command(&watermark));

        let handle = restricted_handle(ANNOTATE_BIT);

        match apply_edit(&handle, watermark).expect_err("content editing is withheld") {
            FfiError::UnsupportedOperation { detail } => {
                assert_eq!(detail, "content editing is not permitted")
            }
            other => panic!("unexpected error: {other}"),
        }
    }

    /// Filling in a field the document already has is the weaker
    /// permission, and a bit-6-only document must still allow it.
    #[test]
    fn a_document_granting_only_the_annotate_bit_still_allows_a_fill() {
        let handle = restricted_handle(ANNOTATE_BIT | MODIFY_CONTENTS_BIT);
        apply_edit(&handle, a_checkbox()).expect("placing should be allowed");
        let id = handle.list_form_fields()[0].id;

        // Narrow the document to bit 6 only, as if it had been opened that
        // way with the field already in the file.
        handle
            .lock()
            .document
            .security
            .as_mut()
            .expect("restricted")
            .permissions = Permissions(ANNOTATE_BIT);

        apply_edit(
            &handle,
            FfiEditCommand::SetFieldValue {
                field_id: id,
                value: crate::form::FfiFieldValue::Checked { checked: true },
            },
        )
        .expect("filling should still be allowed");
        assert_eq!(
            handle.list_form_fields()[0].value,
            crate::form::FfiFieldValue::Checked { checked: true }
        );
    }

    /// The page commands are the ones this boundary used to let through
    /// unasked: neither `is_annotation_command` nor `is_content_command`
    /// claims them, so before the assembly gate existed nothing did.
    #[test]
    fn the_page_commands_are_the_ones_that_need_assembly_permission() {
        for command in [
            FfiEditCommand::RotatePage {
                page: 0,
                delta_degrees: 90,
            },
            FfiEditCommand::InsertBlankPage {
                index: 0,
                size: FfiPageSize::A4,
                orientation: FfiOrientation::Portrait,
            },
            FfiEditCommand::RemovePage { index: 0 },
            FfiEditCommand::RemovePages { index: 0, count: 1 },
            FfiEditCommand::RotatePages {
                from: 0,
                count: 1,
                delta_degrees: 90,
            },
            FfiEditCommand::MovePages {
                from: 0,
                count: 1,
                to: 1,
            },
        ] {
            assert!(is_document_assembly_command(&command), "{command:?}");
            assert!(!is_annotation_command(&command), "{command:?}");
            assert!(!is_content_command(&command), "{command:?}");
        }
    }

    /// The FFI classifies a command before building it; the core classifies
    /// the built one. They must never disagree, or the same edit would be
    /// gated differently here and in `pdf-wasm`.
    #[test]
    fn the_ffi_classes_match_the_core_classes_of_the_built_commands() {
        let handle = restricted_handle(0);
        let rect = FfiRect {
            x: 0.0,
            y: 0.0,
            width: 20.0,
            height: 20.0,
        };
        for command in [
            FfiEditCommand::RotatePage {
                page: 0,
                delta_degrees: 90,
            },
            FfiEditCommand::InsertBlankPage {
                index: 0,
                size: FfiPageSize::A4,
                orientation: FfiOrientation::Portrait,
            },
            FfiEditCommand::RemovePage { index: 0 },
            FfiEditCommand::RemovePages { index: 0, count: 1 },
            FfiEditCommand::RotatePages {
                from: 0,
                count: 1,
                delta_degrees: 90,
            },
            FfiEditCommand::MovePages {
                from: 0,
                count: 1,
                to: 0,
            },
            FfiEditCommand::AddHighlight {
                page: 0,
                rect,
                color: crate::types::FfiColor { r: 0, g: 0, b: 0 },
            },
            a_checkbox(),
            FfiEditCommand::SetDocumentInfo {
                after: FfiDocumentInfo::default(),
            },
        ] {
            let ffi = edit_class(&command);
            let core = handle
                .lock()
                .build_core_command(command.clone())
                .expect("builds")
                .expect("records a step");
            assert_eq!(ffi, pdf_save::EditClass::of(&core), "{command:?}");
        }
    }
}

/// Returns `false` when `EditLog::apply` rejected the command, leaving both
/// the document and the log untouched. Callers map that to an error instead
/// of dropping it: a rejected command records nothing, so an `Ok(())` would
/// tell the shell an edit is queued when none is.
pub(crate) fn apply_command(document: &mut Document, command: Command) -> bool {
    // `EditLog::apply` needs `&mut EditLog` and `&mut Document` at once,
    // which can't both be reached as `document.pending_edits.apply(&mut
    // document, ..)` — same take/apply/restore dance used throughout
    // `pdf-save`/`pdf-document`'s own tests (see e.g. `strategy.rs`).
    let mut log = std::mem::take(&mut document.pending_edits);
    let applied = log.apply(document, command);
    document.pending_edits = log;
    applied
}

fn open_render_doc_from_bytes(
    bytes: Vec<u8>,
    password: Option<&str>,
) -> Result<pdf_render::DocumentHandle, FfiError> {
    pdf_render::PdfiumRenderer::new()
        .open_document_from_bytes(bytes, password)
        .map_err(Into::into)
}

/// Opens the PDF at `path` (GTK4-style convenience — reads the file, then
/// delegates to [`open_from_bytes`], the canonical entrypoint).
#[uniffi::export]
pub fn open(path: String, password: Option<String>) -> Result<Arc<DocumentHandle>, FfiError> {
    let bytes = std::fs::read(Path::new(&path))?;
    open_from_bytes(bytes, password)
}

/// Opens a PDF from an in-memory byte buffer, optionally decrypting it with
/// `password` — the **canonical** cross-platform open entrypoint (spec delta
/// "FileAccessPort").
#[uniffi::export]
pub fn open_from_bytes(
    bytes: Vec<u8>,
    password: Option<String>,
) -> Result<Arc<DocumentHandle>, FfiError> {
    open_with_credentials(bytes, password.into())
}

/// The one open path behind every bytes-based entrypoint: the lopdf model
/// first, then pdfium under the password `pdf_manip::OpenCredentials` picks
/// for it, kept so the render side can be rebuilt later.
fn open_with_credentials(
    bytes: Vec<u8>,
    credentials: pdf_manip::OpenCredentials,
) -> Result<Arc<DocumentHandle>, FfiError> {
    let (base, security) =
        pdf_manip::open_document_with_credentials_from_bytes(&bytes, &credentials)?;
    let document = pdf_save::document_from_lopdf(&base, security)?;
    let render_doc = Some(open_render_doc_from_bytes(
        bytes.clone(),
        credentials.render_password(),
    )?);

    Ok(DocumentHandle::new(DocumentState::new(
        document,
        base,
        Some(bytes),
        render_doc,
        credentials.into_render_password(),
    )))
}

/// Opens the encrypted PDF at `path` after verifying both its user and owner
/// passwords (dual-password convenience — reads the file, then delegates to
/// [`open_with_passwords_from_bytes`]).
#[uniffi::export]
pub fn open_with_passwords(
    path: String,
    user_password: String,
    owner_password: String,
) -> Result<Arc<DocumentHandle>, FfiError> {
    let bytes = std::fs::read(Path::new(&path))?;
    open_with_passwords_from_bytes(bytes, user_password, owner_password)
}

/// Opens an encrypted PDF from an in-memory byte buffer after independently
/// verifying both its user and owner passwords — required before an
/// encrypted **full-rewrite** save (any structural page edit), which must
/// re-apply both password roles and fails with
/// [`FfiError::InvalidSaveRequest`] on a single-password handle (spec
/// "Encrypted Document Save Behavior"). Single-password [`open_from_bytes`]
/// remains sufficient for incremental saves. An unencrypted document opens
/// normally, ignoring the passwords.
#[uniffi::export]
pub fn open_with_passwords_from_bytes(
    bytes: Vec<u8>,
    user_password: String,
    owner_password: String,
) -> Result<Arc<DocumentHandle>, FfiError> {
    open_with_credentials(
        bytes,
        pdf_manip::OpenCredentials::UserAndOwner {
            user: user_password,
            owner: owner_password,
        },
    )
}

/// Creates a new, blank PDF (zero pages) with the given default page size/
/// orientation (spec "Create Blank Document"). Authored with the same
/// `apply_edit`/`insert_image_stamp` tools as any opened PDF — there is no
/// separate "authoring mode" API surface (design.md).
#[uniffi::export]
pub fn create_blank_document(
    page_size: FfiPageSize,
    orientation: FfiOrientation,
) -> Result<Arc<DocumentHandle>, FfiError> {
    let base = pdf_manip::create_blank_document(page_size.into(), orientation.into());
    let document = pdf_save::document_from_lopdf(&base, None)?;

    let mut bytes = Vec::new();
    base.as_lopdf().clone().save_to(&mut bytes)?;
    // A zero-page document may not be renderable by pdfium; that is the one
    // intentional optional rendering case. Opened documents must always have
    // a render-side handle.
    let render_doc = match pdf_render::PdfiumRenderer::new().open_document_from_bytes(bytes, None) {
        Ok(handle) => Some(handle),
        Err(error @ pdf_render::RenderError::LibraryLoad { .. }) => return Err(error.into()),
        Err(_) => None,
    };

    Ok(DocumentHandle::new(DocumentState::new(
        document, base, None, render_doc, None,
    )))
}

/// Creates a new document that already holds one blank page of the given
/// size/orientation — the "File > New" entrypoint a reader can actually
/// display.
///
/// [`create_blank_document`] deliberately returns *zero* pages: its size and
/// orientation are the defaults recorded on the page-tree root for pages
/// inserted later. That is the right base for an authoring pipeline, but a
/// shell that offers "new document" and no page-insertion UI hands its user a
/// dead end, so this wraps the two steps the GTK4 shell already performs by
/// hand (`create_blank_document` then `insert_blank_page`) and opens the
/// result through [`open_from_bytes`], the canonical entrypoint.
///
/// Going through the bytes lifecycle is what makes the difference, and it is
/// why the first page cannot simply be an `apply_edit(InsertBlankPage)` on a
/// zero-page handle: `apply_edit` mutates the `Document` model only, leaving
/// `render_doc` at the `None` a zero-page document starts with (see module
/// docs), so `page_count` would report 1 while `render_page` still failed.
/// The page has to exist in the bytes pdfium opens. It also leaves the
/// returned handle free of pending edits, so a shell's unsaved-work guard
/// does not fire on an untouched document.
#[uniffi::export]
pub fn create_document_with_blank_page(
    page_size: FfiPageSize,
    orientation: FfiOrientation,
) -> Result<Arc<DocumentHandle>, FfiError> {
    let size = page_size.into();
    let orientation = orientation.into();
    let base = pdf_manip::create_blank_document(size, orientation);
    let base = pdf_manip::insert_blank_page(&base, 0, size, orientation)?;

    let mut bytes = Vec::new();
    base.as_lopdf().clone().save_to(&mut bytes)?;
    open_from_bytes(bytes, None)
}

/// Renders `page_index` at `dpi`, returning an opaque, explicitly-releasable
/// [`BitmapHandle`] (spec "Bitmap Handle Lifecycle"). See module docs for
/// the staleness limitation relative to unsaved `apply_edit` changes.
#[uniffi::export]
pub fn render_page(
    handle: &DocumentHandle,
    page_index: u32,
    dpi: u32,
    options: FfiRenderOptions,
) -> Result<Arc<BitmapHandle>, FfiError> {
    let render_doc = handle.lock().render_doc.ok_or(FfiError::DocumentNotFound)?;

    let bitmap = pdf_render::PdfiumRenderer::new()
        .render_page(
            render_doc,
            page_index,
            dpi,
            None,
            options.into(),
            pdf_render::Priority::Visible,
        )
        .wait()?;

    Ok(Arc::new(BitmapHandle::new(bitmap)))
}

/// Renders every tile of one page in a single call, in the order given.
///
/// A viewer at deep zoom needs several tiles to cover one screen. Asking for
/// them one at a time reloads (and re-parses) the page per tile and pays a
/// full FFI round-trip between them; this loads the page once and returns the
/// whole set. The batch fails as a unit — a half-covered viewport is not a
/// useful result.
///
/// A single tile is this call with a one-element `tiles`; there is no separate
/// single-tile export.
#[uniffi::export]
pub fn render_page_tiles(
    handle: &DocumentHandle,
    page_index: u32,
    dpi: u32,
    tiles: Vec<FfiRenderTile>,
    options: FfiRenderOptions,
) -> Result<Vec<Arc<BitmapHandle>>, FfiError> {
    let render_doc = handle.lock().render_doc.ok_or(FfiError::DocumentNotFound)?;
    let bitmaps = pdf_render::PdfiumRenderer::new()
        .render_page_tiles(
            render_doc,
            page_index,
            dpi,
            tiles.into_iter().map(Into::into).collect(),
            options.into(),
            pdf_render::Priority::Visible,
        )
        .wait()?;
    Ok(bitmaps
        .into_iter()
        .map(|bitmap| Arc::new(BitmapHandle::new(bitmap)))
        .collect())
}

/// Applies a single undoable edit command to `handle`'s in-memory document
/// model (spec "Undo/Redo via EditLog"). Persisting the change to disk
/// requires a subsequent `save`/`save_to_bytes`/`save_to_path` call.
#[uniffi::export]
pub fn apply_edit(handle: &DocumentHandle, command: FfiEditCommand) -> Result<(), FfiError> {
    let mut state = handle.lock();
    // Asked before the command is built: building can mint a page id or an
    // annotation id, and a document that forbids the edit has to say so even
    // when the position is also wrong. The order and the words are the
    // core's (`pdf_save::edit_gate`).
    let class = edit_class(&command);
    pdf_save::check_edit(state.document.security.as_ref(), class)?;
    let is_content = class.content;

    // `None`: the edit changed nothing (a retype to the same text), so it
    // must not become an undo step the user has to step over.
    let Some(core_command) = state.build_core_command(command)? else {
        return Ok(());
    };
    // Which comments an edit touches is only known once it is built: a
    // thread removal takes the replies with it.
    pdf_save::check_file_comment_edit(&state.document, &core_command)?;
    if is_content {
        // Tried as it stands first: a checkpoint costs a rewrite, and most
        // edits never need one.
        return state.record_with_checkpoint(core_command, apply_content_command);
    }
    if !apply_command(&mut state.document, core_command) {
        return Err(FfiError::UnsupportedOperation {
            detail: "this edit command was rejected against the open document".to_string(),
        });
    }
    Ok(())
}

/// Records one page-content edit through `pdf_save::record_content_command`
/// — folded into the queued edit of the same item, or validated and
/// appended. Leaves the session untouched when it refuses, which is what lets
/// `pdf_save::checkpoint::retry_after_checkpoint` try again.
fn apply_content_command(state: &mut DocumentState, core_command: Command) -> Result<(), FfiError> {
    state.record(|document, base, sources| {
        pdf_save::record_content_command(document, base, sources, core_command)
    })
}

/// Re-derives the render-side document from the pending edits, so
/// `render_page` shows page-content changes that have not been saved to a
/// destination yet (Batch 21 decision 6).
///
/// Page content is not something a shell can draw over the bitmap the way an
/// annotation overlay can: retyped text *is* the page, and only pdfium can
/// show it. So this saves the current model to an in-memory snapshot and
/// reopens **that** as the render document, leaving `document`, `base` and
/// `original_bytes` — the edit log and everything a real save is computed
/// from — exactly as they were. Nothing touches disk, the handle keeps its
/// full undo history, and the next `save_to_bytes` is still computed from the
/// originally opened bytes rather than from this snapshot.
///
/// Signatures are acknowledged silently here for the same reason: this
/// produces pixels, not a file. Anything the reader could keep still goes
/// through `save_to_bytes`, which refuses an unacknowledged
/// signature-breaking save as before.
///
/// A shell calls this after every committed content edit, and after an
/// undo/redo that moved one. An annotation-only session never needs it.
///
/// The snapshot deliberately leaves this session's **annotations** out. Every
/// shell draws those as its own overlay over the bitmap — that is what makes
/// them selectable and draggable before a save — so baking them in here would
/// paint each of them twice, once by pdfium and once by the shell. Only the
/// session's own annotations are dropped. The comments lifted from the file
/// on open are in the model's set, but no overlay draws them, so the
/// snapshot keeps them — minus the ones the session removed
/// (`pdf_save::session_preview`); every other annotation the file carried
/// reaches the snapshot through `base` like the rest of the page. Each keeps
/// rendering exactly once.
#[uniffi::export]
pub fn refresh_preview(handle: &DocumentHandle) -> Result<(), FfiError> {
    let mut state = handle.lock();

    // The snapshot is the core's (`pdf_save::preview`); reopening it in
    // pdfium is this boundary's.
    let bytes = state.with_imported_sources(|imported_sources| {
        pdf_save::session_preview(
            &state.document,
            &state.base,
            state.original_bytes.as_deref(),
            imported_sources,
        )
    })?;

    let refreshed = open_render_doc_from_bytes(bytes, state.render_password.as_deref())?;
    if let Some(stale) = state.render_doc.replace(refreshed) {
        // Best-effort, exactly as in `Drop`: a preview that already renders
        // is not worth failing over a handle pdfium may have closed itself.
        let _ = pdf_render::PdfiumRenderer::new().close_document(stale);
    }
    Ok(())
}

/// Undoes the most recently applied edit command, if any. Returns `true` if
/// a command was undone (spec "Undo/Redo via EditLog").
#[uniffi::export]
pub fn undo(handle: &DocumentHandle) -> bool {
    handle.lock().undo()
}

/// Re-applies the most recently undone edit command, if any. Returns `true`
/// if a command was redone.
#[uniffi::export]
pub fn redo(handle: &DocumentHandle) -> bool {
    handle.lock().redo()
}

/// Inserts a Stamp annotation built from raw image bytes (PNG/JPEG) at
/// `rect` on `page_index` (spec "Insert Image from Bytes" / "Image Stamp
/// Annotations") — the same building block clipboard-paste and drag-and-drop
/// use shell-side (design.md "Image Insertion & Clipboard Ownership").
#[uniffi::export]
pub fn insert_image_stamp(
    handle: &DocumentHandle,
    page_index: u32,
    image_bytes: Vec<u8>,
    rect: FfiRect,
) -> Result<(), FfiError> {
    let mut state = handle.lock();
    // The same gate `apply_edit` asks, before the id is spent.
    pdf_save::check_edit(
        state.document.security.as_ref(),
        pdf_save::EditClass::ANNOTATION,
    )?;
    let command = state.add_annotation(
        page_index,
        pdf_annotate::NewAnnotation::Stamp {
            image: image_bytes,
            rect: rect.into(),
        },
    )?;
    if !apply_command(&mut state.document, command) {
        return Err(FfiError::UnsupportedOperation {
            detail: "this edit command was rejected against the open document".to_string(),
        });
    }
    Ok(())
}

/// Rect for a stamp the app places at (`anchor_x`, `anchor_y`) — a drop or a
/// clipboard paste — rather than one the user traced.
///
/// The size is the core's policy, not the shell's: the image keeps its own
/// proportions instead of being squashed into a fixed box, and every shell
/// gets the same rect for the same bytes because none of them computes it.
/// Pair it with [`insert_image_stamp`], which takes the rect this returns.
///
/// Takes no document handle — it is pure geometry over the image bytes, and
/// is safe to call before deciding whether the insert can go ahead.
#[uniffi::export]
pub fn stamp_placement(
    image_bytes: Vec<u8>,
    anchor_x: f64,
    anchor_y: f64,
) -> Result<FfiRect, FfiError> {
    let rect = pdf_annotate::stamp_placement(
        &image_bytes,
        (anchor_x, anchor_y),
        pdf_annotate::DEFAULT_STAMP_MAX_SIDE_PT,
    )?;
    Ok(rect.into())
}

/// Records the explicit-strip audit event (spec "Explicit strip with
/// consent") when `intent` is `StripProtection` — `pdf-save` itself never
/// touches `EditLog`/`AuditLog`; the FFI boundary is exactly where the
/// shell's confirmed user consent becomes a durable record, per
/// `pdf_save::security` module docs ("Callers MUST record
/// `AuditEvent::StripProtectionConsent` ... themselves before calling
/// save").
fn record_strip_consent_if_requested(document: &mut Document, intent: FfiSaveIntent) {
    if intent == FfiSaveIntent::StripProtection {
        document.audit_log.record(
            pdf_document::AuditEvent::StripProtectionConsent,
            pdf_document::AuditActor::User,
        );
    }
}

/// Saves `handle`'s current document state, producing a complete, valid PDF
/// byte buffer — the **canonical** cross-platform save entrypoint (spec
/// delta "FileAccessPort"). Each call recomputes a full, self-contained
/// snapshot from the originally opened bytes plus every edit applied so far
/// (an idempotent "recompute" model, not a chained-revisions-on-disk model —
/// callers are free to discard any earlier call's returned bytes).
///
/// `signatures` is how a shell says it has told the user that this save
/// breaks a signature the file carries. Left at
/// [`FfiSignatureAcknowledgement::Unacknowledged`], such a save returns
/// [`FfiError::SignaturesWouldBeInvalidated`] rather than silently producing
/// a file whose signature no longer verifies. Ask
/// [`will_invalidate_signatures`] first if you want to warn before the user
/// commits to saving.
#[uniffi::export]
pub fn save_to_bytes(
    handle: &DocumentHandle,
    intent: FfiSaveIntent,
    signatures: FfiSignatureAcknowledgement,
) -> Result<Vec<u8>, FfiError> {
    let mut state = handle.lock();
    state.record_strip_consent(intent);

    state
        .with_save_input(intent, signatures, pdf_save::save_document)
        .map_err(Into::into)
}

/// Applies new AES-128 password protection to a snapshot of `handle` and
/// returns the protected PDF bytes. The live handle is not mutated: a caller
/// may cancel or fail while writing the destination without changing the open
/// document's security state.
///
/// Both PDF password roles are required and must differ. Giving both roles
/// the same value would let everyone who can open the file also bypass its
/// permission policy, which is not an equivalent simplification.
#[uniffi::export]
pub fn protect_to_bytes(
    handle: &DocumentHandle,
    open_password: String,
    permissions_password: String,
    signatures: FfiSignatureAcknowledgement,
) -> Result<Vec<u8>, FfiError> {
    handle
        .lock()
        .with_save_source(|source| {
            pdf_save::protected_bytes(
                source,
                &open_password,
                &permissions_password,
                signatures.into(),
            )
        })
        .map_err(Into::into)
}

/// Whether applying new password protection would invalidate a signature.
#[uniffi::export]
pub fn protection_will_invalidate_signatures(handle: &DocumentHandle) -> Result<bool, FfiError> {
    handle
        .lock()
        .with_save_source(pdf_save::protection_will_invalidate_signatures)
        .map_err(Into::into)
}

/// Whether saving `handle` with `intent` would break a signature the file
/// already carries — the question a shell asks *before* saving, so it can
/// warn and let the user decide.
///
/// `true` here is exactly the condition under which [`save_to_bytes`] refuses
/// an unacknowledged save.
#[uniffi::export]
pub fn will_invalidate_signatures(
    handle: &DocumentHandle,
    intent: FfiSaveIntent,
) -> Result<bool, FfiError> {
    let state = handle.lock();

    // The acknowledgement is irrelevant to the question: this reports what
    // the file and the edits imply, not what the caller has agreed to.
    state
        .with_save_input(
            intent,
            FfiSignatureAcknowledgement::Unacknowledged,
            pdf_save::will_invalidate_signatures,
        )
        .map_err(Into::into)
}

/// Saves `handle` to `path` (GTK4-style convenience — delegates to
/// [`save_to_bytes`], then writes the result).
#[uniffi::export]
pub fn save_to_path(
    handle: &DocumentHandle,
    path: String,
    intent: FfiSaveIntent,
    signatures: FfiSignatureAcknowledgement,
) -> Result<(), FfiError> {
    let bytes = save_to_bytes(handle, intent, signatures)?;
    std::fs::write(Path::new(&path), bytes)?;
    Ok(())
}

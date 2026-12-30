//! The session's annotations, over the core (B26 T-236): adding, changing
//! and removing them as undo steps, the snapshot a shell draws its overlay
//! from, the comments list, and the two geometry questions a shell asks
//! before there is an annotation (a free-text box's layout, a dropped
//! stamp's size).
//!
//! Every rule is the core's, asked in the order `pdf-ffi`'s `apply_edit` and
//! `insert_image_stamp` ask it: the permission gate
//! (`pdf_save::check_edit` with `EditClass::ANNOTATION`) first, before any
//! id is spent; then the page position; then the build
//! (`pdf_annotate::add_annotation`/`change_annotation`/`remove_annotation`,
//! which spends the id and refuses what the kind cannot take); then the
//! model's own refusal on apply. A retext to the text a box already has is
//! the core's no-op (`change_annotation` answers `None`): nothing is
//! recorded.
//!
//! What stays here is the boundary's vocabulary: a page *position* becomes a
//! `PageId` on the way in and the snapshot names positions on the way out,
//! and ids cross as `u32` (the session counts them from zero).
//!
//! An annotation edit leaves the preview as it was
//! (`pdf_save::shows_in_session_preview`): the shell draws the session's
//! annotations itself, from [`DocumentModel::annotations`].

use pdf_annotate::{AnnotationChange, FreeTextLayout, NewAnnotation};
use pdf_document::{Annotation, AnnotationId, AnnotationKind, Color, Command, Rect, TextStyle};
use pdf_save::{Comment, EditClass, ListedThread};

use super::DocumentModel;
use crate::error::{EngineError, ErrorKind};

mod box_style;
mod stroke;

pub use box_style::{font_name, BoxStyleChange};
pub use stroke::{Stroke, StrokeChange};

/// An annotation edit the web shell can ask for — `pdf-ffi`'s annotation
/// `FfiEditCommand`s plus `insert_image_stamp`, and what `pdf-ffi` lacks: the
/// line of a shape or an ink stroke (`AddStroked`, `Restroke`), the look of a
/// text box (`AddFreeText`, `RestyleText`) and a copy (`Duplicate`), in core types. Pages are 0-based positions; geometry is in
/// the page's unrotated PDF space.
#[derive(Debug, Clone, PartialEq)]
pub enum AnnotationEdit {
    /// Adds `annotation` on the page at position `page`.
    Add {
        page: u32,
        annotation: NewAnnotation,
    },
    /// Adds a shape or an ink stroke whose line is the core's default with
    /// `stroke` applied to it.
    AddStroked {
        page: u32,
        annotation: NewAnnotation,
        stroke: StrokeChange,
    },
    /// Adds a text box whose look is the core's default with `style` applied
    /// to it.
    AddFreeText {
        page: u32,
        rect: Rect,
        contents: String,
        style: BoxStyleChange,
    },
    /// Changes the look of text box `id`, which grows down the page if its
    /// text no longer fits.
    RestyleText { id: u32, style: BoxStyleChange },
    /// Changes the line of shape or ink stroke `id`.
    Restroke { id: u32, stroke: StrokeChange },
    /// Moves, resizes, recolours or retexts annotation `id`.
    Change { id: u32, change: AnnotationChange },
    /// Adds a copy of annotation `id`, moved by (`dx`, `dy`).
    Duplicate { id: u32, dx: f64, dy: f64 },
    /// Removes annotation `id`.
    Remove { id: u32 },
}

impl AnnotationEdit {
    /// What every annotation edit is, in the terms `pdf_save::check_edit`
    /// asks about: the annotate permission, nothing else. Must agree with
    /// `EditClass::of` on the built command
    /// (`each_edit_classifies_like_the_command_it_builds`).
    pub fn class(&self) -> EditClass {
        EditClass::ANNOTATION
    }
}

/// One annotation as the shell draws it: its id, the position its page sits
/// at now, and its shape.
#[derive(Debug, Clone, PartialEq)]
pub struct AnnotationView {
    pub id: u32,
    pub page: u32,
    pub shape: AnnotationShape,
}

/// What a shell needs to draw and edit one annotation — `pdf-ffi`'s
/// `FfiAnnotationKind`. Geometry is in the page's unrotated PDF space.
#[derive(Debug, Clone, PartialEq)]
pub enum AnnotationShape {
    Highlight {
        rect: Rect,
        color: Color,
    },
    Underline {
        rect: Rect,
        color: Color,
    },
    Strikeout {
        rect: Rect,
        color: Color,
    },
    Shape {
        rect: Rect,
        color: Color,
        stroke: Stroke,
    },
    Ink {
        points: Vec<(f64, f64)>,
        color: Color,
        stroke: Stroke,
    },
    Note {
        rect: Rect,
        contents: String,
    },
    /// The image stays with the shell that added it; the snapshot carries
    /// where it is.
    Stamp {
        rect: Rect,
    },
    /// `layout` is the one its saved appearance will have.
    FreeText {
        rect: Rect,
        contents: String,
        style: TextStyle,
        layout: FreeTextLayout,
    },
}

impl DocumentModel {
    /// Gates, builds and records one annotation edit as one undo step.
    ///
    /// Answers the id of the annotation an `Add` or a `Duplicate` created
    /// (`None` for a change or a removal). Nothing is recorded when any step refuses, nor
    /// for a retext or a restroke that leaves things as they were. Refused with
    /// `EditNotPermitted` when the document withholds the annotate
    /// permission (asked first), `PageIndexOutOfBounds`,
    /// `AnnotationNotFound`, `EncodingGap` (free text no font of a
    /// box can show), `InvalidImage` (a stamp that is no PNG/JPEG) or
    /// `UnsupportedOperation` (a change the kind cannot take, an unusable
    /// box, a stroke no line can have, a look no text box can have),
    /// `TextBoxTooNarrow` (a letter wider than the text box) or
    /// `TextBoxNoRoom` (text that would run off the page however far down its
    /// box went). Also `EditNotPermitted` for an edit of a comment the file
    /// carries when the file's certification forbids changing it
    /// (`pdf_save::check_file_comment_edit`, asked once the edit is built).
    pub fn apply_annotation_edit(
        &mut self,
        edit: AnnotationEdit,
    ) -> Result<Option<u32>, EngineError> {
        pdf_save::check_edit(self.document.security.as_ref(), edit.class())?;
        let command = match edit {
            AnnotationEdit::Add { page, annotation } => self.build_annotation(page, annotation)?,
            AnnotationEdit::AddStroked {
                page,
                annotation,
                stroke,
            } => {
                let mut command = self.build_annotation(page, annotation)?;
                if let Command::AddAnnotation(added) = &mut command {
                    stroke::restroke(&mut added.kind, &stroke)?;
                }
                command
            }
            AnnotationEdit::AddFreeText {
                page,
                rect,
                contents,
                style,
            } => {
                let look = style.applied_to(pdf_annotate::default_free_text_style())?;
                // Before it takes an id. Given no look, it is the core's as ever.
                if style != BoxStyleChange::default() {
                    box_style::check_fits(&rect, &contents, &look, self.lower_edge(page))?;
                }
                let new = NewAnnotation::FreeText { rect, contents };
                let mut command = self.build_annotation(page, new)?;
                // The box stays as it was drawn.
                if let Command::AddAnnotation(added) = &mut command {
                    if let AnnotationKind::FreeText { style, .. } = &mut added.kind {
                        *style = look;
                    }
                }
                command
            }
            AnnotationEdit::Restroke { id, stroke } => {
                match self.build_changed(id, |after| stroke::restroke(&mut after.kind, &stroke))? {
                    Some(command) => command,
                    // The line it already has: nothing to record.
                    None => return Ok(None),
                }
            }
            AnnotationEdit::RestyleText { id, style } => {
                let restyled = self.build_changed(id, |after| {
                    let page = self.document.render_index(after.page).unwrap_or_default();
                    box_style::restyle(after, &style, self.lower_edge(page as u32))
                })?;
                match restyled {
                    Some(command) => command,
                    // The look it already has.
                    None => return Ok(None),
                }
            }
            AnnotationEdit::Change { id, change } => {
                let changed = pdf_annotate::change_annotation(
                    &self.document.annotations,
                    core_id(id),
                    change,
                )?;
                match changed {
                    Some(command) => command,
                    // The core's no-op: nothing to record.
                    None => return Ok(None),
                }
            }
            AnnotationEdit::Duplicate { id, dx, dy } => self.build_duplicate(id, dx, dy)?,
            AnnotationEdit::Remove { id } => {
                pdf_annotate::remove_annotation(&self.document.annotations, core_id(id))?
            }
        };
        pdf_save::check_file_comment_edit(&self.document, &command)?;
        let added = match &command {
            Command::AddAnnotation(annotation) => Some(js_id(annotation.id)?),
            _ => None,
        };
        self.record(command)?;
        Ok(added)
    }

    /// The y, in page space, the page at position `page` ends at: 0 unless its
    /// box begins elsewhere. The text of a box stacks towards it at every turn.
    fn lower_edge(&self, page: u32) -> f64 {
        let sizes = self.page_sizes();
        sizes.get(page as usize).map_or(0.0, |s| s.origin_y_pt)
    }

    /// The command that adds `annotation` on the page at position `page`.
    fn build_annotation(
        &mut self,
        page: u32,
        annotation: NewAnnotation,
    ) -> Result<Command, EngineError> {
        let page = self
            .document
            .page_id_at(page as usize)
            .ok_or_else(|| EngineError::page_out_of_bounds(page))?;
        Ok(pdf_annotate::add_annotation(
            &mut self.annotation_ids,
            page,
            annotation,
        )?)
    }

    /// The command that leaves annotation `id` as `change` makes it; `None`
    /// when that is how it is.
    fn build_changed(
        &self,
        id: u32,
        change: impl FnOnce(&mut Annotation) -> Result<(), EngineError>,
    ) -> Result<Option<Command>, EngineError> {
        let id = core_id(id);
        let annotations = &self.document.annotations;
        let mut after = annotations
            .get(id)
            .cloned()
            .ok_or(pdf_annotate::AnnotateError::AnnotationNotFound(id))?;
        change(&mut after)?;
        Ok(pdf_annotate::replace_annotation(annotations, after)?)
    }

    /// The command that adds a copy of annotation `id` moved by (`dx`, `dy`).
    ///
    /// The copy is what the core's own move makes of the annotation, as
    /// linux-gtk's `annotations::duplicate` builds it, so nothing it holds is
    /// rebuilt (a stamp's image, a stroke's points, a comment's text and
    /// author). Replies and review states are annotations of their own and
    /// stay with the original. What a move refuses is refused here with
    /// nothing spent: an id that is not there, a locked comment, a comment
    /// the file carries.
    fn build_duplicate(&mut self, id: u32, dx: f64, dy: f64) -> Result<Command, EngineError> {
        let id = core_id(id);
        let moved = pdf_annotate::change_annotation(
            &self.document.annotations,
            id,
            AnnotationChange::Move { dx, dy },
        )?;
        let Some(Command::ReplaceAnnotation {
            after: mut copy, ..
        }) = moved
        else {
            return Err(pdf_annotate::AnnotateError::AnnotationNotFound(id).into());
        };
        copy.id = self.annotation_ids.allocate();
        Ok(Command::AddAnnotation(copy))
    }

    /// The session's annotations in paint order
    /// (`pdf_annotate::annotation_snapshot`): each with the position its page
    /// is at now. Read-only, so it answers however restricted the document
    /// is. Changes with every edit, undo and redo — a page move moves the
    /// annotations on it.
    pub fn annotations(&self) -> Vec<AnnotationView> {
        pdf_annotate::annotation_snapshot(&self.document)
            .into_iter()
            .filter_map(|entry| {
                let annotation = entry.annotation;
                let shape = match &annotation.kind {
                    AnnotationKind::Highlight { rect, color, .. } => AnnotationShape::Highlight {
                        rect: *rect,
                        color: *color,
                    },
                    AnnotationKind::Underline { rect, color, .. } => AnnotationShape::Underline {
                        rect: *rect,
                        color: *color,
                    },
                    AnnotationKind::Strikeout { rect, color, .. } => AnnotationShape::Strikeout {
                        rect: *rect,
                        color: *color,
                    },
                    AnnotationKind::Shape {
                        rect,
                        color,
                        width_pt,
                        opacity,
                        dash,
                    } => AnnotationShape::Shape {
                        rect: *rect,
                        color: *color,
                        stroke: Stroke {
                            width_pt: *width_pt,
                            opacity: *opacity,
                            dash: *dash,
                        },
                    },
                    AnnotationKind::Ink {
                        points,
                        color,
                        width_pt,
                        opacity,
                        dash,
                    } => AnnotationShape::Ink {
                        points: points.clone(),
                        color: *color,
                        stroke: Stroke {
                            width_pt: *width_pt,
                            opacity: *opacity,
                            dash: *dash,
                        },
                    },
                    AnnotationKind::TextNote { rect, contents, .. } => AnnotationShape::Note {
                        rect: *rect,
                        contents: contents.clone(),
                    },
                    AnnotationKind::Stamp { rect, .. } => AnnotationShape::Stamp { rect: *rect },
                    AnnotationKind::FreeText {
                        rect,
                        contents,
                        style,
                    } => AnnotationShape::FreeText {
                        rect: *rect,
                        contents: contents.clone(),
                        style: *style,
                        // `Some` for every free-text entry of the snapshot.
                        layout: entry.free_text?,
                    },
                    // A kind this boundary has no shape for stays in the
                    // document and the saved file; it is just not offered
                    // (`pdf-ffi` skips it the same way).
                    _ => return None,
                };
                Some(AnnotationView {
                    id: js_id(annotation.id).ok()?,
                    // Positions crossed in as `u32`, so they fit going out.
                    page: entry.page as u32,
                    shape,
                })
            })
            .collect()
    }

    /// Every comment in page order (`pdf_save::comments`): on each page, the
    /// ones its file carries (with the ids they were lifted under; an imported
    /// PDF's read-only, without) and then the session's notes.
    /// Read-only, so it answers however restricted the document is.
    pub fn comments(&self) -> Vec<Comment> {
        pdf_save::comments(&self.document, &self.base, &self.imported)
    }

    /// Every comment with its replies, its review state and the entries of
    /// [`Self::comments`] that are part of it (`pdf_save::listed_threads`),
    /// page by page. Read-only, like [`Self::comments`].
    pub fn comment_threads(&self) -> Vec<ListedThread> {
        pdf_save::listed_threads(&self.document, &self.base, &self.imported)
    }

    /// Whether the document lets annotations be added, changed or removed —
    /// the question `apply_annotation_edit` asks first, so a shell can turn
    /// its tools off before the user tries one.
    pub fn annotation_editing_allowed(&self) -> bool {
        pdf_save::check_edit(self.document.security.as_ref(), EditClass::ANNOTATION).is_ok()
    }
}

/// How `contents` lays out in a free-text box of `width_pt` x `height_pt`
/// with the default style and `style` applied to it — the same layout a stored
/// box's snapshot carries and its saved appearance has. Blank text
/// is no error (a dialog starts empty); a character its font cannot show is
/// `EncodingGap`.
pub fn free_text_layout(
    contents: &str,
    width_pt: f64,
    height_pt: f64,
    style: &BoxStyleChange,
) -> Result<FreeTextLayout, EngineError> {
    Ok(pdf_annotate::layout_free_text(
        contents,
        &style.applied_to(pdf_annotate::default_free_text_style())?,
        width_pt,
        height_pt,
    )?)
}

/// The rect the core gives a stamp the app places at `anchor` — a drop or a
/// paste rather than a traced box: the image's own proportions, its longest
/// side `pdf_annotate::DEFAULT_STAMP_MAX_SIDE_PT`, its top-left corner at
/// `anchor` (`pdf-ffi`'s `stamp_placement`). `InvalidImage` when the bytes
/// are no PNG/JPEG.
pub fn stamp_placement(image: &[u8], anchor: (f64, f64)) -> Result<Rect, EngineError> {
    Ok(pdf_annotate::stamp_placement(
        image,
        anchor,
        pdf_annotate::DEFAULT_STAMP_MAX_SIDE_PT,
    )?)
}

fn core_id(id: u32) -> AnnotationId {
    AnnotationId(u64::from(id))
}

/// An annotation id as JavaScript names it. The session counts them from
/// zero, so running out of a `u32` takes four billion annotations; refuse
/// rather than wrap.
fn js_id(id: AnnotationId) -> Result<u32, EngineError> {
    u32::try_from(id.0).map_err(|_| {
        EngineError::new(
            ErrorKind::UnsupportedOperation,
            "this document cannot take any more annotations",
        )
    })
}

#[cfg(test)]
mod tests;

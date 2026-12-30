//! The `Engine`'s annotation surface (B26 T-236): the annotation
//! `EditCommand`s `applyEdit` records, the snapshot and comments a shell
//! draws and lists, the annotate permission, and the free-text and stamp
//! geometry asked before an annotation exists.
//!
//! The rules live in [`crate::model`]'s annotation module, over the core;
//! this is the JavaScript boundary. Geometry is in the page's unrotated PDF
//! space with a bottom-left origin, as `pdf-ffi` takes it; a colour is one
//! number, `0xRRGGBB`. An annotation edit leaves `previewStale` alone: the
//! shell draws the session's annotations from `annotations`, not from the
//! pixels.

use pdf_annotate::{AnnotationChange, NewAnnotation};
use wasm_bindgen::prelude::*;

use super::edit::Edit;
use super::{js_error, EditCommand, Engine};
use crate::convert::annotation::{points_from_flat, rect, rect_values, unpack_rgb};
use crate::dto::{AnnotationEntry, CommentEntry, CommentThreadEntry, FreeTextLines};
use crate::model::{AnnotationEdit, BoxStyleChange, StrokeChange};

fn add(page: u32, annotation: NewAnnotation) -> EditCommand {
    EditCommand(Edit::Annotation(AnnotationEdit::Add { page, annotation }))
}

fn add_stroked(page: u32, annotation: NewAnnotation, stroke: StrokeChange) -> EditCommand {
    EditCommand(Edit::Annotation(AnnotationEdit::AddStroked {
        page,
        annotation,
        stroke,
    }))
}

fn change(id: u32, change: AnnotationChange) -> EditCommand {
    EditCommand(Edit::Annotation(AnnotationEdit::Change { id, change }))
}

fn box_style(font: Option<String>, size_pt: Option<f64>, rgb: Option<u32>) -> BoxStyleChange {
    BoxStyleChange {
        font,
        size_pt,
        color: rgb.map(unpack_rgb),
    }
}

#[wasm_bindgen]
impl EditCommand {
    /// Highlights the box at (`x`, `y`) of `width` x `height` on the page at
    /// `page`, in colour `rgb`. One box, one annotation, one undo step.
    #[wasm_bindgen(js_name = addHighlight)]
    pub fn add_highlight(page: u32, x: f64, y: f64, width: f64, height: f64, rgb: u32) -> Self {
        add(
            page,
            NewAnnotation::Highlight {
                rect: rect(x, y, width, height),
                color: unpack_rgb(rgb),
            },
        )
    }

    /// Underlines a box; see `addHighlight`.
    #[wasm_bindgen(js_name = addUnderline)]
    pub fn add_underline(page: u32, x: f64, y: f64, width: f64, height: f64, rgb: u32) -> Self {
        add(
            page,
            NewAnnotation::Underline {
                rect: rect(x, y, width, height),
                color: unpack_rgb(rgb),
            },
        )
    }

    /// Strikes a box out; see `addHighlight`.
    #[wasm_bindgen(js_name = addStrikeout)]
    pub fn add_strikeout(page: u32, x: f64, y: f64, width: f64, height: f64, rgb: u32) -> Self {
        add(
            page,
            NewAnnotation::Strikeout {
                rect: rect(x, y, width, height),
                color: unpack_rgb(rgb),
            },
        )
    }

    /// A rectangle outline (`/Square`). Its line is 1 pt wide, opaque and
    /// solid unless `strokeWidthPt` (whole points, 1 to 255),
    /// `strokeOpacityPercent` (whole percent, 1 to 100) or `strokeDash`
    /// (`solid`, `dashed` or `dotted`) say otherwise; `UnsupportedOperation`
    /// on apply for anything else.
    #[wasm_bindgen(js_name = addShape)]
    #[allow(clippy::too_many_arguments)]
    pub fn add_shape(
        page: u32,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        rgb: u32,
        #[wasm_bindgen(js_name = strokeWidthPt)] stroke_width_pt: Option<f64>,
        #[wasm_bindgen(js_name = strokeOpacityPercent)] stroke_opacity_percent: Option<f64>,
        #[wasm_bindgen(js_name = strokeDash)] stroke_dash: Option<String>,
    ) -> Self {
        add_stroked(
            page,
            NewAnnotation::Shape {
                rect: rect(x, y, width, height),
                color: unpack_rgb(rgb),
            },
            StrokeChange {
                width_pt: stroke_width_pt,
                opacity_percent: stroke_opacity_percent,
                dash: stroke_dash,
            },
        )
    }

    /// One freehand stroke through `points` (`x0, y0, x1, y1, ...`). Its
    /// line: see `addShape`.
    #[wasm_bindgen(js_name = addInk)]
    pub fn add_ink(
        page: u32,
        points: Vec<f64>,
        rgb: u32,
        #[wasm_bindgen(js_name = strokeWidthPt)] stroke_width_pt: Option<f64>,
        #[wasm_bindgen(js_name = strokeOpacityPercent)] stroke_opacity_percent: Option<f64>,
        #[wasm_bindgen(js_name = strokeDash)] stroke_dash: Option<String>,
    ) -> Self {
        add_stroked(
            page,
            NewAnnotation::Ink {
                points: points_from_flat(&points),
                color: unpack_rgb(rgb),
            },
            StrokeChange {
                width_pt: stroke_width_pt,
                opacity_percent: stroke_opacity_percent,
                dash: stroke_dash,
            },
        )
    }

    /// A sticky note (`/Text`) saying `contents`.
    #[wasm_bindgen(js_name = addNote)]
    pub fn add_note(page: u32, x: f64, y: f64, width: f64, height: f64, contents: String) -> Self {
        add(
            page,
            NewAnnotation::TextNote {
                rect: rect(x, y, width, height),
                contents,
            },
        )
    }

    /// A visible text box (`/FreeText`), its text in black 12 pt Helvetica
    /// unless `font` (`helvetica`, `timesRoman` or `courier`), `sizePt` (4 to
    /// 400) or `rgb` say otherwise. On apply, `EncodingGap` when the text
    /// holds a character its font cannot show and `UnsupportedOperation` for
    /// a look it cannot have. Given any of the three, also `TextBoxTooNarrow`
    /// when one letter is wider than the box, and `TextBoxNoRoom` when the
    /// page ends before the text does, however far down the box went; text
    /// that only runs past the box is added as it is.
    #[wasm_bindgen(js_name = addFreeText)]
    #[allow(clippy::too_many_arguments)]
    pub fn add_free_text(
        page: u32,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        contents: String,
        font: Option<String>,
        #[wasm_bindgen(js_name = sizePt)] size_pt: Option<f64>,
        rgb: Option<u32>,
    ) -> Self {
        EditCommand(Edit::Annotation(AnnotationEdit::AddFreeText {
            page,
            rect: rect(x, y, width, height),
            contents,
            style: box_style(font, size_pt, rgb),
        }))
    }

    /// Changes the look of text box `id`: what is given, the rest kept (see
    /// `addFreeText` for what each takes). A box whose text no longer fits
    /// grows down, its first line kept in place. On apply, `TextBoxNoRoom`
    /// when the page ends first, `TextBoxTooNarrow` when one letter would be
    /// wider than the box, `UnsupportedOperation` for a look it cannot have or
    /// what is no text box, and `AnnotationNotFound`. The look it already has records nothing.
    #[wasm_bindgen(js_name = restyleFreeText)]
    pub fn restyle_free_text(
        id: u32,
        font: Option<String>,
        #[wasm_bindgen(js_name = sizePt)] size_pt: Option<f64>,
        rgb: Option<u32>,
    ) -> Self {
        EditCommand(Edit::Annotation(AnnotationEdit::RestyleText {
            id,
            style: box_style(font, size_pt, rgb),
        }))
    }

    /// An image stamp from PNG/JPEG bytes. `InvalidImage` on apply when
    /// they do not decode.
    #[wasm_bindgen(js_name = addStamp)]
    pub fn add_stamp(page: u32, image: Vec<u8>, x: f64, y: f64, width: f64, height: f64) -> Self {
        add(
            page,
            NewAnnotation::Stamp {
                image,
                rect: rect(x, y, width, height),
            },
        )
    }

    /// Moves annotation `id` by (`dx`, `dy`).
    #[wasm_bindgen(js_name = moveAnnotation)]
    pub fn move_annotation(id: u32, dx: f64, dy: f64) -> Self {
        change(id, AnnotationChange::Move { dx, dy })
    }

    /// Adds a copy of annotation `id` on its page, moved by (`dx`, `dy`):
    /// everything else is the original's. `applyEdit` answers the copy's id.
    /// Refuses what `moveAnnotation` refuses.
    #[wasm_bindgen(js_name = duplicateAnnotation)]
    pub fn duplicate_annotation(id: u32, dx: f64, dy: f64) -> Self {
        EditCommand(Edit::Annotation(AnnotationEdit::Duplicate { id, dx, dy }))
    }

    /// Gives annotation `id` a new box (not ink, which has none).
    #[wasm_bindgen(js_name = resizeAnnotation)]
    pub fn resize_annotation(id: u32, x: f64, y: f64, width: f64, height: f64) -> Self {
        change(id, AnnotationChange::Resize(rect(x, y, width, height)))
    }

    /// Recolours annotation `id` (markup, shape and ink have a colour).
    #[wasm_bindgen(js_name = recolorAnnotation)]
    pub fn recolor_annotation(id: u32, rgb: u32) -> Self {
        change(id, AnnotationChange::Restyle(unpack_rgb(rgb)))
    }

    /// Changes the line of shape or ink stroke `id`: what is given, the rest
    /// kept (see `addShape` for what each takes). The line it already has
    /// records nothing.
    #[wasm_bindgen(js_name = restrokeAnnotation)]
    pub fn restroke_annotation(
        id: u32,
        #[wasm_bindgen(js_name = widthPt)] width_pt: Option<f64>,
        #[wasm_bindgen(js_name = opacityPercent)] opacity_percent: Option<f64>,
        dash: Option<String>,
    ) -> Self {
        EditCommand(Edit::Annotation(AnnotationEdit::Restroke {
            id,
            stroke: StrokeChange {
                width_pt,
                opacity_percent,
                dash,
            },
        }))
    }

    /// Retypes free-text box `id`. The same text records nothing.
    #[wasm_bindgen(js_name = retextAnnotation)]
    pub fn retext_annotation(id: u32, contents: String) -> Self {
        change(id, AnnotationChange::SetContents(contents))
    }

    /// Removes annotation `id`.
    #[wasm_bindgen(js_name = removeAnnotation)]
    pub fn remove_annotation(id: u32) -> Self {
        EditCommand(Edit::Annotation(AnnotationEdit::Remove { id }))
    }
}

#[wasm_bindgen]
impl Engine {
    /// The session's annotations in paint order, each with the position its
    /// page is at now. Changes with every edit, undo and redo (a page move
    /// moves the annotations on it). Read-only: answers however restricted
    /// the document is.
    pub fn annotations(&self, doc: u32) -> Result<Vec<AnnotationEntry>, JsValue> {
        self.document(doc)
            .map(|open| {
                open.model
                    .annotations()
                    .into_iter()
                    .map(Into::into)
                    .collect()
            })
            .map_err(js_error)
    }

    /// Every comment in page order: on each page the file's own (lifted on
    /// open, with an `annotationId`; an imported PDF's read-only, without)
    /// and then the session's notes. Read-only.
    pub fn comments(&self, doc: u32) -> Result<Vec<CommentEntry>, JsValue> {
        self.document(doc)
            .map(|open| open.model.comments().into_iter().map(Into::into).collect())
            .map_err(js_error)
    }

    /// Every comment with its replies, colour and whether it is resolved,
    /// page by page: what a review summary lists. Read-only.
    #[wasm_bindgen(js_name = commentThreads)]
    pub fn comment_threads(&self, doc: u32) -> Result<Vec<CommentThreadEntry>, JsValue> {
        self.document(doc)
            .map(|open| {
                let threads = open.model.comment_threads().into_iter();
                threads
                    .map(|listed| CommentThreadEntry::new(&open.model, listed))
                    .collect()
            })
            .map_err(js_error)
    }

    /// Whether the document lets annotations be added, changed or removed —
    /// what an annotation `applyEdit` refuses with `EditNotPermitted`.
    #[wasm_bindgen(js_name = annotationEditingAllowed)]
    pub fn annotation_editing_allowed(&self, doc: u32) -> Result<bool, JsValue> {
        self.document(doc)
            .map(|open| open.model.annotation_editing_allowed())
            .map_err(js_error)
    }
}

/// How `contents` lays out in a free-text box of `widthPt` x `heightPt` —
/// the layout the box will have once added with that `font` and `sizePt` (see
/// `addFreeText`). Blank text is fine; `EncodingGap` names a character its
/// font cannot show.
#[wasm_bindgen(js_name = freeTextLayout)]
pub fn free_text_layout(
    contents: &str,
    width_pt: f64,
    height_pt: f64,
    font: Option<String>,
    #[wasm_bindgen(js_name = sizePt)] size_pt: Option<f64>,
) -> Result<FreeTextLines, JsValue> {
    let style = box_style(font, size_pt, None);
    crate::model::free_text_layout(contents, width_pt, height_pt, &style)
        .map(Into::into)
        .map_err(js_error)
}

/// The box (`x, y, width, height`) the core gives an image stamp the app
/// places at (`anchorX`, `anchorY`): the image's proportions, its longest
/// side two inches, its top-left corner at the anchor. `InvalidImage` when
/// the bytes are no PNG/JPEG.
#[wasm_bindgen(js_name = stampPlacement)]
pub fn stamp_placement(image: &[u8], anchor_x: f64, anchor_y: f64) -> Result<Vec<f64>, JsValue> {
    crate::model::stamp_placement(image, (anchor_x, anchor_y))
        .map(rect_values)
        .map_err(js_error)
}

//! Writes `pdf_document::Annotation`s into a real lopdf object graph, and
//! assigns the real indirect object ids `pdf-annotate`'s appearance builders
//! leave as `Object::Reference((0, 0))` placeholders (T-032, per the note on
//! `pdf-annotate::appearance` — "Object numbering ... is `pdf-save`'s job at
//! write time").
//!
//! [`ObjectSink`] abstracts over the two writer targets so this module's
//! logic is shared between the full-rewrite writer (`lopdf::Document`) and
//! the incremental writer (`lopdf::IncrementalDocument`, which must clone a
//! page into its `new_document` before mutating it — see
//! `IncrementalDocument::opt_clone_object_to_new_document`).
//!
//! ## Existing annotations
//!
//! The file's comment threads are lifted into the model on open and written
//! back in place ([`attach_with_lifted`], `crate::file_comments`). Every
//! other existing `/Annots` entry is carried as an opaque PDF object by
//! [`crate::bridge::page_annotation_objects`] and included whenever this
//! module appends in-session annotations, so unknown or unsupported annotation
//! subtypes are preserved without claiming that the editor can modify them.

use std::collections::HashMap;

use lopdf::{Dictionary, Object, ObjectId, Stream};
use pdf_document::annotation::{DashPattern, Opacity};
use pdf_document::{
    Annotation, AnnotationId, AnnotationKind, AnnotationSet, Color, CommentMeta, FileAnnotations,
    PageId, Rect, ReviewStatus,
};

use crate::error::SaveError;
use crate::file_comments::LiftedObjects;

/// Abstracts "add/replace an object, get a page dict ready to mutate, and
/// read/mutate the trailer" over `lopdf::Document` (full-rewrite) and
/// `lopdf::IncrementalDocument` (incremental — must clone-before-mutate).
///
/// The trailer accessors exist for [`crate::metadata::apply_document_info`]
/// (T-171): resolving and, when absent, creating the `/Info` dictionary
/// needs to read the trailer's `/Info` reference and, on a fresh dict, point
/// the trailer at it — on the incremental side that means
/// `new_document.trailer`, which starts as a full clone of the previous
/// revision's trailer (`Document::new_from_prev`) and is what a save
/// actually writes.
pub trait ObjectSink {
    fn add_object(&mut self, object: Object) -> ObjectId;
    fn set_object(&mut self, id: ObjectId, object: Object);
    fn page_dict_mut(&mut self, page_object_id: ObjectId) -> Result<&mut Dictionary, SaveError>;
    /// Reads an object as the save currently sees it, without claiming it
    /// for the new revision — so a caller can look before it touches, and an
    /// incremental save only carries the objects that actually changed.
    fn object(&self, id: ObjectId) -> Option<&Object>;
    fn trailer(&self) -> &Dictionary;
    fn trailer_mut(&mut self) -> &mut Dictionary;
}

impl ObjectSink for lopdf::Document {
    fn add_object(&mut self, object: Object) -> ObjectId {
        lopdf::Document::add_object(self, object)
    }

    fn set_object(&mut self, id: ObjectId, object: Object) {
        self.objects.insert(id, object);
    }

    fn page_dict_mut(&mut self, page_object_id: ObjectId) -> Result<&mut Dictionary, SaveError> {
        self.get_dictionary_mut(page_object_id).map_err(Into::into)
    }

    fn object(&self, id: ObjectId) -> Option<&Object> {
        self.objects.get(&id)
    }

    fn trailer(&self) -> &Dictionary {
        &self.trailer
    }

    fn trailer_mut(&mut self) -> &mut Dictionary {
        &mut self.trailer
    }
}

impl ObjectSink for lopdf::IncrementalDocument {
    fn add_object(&mut self, object: Object) -> ObjectId {
        self.new_document.add_object(object)
    }

    fn set_object(&mut self, id: ObjectId, object: Object) {
        self.new_document.objects.insert(id, object);
    }

    fn page_dict_mut(&mut self, page_object_id: ObjectId) -> Result<&mut Dictionary, SaveError> {
        self.opt_clone_object_to_new_document(page_object_id)?;
        self.new_document
            .get_object_mut(page_object_id)
            .and_then(Object::as_dict_mut)
            .map_err(Into::into)
    }

    fn object(&self, id: ObjectId) -> Option<&Object> {
        self.new_document
            .objects
            .get(&id)
            .or_else(|| self.get_prev_documents().objects.get(&id))
    }

    fn trailer(&self) -> &Dictionary {
        &self.new_document.trailer
    }

    fn trailer_mut(&mut self) -> &mut Dictionary {
        &mut self.new_document.trailer
    }
}

fn color_array(color: Color) -> Vec<Object> {
    vec![
        Object::Real(f32::from(color.r) / 255.0),
        Object::Real(f32::from(color.g) / 255.0),
        Object::Real(f32::from(color.b) / 255.0),
    ]
}

fn rect_array(rect: &Rect) -> Vec<Object> {
    vec![
        Object::Real(rect.x as f32),
        Object::Real(rect.y as f32),
        Object::Real((rect.x + rect.width) as f32),
        Object::Real((rect.y + rect.height) as f32),
    ]
}

/// Quad points for a single-rectangle text-markup annotation (Highlight,
/// Underline, StrikeOut): top-left, top-right, bottom-left, bottom-right, per
/// PDF 32000-1:2008 §12.5.6.10. Real text-selection-derived quad points (one
/// quad per selected line) are a future-phase enhancement — MVP approximates
/// with a single quad covering the whole `rect`.
fn quad_points(rect: &Rect) -> Vec<Object> {
    let (x0, y0) = (rect.x, rect.y);
    let (x1, y1) = (rect.x + rect.width, rect.y + rect.height);
    vec![
        Object::Real(x0 as f32),
        Object::Real(y1 as f32),
        Object::Real(x1 as f32),
        Object::Real(y1 as f32),
        Object::Real(x0 as f32),
        Object::Real(y0 as f32),
        Object::Real(x1 as f32),
        Object::Real(y0 as f32),
    ]
}

fn text_markup_dict(subtype: &str, rect: &Rect, color: Color, opacity: Opacity) -> Dictionary {
    let mut dict = Dictionary::new();
    dict.set("Type", "Annot");
    dict.set("Subtype", subtype);
    dict.set("Rect", rect_array(rect));
    dict.set("C", color_array(color));
    dict.set("QuadPoints", quad_points(rect));
    set_opacity(&mut dict, opacity);
    dict
}

fn set_opacity(dict: &mut Dictionary, opacity: Opacity) {
    if opacity != Opacity::OPAQUE {
        dict.set("CA", Object::Real(opacity.alpha() as f32));
    }
}

fn stroke_style(
    dict: &mut Dictionary,
    width_pt: std::num::NonZeroU8,
    opacity: Opacity,
    dash: DashPattern,
) {
    set_opacity(dict, opacity);
    let width = i64::from(width_pt.get());
    // A solid one-point line is the implicit PDF border. Preserve existing
    // default output.
    let dash = dash.units();
    if width == 1 && dash.is_none() {
        return;
    }
    let mut border = Dictionary::new();
    border.set("W", Object::Integer(width));
    match dash {
        Some(units) => {
            border.set("S", "D");
            border.set(
                "D",
                units
                    .iter()
                    .map(|&unit| Object::Integer(i64::from(unit) * width))
                    .collect::<Vec<_>>(),
            );
        }
        None => border.set("S", "S"),
    }
    dict.set("BS", border);
}

fn shape_dict(
    rect: &Rect,
    color: Color,
    width_pt: std::num::NonZeroU8,
    opacity: Opacity,
    dash: DashPattern,
) -> Dictionary {
    let mut dict = Dictionary::new();
    dict.set("Type", "Annot");
    dict.set("Subtype", "Square");
    stroke_style(&mut dict, width_pt, opacity, dash);
    dict.set("Rect", rect_array(rect));
    dict.set("C", color_array(color));
    dict
}

fn ink_dict(
    points: &[(f64, f64)],
    color: Color,
    width_pt: std::num::NonZeroU8,
    opacity: Opacity,
    dash: DashPattern,
) -> Dictionary {
    let mut dict = Dictionary::new();
    dict.set("Type", "Annot");
    dict.set("Subtype", "Ink");
    stroke_style(&mut dict, width_pt, opacity, dash);
    // InkList describes the centreline; include the thicker stroke in its clip.
    let pad = if width_pt.get() == 1 {
        0.0
    } else {
        f64::from(width_pt.get()) / 2.0
    };

    let (min_x, max_x, min_y, max_y) = points.iter().fold(
        (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
        |(mn_x, mx_x, mn_y, mx_y), &(x, y)| (mn_x.min(x), mx_x.max(x), mn_y.min(y), mx_y.max(y)),
    );
    dict.set(
        "Rect",
        vec![
            Object::Real((min_x - pad) as f32),
            Object::Real((min_y - pad) as f32),
            Object::Real((max_x + pad) as f32),
            Object::Real((max_y + pad) as f32),
        ],
    );

    let flat: Vec<Object> = points
        .iter()
        .flat_map(|&(x, y)| [Object::Real(x as f32), Object::Real(y as f32)])
        .collect();
    dict.set("InkList", vec![Object::Array(flat)]);
    dict.set("C", color_array(color));
    dict
}

/// Builds the `/AP /N` **Form** XObject wrapping `image_id` (an Image
/// XObject) and the owning Stamp annotation dict. `pdf-annotate`'s
/// `build_stamp_appearance` returns only the raw Image XObject — per the PDF
/// spec, `/AP /N` must reference a Form XObject (with its own `/BBox` and
/// `/Resources`), not an Image XObject directly; wrapping it is this
/// module's job (T-032, per `appearance.rs`'s "pdf-save assigns the real
/// object id" note).
fn stamp_annotation_dict<S: ObjectSink>(
    sink: &mut S,
    rect: &Rect,
    image_id: ObjectId,
) -> Dictionary {
    let (width, height) = (rect.width, rect.height);

    let mut form_dict = Dictionary::new();
    form_dict.set("Type", "XObject");
    form_dict.set("Subtype", "Form");
    form_dict.set(
        "BBox",
        vec![
            Object::Real(0.0),
            Object::Real(0.0),
            Object::Real(width as f32),
            Object::Real(height as f32),
        ],
    );
    let mut xobjects = Dictionary::new();
    xobjects.set("Im0", Object::Reference(image_id));
    let mut resources = Dictionary::new();
    resources.set("XObject", xobjects);
    form_dict.set("Resources", resources);

    let content = format!("q {width} 0 0 {height} 0 0 cm /Im0 Do Q");
    let form_id = sink.add_object(Object::Stream(Stream::new(form_dict, content.into_bytes())));

    let mut dict = Dictionary::new();
    dict.set("Type", "Annot");
    dict.set("Subtype", "Stamp");
    dict.set("Rect", rect_array(rect));
    let mut ap = Dictionary::new();
    ap.set("N", Object::Reference(form_id));
    dict.set("AP", ap);
    dict
}

/// `/F` bit 6, `NoView`: a reply or review state is part of its thread,
/// never drawn on the page.
const FLAG_NO_VIEW: i64 = 1 << 5;
/// `/F` bits 8 (`Locked`) and 10 (`LockedContents`), set together.
const FLAGS_LOCKED: i64 = (1 << 7) | (1 << 9);

/// Writes a comment's metadata onto its dictionary. An unset field writes
/// no key at all (spec §3.5): an anonymous comment carries no empty `/T`.
fn set_comment_meta(dict: &mut Dictionary, meta: &CommentMeta) {
    if let Some(author) = &meta.author {
        dict.set("T", pdf_manip::pdf_text_string_object(author));
    }
    if let Some(created) = &meta.created {
        dict.set(
            "CreationDate",
            Object::string_literal(created.to_pdf_string()),
        );
    }
    if let Some(modified) = &meta.modified {
        dict.set("M", Object::string_literal(modified.to_pdf_string()));
    }
    if let Some(name) = &meta.name {
        dict.set("NM", pdf_manip::pdf_text_string_object(name));
    }
    if meta.locked {
        let flags = dict.get(b"F").and_then(Object::as_i64).unwrap_or(0);
        dict.set("F", flags | FLAGS_LOCKED);
    }
}

pub(crate) fn review_state_name(status: ReviewStatus) -> &'static str {
    match status {
        ReviewStatus::None => "None",
        ReviewStatus::Accepted => "Accepted",
        ReviewStatus::Rejected => "Rejected",
        ReviewStatus::Completed => "Completed",
    }
}

/// The rect a comment child borrows from its parent: the anchor it
/// belongs to. Hidden, so only viewers that list it ever read it.
fn anchor_rect(kind: &AnnotationKind) -> Option<Rect> {
    match kind {
        AnnotationKind::Highlight { rect, .. }
        | AnnotationKind::Underline { rect, .. }
        | AnnotationKind::Strikeout { rect, .. }
        | AnnotationKind::TextNote { rect, .. }
        | AnnotationKind::Shape { rect, .. }
        | AnnotationKind::Stamp { rect, .. }
        | AnnotationKind::FreeText { rect, .. } => Some(*rect),
        _ => None,
    }
}

/// The dictionary of a reply or review state, still without its `/IRT`:
/// [`attach_annotations`] adds that once every parent has an object id.
/// `None` for any other kind.
///
/// A reply whose parent is not in the set (`orphan`) is written visible:
/// with no `/IRT` it reads back as a thread of its own, and a hidden one
/// would vanish from every other viewer.
fn comment_child_dict(kind: &AnnotationKind, anchor: Rect, orphan: bool) -> Option<Dictionary> {
    let mut dict = Dictionary::new();
    dict.set("Type", "Annot");
    dict.set("Subtype", "Text");
    dict.set("Rect", rect_array(&anchor));
    if !(orphan && matches!(kind, AnnotationKind::Reply { .. })) {
        dict.set("F", FLAG_NO_VIEW);
    }
    let meta = match kind {
        AnnotationKind::Reply { contents, meta, .. } => {
            dict.set("Contents", pdf_manip::pdf_text_string_object(contents));
            dict.set("RT", "R");
            meta
        }
        AnnotationKind::ReviewState { status, meta, .. } => {
            dict.set("StateModel", "Review");
            dict.set("State", review_state_name(*status));
            meta
        }
        _ => return None,
    };
    set_comment_meta(&mut dict, meta);
    Some(dict)
}

fn write_annotation_object<S: ObjectSink>(
    sink: &mut S,
    annotation: &Annotation,
) -> Result<ObjectId, SaveError> {
    match &annotation.kind {
        AnnotationKind::TextNote { .. } => {
            let (mut markup, mut popup) = pdf_annotate::build_text_note_dicts(annotation)?;
            if let Some(meta) = annotation.kind.comment_meta() {
                set_comment_meta(&mut markup, meta);
            }
            let markup_id = sink.add_object(Object::Dictionary(Dictionary::new()));
            let popup_id = sink.add_object(Object::Dictionary(Dictionary::new()));
            markup.set("Popup", Object::Reference(popup_id));
            popup.set("Parent", Object::Reference(markup_id));
            sink.set_object(markup_id, Object::Dictionary(markup));
            sink.set_object(popup_id, Object::Dictionary(popup));
            Ok(markup_id)
        }
        AnnotationKind::Stamp { rect, .. } => {
            let appearance = pdf_annotate::build_stamp_appearance(annotation)?;
            let smask_id = appearance
                .smask_xobject
                .map(|smask| sink.add_object(Object::Stream(smask)));
            let mut image_xobject = appearance.image_xobject;
            if let Some(smask_id) = smask_id {
                image_xobject.dict.set("SMask", Object::Reference(smask_id));
            }
            let image_id = sink.add_object(Object::Stream(image_xobject));
            let dict = stamp_annotation_dict(sink, rect, image_id);
            Ok(sink.add_object(Object::Dictionary(dict)))
        }
        AnnotationKind::FreeText { rect, contents, .. } => {
            // Rebuilt from the model on every save, so a resize or retype
            // since the box was created is what lands in the file.
            let appearance = pdf_annotate::build_free_text_appearance(annotation)?;
            let form_id = sink.add_object(Object::Stream(appearance.form));
            let mut dict = Dictionary::new();
            dict.set("Type", "Annot");
            dict.set("Subtype", "FreeText");
            dict.set("Rect", rect_array(rect));
            dict.set("Contents", pdf_manip::pdf_text_string_object(contents));
            dict.set(
                "DA",
                Object::String(appearance.da.into_bytes(), lopdf::StringFormat::Literal),
            );
            dict.set("Q", 0);
            // Print flag: the text is content, not a screen-only mark.
            dict.set("F", 4);
            // No border: the box is invisible, only its text paints.
            dict.set(
                "Border",
                vec![Object::Integer(0), Object::Integer(0), Object::Integer(0)],
            );
            let mut ap = Dictionary::new();
            ap.set("N", Object::Reference(form_id));
            dict.set("AP", ap);
            Ok(sink.add_object(Object::Dictionary(dict)))
        }
        AnnotationKind::Highlight {
            rect,
            color,
            opacity,
            comment,
        } => {
            let mut dict = text_markup_dict("Highlight", rect, *color, *opacity);
            let Some(comment) = comment else {
                return Ok(sink.add_object(Object::Dictionary(dict)));
            };
            // The Acrobat shape of "comment on selected text": the text on
            // the highlight itself, shown through a closed popup.
            dict.set(
                "Contents",
                pdf_manip::pdf_text_string_object(&comment.contents),
            );
            set_comment_meta(&mut dict, &comment.meta);
            let markup_id = sink.add_object(Object::Dictionary(Dictionary::new()));
            let mut popup = Dictionary::new();
            popup.set("Type", "Annot");
            popup.set("Subtype", "Popup");
            popup.set("Rect", rect_array(rect));
            popup.set("Open", false);
            popup.set("Parent", Object::Reference(markup_id));
            let popup_id = sink.add_object(Object::Dictionary(popup));
            dict.set("Popup", Object::Reference(popup_id));
            sink.set_object(markup_id, Object::Dictionary(dict));
            Ok(markup_id)
        }
        AnnotationKind::Underline {
            rect,
            color,
            opacity,
        } => Ok(sink.add_object(Object::Dictionary(text_markup_dict(
            "Underline",
            rect,
            *color,
            *opacity,
        )))),
        AnnotationKind::Strikeout {
            rect,
            color,
            opacity,
        } => Ok(sink.add_object(Object::Dictionary(text_markup_dict(
            "StrikeOut",
            rect,
            *color,
            *opacity,
        )))),
        AnnotationKind::Shape {
            rect,
            color,
            width_pt,
            opacity,
            dash,
        } => Ok(sink.add_object(Object::Dictionary(shape_dict(
            rect, *color, *width_pt, *opacity, *dash,
        )))),
        AnnotationKind::Ink {
            points,
            color,
            width_pt,
            opacity,
            dash,
        } => Ok(sink.add_object(Object::Dictionary(ink_dict(
            points, *color, *width_pt, *opacity, *dash,
        )))),
        _ => Err(SaveError::InvalidSaveRequest(
            "unsupported annotation kind for save (unhandled non_exhaustive variant)",
        )),
    }
}

/// Writes every annotation in `annotations` into `sink`, grouping by page and
/// appending them after `existing_annotations` in each touched page's
/// `/Annots` array.
///
/// For a set holding no annotation lifted from the file; a save goes
/// through [`attach_with_lifted`].
pub fn attach_annotations<S: ObjectSink>(
    sink: &mut S,
    page_object_ids: &HashMap<PageId, ObjectId>,
    existing_annotations: &HashMap<PageId, Vec<Object>>,
    annotations: &AnnotationSet,
) -> Result<(), SaveError> {
    attach_with_lifted(
        sink,
        page_object_ids,
        existing_annotations,
        annotations,
        &FileAnnotations::new(),
        &LiftedObjects::default(),
    )
}

/// [`attach_annotations`] for a set that may hold annotations lifted from
/// the file (`crate::file_comments`): each of those is already listed in
/// its page's `/Annots`, so it is never appended — only rewritten in place
/// when it differs from what was lifted. A lifted one the set no longer
/// holds leaves its page's `/Annots` (`lifted`).
pub(crate) fn attach_with_lifted<S: ObjectSink>(
    sink: &mut S,
    page_object_ids: &HashMap<PageId, ObjectId>,
    existing_annotations: &HashMap<PageId, Vec<Object>>,
    annotations: &AnnotationSet,
    file: &FileAnnotations,
    lifted: &LiftedObjects,
) -> Result<(), SaveError> {
    let mut by_page: HashMap<PageId, Vec<ObjectId>> = HashMap::new();
    let mut written: HashMap<AnnotationId, ObjectId> = HashMap::new();
    // Replies and review states, with the parent each one's `/IRT` names.
    let mut children: Vec<(ObjectId, AnnotationId)> = Vec::new();

    for annotation in annotations.iter() {
        if !page_object_ids.contains_key(&annotation.page) {
            return Err(SaveError::InvalidSaveRequest(
                "annotation references a page id not present in the saved document",
            ));
        }
        if let (Some(object), Some(entry)) = (lifted.object(annotation.id), file.get(annotation.id))
        {
            if entry.lifted != *annotation {
                let original = sink
                    .object(object)
                    .and_then(|object| object.as_dict().ok())
                    .cloned()
                    .ok_or(SaveError::InvalidSaveRequest(
                        "a comment the file carried is not a dictionary",
                    ))?;
                let dict = crate::file_comments::edited(original, &entry.lifted, annotation);
                sink.set_object(object, Object::Dictionary(dict));
            }
            written.insert(annotation.id, object);
            continue;
        }
        let annotation_ref = match annotation.kind.comment_parent() {
            Some(parent) => {
                let anchor = annotations
                    .get(parent)
                    .and_then(|parent| anchor_rect(&parent.kind))
                    .unwrap_or(Rect {
                        x: 0.0,
                        y: 0.0,
                        width: 0.0,
                        height: 0.0,
                    });
                let orphan = annotations.get(parent).is_none();
                let dict = comment_child_dict(&annotation.kind, anchor, orphan).ok_or(
                    SaveError::InvalidSaveRequest("a comment parent on a kind with no thread"),
                )?;
                let id = sink.add_object(Object::Dictionary(dict));
                children.push((id, parent));
                id
            }
            None => write_annotation_object(sink, annotation)?,
        };
        written.insert(annotation.id, annotation_ref);
        by_page
            .entry(annotation.page)
            .or_default()
            .push(annotation_ref);
    }

    // After the loop, not inside it: a parent re-added by an undo sits after
    // its replies in the set, so it has no object yet when they are written.
    // A child whose parent is not in the set at all keeps no `/IRT` and so
    // reads back as a thread of its own — the spec's orphan rule — rather
    // than failing the whole save.
    for (child, parent) in children {
        let Some(&parent_ref) = written.get(&parent) else {
            continue;
        };
        if let Some(Object::Dictionary(dict)) = sink.object(child).cloned() {
            let mut dict = dict;
            dict.set("IRT", Object::Reference(parent_ref));
            sink.set_object(child, Object::Dictionary(dict));
        }
    }

    let mut pages: Vec<PageId> = by_page.keys().copied().collect();
    pages.extend(
        lifted
            .pages_with_removals()
            .filter(|page| !by_page.contains_key(page) && page_object_ids.contains_key(page)),
    );
    for page_id in pages {
        let page_object_id = page_object_ids[&page_id];
        let removed = lifted.removed(page_id);
        let mut entries: Vec<Object> = existing_annotations
            .get(&page_id)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|entry| {
                !entry
                    .as_reference()
                    .is_ok_and(|id| removed.is_some_and(|removed| removed.contains(&id)))
            })
            .collect();
        entries.extend(
            by_page
                .remove(&page_id)
                .unwrap_or_default()
                .into_iter()
                .map(Object::Reference),
        );
        let dict = sink.page_dict_mut(page_object_id)?;
        dict.set("Annots", entries);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_document::{AnnotationId, CommentMeta, MarkupComment, Popup, ReviewStatus};

    fn rect() -> Rect {
        Rect {
            x: 10.0,
            y: 20.0,
            width: 100.0,
            height: 50.0,
        }
    }

    fn color() -> Color {
        Color {
            r: 200,
            g: 10,
            b: 10,
        }
    }

    fn one_page_doc() -> lopdf::Document {
        use lopdf::dictionary;
        let mut doc = lopdf::Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        });
        let pages = dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(page_id)],
            "Count" => 1,
        };
        doc.objects.insert(pages_id, Object::Dictionary(pages));
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        doc.trailer.set("Root", catalog_id);
        doc
    }

    #[test]
    fn custom_strokes_write_border_width_and_allow_for_ink_extents() {
        let mut doc = one_page_doc();
        let mut ink = pdf_annotate::ink(
            AnnotationId(1),
            PageId(0),
            vec![(10., 20.), (30., 20.)],
            color(),
        );
        let mut shape = pdf_annotate::shape(AnnotationId(2), PageId(0), rect(), color());
        for annotation in [&mut ink, &mut shape] {
            let id = write_annotation_object(&mut doc, annotation).unwrap();
            assert!(!doc.get_dictionary(id).unwrap().has(b"BS"));
            assert!(!doc.get_dictionary(id).unwrap().has(b"CA"));
            match &mut annotation.kind {
                AnnotationKind::Ink {
                    width_pt, opacity, ..
                }
                | AnnotationKind::Shape {
                    width_pt, opacity, ..
                } => {
                    *opacity = Opacity::from_percent(25).unwrap();
                    *width_pt = std::num::NonZeroU8::new(6).unwrap();
                }
                _ => unreachable!(),
            }
            let id = write_annotation_object(&mut doc, annotation).unwrap();
            let dict = doc.get_dictionary(id).unwrap();
            let border = dict.get(b"BS").unwrap().as_dict().unwrap();
            assert_eq!(dict.get(b"CA").unwrap().as_float().unwrap(), 0.25);
            assert_eq!(border.get(b"W").unwrap().as_i64().unwrap(), 6);
            if dict.has(b"InkList") {
                let bounds: Vec<_> = dict
                    .get(b"Rect")
                    .unwrap()
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| n.as_float().unwrap())
                    .collect();
                assert_eq!(bounds, [7., 17., 33., 23.]);
            }
        }
    }

    #[test]
    fn dash_patterns_write_a_dashed_border_scaled_to_the_stroke_width() {
        let mut doc = one_page_doc();
        let ink = pdf_annotate::ink(
            AnnotationId(1),
            PageId(0),
            vec![(10., 20.), (30., 20.)],
            color(),
        );
        let shape = pdf_annotate::shape(AnnotationId(2), PageId(0), rect(), color());
        for base in [ink, shape] {
            for (width, dash, expected) in [
                (1, DashPattern::Dashed, Some([3, 3])),
                (1, DashPattern::Dotted, Some([1, 2])),
                (4, DashPattern::Dashed, Some([12, 12])),
                (4, DashPattern::Dotted, Some([4, 8])),
                (4, DashPattern::Solid, None),
            ] {
                let mut annotation = base.clone();
                match &mut annotation.kind {
                    AnnotationKind::Ink {
                        width_pt, dash: d, ..
                    }
                    | AnnotationKind::Shape {
                        width_pt, dash: d, ..
                    } => {
                        *width_pt = std::num::NonZeroU8::new(width).unwrap();
                        *d = dash;
                    }
                    _ => unreachable!(),
                }
                let id = write_annotation_object(&mut doc, &annotation).unwrap();
                let border = doc
                    .get_dictionary(id)
                    .unwrap()
                    .get(b"BS")
                    .unwrap()
                    .as_dict()
                    .unwrap();
                assert_eq!(
                    border.get(b"W").unwrap().as_i64().unwrap(),
                    i64::from(width)
                );
                let style = border.get(b"S").unwrap().as_name().unwrap();
                match expected {
                    Some(lengths) => {
                        assert_eq!(style, b"D");
                        let array: Vec<_> = border
                            .get(b"D")
                            .unwrap()
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|n| n.as_i64().unwrap())
                            .collect();
                        assert_eq!(array, lengths);
                    }
                    None => {
                        assert_eq!(style, b"S");
                        assert!(!border.has(b"D"));
                    }
                }
            }
        }
    }

    #[test]
    fn markup_writes_custom_opacity_without_losing_quad_points() {
        let mut doc = one_page_doc();
        for build in [
            pdf_annotate::highlight,
            pdf_annotate::underline,
            pdf_annotate::strikeout,
        ] {
            let mut annotation = build(AnnotationId(1), PageId(0), rect(), color());
            let id = write_annotation_object(&mut doc, &annotation).unwrap();
            assert!(!doc.get_dictionary(id).unwrap().has(b"CA"));
            match &mut annotation.kind {
                AnnotationKind::Highlight { opacity, .. }
                | AnnotationKind::Underline { opacity, .. }
                | AnnotationKind::Strikeout { opacity, .. } => *opacity = Opacity::HALF,
                _ => unreachable!(),
            }
            let id = write_annotation_object(&mut doc, &annotation).unwrap();
            let dict = doc.get_dictionary(id).unwrap();
            assert_eq!(dict.get(b"CA").unwrap().as_float().unwrap(), 0.5);
            assert_eq!(
                dict.get(b"QuadPoints").unwrap().as_array().unwrap(),
                &quad_points(&rect())
            );
        }
    }

    #[test]
    fn attach_highlight_sets_annots_on_the_target_page() {
        let mut doc = one_page_doc();
        let page_object_id = *doc.get_pages().get(&1).unwrap();
        let mut page_ids = HashMap::new();
        page_ids.insert(PageId(0), page_object_id);

        let mut set = AnnotationSet::new();
        set.insert(Annotation {
            id: AnnotationId(1),
            page: PageId(0),
            kind: AnnotationKind::Highlight {
                comment: None,
                opacity: Opacity::OPAQUE,
                rect: rect(),
                color: color(),
            },
        });

        attach_annotations(&mut doc, &page_ids, &HashMap::new(), &set)
            .expect("attach should succeed");

        let annots = doc
            .get_dictionary(page_object_id)
            .unwrap()
            .get(b"Annots")
            .and_then(|o| o.as_array())
            .unwrap();
        assert_eq!(annots.len(), 1);

        let annot_ref = annots[0].as_reference().unwrap();
        let annot_dict = doc.get_dictionary(annot_ref).unwrap();
        assert_eq!(
            annot_dict.get(b"Subtype").unwrap().as_name().unwrap(),
            b"Highlight"
        );
        assert!(annot_dict.has(b"QuadPoints"));
    }

    #[test]
    fn attach_text_note_links_popup_and_parent_with_real_ids() {
        let mut doc = one_page_doc();
        let page_object_id = *doc.get_pages().get(&1).unwrap();
        let mut page_ids = HashMap::new();
        page_ids.insert(PageId(0), page_object_id);

        let mut set = AnnotationSet::new();
        set.insert(Annotation {
            id: AnnotationId(2),
            page: PageId(0),
            kind: AnnotationKind::TextNote {
                meta: pdf_document::CommentMeta::default(),
                rect: rect(),
                contents: "hi".to_string(),
                popup: Popup {
                    is_open: false,
                    contents: "hi".to_string(),
                },
            },
        });

        attach_annotations(&mut doc, &page_ids, &HashMap::new(), &set)
            .expect("attach should succeed");

        let annots = doc
            .get_dictionary(page_object_id)
            .unwrap()
            .get(b"Annots")
            .and_then(|o| o.as_array())
            .unwrap();
        let markup_ref = annots[0].as_reference().unwrap();
        let markup_dict = doc.get_dictionary(markup_ref).unwrap();
        let popup_ref = markup_dict.get(b"Popup").unwrap().as_reference().unwrap();
        assert_ne!(popup_ref, (0, 0));

        let popup_dict = doc.get_dictionary(popup_ref).unwrap();
        let parent_ref = popup_dict.get(b"Parent").unwrap().as_reference().unwrap();
        assert_eq!(parent_ref, markup_ref);
    }

    #[test]
    fn attach_stamp_wraps_image_in_a_form_xobject() {
        use image::{ImageFormat, RgbImage};
        use std::io::Cursor;

        let mut doc = one_page_doc();
        let page_object_id = *doc.get_pages().get(&1).unwrap();
        let mut page_ids = HashMap::new();
        page_ids.insert(PageId(0), page_object_id);

        let dynamic =
            image::DynamicImage::ImageRgb8(RgbImage::from_pixel(2, 2, image::Rgb([1, 2, 3])));
        let mut buf = Cursor::new(Vec::new());
        dynamic.write_to(&mut buf, ImageFormat::Png).unwrap();

        let mut set = AnnotationSet::new();
        set.insert(Annotation {
            id: AnnotationId(3),
            page: PageId(0),
            kind: AnnotationKind::Stamp {
                rect: rect(),
                image_bytes: buf.into_inner(),
                has_alpha: false,
            },
        });

        attach_annotations(&mut doc, &page_ids, &HashMap::new(), &set)
            .expect("attach should succeed");

        let annots = doc
            .get_dictionary(page_object_id)
            .unwrap()
            .get(b"Annots")
            .and_then(|o| o.as_array())
            .unwrap();
        let stamp_ref = annots[0].as_reference().unwrap();
        let stamp_dict = doc.get_dictionary(stamp_ref).unwrap();
        let ap_dict = stamp_dict.get(b"AP").unwrap().as_dict().unwrap();
        let form_ref = ap_dict.get(b"N").unwrap().as_reference().unwrap();
        let form_object = doc.get_object(form_ref).unwrap();
        let form_stream = form_object.as_stream().unwrap();
        assert_eq!(
            form_stream.dict.get(b"Subtype").unwrap().as_name().unwrap(),
            b"Form"
        );
    }

    /// Attaches `annotation` to a one-page document and returns the doc plus
    /// the written annotation dictionary's object id.
    fn attach_one(annotation: Annotation) -> (lopdf::Document, ObjectId) {
        let mut doc = one_page_doc();
        let page_object_id = *doc.get_pages().get(&1).unwrap();
        let page_ids = HashMap::from([(PageId(0), page_object_id)]);
        let mut set = AnnotationSet::new();
        set.insert(annotation);
        attach_annotations(&mut doc, &page_ids, &HashMap::new(), &set).expect("attach");
        let annot_id = doc
            .get_dictionary(page_object_id)
            .unwrap()
            .get(b"Annots")
            .and_then(Object::as_array)
            .unwrap()[0]
            .as_reference()
            .unwrap();
        (doc, annot_id)
    }

    fn free_text(contents: &str, width: f64) -> Annotation {
        pdf_annotate::free_text(
            AnnotationId(7),
            PageId(0),
            Rect {
                x: 10.0,
                y: 20.0,
                width,
                height: 80.0,
            },
            contents,
        )
        .expect("valid free text")
    }

    fn ap_content(doc: &lopdf::Document, annot_id: ObjectId) -> Vec<u8> {
        let ap = doc
            .get_dictionary(annot_id)
            .unwrap()
            .get(b"AP")
            .unwrap()
            .as_dict()
            .unwrap();
        let form_id = ap.get(b"N").unwrap().as_reference().unwrap();
        doc.get_object(form_id)
            .unwrap()
            .as_stream()
            .unwrap()
            .content
            .clone()
    }

    #[test]
    fn attach_free_text_writes_subtype_flags_da_and_a_normal_appearance() {
        let (doc, annot_id) = attach_one(free_text("Hola", 200.0));
        let annot = doc.get_dictionary(annot_id).unwrap();

        assert_eq!(
            annot.get(b"Subtype").unwrap().as_name().unwrap(),
            b"FreeText"
        );
        assert_eq!(annot.get(b"F").unwrap().as_i64().unwrap(), 4);
        assert_eq!(
            annot.get(b"DA").unwrap().as_str().unwrap(),
            b"0 0 0 rg /Helv 12 Tf"
        );
        let ap = annot.get(b"AP").unwrap().as_dict().unwrap();
        let form_id = ap.get(b"N").unwrap().as_reference().unwrap();
        let form = doc.get_object(form_id).unwrap().as_stream().unwrap();
        assert_eq!(
            form.dict.get(b"Subtype").unwrap().as_name().unwrap(),
            b"Form"
        );
        assert!(!form.content.is_empty());
    }

    #[test]
    fn attach_free_text_writes_no_border_colour_or_interior() {
        let (doc, annot_id) = attach_one(free_text("Hola", 200.0));
        let annot = doc.get_dictionary(annot_id).unwrap();
        assert!(!annot.has(b"C"));
        assert!(!annot.has(b"IC"));
        let border: Vec<i64> = annot
            .get(b"Border")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_float().unwrap() as i64)
            .collect();
        assert_eq!(border, [0, 0, 0]);
    }

    #[test]
    fn attach_free_text_contents_is_a_pdf_text_string() {
        let (doc, annot_id) = attach_one(free_text("Canción\nsegunda", 200.0));
        let contents = doc
            .get_dictionary(annot_id)
            .unwrap()
            .get(b"Contents")
            .unwrap();
        assert_eq!(
            lopdf::decode_text_string(contents).unwrap(),
            "Canción\nsegunda"
        );
    }

    #[test]
    fn attach_free_text_appearance_is_rebuilt_from_the_final_state() {
        let mut annotation = free_text("uno dos tres cuatro cinco", 400.0);
        pdf_annotate::resize_annotation(
            &mut annotation,
            Rect {
                x: 10.0,
                y: 20.0,
                width: 60.0,
                height: 80.0,
            },
        )
        .unwrap();
        pdf_annotate::set_annotation_contents(&mut annotation, "seis siete ocho nueve").unwrap();

        let expected = pdf_annotate::build_free_text_appearance(&annotation)
            .unwrap()
            .form
            .content;
        let (doc, annot_id) = attach_one(annotation);

        assert_eq!(ap_content(&doc, annot_id), expected);
        let narrow_lines = String::from_utf8(expected).unwrap().matches(" Tj").count();
        assert!(narrow_lines > 1, "60pt must have wrapped the text");
    }

    #[test]
    fn attach_highlight_still_writes_no_appearance() {
        let (doc, annot_id) = attach_one(Annotation {
            id: AnnotationId(8),
            page: PageId(0),
            kind: AnnotationKind::Highlight {
                comment: None,
                opacity: Opacity::OPAQUE,
                rect: rect(),
                color: color(),
            },
        });
        assert!(!doc.get_dictionary(annot_id).unwrap().has(b"AP"));
    }

    fn date(day: u8) -> pdf_document::PdfDate {
        pdf_document::PdfDate {
            year: 2026,
            month: 12,
            day,
            hour: 22,
            minute: 7,
            second: 0,
            offset: pdf_document::PdfDateOffset::Plus {
                hours: 1,
                minutes: 0,
            },
        }
    }

    fn signed_meta() -> CommentMeta {
        CommentMeta {
            author: Some("Ana Núñez".to_string()),
            created: Some(date(15)),
            modified: Some(date(16)),
            name: Some("vitela-7".to_string()),
            locked: true,
        }
    }

    fn note_with(meta: CommentMeta) -> Annotation {
        let mut note = pdf_annotate::text_note(AnnotationId(1), PageId(0), rect(), "hi");
        *note.kind.comment_meta_mut().expect("a note is a comment") = meta;
        note
    }

    fn text(dict: &Dictionary, key: &[u8]) -> String {
        lopdf::decode_text_string(dict.get(key).unwrap()).unwrap()
    }

    #[test]
    fn a_signed_locked_note_writes_author_dates_name_and_both_lock_bits() {
        let (doc, annot_id) = attach_one(note_with(signed_meta()));
        let annot = doc.get_dictionary(annot_id).unwrap();

        assert_eq!(text(annot, b"T"), "Ana Núñez");
        assert_eq!(text(annot, b"CreationDate"), "D:20261215220700+01'00'");
        assert_eq!(text(annot, b"M"), "D:20261216220700+01'00'");
        assert_eq!(text(annot, b"NM"), "vitela-7");
        assert_eq!(annot.get(b"F").unwrap().as_i64().unwrap(), 128 | 512);
    }

    #[test]
    fn an_anonymous_undated_note_writes_none_of_the_metadata_keys() {
        let (doc, annot_id) = attach_one(note_with(CommentMeta::default()));
        let annot = doc.get_dictionary(annot_id).unwrap();

        for key in [&b"T"[..], b"CreationDate", b"M", b"NM", b"F", b"IRT"] {
            assert!(!annot.has(key), "{}", String::from_utf8_lossy(key));
        }
    }

    #[test]
    fn a_highlight_with_a_comment_writes_contents_metadata_and_a_popup() {
        let mut highlight = pdf_annotate::highlight(AnnotationId(1), PageId(0), rect(), color());
        if let AnnotationKind::Highlight { comment, .. } = &mut highlight.kind {
            *comment = Some(MarkupComment {
                contents: "¿Seguro?".to_string(),
                meta: CommentMeta {
                    author: Some("Ana".to_string()),
                    ..CommentMeta::default()
                },
            });
        }
        let (doc, annot_id) = attach_one(highlight);
        let annot = doc.get_dictionary(annot_id).unwrap();

        assert_eq!(text(annot, b"Contents"), "¿Seguro?");
        assert_eq!(text(annot, b"T"), "Ana");
        assert!(!annot.has(b"CreationDate"));
        let popup_id = annot.get(b"Popup").unwrap().as_reference().unwrap();
        let popup = doc.get_dictionary(popup_id).unwrap();
        assert_eq!(popup.get(b"Subtype").unwrap().as_name().unwrap(), b"Popup");
        assert_eq!(
            popup.get(b"Parent").unwrap().as_reference().unwrap(),
            annot_id
        );
    }

    #[test]
    fn a_plain_highlight_still_writes_no_contents_or_popup() {
        let (doc, annot_id) = attach_one(pdf_annotate::highlight(
            AnnotationId(1),
            PageId(0),
            rect(),
            color(),
        ));
        let annot = doc.get_dictionary(annot_id).unwrap();
        assert!(!annot.has(b"Contents"));
        assert!(!annot.has(b"Popup"));
    }

    /// Writes `set` onto a one-page document and returns it with the page's
    /// `/Annots` references, in order.
    fn attach_all(set: &AnnotationSet) -> (lopdf::Document, Vec<ObjectId>) {
        let mut doc = one_page_doc();
        let page_object_id = *doc.get_pages().get(&1).unwrap();
        let page_ids = HashMap::from([(PageId(0), page_object_id)]);
        attach_annotations(&mut doc, &page_ids, &HashMap::new(), set).expect("attach");
        let annots = doc
            .get_dictionary(page_object_id)
            .unwrap()
            .get(b"Annots")
            .and_then(Object::as_array)
            .unwrap()
            .iter()
            .map(|entry| entry.as_reference().unwrap())
            .collect();
        (doc, annots)
    }

    fn child(id: u64, kind: AnnotationKind) -> Annotation {
        Annotation {
            id: AnnotationId(id),
            page: PageId(0),
            kind,
        }
    }

    /// The parent is deliberately written *after* its children (as a
    /// re-added root would be), so `/IRT` cannot rely on write order.
    #[test]
    fn replies_and_review_states_point_irt_at_the_parents_written_object() {
        let mut set = AnnotationSet::new();
        set.insert(child(
            2,
            AnnotationKind::Reply {
                parent: AnnotationId(1),
                contents: "Agreed".to_string(),
                meta: signed_meta(),
            },
        ));
        set.insert(child(
            3,
            AnnotationKind::ReviewState {
                parent: AnnotationId(1),
                status: ReviewStatus::Completed,
                meta: CommentMeta::default(),
            },
        ));
        set.insert(note_with(CommentMeta::default()));

        let (doc, annots) = attach_all(&set);
        let [reply_id, state_id, root_id] = annots[..] else {
            panic!("three annotations, got {annots:?}");
        };
        let reply = doc.get_dictionary(reply_id).unwrap();
        let state = doc.get_dictionary(state_id).unwrap();

        for dict in [reply, state] {
            assert_eq!(dict.get(b"Subtype").unwrap().as_name().unwrap(), b"Text");
            assert_eq!(dict.get(b"IRT").unwrap().as_reference().unwrap(), root_id);
            assert!(!dict.has(b"AP"), "a hidden child has no appearance");
            assert_eq!(
                dict.get(b"Rect").unwrap().as_array().unwrap(),
                &rect_array(&rect()),
                "a child sits on its parent's anchor"
            );
        }
        assert_eq!(reply.get(b"RT").unwrap().as_name().unwrap(), b"R");
        assert_eq!(text(reply, b"Contents"), "Agreed");
        assert_eq!(text(reply, b"T"), "Ana Núñez");
        assert_eq!(
            reply.get(b"F").unwrap().as_i64().unwrap(),
            32 | 128 | 512,
            "NoView plus the lock bits"
        );
        assert_eq!(
            state.get(b"StateModel").unwrap().as_name().unwrap(),
            b"Review"
        );
        assert_eq!(
            state.get(b"State").unwrap().as_name().unwrap(),
            b"Completed"
        );
        assert_eq!(state.get(b"F").unwrap().as_i64().unwrap(), 32);
    }

    #[test]
    fn a_reply_whose_parent_is_gone_is_written_without_irt() {
        let mut set = AnnotationSet::new();
        set.insert(child(
            2,
            AnnotationKind::Reply {
                parent: AnnotationId(99),
                contents: "Orphan".to_string(),
                meta: CommentMeta::default(),
            },
        ));

        let (doc, annots) = attach_all(&set);
        let reply = doc.get_dictionary(annots[0]).unwrap();

        assert!(!reply.has(b"IRT"));
        assert_eq!(text(reply, b"Contents"), "Orphan");
        assert!(
            !reply.has(b"F"),
            "with no thread to show it in, an orphan must stay visible"
        );
    }

    #[test]
    fn attach_annotations_rejects_unknown_page() {
        let mut doc = one_page_doc();
        let page_ids: HashMap<PageId, ObjectId> = HashMap::new();

        let mut set = AnnotationSet::new();
        set.insert(Annotation {
            id: AnnotationId(4),
            page: PageId(0),
            kind: AnnotationKind::Highlight {
                comment: None,
                opacity: Opacity::OPAQUE,
                rect: rect(),
                color: color(),
            },
        });

        let result = attach_annotations(&mut doc, &page_ids, &HashMap::new(), &set);
        assert!(matches!(result, Err(SaveError::InvalidSaveRequest(_))));
    }

    #[test]
    fn attach_annotations_preserves_existing_page_entries() {
        use lopdf::dictionary;

        let mut doc = one_page_doc();
        let page_object_id = *doc.get_pages().get(&1).unwrap();
        let existing_id = doc.add_object(dictionary! {
            "Type" => "Annot",
            "Subtype" => "Text",
            "Contents" => "created elsewhere",
        });
        doc.get_dictionary_mut(page_object_id)
            .unwrap()
            .set("Annots", vec![Object::Reference(existing_id)]);

        let page_ids = HashMap::from([(PageId(0), page_object_id)]);
        let existing = HashMap::from([(PageId(0), vec![Object::Reference(existing_id)])]);
        let mut set = AnnotationSet::new();
        set.insert(Annotation {
            id: AnnotationId(5),
            page: PageId(0),
            kind: AnnotationKind::Highlight {
                comment: None,
                opacity: Opacity::OPAQUE,
                rect: rect(),
                color: color(),
            },
        });

        attach_annotations(&mut doc, &page_ids, &existing, &set).expect("attach should succeed");

        let annots = doc
            .get_dictionary(page_object_id)
            .unwrap()
            .get(b"Annots")
            .and_then(|object| object.as_array())
            .unwrap();
        assert_eq!(annots.len(), 2);
        assert_eq!(annots[0].as_reference().unwrap(), existing_id);
    }
}

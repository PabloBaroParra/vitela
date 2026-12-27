//! The flatten pass over a finished working graph: which annotations become
//! page content, the drawing itself, and what is left in `/Annots`.
//!
//! Runs inside the full-rewrite writer after annotations and form fields
//! are written, so everything the save would write is here to flatten, and
//! before unreachable objects are dropped, so an annotation taken out of
//! `/Annots` (and its popup) leaves the file with it.

use std::collections::{BTreeSet, HashMap};

use lopdf::{Dictionary, Document, Object, ObjectId};

use super::appearance;
use super::geometry::{form_matrix, num, placement, Bounds};
use super::page::{add_xobjects, wrap_contents};
use super::FlattenReport;
use crate::error::SaveError;

/// `/F` bit 2: never drawn, never printed.
const FLAG_HIDDEN: i64 = 1 << 1;
/// `/F` bit 6: not drawn on screen.
const FLAG_NO_VIEW: i64 = 1 << 5;

/// The subtypes a flatten draws into the page. Everything else — links,
/// widgets, file attachments, multimedia, redactions — stays interactive;
/// see the module header of [`super`] for why each of those is kept.
fn flattens(subtype: &[u8]) -> bool {
    matches!(
        subtype,
        b"Text"
            | b"FreeText"
            | b"Line"
            | b"Square"
            | b"Circle"
            | b"Polygon"
            | b"PolyLine"
            | b"Highlight"
            | b"Underline"
            | b"Squiggly"
            | b"StrikeOut"
            | b"Stamp"
            | b"Caret"
            | b"Ink"
            | b"Watermark"
    )
}

/// One `/Annots` entry and what the pass decided about it.
struct Entry {
    object: Object,
    id: Option<ObjectId>,
    dict: Dictionary,
    verdict: Verdict,
}

enum Verdict {
    Keep,
    /// Drawn with this Form XObject, then removed.
    Draw(ObjectId),
    /// Removed without drawing: a popup or reply of a drawn annotation.
    Drop,
    /// A popup or reply, decided once its parent is.
    Child,
}

/// The appearance generated for each annotation that had none (`None`: none
/// could be), so one that several pages list is generated once.
type Generated = HashMap<ObjectId, Option<ObjectId>>;

/// Flattens every page of `doc`. See [`super::flattened_copy`].
pub(crate) fn flatten_annotations(doc: &mut Document) -> Result<FlattenReport, SaveError> {
    let mut report = FlattenReport::default();
    let mut generated = Generated::new();
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    for page_id in pages {
        flatten_page(doc, page_id, &mut generated, &mut report)?;
    }
    Ok(report)
}

fn flatten_page(
    doc: &mut Document,
    page_id: ObjectId,
    generated: &mut Generated,
    report: &mut FlattenReport,
) -> Result<(), SaveError> {
    let mut entries = annots_of(doc, page_id)?;
    if entries.is_empty() {
        return Ok(());
    }

    for entry in &mut entries {
        entry.verdict = decide(doc, entry, generated, report);
    }

    // In `/Annots` order, which is the order viewers paint them in.
    let mut matrices = Vec::new();
    let mut xobjects = Vec::new();
    for entry in &mut entries {
        let Verdict::Draw(form_id) = entry.verdict else {
            continue;
        };
        match matrix_operands(doc, &entry.dict, form_id) {
            Some(operands) => {
                matrices.push(operands);
                xobjects.push(form_id);
                report.flattened += 1;
            }
            // A rect or box nothing can be fitted to: drawing it is not
            // possible, so it is not removed either.
            None => {
                entry.verdict = Verdict::Keep;
                report.kept_without_appearance += 1;
            }
        }
    }
    settle_children(&mut entries);

    let kept: Vec<Object> = entries
        .into_iter()
        .filter(|entry| matches!(entry.verdict, Verdict::Keep))
        .map(|entry| entry.object)
        .collect();
    if !xobjects.is_empty() {
        let names = add_xobjects(doc, page_id, &xobjects)?;
        let drawing = matrices
            .iter()
            .zip(&names)
            .map(|(operands, name)| format!("q {operands} cm /{name} Do Q\n"))
            .collect();
        wrap_contents(doc, page_id, drawing)?;
    }

    let page = doc.get_dictionary_mut(page_id)?;
    if kept.is_empty() {
        page.remove(b"Annots");
    } else {
        page.set("Annots", Object::Array(kept));
    }
    Ok(())
}

/// The page's annotations. One listed again is the same annotation: it is one
/// entry, so it is drawn and counted once.
fn annots_of(doc: &Document, page_id: ObjectId) -> Result<Vec<Entry>, SaveError> {
    let page = doc.get_dictionary(page_id)?;
    let Ok(annots) = page.get(b"Annots") else {
        return Ok(Vec::new());
    };
    let annots = match doc.dereference(annots)?.1 {
        Object::Array(items) => items.clone(),
        _ => return Ok(Vec::new()),
    };
    let mut seen = BTreeSet::new();
    Ok(annots
        .into_iter()
        .filter_map(|object| {
            let (id, resolved) = doc.dereference(&object).ok()?;
            if id.is_some_and(|id| !seen.insert(id)) {
                return None;
            }
            let dict = resolved.as_dict().ok()?.clone();
            Some(Entry {
                object,
                id,
                dict,
                verdict: Verdict::Keep,
            })
        })
        .collect())
}

fn decide(
    doc: &mut Document,
    entry: &Entry,
    generated: &mut Generated,
    report: &mut FlattenReport,
) -> Verdict {
    let dict = &entry.dict;
    let subtype = dict
        .get(b"Subtype")
        .and_then(Object::as_name)
        .unwrap_or_default()
        .to_vec();
    if subtype == b"Popup" || dict.has(b"IRT") {
        return Verdict::Child;
    }
    if !flattens(&subtype) {
        return Verdict::Keep;
    }
    let flags = dict.get(b"F").and_then(Object::as_i64).unwrap_or(0);
    if flags & (FLAG_HIDDEN | FLAG_NO_VIEW) != 0 {
        report.kept_hidden += 1;
        return Verdict::Keep;
    }
    if let Some(form_id) = normal_appearance(doc, dict) {
        return Verdict::Draw(form_id);
    }
    let form = match entry.id.and_then(|id| generated.get(&id)) {
        Some(known) => *known,
        None => {
            let form = dict
                .get(b"Rect")
                .ok()
                .and_then(Bounds::from_object)
                .filter(|_| appearance::generates(&subtype))
                .and_then(|rect| appearance::generate(&subtype, dict, rect))
                .map(|stream| doc.add_object(Object::Stream(stream)));
            if let Some(id) = entry.id {
                generated.insert(id, form);
            }
            form
        }
    };
    match form {
        Some(form_id) => {
            report.generated += 1;
            Verdict::Draw(form_id)
        }
        None => {
            report.kept_without_appearance += 1;
            Verdict::Keep
        }
    }
}

/// The stream `/AP /N` names, through `/AS` when `/N` is a dictionary of
/// states. Marks it as a Form XObject when the writer that made it left
/// `/Type`/`/Subtype` out, which `Do` needs and annotation readers forgive.
fn normal_appearance(doc: &mut Document, dict: &Dictionary) -> Option<ObjectId> {
    let ap = doc
        .dereference(dict.get(b"AP").ok()?)
        .ok()?
        .1
        .as_dict()
        .ok()?;
    let normal = ap.get(b"N").ok()?;
    let form_id = match doc.dereference(normal).ok()? {
        (Some(id), Object::Stream(_)) => id,
        (_, Object::Dictionary(states)) => {
            let state = dict.get(b"AS").ok()?.as_name().ok()?;
            match doc.dereference(states.get(state).ok()?).ok()? {
                (Some(id), Object::Stream(_)) => id,
                _ => return None,
            }
        }
        _ => return None,
    };
    let Ok(Object::Stream(stream)) = doc.get_object_mut(form_id) else {
        return None;
    };
    if !stream.dict.has(b"BBox") {
        return None;
    }
    stream.dict.set("Type", "XObject");
    stream.dict.set("Subtype", "Form");
    Some(form_id)
}

/// A popup goes with the annotation it belongs to (`/Parent`), a reply or
/// review state with the one it answers (`/IRT`) — through any depth of
/// replies to replies. A child of a kept annotation is kept.
fn settle_children(entries: &mut [Entry]) {
    let mut drawn: BTreeSet<ObjectId> = entries
        .iter()
        .filter(|entry| matches!(entry.verdict, Verdict::Draw(_)))
        .filter_map(|entry| entry.id)
        .collect();
    loop {
        let mut changed = false;
        for entry in entries.iter_mut() {
            if !matches!(entry.verdict, Verdict::Child) {
                continue;
            }
            let parent = [b"Parent".as_slice(), b"IRT"]
                .iter()
                .find_map(|key| entry.dict.get(key).ok()?.as_reference().ok());
            if parent.is_some_and(|parent| drawn.contains(&parent)) {
                entry.verdict = Verdict::Drop;
                drawn.extend(entry.id);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for entry in entries {
        if matches!(entry.verdict, Verdict::Child) {
            entry.verdict = Verdict::Keep;
        }
    }
}

/// The operands of the `cm` that places one drawn annotation's form, `None`
/// when its rect or its form's box is unusable.
fn matrix_operands(doc: &Document, dict: &Dictionary, form_id: ObjectId) -> Option<String> {
    let rect = Bounds::from_object(dict.get(b"Rect").ok()?)?;
    let form = doc.get_object(form_id).ok()?.as_stream().ok()?;
    let bbox = Bounds::from_object(form.dict.get(b"BBox").ok()?)?;
    let matrix = placement(bbox, form_matrix(form.dict.get(b"Matrix").ok()), rect)?;
    let operands: Vec<String> = matrix.iter().map(|value| num(*value)).collect();
    Some(operands.join(" "))
}

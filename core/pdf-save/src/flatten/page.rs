//! Writing a flatten's drawing into its page: the page's own resources
//! and the content array the drawing joins.

use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

use crate::error::SaveError;

/// Registers each form under a fresh name in the page's own `/XObject`
/// resources and returns the names. The page gets a direct copy of its
/// resources — inherited or shared ones included — so nothing another page
/// reads is changed.
pub(super) fn add_xobjects(
    doc: &mut Document,
    page_id: ObjectId,
    forms: &[ObjectId],
) -> Result<Vec<String>, SaveError> {
    let mut resources = page_resources(doc, page_id);
    let mut xobjects = match resources.get(b"XObject") {
        Ok(object) => doc
            .dereference(object)
            .ok()
            .and_then(|(_, object)| object.as_dict().ok().cloned())
            .unwrap_or_default(),
        Err(_) => Dictionary::new(),
    };
    let mut names = Vec::with_capacity(forms.len());
    let mut next = 0usize;
    for form_id in forms {
        let name = loop {
            let candidate = format!("VtFlat{next}");
            next += 1;
            if !xobjects.has(candidate.as_bytes()) {
                break candidate;
            }
        };
        xobjects.set(name.clone(), Object::Reference(*form_id));
        names.push(name);
    }
    resources.set("XObject", xobjects);
    doc.get_dictionary_mut(page_id)?.set("Resources", resources);
    Ok(names)
}

/// The resources the page draws with: its own, or the nearest ancestor's.
fn page_resources(doc: &Document, page_id: ObjectId) -> Dictionary {
    let mut node = Some(page_id);
    // Bounded: a malformed tree with a `/Parent` cycle must still end.
    for _ in 0..64 {
        let Some(id) = node else { break };
        let Ok(dict) = doc.get_dictionary(id) else {
            break;
        };
        if let Ok(resources) = dict.get(b"Resources") {
            return doc
                .dereference(resources)
                .ok()
                .and_then(|(_, object)| object.as_dict().ok().cloned())
                .unwrap_or_default();
        }
        node = dict.get(b"Parent").and_then(Object::as_reference).ok();
    }
    Dictionary::new()
}

/// `[q, <existing contents>…, Q <drawing>]`: the page's own content runs in
/// a saved graphics state, so whatever it leaves set — a clip, a matrix, a
/// colour — cannot move or tint what is drawn after it.
pub(super) fn wrap_contents(
    doc: &mut Document,
    page_id: ObjectId,
    drawing: String,
) -> Result<(), SaveError> {
    let existing: Vec<Object> = match doc.get_dictionary(page_id)?.get(b"Contents") {
        Ok(Object::Reference(id)) => match doc.get_object(*id)? {
            Object::Array(items) => items.clone(),
            _ => vec![Object::Reference(*id)],
        },
        Ok(Object::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    let mut contents = Vec::with_capacity(existing.len() + 2);
    if !existing.is_empty() {
        let open = doc.add_object(Stream::new(Dictionary::new(), b"q\n".to_vec()));
        contents.push(Object::Reference(open));
        contents.extend(existing);
    }
    let prefix = if contents.is_empty() { "" } else { "Q\n" };
    let draw = doc.add_object(Stream::new(
        Dictionary::new(),
        format!("{prefix}{drawing}").into_bytes(),
    ));
    contents.push(Object::Reference(draw));
    doc.get_dictionary_mut(page_id)?
        .set("Contents", Object::Array(contents));
    Ok(())
}

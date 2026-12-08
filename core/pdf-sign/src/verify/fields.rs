//! Finding the signature fields of a PDF: every AcroForm field (walking
//! `/Kids`) whose `/FT`, own or inherited, is `/Sig` and whose `/V` is a
//! signature dictionary.

use std::collections::{HashMap, HashSet};

use lopdf::{Dictionary, Document, Object, ObjectId};

use super::VerifyError;

/// Deeper field trees than this are treated as malformed and not followed.
const MAX_FIELD_DEPTH: usize = 32;

/// A signature field and the entries of its signature dictionary.
#[derive(Debug)]
pub(super) struct SignatureField {
    pub name: String,
    pub page_index: Option<u32>,
    pub value: SignatureValue,
}

/// The entries of a `/Type /Sig` dictionary this reader uses.
#[derive(Debug, Default)]
pub(super) struct SignatureValue {
    pub sub_filter: Option<String>,
    pub byte_range: Option<[i64; 4]>,
    pub contents: Option<Vec<u8>>,
    pub name: Option<String>,
    pub reason: Option<String>,
    pub location: Option<String>,
    pub pdf_signing_time: Option<String>,
}

pub(super) fn signature_fields(bytes: &[u8]) -> Result<Vec<SignatureField>, VerifyError> {
    let document = Document::load_mem(bytes).map_err(|error| VerifyError::Unreadable {
        message: error.to_string(),
    })?;
    let walker = Walker::new(&document);
    let mut found = Vec::new();
    let Some(fields) = walker.acroform_fields() else {
        return Ok(found);
    };
    let mut visited = HashSet::new();
    for field in fields {
        walker.walk(field, None, None, 0, &mut visited, &mut found);
    }
    Ok(found)
}

struct Walker<'a> {
    document: &'a Document,
    /// Page object id → zero-based page index.
    pages: HashMap<ObjectId, u32>,
    /// Annotation object id → zero-based index of the page whose `/Annots`
    /// lists it, for widgets with no `/P`.
    annotations: HashMap<ObjectId, u32>,
}

impl<'a> Walker<'a> {
    fn new(document: &'a Document) -> Self {
        let mut pages = HashMap::new();
        let mut annotations = HashMap::new();
        for (number, page_id) in document.get_pages() {
            let index = number.saturating_sub(1);
            pages.insert(page_id, index);
            let annots = document
                .get_dictionary(page_id)
                .ok()
                .and_then(|page| page.get(b"Annots").ok())
                .and_then(|annots| self_resolve(document, annots).as_array().ok().cloned());
            for annotation in annots.unwrap_or_default() {
                if let Object::Reference(id) = annotation {
                    annotations.entry(id).or_insert(index);
                }
            }
        }
        Walker {
            document,
            pages,
            annotations,
        }
    }

    fn resolve<'o>(&'o self, object: &'o Object) -> &'o Object {
        self_resolve(self.document, object)
    }

    fn acroform_fields(&self) -> Option<Vec<Object>> {
        let catalog = self.document.catalog().ok()?;
        let acroform = self
            .resolve(catalog.get(b"AcroForm").ok()?)
            .as_dict()
            .ok()?;
        let fields = self
            .resolve(acroform.get(b"Fields").ok()?)
            .as_array()
            .ok()?;
        Some(fields.clone())
    }

    fn walk(
        &self,
        node: Object,
        parent_name: Option<&str>,
        inherited_type: Option<&[u8]>,
        depth: usize,
        visited: &mut HashSet<ObjectId>,
        found: &mut Vec<SignatureField>,
    ) {
        if depth > MAX_FIELD_DEPTH {
            return;
        }
        let id = match node {
            Object::Reference(id) => {
                if !visited.insert(id) {
                    return;
                }
                Some(id)
            }
            _ => None,
        };
        let Ok(dictionary) = self.resolve(&node).as_dict() else {
            return;
        };
        let own_name = dictionary
            .get(b"T")
            .ok()
            .and_then(|name| text(self.resolve(name)));
        let name = match (parent_name, own_name) {
            (Some(parent), Some(own)) => Some(format!("{parent}.{own}")),
            (Some(parent), None) => Some(parent.to_owned()),
            (None, own) => own,
        };
        let field_type = dictionary
            .get(b"FT")
            .ok()
            .and_then(|kind| self.resolve(kind).as_name().ok())
            .or(inherited_type);

        if field_type == Some(b"Sig".as_slice()) {
            if let Some(value) = dictionary
                .get(b"V")
                .ok()
                .and_then(|value| self.resolve(value).as_dict().ok())
            {
                found.push(SignatureField {
                    name: name.unwrap_or_default(),
                    page_index: self.page_of_field(id, dictionary),
                    value: self.signature_value(value),
                });
                return;
            }
        }
        let kids = dictionary
            .get(b"Kids")
            .ok()
            .and_then(|kids| self.resolve(kids).as_array().ok())
            .cloned()
            .unwrap_or_default();
        for kid in kids {
            self.walk(kid, name.as_deref(), field_type, depth + 1, visited, found);
        }
    }

    /// The page of the field's widget: the field itself when it is a merged
    /// field/widget, else its first widget kid.
    fn page_of_field(&self, id: Option<ObjectId>, field: &Dictionary) -> Option<u32> {
        if is_widget(field) {
            return self.page_of_widget(id, field);
        }
        let kids = field
            .get(b"Kids")
            .ok()
            .and_then(|kids| self.resolve(kids).as_array().ok())?;
        kids.iter().find_map(|kid| {
            let kid_id = kid.as_reference().ok();
            let widget = self.resolve(kid).as_dict().ok()?;
            is_widget(widget)
                .then(|| self.page_of_widget(kid_id, widget))
                .flatten()
        })
    }

    fn page_of_widget(&self, id: Option<ObjectId>, widget: &Dictionary) -> Option<u32> {
        widget
            .get(b"P")
            .ok()
            .and_then(|page| page.as_reference().ok())
            .and_then(|page| self.pages.get(&page).copied())
            .or_else(|| id.and_then(|id| self.annotations.get(&id).copied()))
    }

    fn signature_value(&self, dictionary: &Dictionary) -> SignatureValue {
        let entry = |key: &[u8]| dictionary.get(key).ok().map(|value| self.resolve(value));
        SignatureValue {
            sub_filter: entry(b"SubFilter")
                .and_then(|name| name.as_name().ok())
                .map(|name| String::from_utf8_lossy(name).into_owned()),
            byte_range: entry(b"ByteRange")
                .and_then(|range| range.as_array().ok())
                .and_then(|values| {
                    let values = values
                        .iter()
                        .map(|value| self.resolve(value).as_i64().ok())
                        .collect::<Option<Vec<_>>>()?;
                    <[i64; 4]>::try_from(values).ok()
                }),
            contents: entry(b"Contents").and_then(|contents| match contents {
                Object::String(bytes, _) => Some(bytes.clone()),
                _ => None,
            }),
            name: entry(b"Name").and_then(text),
            reason: entry(b"Reason").and_then(text),
            location: entry(b"Location").and_then(text),
            pdf_signing_time: entry(b"M").and_then(text),
        }
    }
}

fn self_resolve<'o>(document: &'o Document, object: &'o Object) -> &'o Object {
    let mut current = object;
    // A reference chain longer than a few hops is malformed; stop there.
    for _ in 0..8 {
        match current {
            Object::Reference(id) => match document.get_object(*id) {
                Ok(next) => current = next,
                Err(_) => return current,
            },
            _ => return current,
        }
    }
    current
}

fn is_widget(dictionary: &Dictionary) -> bool {
    matches!(dictionary.get(b"Subtype"), Ok(Object::Name(name)) if name == b"Widget")
}

fn text(object: &Object) -> Option<String> {
    match object {
        Object::String(..) => lopdf::decode_text_string(object).ok(),
        Object::Name(name) => Some(String::from_utf8_lossy(name).into_owned()),
        _ => None,
    }
}

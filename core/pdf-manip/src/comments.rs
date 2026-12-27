//! Read-only comment snapshots. Existing annotations stay in the PDF object
//! graph: adding them to the pending annotation set would write them twice.
//!
//! Besides the comments themselves this reads what threads them (comments
//! panel spec §4): `/IRT` children — replies, and review-state changes that
//! may carry no text at all — with their `/NM`, dates and lock flags. Putting
//! the entries together into threads is `pdf_save::comment_threads`' job.

use lopdf::{Dictionary, Object, ObjectId};
use pdf_document::{Color, Rect};

use crate::LopdfDocument;

/// A comment anchored in unrotated PDF page coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct PdfComment {
    /// `/Subtype`, e.g. `Highlight`.
    pub subtype: String,
    pub rect: Rect,
    pub contents: String,
    pub author: Option<String>,
    /// Original PDF date string, without guessing a timezone or precision.
    /// `/M`, or `/CreationDate` when there is no `/M`.
    pub date: Option<String>,
    /// The annotation's own object, when `/Annots` references it — what a
    /// child's `/IRT` names. `None` for a dictionary written inline.
    pub object: Option<ObjectId>,
    /// `/Popup`: the pop-up window showing the comment, when it names one.
    pub popup: Option<ObjectId>,
    /// `/IRT`: the annotation this one replies to or sets the state of.
    pub in_reply_to: Option<ObjectId>,
    /// `/RT /Group`: grouped with its `/IRT` target rather than a reply.
    pub grouped: bool,
    /// `/NM`.
    pub name: Option<String>,
    /// `/CreationDate`, unparsed.
    pub created: Option<String>,
    /// `/M`, unparsed.
    pub modified: Option<String>,
    /// `/StateModel`, e.g. `Review`.
    pub state_model: Option<String>,
    /// `/State`, e.g. `Completed`.
    pub state: Option<String>,
    /// `/F` bit 8 (`Locked`) or bit 10 (`LockedContents`): either one
    /// protects the comment.
    pub locked: bool,
    /// `/C`: the annotation's colour, as RGB. A gray or CMYK `/C` is turned
    /// into RGB; an empty one (transparent) or a malformed one is `None`.
    pub color: Option<Color>,
}

/// `/F` bits 8 (`Locked`) and 10 (`LockedContents`).
const FLAGS_LOCKED: i64 = (1 << 7) | (1 << 9);

impl LopdfDocument {
    /// Reads all pages in one page-tree traversal for a document-wide panel.
    pub fn comments(&self) -> Vec<Vec<PdfComment>> {
        self.0
            .get_pages()
            .into_values()
            .map(|id| self.comments_on_page(id))
            .collect()
    }

    fn comments_on_page(&self, page_id: lopdf::ObjectId) -> Vec<PdfComment> {
        let doc = &self.0;
        let Some(annots) = doc
            .get_dictionary(page_id)
            .ok()
            .and_then(|page| page.get(b"Annots").ok())
            .and_then(|value| resolve(doc, value))
            .and_then(|value| value.as_array().ok())
        else {
            return Vec::new();
        };
        annots
            .iter()
            .filter_map(|value| {
                let object = value.as_reference().ok();
                let dict = resolve(doc, value)?.as_dict().ok()?;
                let subtype = resolve(doc, dict.get(b"Subtype").ok()?)?.as_name().ok()?;
                if !matches!(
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
                        | b"FileAttachment"
                        | b"Sound"
                        | b"Redact"
                ) {
                    return None;
                }
                // A child is read even without text: a review state has
                // none, and is still part of its thread.
                let in_reply_to = dict
                    .get(b"IRT")
                    .ok()
                    .and_then(|irt| irt.as_reference().ok());
                let contents = text(doc, dict, b"Contents").unwrap_or_default();
                if contents.trim().is_empty() && in_reply_to.is_none() {
                    return None;
                }
                let coords = resolve(doc, dict.get(b"Rect").ok()?)?.as_array().ok()?;
                if coords.len() != 4 {
                    return None;
                }
                let mut numbers = [0.0; 4];
                for (number, value) in numbers.iter_mut().zip(coords) {
                    *number = match resolve(doc, value)? {
                        Object::Integer(n) => *n as f64,
                        Object::Real(n) => f64::from(*n),
                        _ => return None,
                    };
                    if !number.is_finite() {
                        return None;
                    }
                }
                let [x0, y0, x1, y1] = numbers;
                Some(PdfComment {
                    subtype: String::from_utf8_lossy(subtype).into_owned(),
                    popup: dict
                        .get(b"Popup")
                        .ok()
                        .and_then(|popup| popup.as_reference().ok()),
                    rect: Rect {
                        x: x0.min(x1),
                        y: y0.min(y1),
                        width: (x1 - x0).abs(),
                        height: (y1 - y0).abs(),
                    },
                    contents,
                    author: text(doc, dict, b"T"),
                    date: token(doc, dict, b"M").or_else(|| token(doc, dict, b"CreationDate")),
                    object,
                    in_reply_to,
                    grouped: name(doc, dict, b"RT").as_deref() == Some("Group"),
                    name: token(doc, dict, b"NM"),
                    created: token(doc, dict, b"CreationDate"),
                    modified: token(doc, dict, b"M"),
                    state_model: name(doc, dict, b"StateModel"),
                    state: name(doc, dict, b"State"),
                    locked: dict
                        .get(b"F")
                        .ok()
                        .and_then(|flags| resolve(doc, flags)?.as_i64().ok())
                        .is_some_and(|flags| flags & FLAGS_LOCKED != 0),
                    color: color(doc, dict),
                })
            })
            .collect()
    }
}

fn resolve<'a>(doc: &'a lopdf::Document, mut value: &'a Object) -> Option<&'a Object> {
    for _ in 0..64 {
        match value {
            Object::Reference(id) => value = doc.objects.get(id)?,
            _ => return Some(value),
        }
    }
    None
}

/// `/C` as RGB (PDF 32000-1 §12.5.2): one number is gray, three are RGB,
/// four are CMYK, each from 0 to 1. Anything else — none, an empty array
/// (transparent), another length or a value that is not a number — is no
/// colour.
fn color(doc: &lopdf::Document, dict: &Dictionary) -> Option<Color> {
    let values = resolve(doc, dict.get(b"C").ok()?)?.as_array().ok()?;
    let mut numbers = Vec::with_capacity(values.len());
    for value in values {
        let number = match resolve(doc, value)? {
            Object::Integer(n) => *n as f64,
            Object::Real(n) => f64::from(*n),
            _ => return None,
        };
        if !number.is_finite() {
            return None;
        }
        numbers.push(number.clamp(0.0, 1.0));
    }
    let byte = |unit: f64| (unit * 255.0).round() as u8;
    let (r, g, b) = match numbers[..] {
        [gray] => (gray, gray, gray),
        [r, g, b] => (r, g, b),
        [c, m, y, k] => (
            (1.0 - c) * (1.0 - k),
            (1.0 - m) * (1.0 - k),
            (1.0 - y) * (1.0 - k),
        ),
        _ => return None,
    };
    Some(Color {
        r: byte(r),
        g: byte(g),
        b: byte(b),
    })
}

fn name(doc: &lopdf::Document, dict: &Dictionary, key: &[u8]) -> Option<String> {
    let value = resolve(doc, dict.get(key).ok()?)?;
    String::from_utf8(value.as_name().ok()?.to_vec()).ok()
}

fn text(doc: &lopdf::Document, dict: &Dictionary, key: &[u8]) -> Option<String> {
    crate::decode_pdf_text(resolve(doc, dict.get(key).ok()?)?)
}

/// A date or an identifier: a tab or line break there is noise, and would
/// make a date unreadable (`pdf_document::PdfDate::parse` is strict).
fn token(doc: &lopdf::Document, dict: &Dictionary, key: &[u8]) -> Option<String> {
    Some(text(doc, dict, key)?.replace(['\t', '\n', '\r'], ""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;
    use pdf_document::{Orientation, PageSize};

    /// One blank page carrying `annots`, in that order, each as its own
    /// object; returns the document and the annotations' object ids.
    fn page_with(annots: Vec<Dictionary>) -> (LopdfDocument, Vec<lopdf::ObjectId>) {
        let blank = crate::create_blank_document(PageSize::A4, Orientation::Portrait);
        let mut base = crate::insert_blank_page(&blank, 0, PageSize::A4, Orientation::Portrait)
            .expect("one blank page");
        let doc = base.as_lopdf_mut();
        let ids: Vec<_> = annots
            .into_iter()
            .map(|annot| doc.add_object(Object::Dictionary(annot)))
            .collect();
        let page = doc.get_pages().into_values().next().expect("one page");
        doc.get_dictionary_mut(page).expect("page").set(
            "Annots",
            ids.iter()
                .copied()
                .map(Object::Reference)
                .collect::<Vec<_>>(),
        );
        (base, ids)
    }

    fn rect() -> Object {
        vec![10.into(), 20.into(), 30.into(), 40.into()].into()
    }

    #[test]
    fn a_comment_reads_its_name_both_dates_and_lock() {
        let (doc, ids) = page_with(vec![dictionary! {
            "Subtype" => "Highlight",
            "Rect" => rect(),
            "Contents" => Object::string_literal("Why?"),
            "T" => Object::string_literal("Ana"),
            "NM" => Object::string_literal("a-1"),
            "CreationDate" => Object::string_literal("D:20261215"),
            "M" => Object::string_literal("D:20261216"),
            "F" => 4 | 512,
        }]);

        let comment = &doc.comments()[0][0];

        assert_eq!(comment.object, Some(ids[0]));
        assert_eq!(comment.name.as_deref(), Some("a-1"));
        assert_eq!(comment.created.as_deref(), Some("D:20261215"));
        assert_eq!(comment.modified.as_deref(), Some("D:20261216"));
        assert_eq!(
            comment.date.as_deref(),
            Some("D:20261216"),
            "/M first, as before"
        );
        assert!(comment.locked, "LockedContents alone protects the text");
        assert_eq!(comment.in_reply_to, None);
    }

    #[test]
    fn a_comment_keeps_the_line_breaks_and_tabs_of_pdf_doc_encoding() {
        let (doc, _) = page_with(vec![dictionary! {
            "Subtype" => "Text",
            "Rect" => rect(),
            // 0x80 is a bullet and 0xA0 the euro sign in PDFDocEncoding.
            "Contents" => Object::string_literal(b"a\nb\rc\r\nd\te\x80\xA0".to_vec()),
            "T" => Object::string_literal("Ana\tReviewer"),
            "NM" => Object::string_literal("a-1\n"),
            "M" => Object::string_literal("D:20261216\r\n"),
        }]);

        let comment = &doc.comments()[0][0];

        assert_eq!(comment.contents, "a\nb\rc\r\nd\te\u{2022}\u{20AC}");
        assert_eq!(comment.author.as_deref(), Some("Ana\tReviewer"));
        assert_eq!(comment.name.as_deref(), Some("a-1"), "no line break");
        assert_eq!(comment.date.as_deref(), Some("D:20261216"), "still a date");
    }

    #[test]
    fn replies_and_review_states_read_their_parent_and_state() {
        let (doc, ids) = page_with(vec![dictionary! {
            "Subtype" => "Text",
            "Rect" => rect(),
            "Contents" => Object::string_literal("Root"),
        }]);
        let root = ids[0];
        let (doc, ids) = {
            let mut doc = doc;
            let raw = doc.as_lopdf_mut();
            let reply = raw.add_object(dictionary! {
                "Subtype" => "Text",
                "Rect" => rect(),
                "Contents" => Object::string_literal("Reply"),
                "IRT" => root,
                "RT" => "R",
            });
            let state = raw.add_object(dictionary! {
                "Subtype" => "Text",
                "Rect" => rect(),
                "IRT" => root,
                "StateModel" => "Review",
                "State" => "Completed",
            });
            let grouped = raw.add_object(dictionary! {
                "Subtype" => "Square",
                "Rect" => rect(),
                "Contents" => Object::string_literal("Grouped"),
                "IRT" => root,
                "RT" => "Group",
            });
            let page = raw.get_pages().into_values().next().unwrap();
            raw.get_dictionary_mut(page).unwrap().set(
                "Annots",
                vec![root, reply, state, grouped]
                    .into_iter()
                    .map(Object::Reference)
                    .collect::<Vec<_>>(),
            );
            (doc, vec![root, reply, state, grouped])
        };

        let page = &doc.comments()[0];

        assert_eq!(page.len(), 4, "an empty-text state is read, for its thread");
        assert_eq!(page[1].in_reply_to, Some(ids[0]));
        assert!(!page[1].grouped);
        assert_eq!(page[2].contents, "");
        assert_eq!(page[2].state_model.as_deref(), Some("Review"));
        assert_eq!(page[2].state.as_deref(), Some("Completed"));
        assert!(page[3].grouped);
    }

    #[test]
    fn a_comment_reads_its_subtype_and_its_popup() {
        let (mut doc, ids) = page_with(vec![dictionary! {
            "Subtype" => "Square",
            "Rect" => rect(),
            "Contents" => Object::string_literal("Boxed"),
        }]);
        let popup = doc.as_lopdf_mut().add_object(dictionary! {
            "Subtype" => "Popup",
            "Rect" => rect(),
            "Parent" => ids[0],
        });
        doc.as_lopdf_mut()
            .get_dictionary_mut(ids[0])
            .unwrap()
            .set("Popup", popup);

        let comment = &doc.comments()[0][0];

        assert_eq!(comment.subtype, "Square");
        assert_eq!(comment.popup, Some(popup));
    }

    #[test]
    fn an_annotation_without_text_or_parent_is_still_not_a_comment() {
        let (doc, _) = page_with(vec![dictionary! {
            "Subtype" => "Highlight",
            "Rect" => rect(),
        }]);
        assert!(doc.comments()[0].is_empty());
    }

    #[test]
    fn a_comment_reads_its_colour_as_rgb() {
        let with = |c: Object| {
            dictionary! {
                "Subtype" => "Highlight",
                "Rect" => rect(),
                "Contents" => Object::string_literal("x"),
                "C" => c,
            }
        };
        let (doc, _) = page_with(vec![
            with(vec![1.into(), Object::Real(0.8), 0.into()].into()),
            with(vec![Object::Real(0.5)].into()),
            with(vec![0.into(), 0.into(), 1.into(), 0.into()].into()),
            with(Vec::<Object>::new().into()),
            with(vec![1.into(), 0.into()].into()),
            with(vec![Object::string_literal("red"), 0.into(), 0.into()].into()),
            dictionary! {
                "Subtype" => "Text",
                "Rect" => rect(),
                "Contents" => Object::string_literal("no /C"),
            },
        ]);

        let colours: Vec<_> = doc.comments()[0].iter().map(|c| c.color).collect();

        let rgb = |r, g, b| Some(Color { r, g, b });
        assert_eq!(
            colours,
            vec![
                rgb(255, 204, 0),
                rgb(128, 128, 128),
                rgb(255, 255, 0),
                None,
                None,
                None,
                None,
            ],
            "RGB, gray and CMYK turn into RGB; transparent, malformed and missing are none"
        );
    }
}

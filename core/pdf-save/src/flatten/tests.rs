//! The flatten pass, read back from the object graph it writes.

use lopdf::{dictionary, Dictionary, Object, ObjectId, Stream};
use pdf_document::{
    Annotation, AnnotationId, AnnotationKind, Color, Command, Credential, Document,
    EncryptionCredentials, PageId, Permissions, Rect, SecurityContext, SecurityHandler,
};
use pdf_manip::LopdfDocument;

use super::*;
use crate::bridge::{document_from_lopdf, ImportedSources};

mod gates;
mod generated;

struct Fixture {
    document: Document,
    base: LopdfDocument,
}

impl Fixture {
    /// One Letter page drawing a black square, carrying `annots` (each an
    /// annotation dictionary, added as its own object in this order) and
    /// with `/F` and `/Popup`/`/IRT` links filled in by the caller.
    fn with(annots: impl FnOnce(&mut lopdf::Document) -> Vec<ObjectId>) -> Self {
        let mut doc = lopdf::Document::with_version("1.7");
        let content = doc.add_object(Stream::new(
            Dictionary::new(),
            b"0 0 0 rg 10 10 20 20 re f".to_vec(),
        ));
        let annots = annots(&mut doc)
            .into_iter()
            .map(Object::Reference)
            .collect::<Vec<_>>();
        let pages_id = doc.new_object_id();
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Contents" => content,
            "Annots" => annots,
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![Object::Reference(page_id)],
                "Count" => 1,
                "Resources" => dictionary! {},
            }),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);
        let base = LopdfDocument::from_lopdf(doc);
        let document = document_from_lopdf(&base, None).unwrap();
        Fixture { document, base }
    }

    fn source(&self) -> SaveSource<'_> {
        SaveSource {
            document: &self.document,
            base: &self.base,
            original_bytes: None,
            imported_sources: ImportedSources::none(),
        }
    }

    fn flatten(&self) -> (lopdf::Document, FlattenReport) {
        let copy = flattened_copy(self.source()).expect("flatten");
        let reloaded = lopdf::Document::load_mem(&copy.bytes).expect("the copy reloads");
        (reloaded, copy.report)
    }
}

fn annot(subtype: &str, extra: Dictionary) -> Dictionary {
    let mut dict = dictionary! {
        "Type" => "Annot",
        "Subtype" => subtype,
        "Rect" => vec![100.into(), 100.into(), 200.into(), 150.into()],
    };
    dict.extend(&extra);
    dict
}

/// A Form XObject the size of the annotation rect, drawing a red box.
fn red_box(doc: &mut lopdf::Document) -> ObjectId {
    doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), 100.into(), 50.into()],
        },
        b"1 0 0 rg 0 0 100 50 re f".to_vec(),
    ))
}

fn page(doc: &lopdf::Document) -> &Dictionary {
    let id = *doc.get_pages().get(&1).unwrap();
    doc.get_dictionary(id).unwrap()
}

fn annot_subtypes(doc: &lopdf::Document) -> Vec<String> {
    let Ok(annots) = page(doc).get(b"Annots") else {
        return Vec::new();
    };
    annots
        .as_array()
        .unwrap()
        .iter()
        .map(|object| {
            let dict = doc.dereference(object).unwrap().1.as_dict().unwrap();
            String::from_utf8_lossy(dict.get(b"Subtype").unwrap().as_name().unwrap()).into_owned()
        })
        .collect()
}

/// Every content stream of the page, concatenated, and the page's
/// `/XObject` resources.
fn content_and_xobjects(doc: &lopdf::Document) -> (String, Dictionary) {
    let page = page(doc);
    let contents = page.get(b"Contents").unwrap().as_array().unwrap();
    let text: String = contents
        .iter()
        .map(|object| {
            let stream = doc.dereference(object).unwrap().1.as_stream().unwrap();
            String::from_utf8_lossy(
                &stream
                    .decompressed_content()
                    .unwrap_or(stream.content.clone()),
            )
            .into_owned()
        })
        .collect::<Vec<_>>()
        .join("\n");
    let resources = doc.dereference(page.get(b"Resources").unwrap()).unwrap().1;
    let xobjects = resources.as_dict().unwrap().get(b"XObject").unwrap();
    let xobjects = doc
        .dereference(xobjects)
        .unwrap()
        .1
        .as_dict()
        .unwrap()
        .clone();
    (text, xobjects)
}

fn form_content(doc: &lopdf::Document, xobjects: &Dictionary, name: &[u8]) -> String {
    let stream = doc
        .dereference(xobjects.get(name).unwrap())
        .unwrap()
        .1
        .as_stream()
        .unwrap();
    String::from_utf8_lossy(
        &stream
            .decompressed_content()
            .unwrap_or(stream.content.clone()),
    )
    .into_owned()
}

#[test]
fn an_annotation_with_an_appearance_is_drawn_into_the_page_and_removed() {
    let fixture = Fixture::with(|doc| {
        let form = red_box(doc);
        vec![doc.add_object(annot(
            "Square",
            dictionary! { "AP" => dictionary! { "N" => form } },
        ))]
    });

    let (copy, report) = fixture.flatten();

    assert_eq!(
        annot_subtypes(&copy),
        Vec::<String>::new(),
        "no annotation is left"
    );
    assert_eq!(report.flattened, 1);
    assert_eq!(report.generated, 0);
    let (content, xobjects) = content_and_xobjects(&copy);
    assert!(
        content.contains("1 0 0 1 100 100 cm /VtFlat0 Do"),
        "{content}"
    );
    assert!(
        content.starts_with("q\n"),
        "the page's own content runs saved: {content}"
    );
    assert!(
        content.contains("10 10 20 20 re f"),
        "the page keeps its own content"
    );
    assert_eq!(
        form_content(&copy, &xobjects, b"VtFlat0"),
        "1 0 0 rg 0 0 100 50 re f"
    );
}

#[test]
fn the_state_named_by_as_is_the_one_drawn() {
    let fixture = Fixture::with(|doc| {
        let on = red_box(doc);
        let off = doc.add_object(Stream::new(
            dictionary! { "BBox" => vec![0.into(), 0.into(), 1.into(), 1.into()] },
            b"% off".to_vec(),
        ));
        vec![doc.add_object(annot(
            "Square",
            dictionary! {
                "AP" => dictionary! { "N" => dictionary! { "On" => on, "Off" => off } },
                "AS" => "On",
            },
        ))]
    });

    let (copy, _) = fixture.flatten();

    let (_, xobjects) = content_and_xobjects(&copy);
    assert_eq!(
        form_content(&copy, &xobjects, b"VtFlat0"),
        "1 0 0 rg 0 0 100 50 re f"
    );
}

#[test]
fn links_widgets_redactions_and_attachments_stay_interactive() {
    let fixture = Fixture::with(|doc| {
        ["Link", "Widget", "Redact", "FileAttachment"]
            .into_iter()
            .map(|subtype| {
                let form = red_box(doc);
                doc.add_object(annot(
                    subtype,
                    dictionary! { "AP" => dictionary! { "N" => form } },
                ))
            })
            .collect()
    });

    let (copy, report) = fixture.flatten();

    assert_eq!(
        annot_subtypes(&copy),
        ["Link", "Widget", "Redact", "FileAttachment"]
    );
    assert_eq!(report, FlattenReport::default());
}

#[test]
fn hidden_and_no_view_annotations_are_kept_and_counted() {
    let fixture = Fixture::with(|doc| {
        [2, 32]
            .into_iter()
            .map(|flags| {
                let form = red_box(doc);
                doc.add_object(annot(
                    "Square",
                    dictionary! { "F" => flags, "AP" => dictionary! { "N" => form } },
                ))
            })
            .collect()
    });

    let (copy, report) = fixture.flatten();

    assert_eq!(annot_subtypes(&copy), ["Square", "Square"]);
    assert_eq!(report.kept_hidden, 2);
    assert_eq!(report.flattened, 0);
}

#[test]
fn an_annotation_nothing_can_draw_is_kept_and_counted() {
    let fixture = Fixture::with(|doc| vec![doc.add_object(annot("Caret", dictionary! {}))]);

    let (copy, report) = fixture.flatten();

    assert_eq!(annot_subtypes(&copy), ["Caret"]);
    assert_eq!(report.kept_without_appearance, 1);
}

#[test]
fn a_flattened_note_takes_its_popup_and_its_replies_with_it() {
    let fixture = Fixture::with(|doc| {
        let note_id = doc.new_object_id();
        let popup = doc.add_object(annot("Popup", dictionary! { "Parent" => note_id }));
        let reply = doc.add_object(annot("Text", dictionary! { "IRT" => note_id, "F" => 32 }));
        let reply_to_reply = doc.add_object(annot("Text", dictionary! { "IRT" => reply }));
        doc.objects.insert(
            note_id,
            Object::Dictionary(annot("Text", dictionary! { "Popup" => popup })),
        );
        // A kept link's popup-like child must survive: only children of
        // drawn annotations go.
        let link = doc.add_object(annot("Link", dictionary! {}));
        let link_child = doc.add_object(annot("Popup", dictionary! { "Parent" => link }));
        vec![note_id, popup, reply, reply_to_reply, link, link_child]
    });

    let (copy, report) = fixture.flatten();

    assert_eq!(annot_subtypes(&copy), ["Link", "Popup"]);
    assert_eq!(report.flattened, 1, "the note icon, generated");
    assert_eq!(report.generated, 1);
}

#[test]
fn a_page_without_annotations_is_left_as_it_was() {
    let fixture = Fixture::with(|_| Vec::new());

    let (copy, report) = fixture.flatten();

    assert_eq!(report, FlattenReport::default());
    assert!(page(&copy).get(b"Contents").unwrap().as_reference().is_ok());
}

//! `listed_threads` tells which thread each row of the flat `comments` list
//! belongs to, also for the rows a thread leaves out: review states with
//! text, `/Marked` states and `/RT /Group` members.

use lopdf::{dictionary, Dictionary, Object, ObjectId};
use pdf_document::Document;
use pdf_manip::LopdfDocument;
use pdf_save::{comment_threads, comments, listed_threads, ImportedSourceRegistry};

/// One page with `annots` (contents, index of the annotation it answers,
/// more keys), each its own object.
fn page_of(annots: &[(&str, Option<usize>, Dictionary)]) -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut ids: Vec<ObjectId> = Vec::new();
    for (contents, answers, more) in annots {
        let mut dict = dictionary! {
            "Type" => "Annot",
            "Subtype" => "Text",
            "Rect" => vec![10.into(), 20.into(), 30.into(), 40.into()],
            "Contents" => Object::string_literal(*contents),
            "T" => Object::string_literal("Ben"),
        };
        if let Some(parent) = answers {
            dict.set("IRT", ids[*parent]);
        }
        for (key, value) in more.iter() {
            dict.set(key.clone(), value.clone());
        }
        ids.push(doc.add_object(dict));
    }
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Annots" => ids.into_iter().map(Object::Reference).collect::<Vec<_>>(),
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(page_id)],
            "Count" => 1,
        }),
    );
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

fn state(model: &str, state: &str) -> Dictionary {
    dictionary! { "StateModel" => model, "State" => state }
}

fn grouped() -> Dictionary {
    dictionary! { "RT" => "Group" }
}

fn open(bytes: &[u8]) -> (LopdfDocument, Document) {
    let base = LopdfDocument::from_lopdf(lopdf::Document::load_mem(bytes).expect("parse"));
    let document = pdf_save::document_from_lopdf(&base, None).expect("model");
    (base, document)
}

/// Each thread's root text and the texts of its rows; checks on the way that
/// the threads are `comment_threads`' and the rows are `comments`', each in
/// one thread at most.
fn rows(base: &LopdfDocument, document: &Document) -> Vec<(String, Vec<String>)> {
    let imported = ImportedSourceRegistry::new();
    let listed = listed_threads(document, base, &imported);
    let threads: Vec<_> = listed.iter().map(|entry| entry.thread.clone()).collect();
    assert_eq!(threads, comment_threads(document, base, &imported));
    let mut left = comments(document, base, &imported);
    for row in listed.iter().flat_map(|entry| &entry.listed) {
        let at = left.iter().position(|other| other == row);
        left.remove(at.expect("a row of `comments`, listed once"));
    }
    listed
        .into_iter()
        .map(|entry| {
            let texts = entry.listed.into_iter().map(|row| row.contents).collect();
            (entry.thread.root.contents, texts)
        })
        .collect()
}

fn owned(expected: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    expected
        .iter()
        .map(|(root, texts)| {
            let texts = texts.iter().map(|text| text.to_string()).collect();
            (root.to_string(), texts)
        })
        .collect()
}

#[test]
fn states_and_group_members_with_text_are_listed_under_the_thread_they_belong_to() {
    let (base, document) = open(&page_of(&[
        ("Check", None, Dictionary::new()),
        ("Other", None, Dictionary::new()),
        ("Fixed", Some(0), Dictionary::new()),
        ("Accepted set by Ben", Some(0), state("Review", "Accepted")),
        (
            "Completed set by Ben",
            Some(3),
            state("Review", "Completed"),
        ),
        ("Marked set by Ben", Some(2), state("Marked", "Marked")),
        ("Grouped", Some(1), grouped()),
        ("Marked, grouped", Some(6), state("Marked", "Marked")),
        ("", Some(1), state("Review", "Rejected")),
    ]));
    assert_eq!(
        rows(&base, &document),
        owned(&[
            (
                "Check",
                &[
                    "Check",
                    "Fixed",
                    "Accepted set by Ben",
                    "Completed set by Ben",
                    "Marked set by Ben",
                ],
            ),
            ("Other", &["Other", "Grouped", "Marked, grouped"]),
        ])
    );
}

#[test]
fn a_reply_to_a_group_member_is_a_thread_of_its_own_and_keeps_its_rows() {
    let (base, document) = open(&page_of(&[
        ("Root", None, Dictionary::new()),
        ("Grouped", Some(0), grouped()),
        ("On the group", Some(1), Dictionary::new()),
        ("Marked", Some(2), state("Marked", "Marked")),
    ]));
    assert_eq!(
        rows(&base, &document),
        owned(&[
            ("Root", &["Root", "Grouped"]),
            ("On the group", &["On the group", "Marked"]),
        ])
    );
}

#[test]
fn a_row_that_answers_nothing_there_is_in_no_thread_and_a_loop_ends() {
    let gone = || dictionary! { "IRT" => (900, 0) };
    let mut lost = state("Review", "Completed");
    lost.extend(&gone());
    let mut group = grouped();
    group.extend(&gone());
    let (base, document) = open(&page_of(&[
        ("Root", None, Dictionary::new()),
        ("Lost state", None, lost),
        ("Lost group", None, group),
        // The fourth annotation is object 5, after the page tree's.
        ("Itself", None, {
            let mut dict = grouped();
            dict.set("IRT", (5, 0));
            dict
        }),
    ]));
    assert_eq!(rows(&base, &document), owned(&[("Root", &["Root"])]));
}

#[test]
fn an_imported_pages_rows_go_with_its_own_threads() {
    let source = page_of(&[
        ("Same", None, Dictionary::new()),
        ("Same", None, Dictionary::new()),
        (
            "Completed set by Ben",
            Some(1),
            state("Review", "Completed"),
        ),
        ("Grouped", Some(0), grouped()),
    ]);
    let (base, mut document) = open(&page_of(&[("Mine", None, Dictionary::new())]));
    let mut imported = ImportedSourceRegistry::new();
    let lent = LopdfDocument::from_lopdf(lopdf::Document::load_mem(&source).unwrap());
    let id = imported.register(lent, None).expect("importable");
    let mut page = document.pages[0].clone();
    page.id = pdf_document::PageId(900);
    page.origin = pdf_document::PageOrigin::Imported {
        source: id,
        page_index: 0,
    };
    document.pages.push(page);

    let found: Vec<Vec<String>> = listed_threads(&document, &base, &imported)
        .into_iter()
        .map(|entry| entry.listed.into_iter().map(|row| row.contents).collect())
        .collect();
    assert_eq!(
        found,
        [
            vec!["Mine"],
            vec!["Same", "Grouped"],
            vec!["Same", "Completed set by Ben"],
        ]
    );
}

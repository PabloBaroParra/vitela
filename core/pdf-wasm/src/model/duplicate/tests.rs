use super::*;
use crate::error::ErrorKind;
use crate::model::{pdfs, AnnotationEdit, FieldFill, PageEdit, PreparedSources, SpanSource};
use lopdf::dictionary;
use pdf_annotate::NewAnnotation;
use pdf_document::{Color, FieldValue, Orientation, Rect};
use pdf_manip::OpenCredentials;

fn open(bytes: &[u8]) -> DocumentModel {
    DocumentModel::open(bytes, &OpenCredentials::NoPassword).expect("opens")
}

fn three_pages() -> DocumentModel {
    open(&pdfs::text_document(&["one", "two", "three"]))
}

/// The restricted document opened with both of its passwords: every
/// permission, and its encryption can be written again.
fn owned_encrypted() -> DocumentModel {
    let both = OpenCredentials::UserAndOwner {
        user: pdfs::USER_PASSWORD.into(),
        owner: pdfs::OWNER_PASSWORD.into(),
    };
    DocumentModel::open(&pdfs::restricted_document(), &both).expect("opens")
}

fn note_on(page: u32, contents: &str) -> AnnotationEdit {
    AnnotationEdit::Add {
        page,
        annotation: NewAnnotation::FreeText {
            rect: Rect {
                x: 72.0,
                y: 600.0,
                width: 120.0,
                height: 30.0,
            },
            contents: contents.to_string(),
        },
    }
}

fn highlight_on(page: u32) -> AnnotationEdit {
    AnnotationEdit::Add {
        page,
        annotation: NewAnnotation::Highlight {
            rect: Rect {
                x: 72.0,
                y: 690.0,
                width: 120.0,
                height: 30.0,
            },
            color: Color {
                r: 255,
                g: 255,
                b: 0,
            },
        },
    }
}

/// What one saved page holds, read back with lopdf alone.
#[derive(Debug, PartialEq)]
struct SavedPage {
    text: String,
    /// `/Subtype` and `/Contents` of each annotation.
    annotations: Vec<(String, String)>,
}

fn string(dict: &lopdf::Dictionary, key: &[u8]) -> String {
    dict.get(key)
        .and_then(lopdf::Object::as_str)
        .map(|text| String::from_utf8_lossy(text).into_owned())
        .unwrap_or_default()
}

fn pages_of(document: &lopdf::Document) -> Vec<SavedPage> {
    document
        .get_pages()
        .into_values()
        .map(|page| SavedPage {
            text: document
                .get_and_decode_page_content(page)
                .expect("content")
                .operations
                .iter()
                .filter(|operation| operation.operator == "Tj")
                .map(|operation| {
                    String::from_utf8_lossy(operation.operands[0].as_str().expect("a string"))
                        .into_owned()
                })
                .collect(),
            annotations: document
                .get_page_annotations(page)
                .expect("annotations")
                .into_iter()
                .map(|annotation| {
                    let subtype = annotation
                        .get(b"Subtype")
                        .and_then(lopdf::Object::as_name)
                        .expect("a subtype");
                    (
                        String::from_utf8_lossy(subtype).into_owned(),
                        string(annotation, b"Contents"),
                    )
                })
                .collect(),
        })
        .collect()
}

fn saved(model: &DocumentModel) -> Vec<SavedPage> {
    let bytes = model.save_to_bytes(true).expect("saves");
    pages_of(&lopdf::Document::load_mem(&bytes).expect("parses"))
}

fn texts(model: &DocumentModel) -> Vec<String> {
    saved(model).into_iter().map(|page| page.text).collect()
}

/// `(/T, /V)` of every root field of the saved form.
fn saved_fields(model: &DocumentModel) -> Vec<(String, String)> {
    let bytes = model.save_to_bytes(true).expect("saves");
    let document = lopdf::Document::load_mem(&bytes).expect("parses");
    let form = document
        .catalog()
        .and_then(|catalog| catalog.get(b"AcroForm"))
        .and_then(|form| document.dereference(form))
        .and_then(|(_, form)| form.as_dict())
        .expect("a form");
    let fields = form
        .get(b"Fields")
        .and_then(|fields| document.dereference(fields))
        .and_then(|(_, fields)| fields.as_array())
        .expect("fields");
    fields
        .iter()
        .map(|field| {
            let (_, field) = document.dereference(field).expect("a field");
            let field = field.as_dict().expect("a dictionary");
            (string(field, b"T"), string(field, b"V"))
        })
        .collect()
}

/// What each block is a copy of, in page order.
fn copied(model: &DocumentModel) -> Vec<Option<SpanSource>> {
    model.blocks().iter().map(|block| block.copy_of).collect()
}

#[test]
fn a_page_is_copied_right_after_itself_as_one_undo_step() {
    let mut model = three_pages();
    let ids = model.page_ids();

    let notes = model.duplicate_pages(1, 1).expect("duplicates");

    assert_eq!(notes, [], "nothing was left behind");
    assert_eq!(copied(&model), [None, Some(SpanSource::Base), None]);
    let now = model.page_ids();
    assert_eq!([now[0], now[1], now[3]], [ids[0], ids[1], ids[2]]);
    assert!(!ids.contains(&now[2]), "the copy has an id of its own");
    assert!(model.preview_stale());
    assert_eq!(texts(&model), ["one", "two", "two", "three"]);

    assert!(model.undo());
    assert_eq!(model.page_ids(), ids);
    assert!(!model.can_undo(), "it was one step");
    assert!(model.redo());
    assert_eq!(texts(&model), ["one", "two", "two", "three"]);
}

#[test]
fn a_run_is_copied_as_a_run_after_its_last_page_in_one_step() {
    let mut model = three_pages();
    model.duplicate_pages(0, 2).expect("duplicates");
    assert_eq!(texts(&model), ["one", "two", "one", "two", "three"]);
    assert!(model.undo());
    assert!(!model.can_undo());
}

#[test]
fn a_moved_and_turned_page_is_copied_as_it_is_now() {
    let mut model = three_pages();
    model
        .apply_edit(PageEdit::Move {
            from: 2,
            count: 1,
            to: 0,
        })
        .unwrap();
    model
        .apply_edit(PageEdit::Rotate {
            from: 0,
            count: 1,
            delta_degrees: 90,
        })
        .unwrap();
    model.duplicate_pages(0, 1).expect("duplicates");
    assert_eq!(texts(&model), ["three", "three", "one", "two"]);
    let sizes = model.page_sizes();
    assert_eq!(sizes[0].rotation_degrees, 90);
    assert_eq!(sizes[1], sizes[0]);
}

#[test]
fn a_page_already_turned_in_the_file_keeps_its_size_and_turn() {
    let mut model = open(&pdfs::rotated_document(90));
    let before = model.page_sizes()[0];
    model.duplicate_pages(0, 1).expect("duplicates");
    assert_eq!(model.page_sizes(), [before, before]);
    // And through a snapshot of unsaved edits, which writes the turn itself.
    model.apply_annotation_edit(highlight_on(0)).unwrap();
    model.duplicate_pages(0, 1).expect("duplicates");
    assert_eq!(model.page_sizes(), [before, before, before]);
}

/// Two pages turned a quarter by the page tree's root alone.
fn turned_by_the_page_tree() -> Vec<u8> {
    let mut document = lopdf::Document::load_mem(&pdfs::text_document(&["one", "two"])).unwrap();
    let page = document.get_pages()[&1];
    let root = document
        .get_dictionary(page)
        .and_then(|page| page.get(b"Parent"))
        .and_then(lopdf::Object::as_reference)
        .unwrap();
    document.get_dictionary_mut(root).unwrap().set("Rotate", 90);
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).unwrap();
    bytes
}

/// The turn a reader sees on each saved page.
fn saved_turns(model: &DocumentModel) -> Vec<i64> {
    let bytes = model.save_to_bytes(true).expect("saves");
    let document = lopdf::Document::load_mem(&bytes).expect("parses");
    document
        .get_pages()
        .into_values()
        .map(|page| pdf_edit::page_rotation(&document, page))
        .collect()
}

#[test]
fn a_page_turned_by_the_page_tree_is_copied_turned() {
    let mut model = open(&turned_by_the_page_tree());
    model.duplicate_pages(0, 1).expect("duplicates");
    let sizes = model.page_sizes();
    assert_eq!((sizes[0].width_pt, sizes[0].height_pt), (792.0, 612.0));
    assert_eq!((sizes[1].width_pt, sizes[1].height_pt), (792.0, 612.0));
    assert_eq!(sizes[1].rotation_degrees, 90);
    assert_eq!(saved_turns(&model), [90, 90, 90]);

    // A copy of that copy, and one out of a snapshot of unsaved edits.
    model.duplicate_pages(1, 1).expect("duplicates");
    model.apply_annotation_edit(highlight_on(0)).unwrap();
    model.duplicate_pages(0, 1).expect("duplicates");
    assert_eq!(saved_turns(&model), [90; 5]);
}

#[test]
fn an_unsaved_turn_over_an_inherited_one_is_on_the_copy() {
    let mut model = open(&turned_by_the_page_tree());
    for delta_degrees in [90, 90] {
        model
            .apply_edit(PageEdit::Rotate {
                from: 0,
                count: 1,
                delta_degrees,
            })
            .unwrap();
        let shown = saved_turns(&model)[0];
        model.duplicate_pages(0, 1).expect("duplicates");
        assert_eq!(saved_turns(&model)[..2], [shown, shown]);
        assert!(model.undo());
    }
    // Turning the copy starts from what it shows.
    model.duplicate_pages(1, 1).expect("duplicates");
    model
        .apply_edit(PageEdit::Rotate {
            from: 2,
            count: 1,
            delta_degrees: 90,
        })
        .unwrap();
    assert_eq!(saved_turns(&model)[2], 180);
}

#[test]
fn a_page_turned_on_its_own_account_and_again_unsaved_is_copied_so() {
    let mut model = open(&pdfs::rotated_document(90));
    model
        .apply_edit(PageEdit::Rotate {
            from: 0,
            count: 1,
            delta_degrees: 90,
        })
        .unwrap();
    model.duplicate_pages(0, 1).expect("duplicates");
    assert_eq!(saved_turns(&model), [180, 180]);
}

#[test]
fn an_annotation_the_file_carries_is_on_the_page_and_on_its_copy() {
    let mut model = open(&pdfs::commented_document(&["one", "two"]));
    model.duplicate_pages(0, 1).expect("duplicates");
    let pages = saved(&model);
    assert_eq!(pages.len(), 3);
    assert_eq!(pages[0], pages[1]);
    assert_eq!(
        pages[1].annotations,
        [("Text".to_string(), pdfs::FILE_NOTE.to_string())]
    );
    assert!(pages[2].annotations.is_empty());
}

#[test]
fn unsaved_annotations_come_along_and_stay_apart_from_the_original_s() {
    let mut model = three_pages();
    model.apply_annotation_edit(highlight_on(0)).unwrap();
    model.duplicate_pages(0, 1).expect("duplicates");
    let subtypes = |model: &DocumentModel| -> Vec<Vec<String>> {
        saved(model)
            .into_iter()
            .map(|page| page.annotations.into_iter().map(|(kind, _)| kind).collect())
            .collect()
    };
    assert_eq!(
        subtypes(&model),
        [vec!["Highlight"], vec!["Highlight"], vec![], vec![]]
    );
    // An annotation drawn on the original later is the original's alone.
    model.apply_annotation_edit(note_on(0, "later")).unwrap();
    assert_eq!(
        subtypes(&model),
        [
            vec!["Highlight", "FreeText"],
            vec!["Highlight"],
            vec![],
            vec![]
        ]
    );
}

#[test]
fn a_deleted_file_annotation_does_not_come_back_on_the_copy() {
    let mut model = open(&pdfs::commented_document(&["one"]));
    let id = model.comment_threads()[0]
        .thread
        .root
        .annotation
        .expect("editable")
        .0 as u32;
    model
        .apply_annotation_edit(AnnotationEdit::Remove { id })
        .expect("removes");
    model.duplicate_pages(0, 1).expect("duplicates");
    assert!(saved(&model).iter().all(|page| page.annotations.is_empty()));
}

#[test]
fn a_form_page_brings_its_unsaved_values_under_names_of_its_own() {
    let mut model = open(pdfs::ACROFORM);
    let field = model
        .form_fields()
        .into_iter()
        .find(|field| field.name == "full_name")
        .expect("the field");
    model
        .fill_form_field(FieldFill {
            id: field.id,
            value: FieldValue::Text("Grace".into()),
        })
        .expect("fills");
    let notes = model.duplicate_pages(0, 1).expect("duplicates");
    assert_eq!(notes, [CopyNote::Fields]);

    // Filling the original afterwards leaves the copy alone.
    model
        .fill_form_field(FieldFill {
            id: field.id,
            value: FieldValue::Text("Katherine".into()),
        })
        .expect("fills");
    let fields = saved_fields(&model);
    let value = |name: &str| {
        let found: Vec<_> = fields.iter().filter(|(field, _)| field == name).collect();
        assert_eq!(found.len(), 1, "{name} once in {fields:?}");
        found[0].1.clone()
    };
    assert_eq!(value("full_name"), "Katherine");
    assert_eq!(value("full_name-imported"), "Grace");
}

#[test]
fn copies_share_one_source_until_something_on_a_page_changes() {
    let mut model = three_pages();
    model.duplicate_pages(0, 1).unwrap();
    model.duplicate_pages(3, 1).unwrap();
    assert_eq!(model.imported.pairs().len(), 1, "one copy of the file");

    model.apply_annotation_edit(highlight_on(0)).unwrap();
    model.duplicate_pages(0, 1).unwrap();
    model.duplicate_pages(0, 1).unwrap();
    // A copy, too, is copied from where it came from.
    model.duplicate_pages(1, 1).unwrap();
    assert_eq!(model.imported.pairs().len(), 2, "one snapshot of the edits");

    model.apply_annotation_edit(note_on(0, "more")).unwrap();
    model.duplicate_pages(0, 1).unwrap();
    assert_eq!(model.imported.pairs().len(), 3);
    let pages = saved(&model);
    assert_eq!(pages[0], pages[1]);
    assert_eq!(pages[1].annotations.len(), 2);
    assert_eq!(
        pages[2].annotations.len(),
        1,
        "an earlier copy is as it was"
    );
}

#[test]
fn an_undone_edit_is_not_what_the_next_copy_is_made_from() {
    let mut model = three_pages();
    model.apply_annotation_edit(note_on(0, "first")).unwrap();
    model.duplicate_pages(0, 1).unwrap();
    assert!(model.undo() && model.undo());
    model.apply_annotation_edit(note_on(0, "second")).unwrap();
    model.duplicate_pages(0, 1).unwrap();
    assert_eq!(saved(&model)[1].annotations[0].1, "second");
}

#[test]
fn a_blank_page_is_copied_as_another_blank_page() {
    let mut model = three_pages();
    model
        .apply_edit(PageEdit::InsertBlank {
            index: 0,
            orientation: Orientation::Landscape,
        })
        .unwrap();
    model.duplicate_pages(0, 1).expect("duplicates");
    assert!(model.imported.is_empty(), "nothing to graft");
    assert_eq!(model.blocks()[0].source, SpanSource::Blank);
    assert_eq!(model.blocks()[0].count, 2);
    assert_eq!(model.page_sizes()[0], model.page_sizes()[1]);
    assert_eq!(texts(&model), ["", "", "one", "two", "three"]);
}

/// `three_pages` with a PDF of `a1` and `a2` added in front, and its id.
fn with_an_added_pdf() -> (DocumentModel, SpanSource) {
    let mut model = three_pages();
    let mut prepared = PreparedSources::new();
    let source = prepared
        .prepare(&pdfs::text_document(&["a1", "a2"]), None)
        .unwrap();
    let report = model
        .import_prepared(&mut prepared, &[source.id], 0)
        .unwrap();
    (model, SpanSource::Imported(report.source_ids[0]))
}

#[test]
fn an_added_page_is_copied_and_names_the_pdf_it_is_from() {
    let (mut model, added) = with_an_added_pdf();
    model.duplicate_pages(1, 1).expect("duplicates");
    assert_eq!(copied(&model), [None, None], "still pages of the added PDF");
    assert_eq!(texts(&model), ["a1", "a2", "a2", "one", "two", "three"]);

    // With an unsaved edit it comes from a snapshot, which says whose it is.
    model.apply_annotation_edit(highlight_on(0)).unwrap();
    model.duplicate_pages(0, 1).expect("duplicates");
    assert_eq!(copied(&model), [None, Some(added), None, None]);
    let pages = saved(&model);
    assert_eq!(pages[1].text, "a1");
    assert_eq!(pages[1].annotations.len(), 1);

    // A copy of that copy, too, once something else changed.
    model.apply_annotation_edit(highlight_on(1)).unwrap();
    model.duplicate_pages(1, 1).expect("duplicates");
    assert_eq!(copied(&model)[1..3], [Some(added), Some(added)]);
}

#[test]
fn copies_of_different_pdfs_out_of_one_snapshot_are_blocks_of_their_own() {
    let (mut model, added) = with_an_added_pdf();
    model
        .apply_edit(PageEdit::InsertBlank {
            index: 2,
            orientation: Orientation::Portrait,
        })
        .unwrap();
    model.apply_annotation_edit(highlight_on(0)).unwrap();
    // a2, a blank page and one, in one step.
    model.duplicate_pages(1, 3).expect("duplicates");
    assert_eq!(
        texts(&model),
        ["a1", "a2", "", "one", "a2", "", "one", "two", "three"]
    );
    let blank = Some(SpanSource::Blank);
    let base = Some(SpanSource::Base);
    assert_eq!(
        copied(&model),
        [None, None, None, Some(added), blank, base, None]
    );
    // The same snapshot again, now for a page of the opened document next to
    // a copy of the added one's.
    model.duplicate_pages(3, 1).expect("duplicates");
    assert_eq!(
        copied(&model),
        [None, None, None, base, Some(added), blank, base, None]
    );
    let copy = &model.latest_copy().expect("a snapshot");
    let shared = model
        .imported
        .pairs()
        .into_iter()
        .filter(|(_, document)| std::ptr::eq(*document, *copy))
        .count();
    assert_eq!(shared, 3, "one parse under three ids");
}

#[test]
fn rounds_taken_back_do_not_pile_up_copies() {
    let (mut model, _) = with_an_added_pdf();
    for round in 0..5 {
        model
            .apply_annotation_edit(note_on(2, &format!("round {round}")))
            .unwrap();
        model.duplicate_pages(2, 1).expect("duplicates");
        assert!(model.undo());
    }
    assert_eq!(
        model.imported.pairs().len(),
        2,
        "the added PDF and one copy"
    );
    assert!(model.redo());
    assert_eq!(saved(&model)[3].annotations.len(), 5);
}

#[test]
fn a_copy_an_undo_can_bring_back_is_kept() {
    let mut model = three_pages();
    model.apply_annotation_edit(note_on(0, "first")).unwrap();
    model.duplicate_pages(0, 1).expect("duplicates");
    model
        .apply_edit(PageEdit::Remove { index: 1, count: 1 })
        .unwrap();
    model.apply_annotation_edit(note_on(0, "second")).unwrap();
    model.duplicate_pages(0, 1).expect("duplicates");
    for _ in 0..3 {
        assert!(model.undo());
    }
    let pages = saved(&model);
    assert_eq!(pages.len(), 4);
    assert_eq!(pages[1].annotations[0].1, "first");
}

#[test]
fn a_link_to_another_page_is_reported_not_dropped_in_silence() {
    let mut document = lopdf::Document::load_mem(&pdfs::text_document(&["one", "two"])).unwrap();
    let pages: Vec<_> = document.get_pages().into_values().collect();
    let link = document.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Link",
        "Rect" => vec![40.into(), 600.into(), 60.into(), 620.into()],
        "Dest" => vec![lopdf::Object::Reference(pages[1]), "Fit".into()],
    });
    document
        .get_dictionary_mut(pages[0])
        .unwrap()
        .set("Annots", vec![lopdf::Object::Reference(link)]);
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).unwrap();

    let mut model = open(&bytes);
    assert_eq!(model.duplicate_pages(0, 1).unwrap(), [CopyNote::Links]);
    model.apply_annotation_edit(highlight_on(0)).unwrap();
    assert_eq!(model.duplicate_pages(0, 1).unwrap(), [CopyNote::Links]);
}

#[test]
fn a_page_with_a_signature_is_refused_and_nothing_is_recorded() {
    let mut model = open(pdfs::SIGNED);
    let err = model.duplicate_pages(0, 1).unwrap_err();
    assert_eq!(err.kind, ErrorKind::UnsupportedOperation);
    assert_eq!(
        err.message,
        "page 1 carries a digital signature, which a copy of the page could not keep"
    );
    assert!(!model.can_undo());
    assert!(model.imported.is_empty());
}

#[test]
fn a_position_that_does_not_exist_is_refused() {
    let mut model = three_pages();
    for (from, count) in [(3, 1), (2, 2), (0, u32::MAX)] {
        let err = model.duplicate_pages(from, count).unwrap_err();
        assert_eq!(err.kind, ErrorKind::PageIndexOutOfBounds, "{from}+{count}");
    }
    let err = model.duplicate_pages(0, 0).unwrap_err();
    assert_eq!(err.kind, ErrorKind::UnsupportedOperation);
    assert!(!model.can_undo());
}

#[test]
fn the_assembly_permission_is_asked_first() {
    let mut model = DocumentModel::open(
        &pdfs::restricted_document(),
        &OpenCredentials::Password(pdfs::USER_PASSWORD.into()),
    )
    .unwrap();
    let err = model.duplicate_pages(9, 1).unwrap_err();
    assert_eq!(err.kind, ErrorKind::EditNotPermitted);
}

#[test]
fn a_protected_document_copies_saved_pages_and_asks_to_save_unsaved_edits_first() {
    let mut model = owned_encrypted();
    model.duplicate_pages(0, 1).expect("duplicates");
    let bytes = model.save_to_bytes(false).expect("saves");
    let reopened = DocumentModel::open(
        &bytes,
        &OpenCredentials::Password(pdfs::USER_PASSWORD.into()),
    )
    .expect("still protected by the same password");
    assert_eq!(reopened.page_count(), 2);

    model.apply_annotation_edit(highlight_on(0)).unwrap();
    let err = model.duplicate_pages(0, 1).unwrap_err();
    assert_eq!(err.kind, ErrorKind::UnsavedPageEdits);
    assert_eq!(
        err.message,
        "this document is protected: save it and open the saved file, so the copy has its \
         unsaved edits"
    );
    // Saving does not clear the queue: only the saved file, opened, helps.
    let bytes = model.save_to_bytes(false).expect("saves");
    let err = model.duplicate_pages(0, 1).unwrap_err();
    assert_eq!(err.kind, ErrorKind::UnsavedPageEdits);
    let both = OpenCredentials::UserAndOwner {
        user: pdfs::USER_PASSWORD.into(),
        owner: pdfs::OWNER_PASSWORD.into(),
    };
    let mut reopened = DocumentModel::open(&bytes, &both).expect("opens");
    reopened.duplicate_pages(0, 1).expect("duplicates");
    assert_eq!(model.page_count(), 2);
}

#[test]
fn the_properties_are_not_an_edit_of_a_page() {
    let mut model = owned_encrypted();
    let mut properties = model.document_properties();
    properties.title = Some("New title".into());
    model.set_document_properties(properties).unwrap();
    model
        .duplicate_pages(0, 1)
        .expect("nothing on a page is unsaved");
}

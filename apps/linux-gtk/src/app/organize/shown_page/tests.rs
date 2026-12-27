//! Duplicate page against a real three-page base: what the model records,
//! and what a save writes for it.

use pdf_document::{Command, PageId, PageOrigin, Rotation};

use super::duplicate_page;
use crate::app::state::DocumentSession;
use crate::app::test_fixtures::opened_session;

/// "base page 0" … "base page 2", one line each, opened the way a file is.
fn three_pages() -> DocumentSession {
    opened_session(gen_fixtures::build_multi_page_document(3, "base"))
}

fn page_origins(session: &DocumentSession) -> Vec<PageOrigin> {
    session
        .document_model
        .as_ref()
        .expect("a model")
        .pages
        .iter()
        .map(|page| page.origin)
        .collect()
}

fn saved_bytes(session: &DocumentSession) -> Vec<u8> {
    let backing = session.save_backing.as_ref().expect("a backing");
    let sources: Vec<_> = session
        .imported_sources
        .iter()
        .map(|source| (source.id, &source.document))
        .collect();
    pdf_save::save_document(pdf_save::SaveInput {
        document: session.document_model.as_ref().expect("a model"),
        base: &backing.base,
        original_bytes: None,
        intent: pdf_save::SaveIntent::Default,
        signatures: pdf_save::SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::new(&sources),
    })
    .expect("the duplicate saves")
}

/// The text every page of `session` shows once it is saved and reopened.
fn saved_texts(session: &DocumentSession) -> Vec<String> {
    let saved = lopdf::Document::load_mem(&saved_bytes(session)).expect("the output reloads");
    (0..saved.get_pages().len() as u32)
        .map(|page| {
            pdf_edit::read_page_content(&saved, PageId(page))
                .expect("the saved page parses")
                .text_runs
                .into_iter()
                .map(|run| run.text)
                .collect::<String>()
        })
        .collect()
}

#[test]
fn a_base_page_is_copied_right_after_itself_as_one_undo_step() {
    let mut session = three_pages();

    let said = duplicate_page(&mut session, PageId(1)).expect("the page is copied");

    assert_eq!(
        said,
        crate::app::i18n::tr_args("page-menu-duplicated-page", &[("page", 2usize.into())])
    );
    let model = session.document_model.as_ref().expect("a model");
    assert_eq!(model.pages.len(), 4);
    assert_eq!(model.pending_edits.undo_depth(), 1, "one undo step");
    let copy = &model.pages[2];
    assert!(
        model.pages[..2]
            .iter()
            .chain(&model.pages[3..])
            .all(|page| page.id != copy.id),
        "the copy has an id of its own"
    );
    assert_eq!(
        session.imported_sources.len(),
        1,
        "the base copy is registered"
    );
    assert_eq!(
        copy.origin,
        PageOrigin::Imported {
            source: session.imported_sources[0].id,
            page_index: 1
        }
    );
    assert_eq!(
        saved_texts(&session),
        ["base page 0", "base page 1", "base page 1", "base page 2"]
    );
}

#[test]
fn a_second_copy_of_the_same_base_reuses_its_registered_copy() {
    let mut session = three_pages();

    duplicate_page(&mut session, PageId(0)).expect("the first page is copied");
    duplicate_page(&mut session, PageId(2)).expect("the last page is copied");

    assert_eq!(session.imported_sources.len(), 1, "one copy of the base");
    assert_eq!(
        saved_texts(&session),
        [
            "base page 0",
            "base page 0",
            "base page 1",
            "base page 2",
            "base page 2"
        ]
    );
}

#[test]
fn undo_takes_the_copy_back_out() {
    let mut session = three_pages();
    duplicate_page(&mut session, PageId(1)).expect("the page is copied");

    let model = session.document_model.as_mut().expect("a model");
    let mut log = std::mem::take(&mut model.pending_edits);
    assert!(log.undo(model));
    model.pending_edits = log;

    assert_eq!(
        page_origins(&session),
        (0..3)
            .map(|page_index| PageOrigin::Base { page_index })
            .collect::<Vec<_>>()
    );
}

#[test]
fn the_copy_keeps_the_page_s_turn() {
    let mut session = three_pages();
    {
        let model = session.document_model.as_mut().expect("a model");
        let mut log = std::mem::take(&mut model.pending_edits);
        assert!(log.apply(
            model,
            Command::RotatePage {
                page: PageId(0),
                delta_degrees: 90
            }
        ));
        model.pending_edits = log;
    }

    duplicate_page(&mut session, PageId(0)).expect("the page is copied");

    let model = session.document_model.as_ref().expect("a model");
    assert_eq!(model.pages[1].rotation, Rotation::Clockwise90);
}

/// The page has no turn of its own: the page tree turns it.
#[test]
fn the_copy_keeps_a_turn_the_page_inherits() {
    let mut file = gen_fixtures::build_multi_page_document(2, "base");
    let page = file.get_pages()[&1];
    let parent = file
        .get_dictionary(page)
        .and_then(|page| page.get(b"Parent"))
        .and_then(lopdf::Object::as_reference)
        .expect("a parent");
    file.get_dictionary_mut(parent).unwrap().set("Rotate", 90);
    let mut session = opened_session(file);

    duplicate_page(&mut session, PageId(0)).expect("the page is copied");

    let saved = lopdf::Document::load_mem(&saved_bytes(&session)).expect("reloads");
    let turns: Vec<_> = saved
        .get_pages()
        .into_values()
        .map(|page| pdf_edit::page_rotation(&saved, page))
        .collect();
    assert_eq!(turns, [90, 90, 90]);
}

#[test]
fn a_copy_of_a_copy_names_the_same_source_page() {
    let mut session = three_pages();
    duplicate_page(&mut session, PageId(1)).expect("the page is copied");
    let copy = session.document_model.as_ref().expect("a model").pages[2].id;

    duplicate_page(&mut session, copy).expect("the copy is copied");

    let origins = page_origins(&session);
    assert_eq!(origins[2], origins[3]);
    assert_eq!(session.imported_sources.len(), 1);
}

#[test]
fn a_blank_page_is_copied_as_another_blank_page() {
    let mut session = three_pages();
    {
        let model = session.document_model.as_mut().expect("a model");
        let insert = Command::insert_blank_page(
            model,
            0,
            pdf_document::PageSize::Letter,
            pdf_document::Orientation::Landscape,
        )
        .expect("an id");
        let mut log = std::mem::take(&mut model.pending_edits);
        assert!(log.apply(model, insert));
        model.pending_edits = log;
    }
    let blank = session.document_model.as_ref().expect("a model").pages[0].id;

    duplicate_page(&mut session, blank).expect("the blank page is copied");

    let model = session.document_model.as_ref().expect("a model");
    assert_eq!(model.pages[1].origin, PageOrigin::Blank);
    assert_eq!(model.pages[1].size, pdf_document::PageSize::Letter);
    assert_eq!(
        model.pages[1].orientation,
        pdf_document::Orientation::Landscape
    );
    assert!(session.imported_sources.is_empty(), "nothing to graft");
}

#[test]
fn a_page_that_is_gone_is_refused_without_recording_anything() {
    let mut session = three_pages();

    let refused = duplicate_page(&mut session, PageId(9));

    assert_eq!(refused, Err(crate::app::i18n::tr("organize-page-gone")));
    let model = session.document_model.as_ref().expect("a model");
    assert_eq!(model.pages.len(), 3);
    assert_eq!(model.pending_edits.undo_depth(), 0);
    assert!(session.imported_sources.is_empty());
}

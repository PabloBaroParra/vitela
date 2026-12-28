//! Comments the opened file carried are editable like the session's own
//! (comments panel spec §5.2, phase 2): on open they are lifted into the
//! model with ids, and a save writes each one back exactly once — in place,
//! changing only what the session changed, so an untouched one keeps every
//! key another viewer reads (`/AP`, `/C`, `/QuadPoints`, its popup, keys
//! Vitela has never heard of).

use lopdf::{dictionary, Dictionary, Object, ObjectId, Stream};
use pdf_document::{
    AnnotationKind, Command, CommentMeta, Document, PdfDate, PdfDateOffset, ReviewStatus,
};
use pdf_manip::LopdfDocument;
use pdf_save::{
    comment_threads, save_document, save_preview, session_preview, shows_in_session_preview,
    ImportedSourceRegistry, ImportedSources, SaveError, SaveInput, SaveIntent,
    SignatureAcknowledgement,
};

/// The objects of the Acrobat-shaped thread [`fixture`] writes.
#[derive(Debug, Clone, Copy)]
struct Thread {
    page: ObjectId,
    highlight: ObjectId,
    appearance: ObjectId,
    popup: ObjectId,
    reply: ObjectId,
    state: ObjectId,
}

/// `pages` blank Letter pages; the last one carries the thread Acrobat
/// writes for "highlight + comment, answered, marked completed": a
/// `/Highlight` with its own `/AP`, a popup, a `/Text` reply (`/IRT`,
/// `/RT /R`) and a `/Text` review state, plus one key nobody models.
/// With `signed`, the file also declares a signature.
fn fixture(pages: usize, signed: bool) -> (Vec<u8>, Thread) {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let page_ids: Vec<ObjectId> = (0..pages)
        .map(|_| {
            doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            })
        })
        .collect();
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => page_ids.iter().copied().map(Object::Reference).collect::<Vec<_>>(),
            "Count" => pages as i64,
        }),
    );
    let mut catalog = dictionary! { "Type" => "Catalog", "Pages" => pages_id };
    if signed {
        let signature = doc.add_object(dictionary! {
            "Type" => "Sig",
            "Filter" => "Adobe.PPKLite",
            "SubFilter" => "adbe.pkcs7.detached",
            "Contents" => Object::String(vec![0; 16], lopdf::StringFormat::Hexadecimal),
            "ByteRange" => vec![0.into(), 0.into(), 0.into(), 0.into()],
        });
        let field = doc.add_object(dictionary! {
            "FT" => "Sig",
            "T" => Object::string_literal("Signature1"),
            "V" => signature,
        });
        catalog.set(
            "AcroForm",
            dictionary! { "Fields" => vec![Object::Reference(field)], "SigFlags" => 3 },
        );
    }
    let catalog_id = doc.add_object(catalog);
    doc.trailer.set("Root", catalog_id);

    let rect = || -> Object {
        vec![
            Object::Real(72.0),
            Object::Real(700.0),
            Object::Real(200.0),
            Object::Real(714.0),
        ]
        .into()
    };
    let appearance = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), 128.into(), 14.into()],
        },
        b"1 0 0 rg 0 0 128 14 re f".to_vec(),
    ));
    let highlight = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Highlight",
        "Rect" => rect(),
        "QuadPoints" => vec![
            72.into(), 714.into(), 200.into(), 714.into(),
            72.into(), 700.into(), 200.into(), 700.into(),
        ],
        "C" => vec![1.into(), 0.into(), 0.into()],
        "Contents" => Object::string_literal("Is this current?"),
        "T" => Object::string_literal("Reviewer"),
        "NM" => Object::string_literal("3f2a9c1e-0001"),
        "Subj" => Object::string_literal("Highlight"),
        "CreationDate" => Object::string_literal("D:20261210093000+01'00'"),
        "M" => Object::string_literal("D:20261210093500+01'00'"),
        "F" => 4,
        "AP" => dictionary! { "N" => appearance },
        "XYZOtherEditorKey" => Object::string_literal("kept"),
    });
    let popup = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Popup",
        "Rect" => vec![612.into(), 600.into(), 792.into(), 700.into()],
        "Parent" => highlight,
        "Open" => true,
    });
    doc.get_dictionary_mut(highlight)
        .unwrap()
        .set("Popup", Object::Reference(popup));
    let reply = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Text",
        "Rect" => rect(),
        "Contents" => Object::string_literal("Yes, checked last week."),
        "T" => Object::string_literal("Author"),
        "IRT" => highlight,
        "RT" => "R",
        "F" => 28,
    });
    let state = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Text",
        "Rect" => rect(),
        "T" => Object::string_literal("Reviewer"),
        "IRT" => highlight,
        "StateModel" => "Review",
        "State" => "Completed",
        "F" => 30,
    });
    let page = *page_ids.last().unwrap();
    doc.get_dictionary_mut(page).unwrap().set(
        "Annots",
        vec![highlight, popup, reply, state]
            .into_iter()
            .map(Object::Reference)
            .collect::<Vec<_>>(),
    );
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    (
        bytes,
        Thread {
            page,
            highlight,
            appearance,
            popup,
            reply,
            state,
        },
    )
}

fn open(bytes: &[u8]) -> (LopdfDocument, Document) {
    let base = LopdfDocument::from_lopdf(lopdf::Document::load_mem(bytes).expect("parse"));
    let document = pdf_save::document_from_lopdf(&base, None).expect("model");
    (base, document)
}

fn input<'a>(document: &'a Document, base: &'a LopdfDocument, original: &'a [u8]) -> SaveInput<'a> {
    SaveInput {
        document,
        base,
        original_bytes: Some(original),
        intent: SaveIntent::Default,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: ImportedSources::none(),
    }
}

fn save(document: &Document, base: &LopdfDocument, original: &[u8]) -> Vec<u8> {
    save_document(input(document, base, original)).expect("save")
}

fn apply(document: &mut Document, command: Command) {
    let mut log = std::mem::take(&mut document.pending_edits);
    assert!(log.apply(document, command));
    document.pending_edits = log;
}

fn undo(document: &mut Document) {
    let mut log = std::mem::take(&mut document.pending_edits);
    assert!(log.undo(document));
    document.pending_edits = log;
}

fn dict(doc: &lopdf::Document, id: ObjectId) -> Dictionary {
    doc.get_dictionary(id).expect("a dictionary").clone()
}

/// The page's `/Annots`, as object ids.
fn annots(doc: &lopdf::Document, page: ObjectId) -> Vec<ObjectId> {
    let page = doc.get_dictionary(page).unwrap();
    let Ok(annots) = page.get(b"Annots") else {
        return Vec::new();
    };
    let annots = match annots {
        Object::Reference(id) => doc.get_object(*id).unwrap(),
        other => other,
    };
    annots
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry.as_reference().expect("an indirect annotation"))
        .collect()
}

fn the_root(document: &Document) -> pdf_document::AnnotationId {
    document
        .annotations
        .iter()
        .find(|annotation| matches!(annotation.kind, AnnotationKind::FileComment { .. }))
        .expect("a lifted root")
        .id
}

fn date(day: u8) -> PdfDate {
    PdfDate {
        year: 2026,
        month: 12,
        day,
        hour: 9,
        minute: 0,
        second: 0,
        offset: PdfDateOffset::Utc,
    }
}

/// The bytes a save appended after the original file.
fn appended<'a>(saved: &'a [u8], original: &[u8]) -> &'a [u8] {
    assert!(
        saved.starts_with(original),
        "an incremental save keeps every original byte"
    );
    &saved[original.len()..]
}

fn writes_object(tail: &[u8], id: ObjectId) -> bool {
    let header = format!("{} {} obj", id.0, id.1);
    let header = header.as_bytes();
    tail.windows(header.len())
        .enumerate()
        .any(|(at, window)| window == header && (at == 0 || !tail[at - 1].is_ascii_digit()))
}

#[test]
fn a_file_thread_lifts_into_the_model_with_an_id_for_every_entry() {
    let (bytes, _) = fixture(1, false);
    let (base, document) = open(&bytes);

    assert_eq!(document.annotations.len(), 3, "root, reply and state");
    assert_eq!(document.file_annotations.len(), 3);
    let threads = comment_threads(&document, &base, &ImportedSourceRegistry::new());
    assert_eq!(threads.len(), 1, "{threads:#?}");
    let thread = &threads[0];
    assert_eq!(thread.root.contents, "Is this current?");
    assert_eq!(thread.root.meta.author.as_deref(), Some("Reviewer"));
    assert!(thread.root.annotation.is_some());
    assert_eq!(thread.replies.len(), 1);
    assert!(thread.replies[0].annotation.is_some());
    let state = thread.state.as_ref().expect("resolved");
    assert_eq!(state.status, ReviewStatus::Completed);
    assert!(state.annotation.is_some());
    assert!(
        matches!(
            &document.annotations.get(thread.root.annotation.unwrap()).unwrap().kind,
            AnnotationKind::FileComment { subtype, .. } if subtype == "Highlight"
        ),
        "the root keeps the file's subtype"
    );
}

/// The core of "own it once": nothing edited, nothing written — so a
/// signature over the file, or another viewer's view of it, cannot change.
#[test]
fn an_untouched_save_rewrites_none_of_the_files_comments() {
    let (original, thread) = fixture(1, false);
    let (base, document) = open(&original);

    let saved = save(&document, &base, &original);

    let tail = appended(&saved, &original);
    for id in [
        thread.page,
        thread.highlight,
        thread.popup,
        thread.reply,
        thread.state,
    ] {
        assert!(!writes_object(tail, id), "{id:?} was rewritten");
    }
}

/// Reading a PDFDocEncoded comment of several lines is no edit: saving
/// neither re-encodes it nor touches its dictionary.
#[test]
fn an_untouched_multiline_comment_is_read_whole_and_not_rewritten() {
    let (original, thread) = fixture(1, false);
    let original = rewritten(&original, |doc| {
        doc.get_dictionary_mut(thread.highlight)
            .unwrap()
            .set("Contents", Object::string_literal("a\nb\rc\r\nd\te"));
    });
    let (base, document) = open(&original);
    let root = the_root(&document);
    let contents = document
        .annotations
        .iter()
        .find(|annotation| annotation.id == root)
        .map(|annotation| match &annotation.kind {
            AnnotationKind::FileComment { contents, .. } => contents.as_str(),
            other => panic!("not a file comment: {other:?}"),
        });
    assert_eq!(contents, Some("a\nb\rc\r\nd\te"));

    let saved = save(&document, &base, &original);

    let tail = appended(&saved, &original);
    assert!(!writes_object(tail, thread.highlight), "it was rewritten");
}

/// A session note on the same page rewrites its `/Annots`: each file
/// comment is still listed once, as the object it always was, unchanged.
#[test]
fn a_new_note_beside_file_comments_lists_each_of_them_once_unchanged() {
    let (original, thread) = fixture(1, false);
    let (base, mut document) = open(&original);
    let mut ids = pdf_annotate::AnnotationIdCursor::for_document(&document);
    let page = document.pages[0].id;
    let note = pdf_annotate::text_note(
        ids.allocate(),
        page,
        pdf_document::Rect {
            x: 10.0,
            y: 10.0,
            width: 20.0,
            height: 20.0,
        },
        "Mine",
    );
    assert!(
        document.annotations.get(note.id).is_none(),
        "the cursor starts past the file's comments"
    );
    apply(&mut document, Command::AddAnnotation(note));

    let saved = save(&document, &base, &original);
    let reread = lopdf::Document::load_mem(&saved).unwrap();
    let listed = annots(&reread, thread.page);

    assert_eq!(
        &listed[..4],
        &[thread.highlight, thread.popup, thread.reply, thread.state]
    );
    assert_eq!(listed.len(), 5, "plus the note: {listed:?}");
    let before = lopdf::Document::load_mem(&original).unwrap();
    for id in [thread.highlight, thread.popup, thread.reply, thread.state] {
        assert_eq!(dict(&reread, id), dict(&before, id), "{id:?} changed");
    }
}

#[test]
fn retyping_a_file_comment_writes_its_text_and_date_and_keeps_every_other_key() {
    let (original, thread) = fixture(1, false);
    let (base, mut document) = open(&original);
    let root = the_root(&document);
    let edit = pdf_annotate::edit_comment_text(&document, root, "Edited", None)
        .unwrap()
        .unwrap();
    apply(&mut document, edit);

    let saved = save(&document, &base, &original);
    let reread = lopdf::Document::load_mem(&saved).unwrap();
    let before = dict(
        &lopdf::Document::load_mem(&original).unwrap(),
        thread.highlight,
    );
    let mut after = dict(&reread, thread.highlight);

    assert_eq!(
        lopdf::decode_text_string(after.get(b"Contents").unwrap()).unwrap(),
        "Edited"
    );
    assert_eq!(
        after.get(b"M").unwrap(),
        before.get(b"M").unwrap(),
        "no date given, so /M stays"
    );
    after.set("Contents", before.get(b"Contents").unwrap().clone());
    assert_eq!(after, before, "nothing but /Contents changed");
    assert_eq!(annots(&reread, thread.page).len(), 4, "still listed once");

    // With a date, /M is the one given.
    let (base, mut document) = open(&original);
    let edit = pdf_annotate::edit_comment_text(&document, root, "Again", Some(date(20)))
        .unwrap()
        .unwrap();
    apply(&mut document, edit);
    let saved = save(&document, &base, &original);
    let after = dict(
        &lopdf::Document::load_mem(&saved).unwrap(),
        thread.highlight,
    );
    assert_eq!(
        after.get(b"M").unwrap().as_str().unwrap(),
        date(20).to_pdf_string().as_bytes()
    );
    assert_eq!(after.get(b"AP").unwrap(), before.get(b"AP").unwrap());
}

#[test]
fn locking_a_file_comment_sets_both_lock_bits_beside_its_own_flags() {
    let (original, thread) = fixture(1, false);
    let (base, mut document) = open(&original);
    let lock = pdf_annotate::set_comment_locked(&document.annotations, the_root(&document), true)
        .unwrap()
        .unwrap();
    apply(&mut document, lock);

    let saved = save(&document, &base, &original);
    let after = dict(
        &lopdf::Document::load_mem(&saved).unwrap(),
        thread.highlight,
    );
    assert_eq!(after.get(b"F").unwrap().as_i64().unwrap(), 4 | 128 | 512);

    let unlock =
        pdf_annotate::set_comment_locked(&document.annotations, the_root(&document), false)
            .unwrap()
            .unwrap();
    apply(&mut document, unlock);
    let saved = save(&document, &base, &original);
    let after = dict(
        &lopdf::Document::load_mem(&saved).unwrap(),
        thread.highlight,
    );
    assert_eq!(after.get(b"F").unwrap().as_i64().unwrap(), 4);
}

#[test]
fn a_reply_and_a_resolve_on_a_file_comment_point_at_its_own_object() {
    let (original, thread) = fixture(1, false);
    let (base, mut document) = open(&original);
    let root = the_root(&document);
    let mut ids = pdf_annotate::AnnotationIdCursor::for_document(&document);
    let reply = pdf_annotate::add_reply(
        &mut ids,
        &document.annotations,
        root,
        "Thanks",
        CommentMeta::default(),
    )
    .unwrap();
    apply(&mut document, reply);
    let reopen = pdf_annotate::set_review_state(
        &mut ids,
        &document.annotations,
        root,
        ReviewStatus::None,
        CommentMeta::default(),
    )
    .unwrap();
    apply(&mut document, reopen);

    let saved = save(&document, &base, &original);
    let reread = lopdf::Document::load_mem(&saved).unwrap();
    let listed = annots(&reread, thread.page);
    assert_eq!(listed.len(), 6, "{listed:?}");
    for new in &listed[4..] {
        assert_eq!(
            dict(&reread, *new)
                .get(b"IRT")
                .unwrap()
                .as_reference()
                .unwrap(),
            thread.highlight
        );
    }
    let (base, reopened) = open(&saved);
    let threads = comment_threads(&reopened, &base, &ImportedSourceRegistry::new());
    assert_eq!(threads.len(), 1, "{threads:#?}");
    assert_eq!(
        threads[0]
            .replies
            .iter()
            .map(|reply| reply.contents.as_str())
            .collect::<Vec<_>>(),
        vec!["Yes, checked last week.", "Thanks"]
    );
    assert_eq!(
        threads[0].state.as_ref().unwrap().status,
        ReviewStatus::None,
        "the reopen is the latest state"
    );
}

#[test]
fn removing_a_file_thread_drops_it_its_popup_and_children_and_undo_restores_them() {
    let (original, thread) = fixture(1, false);
    let (base, mut document) = open(&original);
    let removal =
        pdf_annotate::remove_comment_thread(&document.annotations, the_root(&document)).unwrap();
    assert!(
        shows_in_session_preview(&removal),
        "the page render drew the file comment, so it must be redrawn"
    );
    apply(&mut document, removal);
    assert!(document.annotations.is_empty());

    let saved = save(&document, &base, &original);
    let reread = lopdf::Document::load_mem(&saved).unwrap();
    assert!(annots(&reread, thread.page).is_empty());
    let (reopened_base, reopened) = open(&saved);
    assert!(comment_threads(&reopened, &reopened_base, &ImportedSourceRegistry::new()).is_empty());
    assert!(
        comment_threads(&document, &base, &ImportedSourceRegistry::new()).is_empty(),
        "a removed file comment is not read back from the file either"
    );

    undo(&mut document);
    let saved = save(&document, &base, &original);
    let tail = appended(&saved, &original);
    assert!(
        !writes_object(tail, thread.page),
        "undo leaves nothing to write"
    );
    assert_eq!(
        comment_threads(&document, &base, &ImportedSourceRegistry::new()).len(),
        1
    );
}

#[test]
fn a_signed_file_keeps_its_signed_bytes_with_file_comments_untouched_or_edited() {
    let (original, thread) = fixture(1, true);
    let (base, mut document) = open(&original);
    assert!(pdf_manip::document_has_signatures(&base));
    assert!(!pdf_save::will_invalidate_signatures(input(&document, &base, &original)).unwrap());

    let untouched = save_document(input(&document, &base, &original))
        .expect("an untouched save needs no acknowledgement");
    appended(&untouched, &original);

    let edit = pdf_annotate::edit_comment_text(&document, the_root(&document), "Edited", None)
        .unwrap()
        .unwrap();
    apply(&mut document, edit);
    assert!(!pdf_save::will_invalidate_signatures(input(&document, &base, &original)).unwrap());
    let edited = save_document(input(&document, &base, &original))
        .expect("like any annotation edit, an incremental update");
    let tail = appended(&edited, &original);
    assert!(writes_object(tail, thread.highlight));
    assert!(
        !writes_object(tail, thread.page),
        "edited in place, /Annots untouched"
    );
}

#[test]
fn a_file_comment_stays_with_its_page_through_a_delete_that_renumbers_the_file() {
    let (original, thread) = fixture(2, false);
    let (base, mut document) = open(&original);
    let edit = pdf_annotate::edit_comment_text(&document, the_root(&document), "Edited", None)
        .unwrap()
        .unwrap();
    apply(&mut document, edit);
    let removal = Command::remove_page(&document, 0).unwrap();
    apply(&mut document, removal);

    let saved = save(&document, &base, &original);
    let reread = lopdf::Document::load_mem(&saved).unwrap();
    let page = *reread.get_pages().get(&1).unwrap();
    let listed = annots(&reread, page);
    assert_eq!(listed.len(), 4, "each entry once: {listed:?}");
    let highlight = dict(&reread, listed[0]);
    assert_eq!(
        lopdf::decode_text_string(highlight.get(b"Contents").unwrap()).unwrap(),
        "Edited"
    );
    assert_eq!(
        highlight
            .get(b"XYZOtherEditorKey")
            .unwrap()
            .as_str()
            .unwrap(),
        b"kept"
    );
    let appearance = highlight
        .get(b"AP")
        .unwrap()
        .as_dict()
        .unwrap()
        .get(b"N")
        .unwrap()
        .as_reference()
        .unwrap();
    let before = lopdf::Document::load_mem(&original).unwrap();
    assert_eq!(
        reread
            .get_object(appearance)
            .unwrap()
            .as_stream()
            .unwrap()
            .content,
        before
            .get_object(thread.appearance)
            .unwrap()
            .as_stream()
            .unwrap()
            .content
    );
    assert_eq!(
        dict(&reread, listed[1])
            .get(b"Parent")
            .unwrap()
            .as_reference()
            .unwrap(),
        listed[0],
        "the popup still names its comment"
    );
    assert_eq!(
        dict(&reread, listed[2])
            .get(b"IRT")
            .unwrap()
            .as_reference()
            .unwrap(),
        listed[0],
        "and the reply its parent"
    );
}

#[test]
fn a_file_comment_moves_with_its_page() {
    let (original, _) = fixture(2, false);
    let (base, mut document) = open(&original);
    apply(
        &mut document,
        Command::MovePages {
            from: 1,
            count: 1,
            to: 0,
        },
    );

    let saved = save(&document, &base, &original);
    let (base, reopened) = open(&saved);
    let threads = comment_threads(&reopened, &base, &ImportedSourceRegistry::new());
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].root.page, 0);
    assert_eq!(threads[0].replies.len(), 1);
    let reread = lopdf::Document::load_mem(&saved).unwrap();
    let pages = reread.get_pages();
    assert_eq!(annots(&reread, pages[&1]).len(), 4);
    assert!(annots(&reread, pages[&2]).is_empty());
}

/// pdfium draws a file comment from its own dictionary, and no overlay
/// draws one, so the preview keeps it — until the session removes it.
#[test]
fn a_preview_keeps_the_files_comments_and_drops_the_ones_removed() {
    let (original, thread) = fixture(1, false);
    let (base, mut document) = open(&original);
    let previews = |document: &Document| -> Vec<Vec<ObjectId>> {
        [
            save_preview(input(document, &base, &original)).expect("preview"),
            session_preview(document, &base, Some(&original), ImportedSources::none())
                .expect("session preview"),
        ]
        .iter()
        .map(|bytes| annots(&lopdf::Document::load_mem(bytes).unwrap(), thread.page))
        .collect()
    };

    for listed in previews(&document) {
        assert_eq!(
            listed,
            vec![thread.highlight, thread.popup, thread.reply, thread.state]
        );
    }

    let removal =
        pdf_annotate::remove_comment_thread(&document.annotations, the_root(&document)).unwrap();
    apply(&mut document, removal);
    for listed in previews(&document) {
        assert!(listed.is_empty(), "{listed:?}");
    }
}

#[test]
fn a_save_refused_for_a_page_the_document_lacks_is_still_refused() {
    // Guard: lifting must not loosen the dangling-page check for session
    // annotations.
    let (original, _) = fixture(1, false);
    let (base, mut document) = open(&original);
    document.annotations.insert(pdf_annotate::highlight(
        pdf_document::AnnotationId(99),
        pdf_document::PageId(42),
        pdf_document::Rect {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
        },
        pdf_document::Color { r: 0, g: 0, b: 0 },
    ));
    assert!(matches!(
        save_document(input(&document, &base, &original)),
        Err(SaveError::InvalidSaveRequest(_))
    ));
}

/// An encrypted file's comment rewritten in place is written encrypted, the
/// way an incremental update writes any annotation of it.
#[test]
fn a_file_comment_of_an_encrypted_file_is_edited_in_place_and_reads_back() {
    use lopdf::encryption::crypt_filters::{Aes128CryptFilter, CryptFilter};
    use std::{collections::BTreeMap, sync::Arc};

    let (plain, thread) = fixture(1, false);
    let mut doc = lopdf::Document::load_mem(&plain).unwrap();
    let id = Object::string_literal("file-comments");
    doc.trailer.set("ID", vec![id.clone(), id]);
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes128CryptFilter);
    let state = lopdf::EncryptionState::try_from(lopdf::EncryptionVersion::V4 {
        document: &doc,
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: "owner",
        user_password: "user",
        permissions: lopdf::Permissions::all(),
    })
    .unwrap();
    doc.encrypt(&state).unwrap();
    let mut original = Vec::new();
    doc.save_to(&mut original).unwrap();

    let (base, security) = pdf_manip::open_document_from_bytes(&original, Some("user")).unwrap();
    let mut document = pdf_save::document_from_lopdf(&base, security).unwrap();
    let edit = pdf_annotate::edit_comment_text(&document, the_root(&document), "Edited", None)
        .unwrap()
        .unwrap();
    apply(&mut document, edit);

    let saved = save(&document, &base, &original);
    let tail = appended(&saved, &original);
    assert!(
        !tail.windows(6).any(|window| window == b"Edited"),
        "the new text is not written in the clear"
    );
    let (reopened, _) = pdf_manip::open_document_from_bytes(&saved, Some("user")).unwrap();
    let after = dict(reopened.as_lopdf(), thread.highlight);
    assert_eq!(
        lopdf::decode_text_string(after.get(b"Contents").unwrap()).unwrap(),
        "Edited"
    );
    assert_eq!(
        after.get(b"XYZOtherEditorKey").unwrap().as_str().unwrap(),
        b"kept"
    );
}

/// `original` reloaded, changed by `change` and saved again.
fn rewritten(original: &[u8], change: impl FnOnce(&mut lopdf::Document)) -> Vec<u8> {
    let mut doc = lopdf::Document::load_mem(original).unwrap();
    change(&mut doc);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

fn the_reply(document: &Document) -> pdf_document::AnnotationId {
    document
        .annotations
        .iter()
        .find(|annotation| matches!(annotation.kind, AnnotationKind::Reply { .. }))
        .expect("a lifted reply")
        .id
}

fn rect_of(dict: &Dictionary) -> Vec<f32> {
    dict.get(b"Rect")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_float().unwrap())
        .collect()
}

/// A reply the session adds to a file comment borrows the comment's
/// `/Rect`, as one to a session note does — never a zero box at the
/// page's corner, where a viewer listing it would place it.
#[test]
fn a_reply_to_a_file_comment_borrows_its_rect() {
    let (original, thread) = fixture(1, false);
    let (base, mut document) = open(&original);
    let mut ids = pdf_annotate::AnnotationIdCursor::for_document(&document);
    let reply = pdf_annotate::add_reply(
        &mut ids,
        &document.annotations,
        the_root(&document),
        "Thanks",
        CommentMeta::default(),
    )
    .unwrap();
    apply(&mut document, reply);

    let saved = save(&document, &base, &original);
    let reread = lopdf::Document::load_mem(&saved).unwrap();
    let listed = annots(&reread, thread.page);
    assert_eq!(
        rect_of(&dict(&reread, listed[4])),
        rect_of(&dict(&reread, thread.highlight))
    );
}

/// `/RC` is the rich text of `/Contents`, and Acrobat shows it in
/// preference: a retype that kept the old one would show the old words.
#[test]
fn retyping_a_file_comment_or_reply_drops_its_rich_text() {
    let (plain, thread) = fixture(1, false);
    let original = rewritten(&plain, |doc| {
        for id in [thread.highlight, thread.reply] {
            doc.get_dictionary_mut(id)
                .unwrap()
                .set("RC", Object::string_literal("<body><p>Old</p></body>"));
        }
    });
    let (base, mut document) = open(&original);
    for id in [the_root(&document), the_reply(&document)] {
        let edit = pdf_annotate::edit_comment_text(&document, id, "Edited", None)
            .unwrap()
            .unwrap();
        apply(&mut document, edit);
    }

    let saved = save(&document, &base, &original);
    let reread = lopdf::Document::load_mem(&saved).unwrap();
    for id in [thread.highlight, thread.reply] {
        let after = dict(&reread, id);
        assert!(after.get(b"RC").is_err(), "{id:?} kept its stale /RC");
        assert_eq!(
            lopdf::decode_text_string(after.get(b"Contents").unwrap()).unwrap(),
            "Edited"
        );
    }
}

/// A free-text reply draws its words with its own `/AP`, which a lifted
/// one keeps: retyping only `/Contents` would leave the page unchanged.
#[test]
fn a_free_text_reply_the_file_carried_is_not_retyped() {
    let (plain, thread) = fixture(1, false);
    let original = rewritten(&plain, |doc| {
        doc.get_dictionary_mut(thread.reply)
            .unwrap()
            .set("Subtype", "FreeText");
    });
    let (_, document) = open(&original);

    assert!(matches!(
        pdf_annotate::edit_comment_text(&document, the_reply(&document), "New", None),
        Err(pdf_annotate::AnnotateError::UnsupportedOperation(_))
    ));
}

/// RES-1: a `/Popup` naming something that is not the removed comment's
/// own pop-up — another comment the model still holds, an annotation of
/// another subtype, a pop-up of someone else — stays in `/Annots`.
#[test]
fn removing_a_file_comment_keeps_a_popup_target_it_does_not_own() {
    let (plain, thread) = fixture(1, false);
    let mut other = (0, 0);
    let mut link = (0, 0);
    let mut foreign_popup = (0, 0);
    let original = rewritten(&plain, |doc| {
        let rect = || -> Object { vec![10.into(), 10.into(), 20.into(), 20.into()].into() };
        other = doc.add_object(dictionary! {
            "Type" => "Annot",
            "Subtype" => "Text",
            "Rect" => rect(),
            "Contents" => Object::string_literal("Another thread"),
        });
        link = doc.add_object(dictionary! {
            "Type" => "Annot",
            "Subtype" => "Link",
            "Rect" => rect(),
        });
        foreign_popup = doc.add_object(dictionary! {
            "Type" => "Annot",
            "Subtype" => "Popup",
            "Rect" => rect(),
            "Parent" => other,
        });
        // The root's own popup goes; each malformed `/Popup` below names
        // something it does not own.
        doc.get_dictionary_mut(thread.reply)
            .unwrap()
            .set("Popup", Object::Reference(other));
        doc.get_dictionary_mut(thread.state)
            .unwrap()
            .set("Popup", Object::Reference(link));
        let highlight = doc.get_dictionary_mut(thread.highlight).unwrap();
        highlight.set("Popup", Object::Reference(foreign_popup));
        let page = doc.get_dictionary_mut(thread.page).unwrap();
        let mut listed = page.get(b"Annots").unwrap().as_array().unwrap().clone();
        listed.extend([other, link, foreign_popup].map(Object::Reference));
        page.set("Annots", listed);
    });
    let (base, mut document) = open(&original);
    let root = document
        .annotations
        .iter()
        .find(|annotation| {
            matches!(&annotation.kind, AnnotationKind::FileComment { contents, .. } if contents == "Is this current?")
        })
        .unwrap()
        .id;
    let removal = pdf_annotate::remove_comment_thread(&document.annotations, root).unwrap();
    apply(&mut document, removal);

    let saved = save(&document, &base, &original);
    let reread = lopdf::Document::load_mem(&saved).unwrap();
    assert_eq!(
        annots(&reread, thread.page),
        vec![other, link, foreign_popup],
        "only the removed thread and its own popup left"
    );
}

/// The fixture's thread listed on page 1 as well as on page 2 (where it
/// is listed twice).
fn listed_on_two_pages() -> (Vec<u8>, Thread, ObjectId) {
    let (plain, thread) = fixture(2, false);
    let mut first = (0, 0);
    let original = rewritten(&plain, |doc| {
        first = *doc.get_pages().get(&1).unwrap();
        let listed = doc
            .get_dictionary(thread.page)
            .unwrap()
            .get(b"Annots")
            .unwrap()
            .clone();
        doc.get_dictionary_mut(first)
            .unwrap()
            .set("Annots", listed.clone());
        let mut twice = listed.as_array().unwrap().clone();
        twice.push(Object::Reference(thread.highlight));
        doc.get_dictionary_mut(thread.page)
            .unwrap()
            .set("Annots", twice);
    });
    (original, thread, first)
}

/// RES-2: an annotation object listed twice, or on two pages, is lifted
/// once — where it is first listed — and removing it takes it off every
/// page that lists it.
#[test]
fn an_annotation_listed_twice_is_lifted_once_and_removed_everywhere() {
    let (original, thread, first) = listed_on_two_pages();
    let (base, mut document) = open(&original);

    assert_eq!(document.annotations.len(), 3, "root, reply and state, once");
    assert!(document
        .annotations
        .iter()
        .all(|annotation| annotation.page == document.pages[0].id));
    let registry = ImportedSourceRegistry::new();
    assert_eq!(comment_threads(&document, &base, &registry).len(), 1);
    let listed: Vec<_> = pdf_save::comments(&document, &base, &registry)
        .into_iter()
        .filter(|comment| comment.contents == "Is this current?")
        .collect();
    assert_eq!(listed.len(), 1, "{listed:#?}");

    let untouched = save(&document, &base, &original);
    appended(&untouched, &original);

    let removal =
        pdf_annotate::remove_comment_thread(&document.annotations, the_root(&document)).unwrap();
    apply(&mut document, removal);
    let saved = save(&document, &base, &original);
    let reread = lopdf::Document::load_mem(&saved).unwrap();
    assert!(annots(&reread, first).is_empty());
    assert!(annots(&reread, thread.page).is_empty());
}

/// RES-3: an `/Annots` entry naming an object that is itself only a
/// reference is not lifted — a save writes a lifted comment back into its
/// own object — and stays read-only, read from the file.
#[test]
fn an_annots_entry_naming_a_reference_is_read_only_and_saves_still_work() {
    let (plain, thread) = fixture(1, false);
    let original = rewritten(&plain, |doc| {
        let target = doc.add_object(dictionary! {
            "Type" => "Annot",
            "Subtype" => "Text",
            "Rect" => vec![10.into(), 10.into(), 20.into(), 20.into()],
            "Contents" => Object::string_literal("Behind a reference"),
        });
        let indirection = doc.add_object(Object::Reference(target));
        let page = doc.get_dictionary_mut(thread.page).unwrap();
        let mut listed = page.get(b"Annots").unwrap().as_array().unwrap().clone();
        listed.push(Object::Reference(indirection));
        page.set("Annots", listed);
    });
    let (base, mut document) = open(&original);
    assert_eq!(document.annotations.len(), 3, "the thread, not the entry");
    let threads = comment_threads(&document, &base, &ImportedSourceRegistry::new());
    let indirect = threads
        .iter()
        .find(|thread| thread.root.contents == "Behind a reference")
        .expect("still listed");
    assert_eq!(indirect.root.annotation, None);

    let edit = pdf_annotate::edit_comment_text(&document, the_root(&document), "Edited", None)
        .unwrap()
        .unwrap();
    apply(&mut document, edit);
    save(&document, &base, &original);
    save_preview(input(&document, &base, &original)).expect("preview");
}

/// RES-4: a page whose `/Annots` is not an array never stopped a preview,
/// and a removed file comment on another page must not make it start.
#[test]
fn a_preview_tolerates_a_malformed_annots_on_another_page() {
    let (plain, thread) = fixture(2, false);
    let original = rewritten(&plain, |doc| {
        let first = *doc.get_pages().get(&1).unwrap();
        doc.get_dictionary_mut(first)
            .unwrap()
            .set("Annots", Object::Integer(7));
    });
    let (base, mut document) = open(&original);
    let removal =
        pdf_annotate::remove_comment_thread(&document.annotations, the_root(&document)).unwrap();
    apply(&mut document, removal);

    let preview = save_preview(input(&document, &base, &original)).expect("preview");
    let reread = lopdf::Document::load_mem(&preview).unwrap();
    assert!(annots(&reread, thread.page).is_empty());
    // A real save still refuses the malformed page, as it always did.
    assert!(matches!(
        save_document(input(&document, &base, &original)),
        Err(SaveError::InvalidSaveRequest(_))
    ));
}

/// The fixture certified with DocMDP permission `p`.
fn certified(p: i64) -> (Vec<u8>, Thread) {
    let (plain, thread) = fixture(1, false);
    let original = rewritten(&plain, |doc| {
        let signature = doc.add_object(dictionary! {
            "Type" => "Sig",
            "Filter" => "Adobe.PPKLite",
            "SubFilter" => "adbe.pkcs7.detached",
            "Reference" => vec![Object::Dictionary(dictionary! {
                "Type" => "SigRef",
                "TransformMethod" => "DocMDP",
                "TransformParams" => dictionary! { "Type" => "TransformParams", "P" => p, "V" => "1.2" },
            })],
        });
        let root = doc.trailer.get(b"Root").unwrap().as_reference().unwrap();
        doc.get_dictionary_mut(root)
            .unwrap()
            .set("Perms", dictionary! { "DocMDP" => signature });
    });
    (original, thread)
}

/// Item 6: a certification that permits no annotation changes (DocMDP
/// `/P` 1 or 2) refuses editing or removing a comment the file carries;
/// `/P` 3 permits it, and a session note is not the file's.
#[test]
fn a_certified_file_refuses_editing_its_comments_unless_docmdp_permits_annotations() {
    for p in [1, 2] {
        let (original, _) = certified(p);
        let (_, document) = open(&original);
        let root = the_root(&document);
        let removal = pdf_annotate::remove_comment_thread(&document.annotations, root).unwrap();
        assert_eq!(
            pdf_save::check_file_comment_edit(&document, &removal),
            Err(pdf_save::EditRefusal::CertifiedDocument),
            "P {p}"
        );
        let edit = pdf_annotate::edit_comment_text(&document, root, "Edited", None)
            .unwrap()
            .unwrap();
        assert_eq!(
            pdf_save::check_file_comment_edit(&document, &edit),
            Err(pdf_save::EditRefusal::CertifiedDocument)
        );
        let note = Command::AddAnnotation(pdf_annotate::highlight(
            pdf_document::AnnotationId(99),
            document.pages[0].id,
            pdf_document::Rect {
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 1.0,
            },
            pdf_document::Color { r: 0, g: 0, b: 0 },
        ));
        assert_eq!(pdf_save::check_file_comment_edit(&document, &note), Ok(()));
    }

    let (original, _) = certified(3);
    let (_, document) = open(&original);
    let removal =
        pdf_annotate::remove_comment_thread(&document.annotations, the_root(&document)).unwrap();
    assert_eq!(
        pdf_save::check_file_comment_edit(&document, &removal),
        Ok(())
    );

    let (original, _) = fixture(1, true);
    let (_, document) = open(&original);
    let removal =
        pdf_annotate::remove_comment_thread(&document.annotations, the_root(&document)).unwrap();
    assert_eq!(
        pdf_save::check_file_comment_edit(&document, &removal),
        Ok(()),
        "an approval signature is no certification"
    );
}

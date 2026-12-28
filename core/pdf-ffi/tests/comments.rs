//! Comment interoperability is a bytes contract: the opened file's comments
//! are lifted with ids (inline and imported ones stay read-only), pending
//! notes survive save/reopen, and repeated saves never duplicate them.

use lopdf::{dictionary, Object, StringFormat};
use pdf_ffi::{
    apply_edit, import_pdf, open_from_bytes, redo, save_to_bytes, undo, FfiCommentThread,
    FfiEditCommand, FfiRect, FfiSaveIntent, FfiSignatureAcknowledgement,
};

fn fixture() -> Vec<u8> {
    let mut doc = gen_fixtures::build_multi_page_document(2, "comments");
    let pages: Vec<_> = doc.get_pages().into_values().collect();
    let text = doc.add_object(pdf_manip::pdf_text_string_object(
        "  Revisión — 日本語\rSecond line  ",
    ));
    let note = doc.add_object(dictionary! {
        "Subtype" => "Text", "Rect" => vec![40.into(), 60.into(), 10.into(), 20.into()],
        "Contents" => text, "T" => pdf_manip::pdf_text_string_object("Zoë"),
        "M" => Object::string_literal("D:20261008123000+02'00'"),
    });
    let highlight = dictionary! {
        "Subtype" => "Highlight", "Rect" => vec![1.into(), 2.into(), 30.into(), 40.into()],
        // 0x80 is a bullet in PDFDocEncoding, not the Latin-1 control.
        "Contents" => Object::String(vec![0x80, b' ', b'A'], StringFormat::Literal),
        "CreationDate" => Object::string_literal("D:20261008"),
        "C" => vec![0.into(), 0.into(), 1.into()],
    };
    let cycle = doc.new_object_id();
    doc.objects.insert(cycle, Object::Reference(cycle));
    let annots = doc.add_object(Object::Array(vec![Object::Reference(note), Object::Dictionary(highlight),
        Object::Reference(cycle), Object::Dictionary(dictionary! { "Subtype" => "Text", "Contents" => Object::string_literal("broken") }),
        Object::Dictionary(dictionary! { "Subtype" => "Popup", "Rect" => vec![0.into(), 0.into(), 10.into(), 10.into()], "Contents" => Object::string_literal("not a comment") }),
        Object::Dictionary(dictionary! { "Subtype" => "Widget", "Rect" => vec![0.into(), 0.into(), 10.into(), 10.into()], "Contents" => Object::string_literal("not a comment") }),
    ]));
    doc.get_dictionary_mut(pages[0])
        .unwrap()
        .set("Annots", annots);
    doc.get_dictionary_mut(pages[1]).unwrap().set("Annots", vec![Object::Dictionary(dictionary! {
        "Subtype" => "Ink", "Rect" => vec![100.into(), 100.into(), 110.into(), 120.into()],
        "Contents" => Object::String(b"\xEF\xBB\xBFUTF-8 comment".to_vec(), StringFormat::Literal),
    })]);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

/// Each comment's annotation id.
fn ids(comments: &[pdf_ffi::FfiComment]) -> Vec<Option<u64>> {
    comments
        .iter()
        .map(|comment| comment.annotation_id)
        .collect()
}

/// `comments` without their ids: a reopened file lifts its comments under
/// ids of its own.
fn without_ids(mut comments: Vec<pdf_ffi::FfiComment>) -> Vec<pdf_ffi::FfiComment> {
    for comment in &mut comments {
        comment.annotation_id = None;
    }
    comments
}

fn save(handle: &pdf_ffi::DocumentHandle) -> Vec<u8> {
    save_to_bytes(
        handle,
        FfiSaveIntent::Default,
        FfiSignatureAcknowledgement::Unacknowledged,
    )
    .unwrap()
}

#[test]
fn saved_comments_are_readable_when_annotation_and_copy_permissions_are_withheld() {
    use lopdf::encryption::crypt_filters::{Aes128CryptFilter, CryptFilter};
    use std::{collections::BTreeMap, sync::Arc};
    let mut doc = lopdf::Document::load_mem(&fixture()).unwrap();
    doc.reference_table.cross_reference_type = lopdf::xref::XrefType::CrossReferenceTable;
    let id = Object::string_literal("comment-permissions");
    doc.trailer.set("ID", vec![id.clone(), id]);
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes128CryptFilter);
    let state = lopdf::EncryptionState::try_from(lopdf::EncryptionVersion::V4 {
        document: &doc,
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: "comments-owner",
        user_password: "comments-user",
        permissions: lopdf::Permissions::PRINTABLE,
    })
    .unwrap();
    doc.encrypt(&state).unwrap();
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    let handle = open_from_bytes(bytes, Some("comments-user".into())).unwrap();
    assert!(!handle.annotation_editing_allowed());
    assert!(matches!(
        pdf_ffi::flattened_copy(&handle),
        Err(pdf_ffi::FfiError::UnsupportedOperation { .. })
    ));
    assert!(!handle.text_extraction_allowed());
    assert_eq!(
        handle.comments(),
        open_from_bytes(fixture(), None).unwrap().comments()
    );
    assert!(!handle.can_undo());
}

#[test]
fn reads_external_comments_metadata_encodings_and_indirect_arrays_without_editing() {
    let handle = open_from_bytes(fixture(), None).unwrap();
    let comments = handle.comments();
    let text: Vec<_> = comments
        .iter()
        .map(|c| (c.page, c.contents.as_str()))
        .collect();
    assert_eq!(
        text,
        vec![
            (0, "  Revisión — 日本語\rSecond line  "),
            (0, "• A"),
            (1, "UTF-8 comment")
        ]
    );
    assert_eq!(comments[0].author.as_deref(), Some("Zoë"));
    assert_eq!(comments[0].date.as_deref(), Some("D:20261008123000+02'00'"));
    assert_eq!(comments[1].date.as_deref(), Some("D:20261008"));
    assert_eq!(
        ids(&comments),
        vec![Some(0), None, None],
        "the note object is lifted; comments written inline stay read-only"
    );
    assert!(comments[1..].iter().all(|c| c.author.is_none()));
    assert!(comments[2].date.is_none());
    assert_eq!(
        comments[0].rect,
        FfiRect {
            x: 10.0,
            y: 20.0,
            width: 30.0,
            height: 40.0
        }
    );
    assert!(handle.annotations().is_empty());
    assert!(!handle.can_undo());
}

#[test]
fn pending_note_roundtrips_through_pdf_bytes_once_and_retains_unicode() {
    let handle = open_from_bytes(fixture(), None).unwrap();
    apply_edit(
        &handle,
        FfiEditCommand::AddTextNote {
            page: 0,
            rect: handle.comments()[0].rect,
            contents: "Linux → Windows → Android 📝".into(),
        },
    )
    .unwrap();
    let pending = handle.comments();
    assert_eq!(pending.len(), 4);
    assert_eq!(
        pending[2].annotation_id,
        Some(1),
        "past the id the file's note was lifted under"
    );
    for bytes in [save(&handle), save(&handle)] {
        let reopened = open_from_bytes(bytes, None).unwrap();
        let saved = reopened.comments();
        assert_eq!(saved.len(), 4);
        assert_eq!(saved[2].contents, pending[2].contents);
        assert_eq!(ids(&saved), vec![Some(0), None, Some(1), None]);
        assert!(
            reopened.annotations().is_empty(),
            "a lifted comment is drawn by the page render, not offered to an overlay"
        );
        let twice = open_from_bytes(save(&reopened), None).unwrap();
        assert_eq!(twice.comments(), saved);
    }
    assert!(undo(&handle));
    assert_eq!(handle.comments().len(), 3);
    assert!(redo(&handle));
    assert_eq!(handle.comments(), pending);
}

#[test]
fn comments_follow_reorder_remove_undo_and_imported_page_origins() {
    let handle = open_from_bytes(fixture(), None).unwrap();
    apply_edit(
        &handle,
        FfiEditCommand::MovePages {
            from: 0,
            count: 1,
            to: 1,
        },
    )
    .unwrap();
    assert_eq!(
        handle
            .comments()
            .iter()
            .map(|comment| (comment.page, comment.contents.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (0, "UTF-8 comment"),
            (1, "  Revisión — 日本語\rSecond line  "),
            (1, "• A")
        ]
    );
    apply_edit(&handle, FfiEditCommand::RemovePage { index: 1 }).unwrap();
    assert_eq!(handle.comments().len(), 1);
    assert!(undo(&handle));
    assert_eq!(handle.comments().len(), 3);
    let mut source = lopdf::Document::load_mem(&fixture()).unwrap();
    let page = source.get_pages()[&1];
    let annots = source
        .get_dictionary(page)
        .unwrap()
        .get(b"Annots")
        .unwrap()
        .as_reference()
        .unwrap();
    // Import intentionally refuses inline Widgets; this fixture's Widget
    // only exercises comment filtering, not the form import contract.
    source
        .get_object_mut(annots)
        .unwrap()
        .as_array_mut()
        .unwrap()
        .pop();
    let mut bytes = Vec::new();
    source.save_to(&mut bytes).unwrap();
    import_pdf(&handle, bytes, None, 2).unwrap();
    assert_eq!(
        handle
            .comments()
            .iter()
            .map(|comment| comment.page)
            .collect::<Vec<_>>(),
        vec![0, 1, 1, 2, 2, 3]
    );
    let reopened = open_from_bytes(save(&handle), None).unwrap();
    assert_eq!(
        without_ids(reopened.comments()),
        without_ids(handle.comments())
    );
}

/// `fixture()` certified with DocMDP permission `p`.
fn certified(p: i64) -> Vec<u8> {
    let mut doc = lopdf::Document::load_mem(&fixture()).unwrap();
    let signature = doc.add_object(dictionary! {
        "Type" => "Sig",
        "Reference" => vec![Object::Dictionary(dictionary! {
            "Type" => "SigRef",
            "TransformMethod" => "DocMDP",
            "TransformParams" => dictionary! { "P" => p },
        })],
    });
    let root = doc.trailer.get(b"Root").unwrap().as_reference().unwrap();
    doc.get_dictionary_mut(root)
        .unwrap()
        .set("Perms", dictionary! { "DocMDP" => signature });
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

/// A certification that permits no annotation change refuses removing a
/// comment the file carries, with the gate's own message; `/P` 3 permits it.
#[test]
fn a_certified_file_refuses_removing_its_comments_unless_docmdp_permits_annotations() {
    let handle = open_from_bytes(certified(2), None).unwrap();
    let id = handle.comments()[0].annotation_id.expect("lifted");
    let refused = apply_edit(
        &handle,
        FfiEditCommand::RemoveAnnotation { annotation_id: id },
    );
    assert!(
        matches!(
            &refused,
            Err(pdf_ffi::FfiError::UnsupportedOperation { detail })
                if *detail == pdf_save::EditRefusal::CertifiedDocument.to_string()
        ),
        "{refused:?}"
    );
    assert_eq!(handle.comments()[0].annotation_id, Some(id), "still there");

    let handle = open_from_bytes(certified(3), None).unwrap();
    let id = handle.comments()[0].annotation_id.expect("lifted");
    apply_edit(
        &handle,
        FfiEditCommand::RemoveAnnotation { annotation_id: id },
    )
    .unwrap();
}

/// Threads go together as one step, the locked ones stay, and a comment the
/// file is certified to keep refuses the step and says so beforehand.
#[test]
fn threads_are_removed_together_but_for_the_locked_ones() {
    let handle = open_from_bytes(certified(2), None).unwrap();
    for x in [10.0, 40.0, 70.0] {
        let rect = FfiRect {
            x,
            y: 10.0,
            width: 20.0,
            height: 20.0,
        };
        let contents = x.to_string();
        apply_edit(
            &handle,
            FfiEditCommand::AddTextNote {
                page: 0,
                rect,
                contents,
            },
        )
        .unwrap();
    }
    let ids = |certified| -> Vec<u64> {
        let threads = handle.comment_threads().into_iter();
        threads
            .filter(|thread| thread.certified == certified)
            .filter_map(|thread| thread.root.annotation_id)
            .collect()
    };
    let (of_the_file, own) = (ids(true), ids(false));
    assert_eq!((of_the_file.is_empty(), own.len()), (false, 3));
    let remove = |annotation_ids: &[u64]| {
        let annotation_ids = annotation_ids.to_vec();
        apply_edit(
            &handle,
            FfiEditCommand::RemoveCommentThreads { annotation_ids },
        )
    };

    apply_edit(
        &handle,
        FfiEditCommand::AddCommentReply {
            annotation_id: own[0],
            contents: "goes too".into(),
        },
    )
    .unwrap();
    apply_edit(
        &handle,
        FfiEditCommand::SetCommentLocked {
            annotation_id: own[1],
            locked: true,
        },
    )
    .unwrap();
    assert!(remove(&[own[0], of_the_file[0]]).is_err());
    assert_eq!(ids(false), own, "a refused step removes nothing");
    remove(&own).unwrap();
    assert_eq!(ids(false), [own[1]]);
    remove(&[own[1]]).unwrap();
    assert!(undo(&handle));
    assert_eq!(ids(false), own, "one step, and the locked alone was none");
    assert_eq!(ids(true), of_the_file);
}

/// A page renders without the annotations the file carries when asked to, as
/// a whole and in tiles, and only for that render.
#[test]
fn a_page_renders_without_its_annotations() {
    let handle = open_from_bytes(fixture(), None).unwrap();
    let render = |hide_annotations| {
        let options = pdf_ffi::FfiRenderOptions {
            hide_annotations,
            ..Default::default()
        };
        let page = pdf_ffi::render_page(&handle, 0, 72, options).unwrap();
        let tile = pdf_ffi::FfiRenderTile {
            left_px: 0,
            top_px: 0,
            width_px: page.width().unwrap(),
            height_px: page.height().unwrap(),
        };
        let tiles = pdf_ffi::render_page_tiles(&handle, 0, 72, vec![tile], options).unwrap();
        (page.get_pixels().unwrap(), tiles[0].get_pixels().unwrap())
    };
    let (shown, hidden) = (render(false), render(true));
    assert!(shown.0 != hidden.0, "the page kept its annotations");
    assert!(shown.1 != hidden.1, "the tile kept its annotations");
    assert!(render(false) == shown, "hiding outlived its render");
}

/// The copy holds the file's annotations and the unsaved ones as page
/// content, and the open document keeps them all.
#[test]
fn a_flattened_copy_draws_the_annotations_and_leaves_the_document_alone() {
    let handle = open_from_bytes(fixture(), None).unwrap();
    let rect = handle.comments()[0].rect;
    let contents = "unsaved".into();
    apply_edit(
        &handle,
        FfiEditCommand::AddTextNote {
            page: 0,
            rect,
            contents,
        },
    )
    .unwrap();
    let before = handle.comments();

    let copy = pdf_ffi::flattened_copy(&handle).unwrap();

    // Both notes and the highlight. The ink has no strokes to draw, and the
    // broken note, which no list shows, has no place on the page.
    assert_eq!(
        (copy.flattened, copy.kept_without_appearance, copy.signed),
        (3, 2, false)
    );
    let left = open_from_bytes(copy.bytes, None).unwrap().comments();
    let left: Vec<_> = left.iter().map(|it| it.contents.as_str()).collect();
    assert_eq!(left, ["UTF-8 comment"]);
    assert_eq!(handle.comments(), before);
    assert!(undo(&handle), "the note is still the last step");
}

fn only_thread(handle: &pdf_ffi::DocumentHandle) -> FfiCommentThread {
    let mut threads = handle.comment_threads();
    assert_eq!(threads.len(), 1);
    threads.remove(0)
}

/// A session note's thread through every change a comment card offers, each
/// one undo step, and into the saved file.
#[test]
fn a_thread_is_replied_to_resolved_retyped_locked_and_saved() {
    let mut blank = gen_fixtures::build_multi_page_document(1, "thread");
    let mut bytes = Vec::new();
    blank.save_to(&mut bytes).unwrap();
    let handle = open_from_bytes(bytes, None).unwrap();
    let edit = |command| apply_edit(&handle, command);
    edit(FfiEditCommand::AddTextNote {
        page: 0,
        rect: FfiRect {
            x: 10.0,
            y: 10.0,
            width: 20.0,
            height: 20.0,
        },
        contents: "question".into(),
    })
    .unwrap();
    let thread = only_thread(&handle);
    let id = thread.root.annotation_id.unwrap();
    assert_eq!(
        (
            thread.root.contents.as_str(),
            thread.resolved,
            thread.locked
        ),
        ("question", false, false)
    );
    assert!(thread.root.text_editable && thread.replies.is_empty());

    let set_resolved = |resolved| FfiEditCommand::SetCommentResolved {
        annotation_id: id,
        resolved,
    };
    let set_locked = |locked| FfiEditCommand::SetCommentLocked {
        annotation_id: id,
        locked,
    };
    let reply = FfiEditCommand::AddCommentReply {
        annotation_id: id,
        contents: "answer".into(),
    };
    edit(reply.clone()).unwrap();
    let reply_id = only_thread(&handle).replies[0].annotation_id.unwrap();
    let retype = |annotation_id, contents: &str| FfiEditCommand::SetCommentText {
        annotation_id,
        contents: contents.into(),
    };
    edit(retype(reply_id, "better answer")).unwrap();
    edit(set_resolved(false)).unwrap();
    assert!(undo(&handle));
    let reply_text = || only_thread(&handle).replies[0].contents.clone();
    assert_eq!(
        reply_text(),
        "answer",
        "reopening an open thread is no step"
    );
    assert!(redo(&handle));
    edit(set_resolved(true)).unwrap();
    assert!(only_thread(&handle).resolved);
    edit(set_resolved(false)).unwrap();
    assert!(!only_thread(&handle).resolved);
    assert!(undo(&handle));
    assert!(only_thread(&handle).resolved, "reopening is one step");

    edit(set_locked(true)).unwrap();
    let before = only_thread(&handle);
    assert!(before.locked);
    let removal = FfiEditCommand::RemoveAnnotation { annotation_id: id };
    for refused in [
        reply,
        set_resolved(false),
        retype(id, "x"),
        retype(reply_id, "x"),
        removal,
    ] {
        assert!(edit(refused.clone()).is_err(), "{refused:?}");
    }
    assert_eq!(only_thread(&handle), before);

    let saved = open_from_bytes(save(&handle), None).unwrap();
    let thread = only_thread(&saved);
    assert_eq!(thread.root.contents, "question");
    assert_eq!(thread.replies.len(), 1);
    assert_eq!(thread.replies[0].contents, "better answer");
    assert!(thread.resolved && thread.locked);

    // Asking for what is already so records nothing to undo.
    edit(set_locked(true)).unwrap();
    assert!(undo(&handle));
    assert!(!only_thread(&handle).locked);
}

/// The opened file's comments: one with an object of its own can be answered
/// and retyped, one written inline is read-only.
#[test]
fn a_file_comment_is_a_thread_that_says_whether_it_can_be_edited() {
    let handle = open_from_bytes(fixture(), None).unwrap();
    let threads = handle.comment_threads();
    let note = threads
        .iter()
        .find(|thread| thread.root.author.as_deref() == Some("Zoë"))
        .expect("the note");
    assert_eq!(note.root.date.as_deref(), Some("D:20261008123000+02'00'"));
    assert!(note.root.text_editable);
    let inline = threads
        .iter()
        .find(|thread| thread.root.annotation_id.is_none())
        .expect("an inline comment");
    assert!(!inline.root.text_editable);
    assert_eq!(
        (note.subtype.as_str(), inline.subtype.as_str()),
        ("Text", "Highlight")
    );
    let blue = pdf_ffi::FfiColor { r: 0, g: 0, b: 255 };
    assert_eq!((note.color, inline.color), (None, Some(blue)));

    let annotation_id = note.root.annotation_id.unwrap();
    let contents = "reply".to_string();
    apply_edit(
        &handle,
        FfiEditCommand::AddCommentReply {
            annotation_id,
            contents,
        },
    )
    .unwrap();
    let answered = handle
        .comment_threads()
        .into_iter()
        .find(|thread| thread.root.annotation_id == Some(annotation_id))
        .unwrap();
    assert_eq!(answered.replies[0].contents, "reply");
}

/// A reply the file wrote as a text box, or locked on its own, refuses a new
/// text, and says so beforehand.
#[test]
fn a_reply_the_file_does_not_let_change_says_so() {
    let mut doc = gen_fixtures::build_multi_page_document(1, "replies");
    let page = *doc.get_pages().get(&1).unwrap();
    let comment = |subtype: &str, text: &str| {
        let subtype = Object::Name(subtype.into());
        dictionary! {
            "Subtype" => subtype, "Contents" => Object::string_literal(text),
            "Rect" => vec![10.into(), 10.into(), 30.into(), 30.into()],
        }
    };
    let root = doc.add_object(comment("Text", "root"));
    let mut annots = vec![Object::Reference(root)];
    for (subtype, text, flags) in [
        ("Text", "plain", 0),
        ("FreeText", "box", 0),
        ("Text", "locked", 128),
    ] {
        let mut reply = comment(subtype, text);
        reply.set("IRT", Object::Reference(root));
        reply.set("F", flags);
        annots.push(Object::Reference(doc.add_object(reply)));
    }
    doc.get_dictionary_mut(page).unwrap().set("Annots", annots);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();

    let handle = open_from_bytes(bytes, None).unwrap();
    let thread = only_thread(&handle);
    assert!(!thread.locked && thread.root.text_editable);
    let editable: Vec<_> = thread
        .replies
        .iter()
        .map(|reply| (reply.contents.as_str(), reply.text_editable))
        .collect();
    assert_eq!(
        editable,
        [("plain", true), ("box", false), ("locked", false)]
    );
    for reply in &thread.replies {
        let retype = FfiEditCommand::SetCommentText {
            annotation_id: reply.annotation_id.unwrap(),
            contents: "new".into(),
        };
        assert_eq!(apply_edit(&handle, retype).is_ok(), reply.text_editable);
    }
}

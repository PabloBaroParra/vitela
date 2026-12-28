use super::*;
use crate::error::ErrorKind;
use crate::model::{pdfs, AnnotationEdit, PageEdit};
use pdf_annotate::NewAnnotation;
use pdf_document::Rect;
use pdf_manip::OpenCredentials;
use pdf_save::CommentThread;

fn open(bytes: &[u8]) -> DocumentModel {
    DocumentModel::open(bytes, &OpenCredentials::NoPassword).expect("opens")
}

/// Ana's highlight (id 0) with Ben's reply, completed, on page 1 and a note
/// of the session's on page 2.
fn reviewed() -> (DocumentModel, u32) {
    let mut model = open(&pdfs::reviewed_document(&["one", "two"]));
    let rect = Rect {
        x: 72.0,
        y: 690.0,
        width: 20.0,
        height: 20.0,
    };
    let annotation = NewAnnotation::TextNote {
        rect,
        contents: "Mine".to_string(),
    };
    let added = model
        .apply_annotation_edit(AnnotationEdit::Add {
            page: 1,
            annotation,
        })
        .unwrap();
    (model, added.unwrap())
}

fn threads(model: &DocumentModel) -> Vec<CommentThread> {
    let listed = model.comment_threads().into_iter();
    listed.map(|listed| listed.thread).collect()
}

/// Text, replies and whether it is resolved, of each thread.
fn talk(model: &DocumentModel) -> Vec<(String, Vec<String>, bool)> {
    let text = |comment: ThreadComment| comment.contents;
    threads(model)
        .into_iter()
        .map(|thread| {
            let resolved = thread.state.is_some_and(|state| state.status.is_resolved());
            let replies = thread.replies.into_iter().map(text).collect();
            (thread.root.contents, replies, resolved)
        })
        .collect()
}

fn reply(id: u32, contents: &str) -> CommentEdit {
    let contents = contents.to_string();
    CommentEdit::Reply { id, contents }
}

fn retype(id: u32, contents: &str) -> CommentEdit {
    let contents = contents.to_string();
    CommentEdit::SetText { id, contents }
}

fn resolve(id: u32, resolved: bool) -> CommentEdit {
    CommentEdit::SetResolved { id, resolved }
}

fn every(id: u32) -> [CommentEdit; 4] {
    let removal = CommentEdit::RemoveThread { id };
    [reply(id, "x"), resolve(id, false), retype(id, "x"), removal]
}

fn file_id(model: &DocumentModel) -> u32 {
    threads(model)[0].root.annotation.expect("lifted").0 as u32
}

#[test]
fn a_file_comment_and_a_session_note_take_every_change_and_keep_it_once_saved() {
    let (mut model, mine) = reviewed();
    let long = format!("First line\nsecond line\n\n{}", "word ".repeat(400));
    for id in [file_id(&model), mine] {
        model.apply_comment_edit(reply(id, &long)).unwrap();
        model.apply_comment_edit(retype(id, "Ñandú\n日本")).unwrap();
        model.apply_comment_edit(resolve(id, false)).unwrap();
        model.apply_comment_edit(resolve(id, true)).unwrap();
    }
    let changed = talk(&model);
    let text = "Ñandú\n日本".to_string();
    assert_eq!(
        changed,
        [
            (text.clone(), vec!["Fixed".to_string(), long.clone()], true),
            (text, vec![long], true),
        ]
    );
    let saved = open(&model.save_to_bytes(false).unwrap());
    assert_eq!(talk(&saved), changed);
    let root = &threads(&saved)[0].root;
    assert_eq!(root.meta.author.as_deref(), Some("Ana"), "still hers");
    let mine = &threads(&saved)[0].replies[1].meta;
    assert_eq!(
        (&mine.author, mine.created, mine.modified),
        (&None, None, None)
    );
}

#[test]
fn each_change_is_one_step_and_what_is_already_so_is_none() {
    let (mut model, mine) = reviewed();
    let file = file_id(&model);
    let before = talk(&model);
    model.apply_comment_edit(resolve(file, true)).unwrap();
    model.apply_comment_edit(resolve(mine, false)).unwrap();
    model.apply_comment_edit(retype(mine, "Mine")).unwrap();
    for edit in every(file) {
        model.apply_comment_edit(edit.clone()).unwrap();
        assert_ne!(talk(&model), before, "{edit:?}");
        assert!(model.undo());
        assert_eq!(talk(&model), before, "{edit:?}");
    }
    assert!(model.undo(), "the note itself");
    assert!(!model.undo());
}

/// pdfium draws the file's own comments: the pages have to be drawn again
/// when one goes, and when its undo brings it back.
#[test]
fn deleting_a_file_thread_takes_its_replies_and_repaints_the_pages() {
    let (mut model, _) = reviewed();
    let id = file_id(&model);
    model.apply_comment_edit(reply(id, "x")).unwrap();
    assert_eq!((model.preview_stale(), model.paint_revision()), (false, 0));
    model
        .apply_comment_edit(CommentEdit::RemoveThread { id })
        .unwrap();
    assert_eq!(talk(&model), [("Mine".to_string(), vec![], false)]);
    assert!(model.preview_stale());
    assert_ne!(model.paint_revision(), 0);
    let saved = open(&model.save_to_bytes(false).unwrap());
    assert_eq!(threads(&saved).len(), 1);
    assert!(model.undo());
    assert_eq!(model.paint_revision(), 0);
    assert_eq!(threads(&model)[0].replies.len(), 2);
}

#[test]
fn a_locked_thread_refuses_every_change_and_says_so() {
    let (mut model, mine) = reviewed();
    for id in [file_id(&model), mine] {
        let root = AnnotationId(u64::from(id));
        let lock = pdf_annotate::set_comment_locked(&model.document.annotations, root, true);
        model.record(lock.unwrap().expect("a change")).unwrap();
        for edit in every(id) {
            let refused = model.apply_comment_edit(edit).unwrap_err();
            assert_eq!(refused.kind, ErrorKind::UnsupportedOperation);
            assert!(refused.message.contains("locked"), "{}", refused.message);
        }
    }
    for thread in threads(&model) {
        assert_eq!(
            model.comment_freeze(&thread.root),
            Some(CommentFreeze::Locked)
        );
        assert!(model.comment_text_editable(&thread.root));
    }
}

#[test]
fn a_certified_file_keeps_its_comments_and_the_sessions_can_change() {
    let (mut model, mine) = reviewed();
    let file = file_id(&model);
    model
        .document
        .file_annotations
        .set_certified_unchangeable(true);
    let roots: Vec<_> = threads(&model).into_iter().map(|t| t.root).collect();
    let freezes = roots.iter().map(|root| model.comment_freeze(root));
    assert_eq!(
        freezes.collect::<Vec<_>>(),
        [Some(CommentFreeze::Certified), None]
    );
    let refused = model.apply_comment_edit(retype(file, "x")).unwrap_err();
    assert_eq!(refused.kind, ErrorKind::EditNotPermitted);
    model.apply_comment_edit(retype(mine, "x")).unwrap();
}

#[test]
fn a_comment_that_went_or_whose_page_did_is_not_found() {
    let (mut model, mine) = reviewed();
    let remove = PageEdit::Remove { index: 1, count: 1 };
    model.apply_edit(remove).unwrap();
    for id in [mine, 99] {
        for edit in every(id) {
            let refused = model.apply_comment_edit(edit).unwrap_err();
            assert_eq!(refused.kind, ErrorKind::AnnotationNotFound);
        }
    }
}

#[test]
fn without_the_annotate_permission_every_change_is_refused_first() {
    let mut model = DocumentModel::open(
        &pdfs::restricted_document(),
        &OpenCredentials::Password(pdfs::USER_PASSWORD.into()),
    )
    .unwrap();
    for edit in every(99) {
        let refused = model.apply_comment_edit(edit).unwrap_err();
        assert_eq!(refused.kind, ErrorKind::EditNotPermitted);
    }
}

/// Ben's answer grouped with Ana's highlight is a thread of its own, which
/// the file loses with hers.
#[test]
fn deleting_a_comment_takes_the_ones_grouped_with_it_off_the_list_as_the_save_does() {
    let mut file = lopdf::Document::load_mem(&pdfs::reviewed_document(&["one"])).unwrap();
    for object in file.objects.values_mut() {
        if let Ok(dict) = object.as_dict_mut() {
            if dict.has(b"IRT") && !dict.has(b"State") {
                dict.set("RT", "Group");
            }
        }
    }
    let mut bytes = Vec::new();
    file.save_to(&mut bytes).unwrap();
    let mut model = open(&bytes);
    let before = talk(&model);
    assert_eq!(before.len(), 2);
    let grouped = threads(&model).into_iter().map(|thread| thread.root);
    let id = grouped.filter_map(|root| root.annotation).next().unwrap().0 as u32;
    model
        .apply_comment_edit(CommentEdit::RemoveThread { id })
        .unwrap();
    assert_eq!(talk(&model), []);
    assert_eq!(talk(&open(&model.save_to_bytes(false).unwrap())), []);
    assert!(model.undo());
    assert_eq!(talk(&model), before);
}

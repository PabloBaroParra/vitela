//! What a card's buttons do to the document (comments panel spec §3.3,
//! §9.3, §9.5): resolve or reopen, reply, edit the text, lock or unlock,
//! delete the thread.
//!
//! Every one is a command the core builds (`pdf_annotate::comments`),
//! asked of the file's certification before it is recorded
//! (`annotations::command::record_checked`, the order `delete_checked`
//! and the FFI's `apply_edit` use), and recorded as one undo step. The
//! functions here work on a bare [`Document`] so they can be tested
//! without a window; [`run`] is the door from a button to them.

use gtk::prelude::*;
use pdf_annotate::{AnnotateError, AnnotationIdCursor};
use pdf_document::{
    Annotation, AnnotationId, AnnotationKind, Command, CommentMeta, Document, ReviewStatus,
};

use super::card::Card;
use super::model::{CardKey, CardModel};
use crate::app::annotations::command::{annotate_refusal, command_if, model, record_checked};
use crate::app::i18n::tr;
use crate::app::state::Viewer;

const LOCKED_DELETE: &str = "annotate-comment-locked";
const LOCKED_CHANGE: &str = "annotate-comment-locked-change";
const GONE: &str = "comments-gone";

/// Who and when a comment or state this session writes says it is from.
///
/// Anonymous and undated for now: the "Nombre para comentarios" and "Añadir
/// fecha" settings (spec §3.5) arrive in phase 3c, and fill this in.
pub(super) fn authored() -> CommentMeta {
    CommentMeta::default()
}

/// Runs `operation` on the open document through the shell's one door for
/// annotation edits — which refuses first when the document withholds the
/// annotate permission — says `done` if it recorded, and answers if it worked.
///
/// `operation` is handed the model and the session's id counter: a reply or
/// review state is a new annotation and takes the next id.
pub(super) fn run(
    viewer: &Viewer,
    done: &str,
    operation: impl FnOnce(&mut Document, &mut u64) -> Result<(), String>,
) -> bool {
    command_if(viewer, |session| {
        let mut next = session.next_annotation_id;
        let document = model(session)?;
        let depth = document.pending_edits.undo_depth();
        operation(document, &mut next)?;
        let recorded = document.pending_edits.undo_depth() > depth;
        forget_vanished_selection(session);
        // Ids are spent only by what was recorded.
        session.next_annotation_id = next;
        Ok(recorded.then(|| tr(done)))
    })
}

/// Drops a canvas selection on a thread just deleted: kept, it would aim
/// the next edit at an id the document no longer holds.
pub(super) fn forget_vanished_selection(session: &mut crate::app::state::DocumentSession) {
    let document = session.document_model.as_ref();
    session.selected_annotation = session
        .selected_annotation
        .filter(|id| document.is_some_and(|document| document.annotations.get(*id).is_some()));
}

/// Wires `card`'s buttons. Each looks its card up again when pressed and
/// lets go of the column's state before it acts: recording a command
/// refreshes the column, which needs it.
pub(super) fn connect(viewer: &Viewer, card: &Card) {
    let click = |button: &gtk::Button, action: fn(&Viewer, CardKey)| {
        let viewer = viewer.clone();
        let key = card.key.clone();
        button.connect_clicked(move |_| action(&viewer, key.get()));
    };
    click(&card.resolve, resolve_clicked);
    click(&card.edit, edit_clicked);
    click(&card.editor.cancel, edit_cancelled);
    click(&card.editor.confirm, edit_confirmed);
    click(&card.copy, copy_clicked);
    click(&card.lock, lock_clicked);
    click(&card.delete, delete_clicked);
    click(&card.reply.cancel, reply_cancelled);
    click(&card.reply.confirm, reply_confirmed);
}

/// Runs `f` with the card for `key`, while it is in the column.
fn with_card<R>(viewer: &Viewer, key: CardKey, f: impl FnOnce(&Card) -> R) -> Option<R> {
    let state = viewer.comments.state.borrow();
    state.cards.iter().find(|card| card.model.key == key).map(f)
}

/// The root of the card for `key` and its model, when it can be changed.
fn editable(viewer: &Viewer, key: CardKey) -> Option<(AnnotationId, CardModel)> {
    let model = with_card(viewer, key, |card| card.model.clone())?;
    Some((model.annotation?, model))
}

/// Whether `root` is resolved and locked in the document now, which the
/// card's model may lag behind.
fn current(viewer: &Viewer, root: AnnotationId) -> (bool, bool) {
    let state = viewer.state.borrow();
    let session = state.session.as_ref();
    let Some(document) = session.and_then(|s| s.document_model.as_ref()) else {
        return (false, false);
    };
    let status = |a: &Annotation| match a.kind {
        AnnotationKind::ReviewState { parent, status, .. } if parent == root => Some(status),
        _ => None,
    };
    let last = document.annotations.iter().filter_map(status).last();
    let kind = document.annotations.get(root).map(|a| &a.kind);
    let meta = kind.and_then(AnnotationKind::comment_meta);
    let locked = meta.is_some_and(|m| m.locked);
    (last.is_some_and(ReviewStatus::is_resolved), locked)
}

fn resolve_clicked(viewer: &Viewer, key: CardKey) {
    let Some((root, _)) = editable(viewer, key) else {
        return;
    };
    let (resolved, _) = current(viewer, root);
    let done = if resolved {
        "comments-did-reopen"
    } else {
        "comments-did-resolve"
    };
    run(viewer, done, |document, next| {
        resolve(document, next, root, !resolved, authored())
    });
}

fn edit_clicked(viewer: &Viewer, key: CardKey) {
    with_card(viewer, key, Card::start_editing);
    super::focus_card(viewer, key);
}

fn edit_cancelled(viewer: &Viewer, key: CardKey) {
    with_card(viewer, key, Card::stop_editing);
    super::reposition(viewer);
}

fn edit_confirmed(viewer: &Viewer, key: CardKey) {
    let Some((id, model)) = editable(viewer, key) else {
        return;
    };
    let Some(text) = with_card(viewer, key, |card| card.editor.text()) else {
        return;
    };
    if text == model.text {
        edit_cancelled(viewer, key);
        return;
    }
    if run(viewer, "comments-did-edit", |document, _| {
        edit_text(document, id, &text)
    }) {
        edit_cancelled(viewer, key);
    }
}

fn copy_clicked(viewer: &Viewer, key: CardKey) {
    if let Some(refusal) = viewer.text_extraction_refusal() {
        viewer.refuse(&refusal);
        return;
    }
    let Some(text) = with_card(viewer, key, |card| card.model.text.clone()) else {
        return;
    };
    viewer.scroll.clipboard().set_text(&text);
    viewer.info(&tr("comments-did-copy"));
}

fn lock_clicked(viewer: &Viewer, key: CardKey) {
    let Some((root, _)) = editable(viewer, key) else {
        return;
    };
    let (_, locked) = current(viewer, root);
    let done = if locked {
        "comments-did-unlock"
    } else {
        "comments-did-lock"
    };
    run(viewer, done, |document, _| {
        set_locked(document, root, !locked)
    });
}

fn delete_clicked(viewer: &Viewer, key: CardKey) {
    let Some((root, _)) = editable(viewer, key) else {
        return;
    };
    run(viewer, "comments-did-delete", |document, _| {
        delete_thread(document, root)
    });
}

/// Cancel (or Escape) in the reply field: the draft goes and the card
/// closes, its replies and the field with it.
fn reply_cancelled(viewer: &Viewer, key: CardKey) {
    with_card(viewer, key, |card| card.reply.set_text(""));
    super::collapse_card(viewer, key);
}

fn reply_confirmed(viewer: &Viewer, key: CardKey) {
    let Some((root, _)) = editable(viewer, key) else {
        return;
    };
    let Some(text) = with_card(viewer, key, |card| card.reply.text()) else {
        return;
    };
    // An empty reply does nothing: no command, no status line.
    if text.trim().is_empty() {
        return;
    }
    run(viewer, "comments-did-reply", |document, next| {
        reply(document, next, root, &text, authored()).map(|_| ())
    });
}

/// Resolves (`true`) or reopens the thread `root` roots: a new review state,
/// the latest one winning, so undo is a plain removal.
pub(super) fn resolve(
    document: &mut Document,
    next: &mut u64,
    root: AnnotationId,
    resolved: bool,
    meta: CommentMeta,
) -> Result<(), String> {
    let status = if resolved {
        ReviewStatus::Completed
    } else {
        ReviewStatus::None
    };
    let built = pdf_annotate::set_review_state(
        &mut AnnotationIdCursor::new(),
        &document.annotations,
        root,
        status,
        meta,
    )
    .map_err(refusal(LOCKED_CHANGE))?;
    record_checked(document, with_session_id(document, next, built))
}

/// Adds `text` as a reply to the thread `root` roots. Blank text adds
/// nothing and answers `Ok(false)`.
pub(super) fn reply(
    document: &mut Document,
    next: &mut u64,
    root: AnnotationId,
    text: &str,
    meta: CommentMeta,
) -> Result<bool, String> {
    if text.trim().is_empty() {
        return Ok(false);
    }
    let built = pdf_annotate::add_reply(
        &mut AnnotationIdCursor::new(),
        &document.annotations,
        root,
        text,
        meta,
    )
    .map_err(refusal(LOCKED_CHANGE))?;
    record_checked(document, with_session_id(document, next, built))?;
    Ok(true)
}

/// Retypes comment `id` (a thread root or a reply). The author is never
/// touched (spec §9.3); `/M` stays as it was until the date setting
/// (phase 3c) says otherwise. Unchanged text records nothing.
pub(super) fn edit_text(
    document: &mut Document,
    id: AnnotationId,
    text: &str,
) -> Result<(), String> {
    match pdf_annotate::edit_comment_text(document, id, text, None)
        .map_err(refusal(LOCKED_CHANGE))?
    {
        Some(built) => record_checked(document, built),
        None => Ok(()),
    }
}

/// Locks or unlocks the thread root `root` (`Locked` + `LockedContents`).
pub(super) fn set_locked(
    document: &mut Document,
    root: AnnotationId,
    locked: bool,
) -> Result<(), String> {
    match pdf_annotate::set_comment_locked(&document.annotations, root, locked)
        .map_err(refusal(LOCKED_CHANGE))?
    {
        Some(built) => record_checked(document, built),
        None => Ok(()),
    }
}

/// Removes the thread `root` roots — root, replies and review states — as
/// one undo step. A locked root is refused.
pub(super) fn delete_thread(document: &mut Document, root: AnnotationId) -> Result<(), String> {
    let built = pdf_annotate::remove_comment_thread(&document.annotations, root)
        .map_err(refusal(LOCKED_DELETE))?;
    record_checked(document, built)
}

fn refusal(locked_key: &'static str) -> impl Fn(AnnotateError) -> String {
    move |error| annotate_refusal(error, locked_key, GONE)
}

/// Gives the annotation a built `AddAnnotation` adds the session's next id.
///
/// The core mints ids from an `AnnotationIdCursor`; this shell keeps its
/// counter as `DocumentSession::next_annotation_id`, which every other
/// placement spends from. Past every id the document holds too, so an id
/// can never be reused whichever of the two is ahead.
fn with_session_id(document: &Document, next: &mut u64, mut built: Command) -> Command {
    if let Command::AddAnnotation(annotation) = &mut built {
        let id = (*next).max(document.next_annotation_id().0);
        annotation.id = AnnotationId(id);
        *next = id + 1;
    }
    built
}

#[cfg(test)]
mod tests {
    use super::*;

    use pdf_document::{Annotation, AnnotationKind, PageId, Rect};

    fn note(id: u64, text: &str) -> Annotation {
        let mut note = pdf_annotate::text_note(
            AnnotationId(id),
            PageId(0),
            Rect {
                x: 72.0,
                y: 72.0,
                width: 20.0,
                height: 20.0,
            },
            text,
        );
        if let Some(meta) = note.kind.comment_meta_mut() {
            meta.author = Some("Ana".into());
        }
        note
    }

    fn reply_to(id: u64, parent: u64, text: &str) -> Annotation {
        Annotation {
            id: AnnotationId(id),
            page: PageId(0),
            kind: AnnotationKind::Reply {
                parent: AnnotationId(parent),
                contents: text.into(),
                meta: CommentMeta::default(),
            },
        }
    }

    fn document_with(annotations: impl IntoIterator<Item = Annotation>) -> Document {
        let mut document = Document::blank();
        for annotation in annotations {
            document.annotations.insert(annotation);
        }
        document
    }

    fn undo(document: &mut Document) {
        let mut log = std::mem::take(&mut document.pending_edits);
        assert!(log.undo(document), "one undo step");
        document.pending_edits = log;
    }

    fn ids(document: &Document) -> Vec<u64> {
        document.annotations.iter().map(|a| a.id.0).collect()
    }

    fn text(document: &Document, id: u64) -> String {
        match &document
            .annotations
            .get(AnnotationId(id))
            .expect("there")
            .kind
        {
            AnnotationKind::TextNote { popup, .. } => popup.contents.clone(),
            AnnotationKind::Reply { contents, .. } => contents.clone(),
            other => panic!("not a comment: {other:?}"),
        }
    }

    fn status(document: &Document) -> Option<ReviewStatus> {
        document.annotations.iter().find_map(|a| match &a.kind {
            AnnotationKind::ReviewState { status, .. } => Some(*status),
            _ => None,
        })
    }

    /// Marks `id` as a comment the opened file carried, on a file certified
    /// against changing them.
    fn certified_carrying(document: &mut Document, id: u64) {
        let lifted = document
            .annotations
            .get(AnnotationId(id))
            .cloned()
            .expect("there");
        document
            .file_annotations
            .insert(pdf_document::FileAnnotation {
                object: pdf_document::FileObjectId {
                    number: 7,
                    generation: 0,
                },
                subtype: "Text".to_string(),
                lifted,
                date: None,
            });
        document.file_annotations.set_certified_unchangeable(true);
    }

    #[test]
    fn resolving_adds_a_completed_state_and_one_undo_reopens() {
        let mut document = document_with([note(1, "Root")]);
        let mut next = 2;

        resolve(&mut document, &mut next, AnnotationId(1), true, authored()).expect("resolved");

        assert_eq!(status(&document), Some(ReviewStatus::Completed));
        assert_eq!(ids(&document), [1, 2], "the session's next id");
        assert_eq!(next, 3);
        undo(&mut document);
        assert_eq!(status(&document), None);
    }

    #[test]
    fn reopening_adds_a_state_back_to_none() {
        let mut document = document_with([note(1, "Root")]);
        let mut next = 2;
        resolve(&mut document, &mut next, AnnotationId(1), true, authored()).expect("resolved");

        resolve(&mut document, &mut next, AnnotationId(1), false, authored()).expect("reopened");

        let states: Vec<_> = document
            .annotations
            .iter()
            .filter_map(|a| match &a.kind {
                AnnotationKind::ReviewState { status, .. } => Some(*status),
                _ => None,
            })
            .collect();
        assert_eq!(states, [ReviewStatus::Completed, ReviewStatus::None]);
    }

    #[test]
    fn a_reply_is_added_under_its_root_and_one_undo_removes_it() {
        let mut document = document_with([note(1, "Root")]);
        let mut next = 5;

        assert_eq!(
            reply(
                &mut document,
                &mut next,
                AnnotationId(1),
                "Agreed",
                authored()
            ),
            Ok(true)
        );

        assert_eq!(ids(&document), [1, 5]);
        assert_eq!(text(&document, 5), "Agreed");
        undo(&mut document);
        assert_eq!(ids(&document), [1]);
    }

    #[test]
    fn a_blank_reply_adds_nothing() {
        let mut document = document_with([note(1, "Root")]);
        let mut next = 2;

        assert_eq!(
            reply(
                &mut document,
                &mut next,
                AnnotationId(1),
                " \n ",
                authored()
            ),
            Ok(false)
        );

        assert_eq!(ids(&document), [1]);
        assert_eq!(next, 2);
        assert_eq!(document.pending_edits.undo_depth(), 0);
    }

    #[test]
    fn a_new_id_is_past_the_documents_too() {
        let mut document = document_with([note(1, "Root"), reply_to(7, 1, "x")]);
        let mut next = 2;

        reply(&mut document, &mut next, AnnotationId(1), "y", authored()).expect("added");

        assert_eq!(ids(&document), [1, 7, 8]);
        assert_eq!(next, 9);
    }

    #[test]
    fn editing_keeps_the_author_and_one_undo_restores_the_text() {
        let mut document = document_with([note(1, "Before")]);

        edit_text(&mut document, AnnotationId(1), "After").expect("edited");

        assert_eq!(text(&document, 1), "After");
        let author = document
            .annotations
            .get(AnnotationId(1))
            .and_then(|a| a.kind.comment_meta())
            .and_then(|meta| meta.author.clone());
        assert_eq!(author.as_deref(), Some("Ana"));
        undo(&mut document);
        assert_eq!(text(&document, 1), "Before");
    }

    #[test]
    fn a_reply_can_be_edited_too() {
        let mut document = document_with([note(1, "Root"), reply_to(2, 1, "Old")]);

        edit_text(&mut document, AnnotationId(2), "New").expect("edited");

        assert_eq!(text(&document, 2), "New");
    }

    #[test]
    fn unchanged_text_records_nothing() {
        let mut document = document_with([note(1, "Same")]);

        edit_text(&mut document, AnnotationId(1), "Same").expect("nothing to do");

        assert_eq!(document.pending_edits.undo_depth(), 0);
    }

    #[test]
    fn a_locked_comment_refuses_edit_and_delete_until_unlocked() {
        let mut document = document_with([note(1, "Root"), reply_to(2, 1, "r")]);
        set_locked(&mut document, AnnotationId(1), true).expect("locked");

        assert_eq!(
            edit_text(&mut document, AnnotationId(1), "x"),
            Err(tr(LOCKED_CHANGE))
        );
        assert_eq!(
            delete_thread(&mut document, AnnotationId(1)),
            Err(tr(LOCKED_DELETE))
        );
        assert_eq!(document.pending_edits.undo_depth(), 1, "only the lock");

        set_locked(&mut document, AnnotationId(1), false).expect("unlocked");
        edit_text(&mut document, AnnotationId(1), "x").expect("edited");
    }

    /// The padlock freezes the whole thread (spec §9.5): no reply, no
    /// resolve or reopen, no retyping a reply — each refused with the
    /// locked line, nothing recorded — until it is unlocked.
    #[test]
    fn a_locked_thread_refuses_replies_resolving_and_reply_edits() {
        let mut document = document_with([note(1, "Root"), reply_to(2, 1, "r")]);
        let mut next = 3;
        set_locked(&mut document, AnnotationId(1), true).expect("locked");

        assert_eq!(
            reply(&mut document, &mut next, AnnotationId(1), "x", authored()),
            Err(tr(LOCKED_CHANGE))
        );
        for resolved in [true, false] {
            assert_eq!(
                resolve(
                    &mut document,
                    &mut next,
                    AnnotationId(1),
                    resolved,
                    authored()
                ),
                Err(tr(LOCKED_CHANGE))
            );
        }
        assert_eq!(
            edit_text(&mut document, AnnotationId(2), "x"),
            Err(tr(LOCKED_CHANGE))
        );
        assert_eq!(document.pending_edits.undo_depth(), 1, "only the lock");
        assert_eq!(next, 3, "no id spent");

        set_locked(&mut document, AnnotationId(1), false).expect("unlocking is allowed");
        reply(&mut document, &mut next, AnnotationId(1), "x", authored()).expect("replied");
        resolve(&mut document, &mut next, AnnotationId(1), true, authored()).expect("resolved");
        edit_text(&mut document, AnnotationId(2), "x").expect("edited");
    }

    #[test]
    fn a_lock_is_one_undo_step() {
        let mut document = document_with([note(1, "Root")]);
        let locked = |document: &Document| {
            document
                .annotations
                .get(AnnotationId(1))
                .and_then(|a| a.kind.comment_meta())
                .is_some_and(|meta| meta.locked)
        };

        set_locked(&mut document, AnnotationId(1), true).expect("locked");
        assert!(locked(&document));
        undo(&mut document);
        assert!(!locked(&document));
    }

    #[test]
    fn deleting_a_thread_takes_its_replies_and_one_undo_restores_them() {
        let mut document = document_with([
            note(1, "Root"),
            reply_to(2, 1, "a"),
            note(3, "Other"),
            reply_to(4, 1, "b"),
        ]);

        delete_thread(&mut document, AnnotationId(1)).expect("deleted");
        assert_eq!(ids(&document), [3]);

        undo(&mut document);
        assert_eq!(ids(&document), [1, 2, 3, 4]);
    }

    #[test]
    fn a_certified_document_refuses_editing_a_comment_the_file_carries() {
        let mut document = document_with([note(1, "Carried"), note(2, "Mine")]);
        certified_carrying(&mut document, 1);

        assert_eq!(
            edit_text(&mut document, AnnotationId(1), "x"),
            Err(tr("annotate-comment-certified"))
        );
        assert_eq!(
            delete_thread(&mut document, AnnotationId(1)),
            Err(tr("annotate-comment-certified"))
        );
        assert_eq!(text(&document, 1), "Carried");
        edit_text(&mut document, AnnotationId(2), "y").expect("own comment edited");
    }

    #[test]
    fn a_vanished_comment_says_so() {
        let mut document = document_with([]);
        let mut next = 1;

        assert_eq!(
            reply(&mut document, &mut next, AnnotationId(9), "x", authored()),
            Err(tr(GONE))
        );
        assert_eq!(
            edit_text(&mut document, AnnotationId(9), "x"),
            Err(tr(GONE))
        );
    }
}

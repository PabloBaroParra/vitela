//! The comment-thread edits a boundary records (comments panel spec §5.3),
//! as `pdf_document::Command`s: reply, resolve/reopen, edit the text, lock,
//! and remove whole threads.
//!
//! None of these needed a command of its own. A reply and a review state
//! are annotations ([`AnnotationKind::Reply`], [`AnnotationKind::ReviewState`]),
//! so adding one is an `AddAnnotation` and undoing it a plain removal; a
//! text edit and a lock are `ReplaceAnnotation`s; a thread removal is one
//! `RemoveAnnotations` carrying the root, its replies and its states with
//! their positions. Every one is therefore an annotation edit, and goes
//! through the annotate-permission gate with no new rule.
//!
//! **Locking** (spec §9.5) is enforced here, where commands are built, not in
//! `Command::apply`: an undo of the edit that locked a comment must still be
//! able to put back the unlocked one. A locked comment refuses a text edit
//! and a removal with [`AnnotateError::Locked`] until it is unlocked; so do
//! the session's move/resize/restyle/remove (`crate::session`).

use pdf_document::{
    Annotation, AnnotationId, AnnotationKind, AnnotationSet, Color, Command, CommentMeta, Document,
    MarkupComment, PageId, PdfDate, Rect, ReviewStatus,
};

use crate::{AnnotateError, AnnotationIdCursor};

/// Builds a comment on selected text: a highlight over `rect` carrying
/// `contents` (`/Highlight` + `/Contents`, spec §3.2).
pub fn highlight_comment(
    id: AnnotationId,
    page: PageId,
    rect: Rect,
    color: Color,
    contents: impl Into<String>,
    meta: CommentMeta,
) -> Annotation {
    let mut annotation = crate::highlight(id, page, rect, color);
    if let AnnotationKind::Highlight { comment, .. } = &mut annotation.kind {
        *comment = Some(MarkupComment {
            contents: contents.into(),
            meta,
        });
    }
    annotation
}

/// Whether `kind` roots a comment thread: a text note, a highlight that
/// carries a comment, or a thread root lifted from the opened file.
pub fn is_thread_root(kind: &AnnotationKind) -> bool {
    matches!(
        kind,
        AnnotationKind::TextNote { .. }
            | AnnotationKind::FileComment { .. }
            | AnnotationKind::Highlight {
                comment: Some(_),
                ..
            }
    )
}

/// The `AddAnnotation` command for a reply to the thread `parent` roots.
/// The reply goes on the parent's page.
pub fn add_reply(
    ids: &mut AnnotationIdCursor,
    annotations: &AnnotationSet,
    parent: AnnotationId,
    contents: impl Into<String>,
    meta: CommentMeta,
) -> Result<Command, AnnotateError> {
    let page = thread_root(annotations, parent)?.page;
    Ok(Command::AddAnnotation(Annotation {
        id: ids.allocate(),
        page,
        kind: AnnotationKind::Reply {
            parent,
            contents: contents.into(),
            meta,
        },
    }))
}

/// The `AddAnnotation` command that sets the review state of the thread
/// `parent` roots: [`ReviewStatus::Completed`] resolves it,
/// [`ReviewStatus::None`] reopens it. The latest state wins, so an earlier
/// one stays as history and undo is a plain removal.
pub fn set_review_state(
    ids: &mut AnnotationIdCursor,
    annotations: &AnnotationSet,
    parent: AnnotationId,
    status: ReviewStatus,
    meta: CommentMeta,
) -> Result<Command, AnnotateError> {
    let page = thread_root(annotations, parent)?.page;
    Ok(Command::AddAnnotation(Annotation {
        id: ids.allocate(),
        page,
        kind: AnnotationKind::ReviewState {
            parent,
            status,
            meta,
        },
    }))
}

/// The `ReplaceAnnotation` command that retypes comment `id` (a note, a
/// highlight's comment, a reply or a comment the file carried), or `None`
/// when the text is unchanged.
///
/// The author is never touched (spec §9.3); `modified` becomes `/M` when the
/// caller passes one — the date setting is the caller's, and so is the clock.
///
/// A free-text box the file carried — a thread root or a reply — is
/// refused: its words are drawn by its own appearance stream, which a lifted
/// annotation keeps, so a new `/Contents` would not change what any viewer
/// shows. Which lifted reply is one only `document.file_annotations` knows,
/// so this reads the document, not just its set.
pub fn edit_comment_text(
    document: &Document,
    id: AnnotationId,
    contents: &str,
    modified: Option<PdfDate>,
) -> Result<Option<Command>, AnnotateError> {
    let before = unlocked(&document.annotations, id)?;
    if document
        .file_annotations
        .get(id)
        .is_some_and(|entry| entry.subtype == "FreeText")
    {
        return Err(AnnotateError::UnsupportedOperation(
            "edit the text of a free-text box the file carried",
        ));
    }
    let mut after = before.clone();
    let text = match &mut after.kind {
        AnnotationKind::TextNote {
            contents: text,
            popup,
            ..
        } => {
            popup.contents = contents.to_string();
            text
        }
        AnnotationKind::Highlight {
            comment: Some(comment),
            ..
        } => &mut comment.contents,
        AnnotationKind::Reply { contents: text, .. } => text,
        AnnotationKind::FileComment { subtype, .. } if subtype == "FreeText" => {
            return Err(AnnotateError::UnsupportedOperation(
                "edit the text of a free-text box the file carried",
            ))
        }
        AnnotationKind::FileComment { contents: text, .. } => text,
        _ => return Err(AnnotateError::UnsupportedOperation("edit comment text")),
    };
    if text == contents {
        return Ok(None);
    }
    *text = contents.to_string();
    if let (Some(date), Some(meta)) = (modified, after.kind.comment_meta_mut()) {
        meta.modified = Some(date);
    }
    Ok(Some(Command::ReplaceAnnotation { before, after }))
}

/// The `ReplaceAnnotation` command that locks or unlocks comment `id`, or
/// `None` when it already is.
///
/// Only a thread root can be locked (spec §9.5 puts the lock on the root):
/// a thread removal checks the root's lock alone, so a locked reply would be
/// removed with its thread without a word.
pub fn set_comment_locked(
    annotations: &AnnotationSet,
    id: AnnotationId,
    locked: bool,
) -> Result<Option<Command>, AnnotateError> {
    let before = existing(annotations, id)?;
    if !is_thread_root(&before.kind) {
        return Err(AnnotateError::UnsupportedOperation(
            "lock a comment that is not a thread root",
        ));
    }
    let mut after = before.clone();
    let meta = after
        .kind
        .comment_meta_mut()
        .ok_or(AnnotateError::UnsupportedOperation("lock a non-comment"))?;
    if meta.locked == locked {
        return Ok(None);
    }
    meta.locked = locked;
    Ok(Some(Command::ReplaceAnnotation { before, after }))
}

/// What [`remove_comment_threads`] removes and what it had to keep.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadRemoval {
    /// One step removing every unlocked thread, replies and states
    /// included; `None` when every thread named was locked.
    pub command: Option<Command>,
    /// The roots skipped because they are locked (spec §3.4: bulk deletes
    /// skip them and say how many were kept), in the order named.
    pub kept_locked: Vec<AnnotationId>,
}

/// The removal of the thread rooted at `root` — the root, its replies and
/// its review states — as one undoable step. A locked root is refused.
pub fn remove_comment_thread(
    annotations: &AnnotationSet,
    root: AnnotationId,
) -> Result<Command, AnnotateError> {
    unlocked(annotations, root)?;
    Command::remove_annotations(annotations, &with_descendants(annotations, &[root]))
        .ok_or(AnnotateError::AnnotationNotFound(root))
}

/// The removal of every thread in `roots` as **one** undoable step, skipping
/// the locked ones. An id the set does not hold is an error: the caller's
/// selection is stale.
pub fn remove_comment_threads(
    annotations: &AnnotationSet,
    roots: &[AnnotationId],
) -> Result<ThreadRemoval, AnnotateError> {
    let mut removable = Vec::new();
    let mut kept_locked = Vec::new();
    for &root in roots {
        match unlocked(annotations, root) {
            Ok(_) => removable.push(root),
            Err(AnnotateError::Locked(_)) => kept_locked.push(root),
            Err(other) => return Err(other),
        }
    }
    let command = (!removable.is_empty())
        .then(|| {
            Command::remove_annotations(annotations, &with_descendants(annotations, &removable))
        })
        .flatten();
    Ok(ThreadRemoval {
        command,
        kept_locked,
    })
}

/// Whether any annotation in the set names `id` as its comment parent.
pub(crate) fn has_comment_children(annotations: &AnnotationSet, id: AnnotationId) -> bool {
    annotations
        .iter()
        .any(|annotation| annotation.kind.comment_parent() == Some(id))
}

/// `ids` plus every annotation whose parent chain reaches one of them —
/// replies to replies included, which other viewers do write.
pub(crate) fn with_descendants(
    annotations: &AnnotationSet,
    ids: &[AnnotationId],
) -> Vec<AnnotationId> {
    let mut group: Vec<AnnotationId> = ids.to_vec();
    loop {
        let before = group.len();
        for annotation in annotations.iter() {
            if !group.contains(&annotation.id)
                && annotation
                    .kind
                    .comment_parent()
                    .is_some_and(|parent| group.contains(&parent))
            {
                group.push(annotation.id);
            }
        }
        if group.len() == before {
            return group;
        }
    }
}

/// A copy of annotation `id`, refused with [`AnnotateError::Locked`] when it
/// is a locked comment.
pub(crate) fn unlocked(
    annotations: &AnnotationSet,
    id: AnnotationId,
) -> Result<Annotation, AnnotateError> {
    let annotation = existing(annotations, id)?;
    if annotation
        .kind
        .comment_meta()
        .is_some_and(|meta| meta.locked)
    {
        return Err(AnnotateError::Locked(id));
    }
    Ok(annotation)
}

fn thread_root(
    annotations: &AnnotationSet,
    id: AnnotationId,
) -> Result<&Annotation, AnnotateError> {
    let annotation = annotations
        .get(id)
        .ok_or(AnnotateError::AnnotationNotFound(id))?;
    if !is_thread_root(&annotation.kind) {
        return Err(AnnotateError::UnsupportedOperation(
            "reply to an annotation that is not a comment",
        ));
    }
    Ok(annotation)
}

fn existing(annotations: &AnnotationSet, id: AnnotationId) -> Result<Annotation, AnnotateError> {
    annotations
        .get(id)
        .cloned()
        .ok_or(AnnotateError::AnnotationNotFound(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_document::{EditLog, Orientation, Page, PageSize, PdfDateOffset};

    fn rect() -> Rect {
        Rect {
            x: 10.0,
            y: 20.0,
            width: 120.0,
            height: 40.0,
        }
    }

    fn yellow() -> Color {
        Color {
            r: 255,
            g: 230,
            b: 0,
        }
    }

    fn date(day: u8) -> PdfDate {
        PdfDate {
            year: 2026,
            month: 12,
            day,
            hour: 9,
            minute: 30,
            second: 0,
            offset: PdfDateOffset::Utc,
        }
    }

    fn author(name: &str) -> CommentMeta {
        CommentMeta {
            author: Some(name.to_string()),
            ..CommentMeta::default()
        }
    }

    /// A document with one page, a note (id 0) and a highlight comment
    /// (id 1), plus the cursor that minted them.
    fn session() -> (Document, EditLog, AnnotationIdCursor) {
        let page = PageId(0);
        let mut document =
            Document::with_pages(vec![Page::blank(page, PageSize::A4, Orientation::Portrait)]);
        let mut ids = AnnotationIdCursor::new();
        let mut log = EditLog::new();
        let note = crate::text_note(ids.allocate(), page, rect(), "A note");
        let highlight = highlight_comment(
            ids.allocate(),
            page,
            rect(),
            yellow(),
            "Why?",
            author("Ana"),
        );
        assert!(log.apply(&mut document, Command::AddAnnotation(note)));
        assert!(log.apply(&mut document, Command::AddAnnotation(highlight)));
        (document, log, ids)
    }

    fn apply(document: &mut Document, log: &mut EditLog, command: Command) {
        assert!(log.apply(document, command));
    }

    fn ids_of(document: &Document) -> Vec<u64> {
        document.annotations.iter().map(|a| a.id.0).collect()
    }

    #[test]
    fn a_highlight_comment_is_a_thread_root_and_a_plain_highlight_is_not() {
        let comment = highlight_comment(
            AnnotationId(0),
            PageId(0),
            rect(),
            yellow(),
            "x",
            author("Ana"),
        );
        let plain = crate::highlight(AnnotationId(1), PageId(0), rect(), yellow());

        assert!(is_thread_root(&comment.kind));
        assert!(!is_thread_root(&plain.kind));
        assert_eq!(comment.kind.comment_meta(), Some(&author("Ana")));
    }

    #[test]
    fn a_reply_goes_on_its_parents_page_and_undo_takes_it_back() {
        let (mut document, mut log, mut ids) = session();

        let command = add_reply(
            &mut ids,
            &document.annotations,
            AnnotationId(1),
            "Because",
            author("Bea"),
        )
        .expect("the highlight is a comment");
        apply(&mut document, &mut log, command);

        let reply = document.annotations.get(AnnotationId(2)).expect("added");
        assert_eq!(reply.page, PageId(0));
        assert_eq!(
            reply.kind,
            AnnotationKind::Reply {
                parent: AnnotationId(1),
                contents: "Because".to_string(),
                meta: author("Bea"),
            }
        );
        assert!(log.undo(&mut document));
        assert_eq!(ids_of(&document), vec![0, 1]);
    }

    #[test]
    fn only_a_comment_can_be_replied_to_or_resolved() {
        let (mut document, _, mut ids) = session();
        let plain = crate::highlight(AnnotationId(50), PageId(0), rect(), yellow());
        document.annotations.insert(plain);

        for parent in [AnnotationId(50), AnnotationId(99)] {
            assert!(add_reply(
                &mut ids,
                &document.annotations,
                parent,
                "x",
                CommentMeta::default()
            )
            .is_err());
            assert!(set_review_state(
                &mut ids,
                &document.annotations,
                parent,
                ReviewStatus::Completed,
                CommentMeta::default()
            )
            .is_err());
        }
    }

    #[test]
    fn resolving_then_reopening_adds_one_state_each_and_undo_steps_back() {
        let (mut document, mut log, mut ids) = session();
        for status in [ReviewStatus::Completed, ReviewStatus::None] {
            let command = set_review_state(
                &mut ids,
                &document.annotations,
                AnnotationId(0),
                status,
                CommentMeta::default(),
            )
            .expect("the note is a comment");
            apply(&mut document, &mut log, command);
        }

        let states: Vec<_> = document
            .annotations
            .iter()
            .filter_map(|a| match a.kind {
                AnnotationKind::ReviewState { parent, status, .. } => Some((parent, status)),
                _ => None,
            })
            .collect();
        assert_eq!(
            states,
            vec![
                (AnnotationId(0), ReviewStatus::Completed),
                (AnnotationId(0), ReviewStatus::None)
            ]
        );
        assert!(log.undo(&mut document));
        assert_eq!(ids_of(&document), vec![0, 1, 2]);
    }

    #[test]
    fn editing_a_comment_keeps_its_author_and_stamps_the_modified_date_given() {
        let (document, _, _) = session();

        let command = edit_comment_text(&document, AnnotationId(1), "Why not?", Some(date(16)))
            .expect("unlocked")
            .expect("changed");

        let Command::ReplaceAnnotation { after, .. } = command else {
            panic!("expected a replacement, got {command:?}");
        };
        assert_eq!(
            after.kind.comment_meta(),
            Some(&CommentMeta {
                author: Some("Ana".to_string()),
                modified: Some(date(16)),
                ..CommentMeta::default()
            })
        );
        let AnnotationKind::Highlight {
            comment: Some(comment),
            ..
        } = after.kind
        else {
            panic!("still a highlight comment");
        };
        assert_eq!(comment.contents, "Why not?");
    }

    #[test]
    fn editing_a_note_retypes_its_popup_too_and_without_a_date_leaves_m_unset() {
        let (document, _, _) = session();

        let Some(Command::ReplaceAnnotation { after, .. }) =
            edit_comment_text(&document, AnnotationId(0), "Changed", None).expect("unlocked")
        else {
            panic!("a changed note is a replacement");
        };

        let AnnotationKind::TextNote {
            contents,
            popup,
            meta,
            ..
        } = after.kind
        else {
            panic!("still a note");
        };
        assert_eq!(
            (contents.as_str(), popup.contents.as_str()),
            ("Changed", "Changed")
        );
        assert_eq!(meta.modified, None);
    }

    #[test]
    fn retyping_the_same_text_records_nothing() {
        let (document, _, _) = session();
        assert_eq!(
            edit_comment_text(&document, AnnotationId(0), "A note", Some(date(1))),
            Ok(None)
        );
    }

    #[test]
    fn a_locked_comment_refuses_edits_and_removal_until_unlocked() {
        let (mut document, mut log, _) = session();
        let lock = set_comment_locked(&document.annotations, AnnotationId(1), true)
            .expect("a comment")
            .expect("was unlocked");
        apply(&mut document, &mut log, lock);
        let id = AnnotationId(1);
        let set = &document.annotations;

        assert_eq!(
            edit_comment_text(&document, id, "x", None),
            Err(AnnotateError::Locked(id))
        );
        assert_eq!(
            remove_comment_thread(set, id),
            Err(AnnotateError::Locked(id))
        );
        assert_eq!(
            crate::remove_annotation(set, id),
            Err(AnnotateError::Locked(id))
        );
        assert_eq!(
            crate::change_annotation(set, id, crate::AnnotationChange::Move { dx: 1.0, dy: 0.0 }),
            Err(AnnotateError::Locked(id))
        );
        assert_eq!(set_comment_locked(set, id, true), Ok(None));

        let unlock = set_comment_locked(set, id, false)
            .expect("a comment")
            .expect("was locked");
        apply(&mut document, &mut log, unlock);
        assert!(edit_comment_text(&document, id, "x", None)
            .expect("unlocked now")
            .is_some());
    }

    #[test]
    fn undoing_a_lock_puts_back_the_unlocked_comment() {
        let (mut document, mut log, _) = session();
        let before = document.annotations.clone();
        let lock = set_comment_locked(&document.annotations, AnnotationId(0), true)
            .unwrap()
            .unwrap();
        apply(&mut document, &mut log, lock);

        assert!(log.undo(&mut document));
        assert_eq!(document.annotations, before);
    }

    /// Note (0), highlight comment (1), then: reply to 1 (2), reply to 0 (3),
    /// state of 1 (4), reply to 1 (5) — interleaved, so the undo has to put
    /// each one back in its own slot.
    fn threaded_session() -> (Document, EditLog, AnnotationIdCursor) {
        let (mut document, mut log, mut ids) = session();
        for (parent, is_state) in [(1, false), (0, false), (1, true), (1, false)] {
            let parent = AnnotationId(parent);
            let command = if is_state {
                set_review_state(
                    &mut ids,
                    &document.annotations,
                    parent,
                    ReviewStatus::Completed,
                    CommentMeta::default(),
                )
            } else {
                add_reply(
                    &mut ids,
                    &document.annotations,
                    parent,
                    "r",
                    CommentMeta::default(),
                )
            }
            .unwrap();
            apply(&mut document, &mut log, command);
        }
        (document, log, ids)
    }

    #[test]
    fn removing_a_thread_takes_its_replies_and_states_in_one_undoable_step() {
        let (mut document, mut log, _) = threaded_session();
        let before = document.annotations.clone();
        let depth = log.undo_depth();

        let command = remove_comment_thread(&document.annotations, AnnotationId(1)).unwrap();
        apply(&mut document, &mut log, command);

        assert_eq!(ids_of(&document), vec![0, 3]);
        assert_eq!(log.undo_depth(), depth + 1);
        assert!(log.undo(&mut document));
        assert_eq!(
            document.annotations, before,
            "undo restores the thread, its replies and their order"
        );
    }

    #[test]
    fn removing_a_root_through_the_session_takes_its_thread_with_it() {
        let (mut document, mut log, _) = threaded_session();

        let command = crate::remove_annotation(&document.annotations, AnnotationId(0)).unwrap();
        apply(&mut document, &mut log, command);

        assert_eq!(ids_of(&document), vec![1, 2, 4, 5]);
    }

    #[test]
    fn removing_one_reply_and_undoing_keeps_the_replies_in_order() {
        let (mut document, mut log, _) = threaded_session();
        let before = document.annotations.clone();

        let command = crate::remove_annotation(&document.annotations, AnnotationId(2)).unwrap();
        apply(&mut document, &mut log, command);
        assert_eq!(ids_of(&document), vec![0, 1, 3, 4, 5]);

        assert!(log.undo(&mut document));
        assert_eq!(
            document.annotations, before,
            "the reply is back in its slot"
        );
    }

    #[test]
    fn removing_an_earlier_state_and_undoing_keeps_the_later_one_latest() {
        let (mut document, mut log, mut ids) = session();
        for status in [ReviewStatus::Completed, ReviewStatus::None] {
            let command = set_review_state(
                &mut ids,
                &document.annotations,
                AnnotationId(0),
                status,
                CommentMeta::default(),
            )
            .unwrap();
            apply(&mut document, &mut log, command);
        }
        let before = document.annotations.clone();

        let command = crate::remove_annotation(&document.annotations, AnnotationId(2)).unwrap();
        apply(&mut document, &mut log, command);
        assert!(log.undo(&mut document));

        assert_eq!(
            document.annotations, before,
            "Completed must not come back after the reopen"
        );
    }

    #[test]
    fn only_a_thread_root_can_be_locked() {
        let (mut document, mut log, _) = threaded_session();
        let reply = AnnotationId(2);

        assert_eq!(
            set_comment_locked(&document.annotations, reply, true),
            Err(AnnotateError::UnsupportedOperation(
                "lock a comment that is not a thread root"
            ))
        );
        let lock = set_comment_locked(&document.annotations, AnnotationId(1), true)
            .unwrap()
            .unwrap();
        apply(&mut document, &mut log, lock);
    }

    #[test]
    fn a_bulk_removal_skips_locked_threads_and_is_one_step() {
        let (mut document, mut log, _) = threaded_session();
        let lock = set_comment_locked(&document.annotations, AnnotationId(0), true)
            .unwrap()
            .unwrap();
        apply(&mut document, &mut log, lock);
        let depth = log.undo_depth();

        let removal =
            remove_comment_threads(&document.annotations, &[AnnotationId(0), AnnotationId(1)])
                .unwrap();

        assert_eq!(removal.kept_locked, vec![AnnotationId(0)]);
        apply(
            &mut document,
            &mut log,
            removal.command.expect("one thread left"),
        );
        assert_eq!(ids_of(&document), vec![0, 3]);
        assert_eq!(log.undo_depth(), depth + 1);
    }

    #[test]
    fn a_bulk_removal_of_only_locked_threads_records_nothing() {
        let (mut document, mut log, _) = session();
        let lock = set_comment_locked(&document.annotations, AnnotationId(0), true)
            .unwrap()
            .unwrap();
        apply(&mut document, &mut log, lock);

        let removal = remove_comment_threads(&document.annotations, &[AnnotationId(0)]).unwrap();

        assert_eq!(removal.command, None);
        assert_eq!(removal.kept_locked, vec![AnnotationId(0)]);
        assert_eq!(
            remove_comment_threads(&document.annotations, &[AnnotationId(42)]),
            Err(AnnotateError::AnnotationNotFound(AnnotationId(42)))
        );
    }

    fn file_comment(id: u64, subtype: &str) -> Annotation {
        Annotation {
            id: AnnotationId(id),
            page: PageId(0),
            kind: AnnotationKind::FileComment {
                subtype: subtype.to_string(),
                rect: rect(),
                contents: "From the file".to_string(),
                meta: author("Acrobat user"),
            },
        }
    }

    /// A comment the file carried (lifted on open) is a thread root like a
    /// session one: it is replied to, resolved, retyped, locked and removed
    /// with its thread.
    #[test]
    fn a_file_comment_is_replied_to_resolved_retyped_locked_and_removed() {
        let (mut document, mut log, mut ids) = session();
        document.annotations.insert(file_comment(7, "Highlight"));
        let root = AnnotationId(7);
        assert!(is_thread_root(
            &document.annotations.get(root).unwrap().kind
        ));

        let reply = add_reply(&mut ids, &document.annotations, root, "Ok", author("Bea"))
            .expect("a file comment takes replies");
        apply(&mut document, &mut log, reply);
        let resolve = set_review_state(
            &mut ids,
            &document.annotations,
            root,
            ReviewStatus::Completed,
            CommentMeta::default(),
        )
        .expect("and a state");
        apply(&mut document, &mut log, resolve);

        let edit = edit_comment_text(&document, root, "Edited", Some(date(16)))
            .expect("retypes")
            .expect("changes");
        apply(&mut document, &mut log, edit);
        let AnnotationKind::FileComment { contents, meta, .. } =
            &document.annotations.get(root).unwrap().kind
        else {
            panic!("still a file comment");
        };
        assert_eq!(contents, "Edited");
        assert_eq!(meta.author.as_deref(), Some("Acrobat user"));
        assert_eq!(meta.modified, Some(date(16)));

        let lock = set_comment_locked(&document.annotations, root, true)
            .expect("a root locks")
            .expect("changes");
        apply(&mut document, &mut log, lock);
        assert!(matches!(
            remove_comment_thread(&document.annotations, root),
            Err(AnnotateError::Locked(_))
        ));
        let unlock = set_comment_locked(&document.annotations, root, false)
            .unwrap()
            .unwrap();
        apply(&mut document, &mut log, unlock);

        let before = document.annotations.clone();
        let removal = remove_comment_thread(&document.annotations, root).expect("removes");
        apply(&mut document, &mut log, removal);
        assert_eq!(ids_of(&document), vec![0, 1], "replies and states went too");
        assert!(log.undo(&mut document));
        assert_eq!(
            document.annotations, before,
            "undo puts every one back in place"
        );
    }

    /// A free-text box shows its text in its own appearance stream, which a
    /// lifted one keeps: retyping only `/Contents` would leave the page
    /// showing the old words.
    #[test]
    fn the_text_of_a_free_text_box_the_file_carried_is_not_retyped() {
        let mut document = Document::blank();
        document.annotations.insert(file_comment(3, "FreeText"));

        assert!(matches!(
            edit_comment_text(&document, AnnotationId(3), "New", None),
            Err(AnnotateError::UnsupportedOperation(_))
        ));
    }

    /// The same holds for a free-text box the file carried as a reply: the
    /// model keeps it as a `Reply`, and only the record of what it was
    /// lifted from knows it draws its own words.
    #[test]
    fn a_free_text_reply_the_file_carried_is_not_retyped_but_a_text_one_is() {
        let mut document = Document::blank();
        document.annotations.insert(file_comment(3, "Text"));
        for (id, subtype) in [(4, "FreeText"), (5, "Text")] {
            let reply = Annotation {
                id: AnnotationId(id),
                page: PageId(0),
                kind: AnnotationKind::Reply {
                    parent: AnnotationId(3),
                    contents: "From the file".to_string(),
                    meta: CommentMeta::default(),
                },
            };
            document.annotations.insert(reply.clone());
            document
                .file_annotations
                .insert(pdf_document::FileAnnotation {
                    object: pdf_document::FileObjectId {
                        number: id as u32,
                        generation: 0,
                    },
                    subtype: subtype.to_string(),
                    lifted: reply,
                    date: None,
                });
        }

        assert!(matches!(
            edit_comment_text(&document, AnnotationId(4), "New", None),
            Err(AnnotateError::UnsupportedOperation(_))
        ));
        assert!(edit_comment_text(&document, AnnotationId(5), "New", None)
            .unwrap()
            .is_some());
    }
}

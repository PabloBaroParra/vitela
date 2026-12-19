//! Deleting every thread the column shows at once (comments panel spec
//! §3.4, issue #909): all of them, or only what the search and the filter
//! leave on screen.
//!
//! The batch is one undo step — `pdf_annotate::remove_comment_threads`
//! builds a single `Command::RemoveAnnotations` — recorded through the
//! shell's one door for annotation edits, so a document that withholds the
//! annotate permission refuses it as it does a card's Delete.
//!
//! A thread that cannot be deleted is **skipped, not the batch refused**,
//! as the spec asks of every bulk delete: a locked thread, a comment the
//! file carried on a document certified against changing comments, a
//! read-only thread from an added PDF. The confirmation says how many will
//! be kept and the status line after says why.

use gtk::prelude::*;
use gtk::{gio, AlertDialog};
use pdf_annotate::AnnotateError;
use pdf_document::{AnnotationId, Document};

use super::model::CardModel;
use crate::app::annotations::command::{annotate_refusal, command_if, model, record_checked};
use crate::app::i18n::{tr, tr_args};
use crate::app::state::Viewer;

/// What deleting a set of threads would do: which go, and how many stay
/// and why.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Plan {
    /// The roots of the threads that can be deleted, in column order.
    pub(super) roots: Vec<AnnotationId>,
    /// Threads kept because they are locked.
    pub(super) locked: usize,
    /// Threads kept because the file's certification forbids it.
    pub(super) certified: usize,
    /// Read-only threads from an added PDF, which the model does not hold.
    pub(super) read_only: usize,
}

impl Plan {
    /// How many threads the batch leaves in place.
    pub(super) fn kept(&self) -> usize {
        self.locked + self.certified + self.read_only
    }

    /// One sentence per reason a thread is kept, in a fixed order.
    fn kept_sentences(&self) -> Vec<String> {
        [
            (self.locked, "comments-bulk-kept-locked"),
            (self.certified, "comments-bulk-kept-certified"),
            (self.read_only, "comments-bulk-kept-read-only"),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, key)| tr_args(key, &[("count", (count as i64).into())]))
        .collect()
    }
}

/// What deleting the threads of `cards` from `document` would do. Asked
/// of each thread alone, so one undeletable thread never hides the rest. A
/// card whose root has gone meanwhile counts for nothing: the column is a
/// rebuild behind, and the thread is already deleted.
pub(super) fn plan<'a>(
    document: &Document,
    cards: impl IntoIterator<Item = &'a CardModel>,
) -> Plan {
    let mut plan = Plan::default();
    for card in cards {
        let Some(root) = card.annotation else {
            plan.read_only += 1;
            continue;
        };
        match pdf_annotate::remove_comment_thread(&document.annotations, root) {
            Ok(command) => {
                if pdf_save::check_file_comment_edit(document, &command).is_ok() {
                    plan.roots.push(root);
                } else {
                    plan.certified += 1;
                }
            }
            Err(AnnotateError::Locked(_)) => plan.locked += 1,
            Err(_) => {}
        }
    }
    plan
}

/// Deletes the threads `roots` root as one undo step and answers how many
/// went. A locked one is skipped (it may have been locked since the plan);
/// a certified file comment refuses the whole step, recording nothing, as
/// a vanished root does.
pub(super) fn delete_threads(
    document: &mut Document,
    roots: &[AnnotationId],
) -> Result<usize, String> {
    let removal = pdf_annotate::remove_comment_threads(&document.annotations, roots)
        .map_err(|error| annotate_refusal(error, "annotate-comment-locked", "comments-gone"))?;
    let Some(command) = removal.command else {
        return Ok(0);
    };
    record_checked(document, command)?;
    Ok(roots.len() - removal.kept_locked.len())
}

/// The plan for the cards the column shows now, in the open document.
fn shown_plan(viewer: &Viewer) -> Option<Plan> {
    let models: Vec<CardModel> = {
        let state = viewer.comments.state.borrow();
        state
            .cards
            .iter()
            .filter(|card| card.shown)
            .map(|card| card.model.clone())
            .collect()
    };
    let state = viewer.state.borrow();
    let document = state.session.as_ref()?.document_model.as_ref()?;
    Some(plan(document, &models))
}

/// The header's "Delete shown comments": refuses at once where nothing
/// can go, otherwise asks first, saying how many threads will go and how
/// many will be kept.
pub(super) fn delete_shown_clicked(viewer: &Viewer) {
    // Where annotations cannot be edited the answer is known before asking.
    if let Some(refusal) = viewer.annotation_editing_refusal() {
        viewer.refuse(&refusal);
        return;
    }
    let Some(plan) = shown_plan(viewer) else {
        return;
    };
    if plan.roots.is_empty() {
        let mut words = vec![tr("comments-bulk-none")];
        words.extend(plan.kept_sentences());
        viewer.refuse(&words.join(" "));
        return;
    }
    let Some(window) = viewer.window() else {
        return;
    };
    let mut detail = vec![tr("comments-bulk-confirm-detail")];
    if plan.kept() > 0 {
        detail.push(tr_args(
            "comments-bulk-confirm-kept",
            &[("count", (plan.kept() as i64).into())],
        ));
    }
    let dialog = AlertDialog::builder()
        .message(tr_args(
            "comments-bulk-confirm",
            &[("count", (plan.roots.len() as i64).into())],
        ))
        .detail(detail.join("\n"))
        .buttons([tr("comments-cancel"), tr("comments-bulk-delete")])
        .cancel_button(0)
        // Deleting is undoable, but a batch is many threads: Enter keeps them.
        .default_button(0)
        .modal(true)
        .build();
    // The threads are the active tab's: it stays the active one until the
    // question is answered.
    let guard = crate::app::tabs::PromptGuard::hold(viewer);
    dialog.choose(Some(&window), None::<&gio::Cancellable>, {
        let viewer = viewer.clone();
        move |response| {
            drop(guard);
            if response == Ok(1) {
                delete_confirmed(&viewer, &plan);
            }
        }
    });
}

/// The batch was confirmed: deletes `plan`'s threads as one undo step and
/// says how many went and why any were kept.
pub(super) fn delete_confirmed(viewer: &Viewer, plan: &Plan) {
    let recorded = command_if(viewer, |session| {
        let deleted = delete_threads(model(session)?, &plan.roots)?;
        super::actions::forget_vanished_selection(session);
        if deleted == 0 {
            return Ok(None);
        }
        let mut words = vec![tr_args(
            "comments-bulk-did-delete",
            &[("count", (deleted as i64).into())],
        )];
        // Locked since the plan: skipped by the core, and said so too.
        let late = Plan {
            locked: plan.locked + plan.roots.len() - deleted,
            ..plan.clone()
        };
        words.extend(late.kept_sentences());
        Ok(Some(words.join(" ")))
    });
    if recorded {
        // The button pressed may be greyed out, or the whole column hidden,
        // once the cards go: the keyboard focus is moved somewhere stable
        // before GTK picks a fallback that can scroll the canvas.
        let column = &viewer.comments;
        let focus = viewer
            .window()
            .and_then(|window| gtk::prelude::GtkWindowExt::focus(&window));
        if focus.is_some_and(|focus| focus.is_ancestor(&column.root)) {
            column.filter.grab_focus();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use pdf_document::{Annotation, AnnotationKind, CommentMeta, PageId, Rect};

    use super::super::filter::CommentKind;
    use super::super::model::CardKey;

    fn note(id: u64, text: &str) -> Annotation {
        pdf_annotate::text_note(
            AnnotationId(id),
            PageId(0),
            Rect {
                x: 72.0,
                y: 72.0 + id as f64 * 30.0,
                width: 20.0,
                height: 20.0,
            },
            text,
        )
    }

    fn reply_to(id: u64, parent: u64) -> Annotation {
        Annotation {
            id: AnnotationId(id),
            page: PageId(0),
            kind: AnnotationKind::Reply {
                parent: AnnotationId(parent),
                contents: "reply".into(),
                meta: CommentMeta::default(),
            },
        }
    }

    fn locked(id: u64) -> Annotation {
        let mut note = note(id, "locked");
        if let Some(meta) = note.kind.comment_meta_mut() {
            meta.locked = true;
        }
        note
    }

    fn document_with(annotations: impl IntoIterator<Item = Annotation>) -> Document {
        let mut document = Document::blank();
        for annotation in annotations {
            document.annotations.insert(annotation);
        }
        document
    }

    fn card(annotation: Option<u64>) -> CardModel {
        CardModel {
            key: match annotation {
                Some(id) => CardKey::Annotation(AnnotationId(id)),
                None => CardKey::File {
                    page: 0,
                    ordinal: 0,
                },
            },
            annotation: annotation.map(AnnotationId),
            page: 0,
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 1.0,
            },
            author: None,
            date: None,
            text: String::new(),
            replies: Vec::new(),
            resolved: false,
            locked: false,
            text_editable: false,
            kind: CommentKind::Note,
            color: None,
        }
    }

    fn ids(document: &Document) -> Vec<u64> {
        document.annotations.iter().map(|a| a.id.0).collect()
    }

    fn undo(document: &mut Document) {
        let mut log = std::mem::take(&mut document.pending_edits);
        assert!(log.undo(document), "one undo step");
        document.pending_edits = log;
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
    fn the_plan_keeps_locked_certified_and_read_only_threads_and_says_why() {
        let mut document =
            document_with([note(1, "a"), locked(2), note(3, "carried"), note(4, "b")]);
        certified_carrying(&mut document, 3);
        let cards = [
            card(Some(1)),
            card(Some(2)),
            card(Some(3)),
            card(None),
            card(Some(4)),
        ];

        let plan = plan(&document, &cards);

        assert_eq!(
            plan,
            Plan {
                roots: vec![AnnotationId(1), AnnotationId(4)],
                locked: 1,
                certified: 1,
                read_only: 1,
            }
        );
        assert_eq!(plan.kept(), 3);
        assert_eq!(plan.kept_sentences().len(), 3);
    }

    #[test]
    fn a_card_whose_thread_is_gone_counts_for_nothing() {
        let document = document_with([note(1, "a")]);
        let plan = plan(&document, &[card(Some(1)), card(Some(9))]);
        assert_eq!(plan.roots, [AnnotationId(1)]);
        assert_eq!(plan.kept(), 0);
    }

    #[test]
    fn deleting_several_threads_is_one_undo_step_that_restores_them_all() {
        let mut document = document_with([
            note(1, "a"),
            reply_to(2, 1),
            note(3, "b"),
            note(4, "kept"),
            reply_to(5, 3),
        ]);

        let deleted = delete_threads(&mut document, &[AnnotationId(1), AnnotationId(3)]);

        assert_eq!(deleted, Ok(2));
        assert_eq!(ids(&document), [4]);
        assert_eq!(document.pending_edits.undo_depth(), 1);
        undo(&mut document);
        assert_eq!(ids(&document), [1, 2, 3, 4, 5]);
    }

    #[test]
    fn a_thread_locked_since_the_plan_is_skipped() {
        let mut document = document_with([note(1, "a"), locked(2)]);
        let deleted = delete_threads(&mut document, &[AnnotationId(1), AnnotationId(2)]);
        assert_eq!(deleted, Ok(1));
        assert_eq!(ids(&document), [2]);
    }

    #[test]
    fn only_locked_threads_record_nothing() {
        let mut document = document_with([locked(1)]);
        assert_eq!(delete_threads(&mut document, &[AnnotationId(1)]), Ok(0));
        assert_eq!(document.pending_edits.undo_depth(), 0);
    }

    #[test]
    fn a_certified_comment_refuses_the_whole_step() {
        let mut document = document_with([note(1, "carried"), note(2, "mine")]);
        certified_carrying(&mut document, 1);

        let deleted = delete_threads(&mut document, &[AnnotationId(1), AnnotationId(2)]);

        assert_eq!(deleted, Err(tr("annotate-comment-certified")));
        assert_eq!(ids(&document), [1, 2], "nothing deleted");
        assert_eq!(document.pending_edits.undo_depth(), 0);
    }
}

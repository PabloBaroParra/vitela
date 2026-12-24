//! The selected annotation's right-click menu (issue #918): Edit, Recolor,
//! Reply, Duplicate, Lock or Unlock, and Delete, without a trip to the
//! tools panel or the comments column.
//!
//! Every entry runs what a button, a key or a comment card already runs —
//! the toolbar's Edit text and Delete, a recent swatch's recolour, Ctrl+D,
//! the card's editor, reply field and lock — so a refusal, an undo step and
//! a status line come out the same whichever door was used.
//!
//! What this module decides is only which entries are offered greyed, and
//! why ([`Offer`]): the document withholding annotation edits greys them
//! all; a locked comment greys everything but Unlock (comments spec §9.5);
//! and an entry that has nothing to act on — no text, no colour, no thread
//! — says so. Locking is a comment's: the model carries no lock for ink,
//! shapes, stamps, text boxes or plain markup.

use gtk::prelude::*;
use pdf_document::{Annotation, AnnotationId, AnnotationKind, Color, Restack};

use crate::app::comments::{self, CardRequest};
use crate::app::context_menu::{Entry, Sections};
use crate::app::i18n::tr;
use crate::app::shortcuts;
use crate::app::state::Viewer;
use crate::app::z_order;

use super::recent_colors::color_hex;
use super::{MARKUP_PRESETS, SELECTION_GONE};

/// The reading toolbar's preset colours (`MARKUP_PRESETS`), by name.
const PRESET_NAMES: [&str; 5] = [
    "annotate-color-yellow",
    "annotate-color-green",
    "annotate-color-blue",
    "annotate-color-pink",
    "annotate-color-red",
];

/// What the menu offers for the annotation selected when it opens, and why
/// each greyed entry is greyed (`Some(reason)`).
#[derive(Clone, Debug, PartialEq)]
struct Offer {
    id: AnnotationId,
    /// How Edit retypes it, or why it cannot.
    edit: Result<EditBy, String>,
    recolor: Option<String>,
    reply: Option<String>,
    duplicate: Option<String>,
    /// Whether it is a locked comment, and why the lock cannot be toggled.
    locked: bool,
    lock: Option<String>,
    delete: Option<String>,
    /// Why each of `Restack::ALL` is greyed (#935).
    restack: [Option<String>; 4],
}

/// The way Edit retypes the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditBy {
    /// A text box: the toolbar's Edit text dialog.
    TextBox,
    /// A comment: its card's editor.
    Card,
}

impl Offer {
    /// The offer for `annotation` in `document`, where `refusal` is the
    /// document's refusal of annotation edits, if any.
    fn new(
        annotation: &Annotation,
        document: &pdf_document::Document,
        refusal: Option<String>,
    ) -> Self {
        let kind = &annotation.kind;
        let root = pdf_annotate::is_thread_root(kind);
        let locked = kind.comment_meta().is_some_and(|meta| meta.locked);
        // The document's refusal outranks everything, Unlock included; a
        // lock outranks the rest, and leaves only Unlock.
        let gate = |locked_key: &str| refusal.clone().or_else(|| locked.then(|| tr(locked_key)));
        let change = || gate("annotate-comment-locked-change");
        let edit = match change() {
            Some(reason) => Err(reason),
            None if matches!(kind, AnnotationKind::FreeText { .. }) => Ok(EditBy::TextBox),
            None if root => {
                match pdf_annotate::edit_comment_text(document, annotation.id, "", None) {
                    Err(pdf_annotate::AnnotateError::UnsupportedOperation(_)) => {
                        Err(tr("annotate-menu-file-text"))
                    }
                    _ => Ok(EditBy::Card),
                }
            }
            None => Err(tr("annotate-menu-no-text")),
        };
        Self {
            id: annotation.id,
            edit,
            recolor: change().or_else(|| {
                (!super::style::supports_restyle(annotation)).then(|| tr("annotate-menu-no-color"))
            }),
            reply: change().or_else(|| (!root).then(|| tr("annotate-menu-no-thread"))),
            duplicate: change(),
            locked,
            lock: refusal
                .clone()
                .or_else(|| (!root).then(|| tr("annotate-menu-lock-comments-only"))),
            delete: gate("annotate-comment-locked"),
            restack: {
                let offered = pdf_annotate::annotation_restack_offer(document, annotation.id);
                let mut reasons = [None, None, None, None];
                for ((reason, result), to) in reasons.iter_mut().zip(offered).zip(Restack::ALL) {
                    *reason = refusal.clone().or_else(|| {
                        result
                            .err()
                            .map(|refused| tr(super::restack::refusal_key(refused, to)))
                    });
                }
                reasons
            },
        }
    }
}

/// The offer for the annotation selected now, if there is one.
fn offer(viewer: &Viewer) -> Option<Offer> {
    let refusal = viewer.annotation_editing_refusal();
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let document = session.document_model.as_ref()?;
    let annotation = document.annotations.get(session.selected_annotation?)?;
    Some(Offer::new(annotation, document, refusal))
}

/// The menu of the annotation selected now; empty without one.
pub(crate) fn entries(viewer: &Viewer) -> Sections {
    let Some(offer) = offer(viewer) else {
        return Vec::new();
    };
    let id = offer.id;
    // Each entry acts on the annotation the menu was opened on, and on
    // nothing if the selection has moved on by the time it runs.
    let on_it = |run: fn(&Viewer, AnnotationId)| {
        let viewer = viewer.clone();
        move || {
            if still_selected(&viewer, id) {
                run(&viewer, id);
            } else {
                viewer.refuse(&tr(SELECTION_GONE));
            }
        }
    };

    let edit = match offer.edit {
        Ok(EditBy::TextBox) => Entry::new(tr("annotate-menu-edit"), on_it(edit_text_box)),
        Ok(EditBy::Card) => Entry::new(tr("annotate-menu-edit"), on_it(edit_comment)),
        Err(reason) => Entry::new(tr("annotate-menu-edit"), || {}).refused(Some(reason)),
    };
    let recolor = match offer.recolor {
        None => Entry::submenu(tr("annotate-menu-recolor"), recolor_sections(viewer, id)),
        refused => Entry::new(tr("annotate-menu-recolor"), || {}).refused(refused),
    };
    let reply = Entry::new(tr("comments-reply"), on_it(reply)).refused(offer.reply);
    let duplicate = Entry::new(tr("annotate-menu-duplicate"), on_it(duplicate))
        .shortcut(shortcuts::DUPLICATE)
        .refused(offer.duplicate);
    let lock = if offer.locked {
        Entry::new(tr("comments-unlock"), on_it(unlock))
    } else {
        Entry::new(tr("comments-lock"), on_it(lock))
    }
    .refused(offer.lock);
    let delete = Entry::new(tr("annotate-delete"), on_it(delete))
        .shortcut(shortcuts::DELETE)
        .refused(offer.delete);
    let order = Restack::ALL
        .into_iter()
        .zip(offer.restack)
        .map(|(to, refused)| {
            let viewer = viewer.clone();
            Entry::new(tr(z_order::label_key(to)), move || {
                if still_selected(&viewer, id) {
                    super::restack::restack_id(&viewer, id, to);
                } else {
                    viewer.refuse(&tr(SELECTION_GONE));
                }
            })
            .shortcut(z_order::shortcut(to))
            .refused(refused)
        })
        .collect();
    vec![
        vec![edit, recolor, reply],
        vec![duplicate, lock],
        order,
        vec![delete],
    ]
}

/// Recolor's submenu: the reading toolbar's presets, the recent colours
/// that are not among them, and the colour dialog.
fn recolor_sections(viewer: &Viewer, id: AnnotationId) -> Sections {
    let swatch = |label: String, color: Color| {
        let viewer = viewer.clone();
        Entry::new(label, move || {
            if still_selected(&viewer, id) {
                super::style::pick_recent_color(&viewer, color);
            } else {
                viewer.refuse(&tr(SELECTION_GONE));
            }
        })
    };
    let presets = MARKUP_PRESETS
        .iter()
        .zip(PRESET_NAMES)
        .map(|(&color, name)| swatch(tr(name), color))
        .collect();
    let recent = viewer
        .state
        .borrow()
        .recent_colors
        .colors()
        .iter()
        .filter(|color| !MARKUP_PRESETS.contains(color))
        .map(|&color| swatch(color_hex(color), color))
        .collect();
    let other = Entry::new(tr("annotate-menu-other-color"), {
        let viewer = viewer.clone();
        move || {
            if still_selected(&viewer, id) {
                super::style::choose_restyle_color(&viewer);
            }
        }
    });
    vec![presets, recent, vec![other]]
}

fn still_selected(viewer: &Viewer, id: AnnotationId) -> bool {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .is_some_and(|session| session.selected_annotation == Some(id))
}

fn edit_text_box(viewer: &Viewer, _: AnnotationId) {
    super::freetext::edit_selected_text(viewer);
}

fn edit_comment(viewer: &Viewer, id: AnnotationId) {
    comments::open_card_for(viewer, id, CardRequest::Edit);
}

fn reply(viewer: &Viewer, id: AnnotationId) {
    comments::open_card_for(viewer, id, CardRequest::Reply);
}

fn duplicate(viewer: &Viewer, _: AnnotationId) {
    super::duplicate(viewer);
}

fn lock(viewer: &Viewer, id: AnnotationId) {
    comments::set_locked(viewer, id, true);
}

fn unlock(viewer: &Viewer, id: AnnotationId) {
    comments::set_locked(viewer, id, false);
}

fn delete(viewer: &Viewer, _: AnnotationId) {
    viewer.annotation_buttons.delete_selection.emit_clicked();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::i18n::{has_message, Language};
    use crate::app::test_fixtures::a_highlight;
    use pdf_document::{CommentMeta, Document, MarkupComment, Page, PageId, PageSize, Rotation};

    fn document(annotation: &Annotation) -> Document {
        let mut document = Document::with_pages(vec![Page::base(
            PageId(0),
            0,
            PageSize::A4,
            pdf_document::Orientation::Portrait,
            Rotation::None,
        )]);
        document.annotations.insert(annotation.clone());
        document
    }

    fn commented(locked: bool) -> Annotation {
        let mut highlight = a_highlight(1, PageId(0));
        if let AnnotationKind::Highlight { comment, .. } = &mut highlight.kind {
            *comment = Some(MarkupComment {
                contents: "why?".to_owned(),
                meta: CommentMeta {
                    locked,
                    ..Default::default()
                },
            });
        }
        highlight
    }

    fn offer_for(annotation: &Annotation, refusal: Option<&str>) -> Offer {
        Offer::new(
            annotation,
            &document(annotation),
            refusal.map(str::to_owned),
        )
    }

    #[test]
    fn a_plain_highlight_recolours_duplicates_and_deletes_but_has_no_text_or_thread() {
        let offer = offer_for(&a_highlight(1, PageId(0)), None);
        assert_eq!(offer.edit, Err(tr("annotate-menu-no-text")));
        assert_eq!(offer.recolor, None);
        assert_eq!(offer.reply, Some(tr("annotate-menu-no-thread")));
        assert_eq!(offer.duplicate, None);
        assert!(!offer.locked);
        assert_eq!(offer.lock, Some(tr("annotate-menu-lock-comments-only")));
        assert_eq!(offer.delete, None);
    }

    #[test]
    fn a_commented_highlight_edits_in_its_card_and_takes_replies_and_a_lock() {
        let offer = offer_for(&commented(false), None);
        assert_eq!(offer.edit, Ok(EditBy::Card));
        assert_eq!(offer.recolor, None);
        assert_eq!(offer.reply, None);
        assert_eq!(offer.lock, None);
        assert_eq!(offer.delete, None);
    }

    /// Spec §9.5: the padlock leaves only Unlock, and every other entry
    /// says why it is greyed.
    #[test]
    fn a_locked_comment_offers_only_unlock() {
        let offer = offer_for(&commented(true), None);
        let change = tr("annotate-comment-locked-change");
        assert!(offer.locked);
        assert_eq!(offer.edit, Err(change.clone()));
        assert_eq!(offer.recolor, Some(change.clone()));
        assert_eq!(offer.reply, Some(change.clone()));
        assert_eq!(offer.duplicate, Some(change));
        assert_eq!(offer.delete, Some(tr("annotate-comment-locked")));
        assert_eq!(offer.lock, None, "unlocking is always allowed");
    }

    /// A document that withholds annotation edits greys everything with its
    /// own refusal, Unlock included.
    #[test]
    fn the_documents_refusal_greys_every_entry_first() {
        let offer = offer_for(&commented(true), Some("No annotating here."));
        let refused = Some("No annotating here.".to_owned());
        assert_eq!(offer.edit, Err("No annotating here.".to_owned()));
        for reason in [
            &offer.recolor,
            &offer.reply,
            &offer.duplicate,
            &offer.lock,
            &offer.delete,
        ] {
            assert_eq!(reason, &refused);
        }
    }

    /// A free-text box the file carried is a comment whose words its own
    /// appearance draws: it takes a reply and a lock, never a retype.
    #[test]
    fn a_text_box_the_file_carried_cannot_be_retyped() {
        let carried = Annotation {
            id: AnnotationId(1),
            page: PageId(0),
            kind: AnnotationKind::FileComment {
                subtype: "FreeText".to_owned(),
                rect: pdf_document::Rect {
                    x: 10.0,
                    y: 10.0,
                    width: 50.0,
                    height: 20.0,
                },
                contents: "Typed".to_owned(),
                meta: CommentMeta::default(),
            },
        };
        let offer = offer_for(&carried, None);
        assert_eq!(offer.edit, Err(tr("annotate-menu-file-text")));
        assert_eq!(offer.recolor, Some(tr("annotate-menu-no-color")));
        assert_eq!(offer.reply, None);
        assert_eq!(offer.lock, None);
    }

    #[test]
    fn every_preset_has_a_name_in_both_languages() {
        for name in PRESET_NAMES {
            for language in [Language::English, Language::Spanish] {
                assert!(has_message(language, name), "{name} in {language:?}");
            }
        }
    }
}

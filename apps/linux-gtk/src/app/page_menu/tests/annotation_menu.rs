//! The annotation's right-click menu (issue #918): recolour, reply, edit,
//! lock and unlock from the canvas, on the same one-page canvas as the
//! page menu's cases.

use gtk::prelude::*;
use pdf_document::{Annotation, AnnotationId, AnnotationKind, Color, CommentMeta, MarkupComment};

use super::{Canvas, ON_THE_HIGHLIGHT};
use crate::app::annotations::recent_colors::color_hex;
use crate::app::annotations::MARKUP_PRESETS;
use crate::app::context_menu::{press_menu_key, take_opened};
use crate::app::i18n::tr;
use crate::app::state::AnnotationAccess;
use crate::app::test_support::{pump, wait_until};

const ROOT: AnnotationId = AnnotationId(1);

impl Canvas {
    /// Turns the highlight into a comment on its text, `locked` or not.
    fn make_comment(&self, locked: bool) {
        {
            let mut state = self.viewer().state.borrow_mut();
            let session = state.session.as_mut().expect("a session");
            // What the comments column's fingerprint watches for a change.
            session.edit_revision += 1;
            let document = session.document_model.as_mut().expect("a document");
            let mut highlight = document.annotations.get(ROOT).cloned().expect("the mark");
            if let AnnotationKind::Highlight { comment, .. } = &mut highlight.kind {
                *comment = Some(MarkupComment {
                    contents: "Why this?".to_owned(),
                    meta: CommentMeta {
                        locked,
                        ..Default::default()
                    },
                });
            }
            document.annotations.replace(highlight);
        }
        crate::app::annotations::update_annotation_controls(self.viewer());
        pump();
    }

    fn root(&self) -> Annotation {
        self.viewer()
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.document_model.as_ref())
            .and_then(|document| document.annotations.get(ROOT).cloned())
            .expect("the annotation")
    }

    fn color(&self) -> Color {
        match self.root().kind {
            AnnotationKind::Highlight { color, .. } => color,
            other => panic!("not a highlight: {other:?}"),
        }
    }

    fn is_locked(&self) -> bool {
        self.root()
            .kind
            .comment_meta()
            .is_some_and(|meta| meta.locked)
    }

    fn undo_depth(&self) -> usize {
        self.viewer()
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.document_model.as_ref())
            .map_or(0, |document| document.pending_edits.undo_depth())
    }

    fn undo(&self) {
        self.viewer().undo_action.activate(None);
        pump();
    }
}

/// Recolor opens the reading toolbar's presets, the recent colours that
/// are not among them, and the colour dialog; a pick is one undo step and
/// becomes the newest recent colour.
#[gtk::test]
fn gtk_ui_recolor_offers_presets_recent_colours_and_the_dialog() {
    let canvas = Canvas::new(900);
    let purple = Color {
        r: 0x80,
        g: 0x00,
        b: 0x80,
    };
    {
        let mut state = canvas.viewer().state.borrow_mut();
        state.recent_colors.remember(MARKUP_PRESETS[0]);
        state.recent_colors.remember(purple);
    }
    let menu = canvas.right_click(ON_THE_HIGHLIGHT);
    let recolor = tr("annotate-menu-recolor");
    assert!(menu.opens_submenu(&recolor));
    assert_eq!(
        menu.submenu_labels(&recolor),
        [
            tr("annotate-color-yellow"),
            tr("annotate-color-green"),
            tr("annotate-color-blue"),
            tr("annotate-color-pink"),
            tr("annotate-color-red"),
            color_hex(purple),
            tr("annotate-menu-other-color"),
        ],
        "a recent colour that is a preset is not offered twice"
    );

    let before = canvas.color();
    menu.choose(&tr("annotate-color-blue"));
    pump();
    assert_eq!(canvas.color(), MARKUP_PRESETS[2]);
    assert_eq!(canvas.undo_depth(), 1);
    assert_eq!(
        canvas.viewer().state.borrow().recent_colors.colors()[0],
        MARKUP_PRESETS[2],
        "remembered as the newest recent colour"
    );
    canvas.undo();
    assert_eq!(canvas.color(), before, "one undo step");
}

/// A locked comment offers only Unlock; everything else is greyed with the
/// lock as its reason. Unlock is one undo step, and Lock puts it back.
#[gtk::test]
fn gtk_ui_a_locked_comment_offers_only_unlock() {
    let canvas = Canvas::new(900);
    canvas.make_comment(true);
    let menu = canvas.right_click(ON_THE_HIGHLIGHT);
    let change = tr("annotate-comment-locked-change");
    for (label, reason) in [
        ("annotate-menu-edit", change.clone()),
        ("annotate-menu-recolor", change.clone()),
        ("comments-reply", change.clone()),
        ("annotate-menu-duplicate", change.clone()),
        ("annotate-delete", tr("annotate-comment-locked")),
    ] {
        assert!(!menu.is_enabled(&tr(label)), "{label}");
        assert_eq!(menu.tooltip(&tr(label)), Some(reason), "{label}");
    }
    assert!(
        !menu.opens_submenu(&tr("annotate-menu-recolor")),
        "a greyed Recolor opens nothing"
    );
    assert!(!menu.labels().contains(&tr("comments-lock")));
    assert!(menu.is_enabled(&tr("comments-unlock")));

    let said = canvas.viewer().said_log();
    menu.choose(&tr("comments-unlock"));
    pump();
    assert!(!canvas.is_locked());
    assert_eq!(canvas.undo_depth(), 1);
    assert!(
        said.borrow().contains(&tr("comments-did-unlock")),
        "{:?}",
        said.borrow()
    );

    let menu = canvas.right_click(ON_THE_HIGHLIGHT);
    assert!(menu.is_enabled(&tr("annotate-delete")), "unlocked again");
    menu.choose(&tr("comments-lock"));
    pump();
    assert!(canvas.is_locked());
    canvas.undo();
    assert!(!canvas.is_locked(), "Lock was one undo step");
}

/// Reply shows the comments column the user hid, focuses the comment's
/// card and puts the keyboard in its reply field.
#[gtk::test]
fn gtk_ui_reply_opens_the_hidden_column_on_the_reply_field() {
    let canvas = Canvas::new(900);
    canvas.make_comment(false);
    let comments = &canvas.viewer().comments;
    assert!(wait_until(|| comments.toggle.is_active()), "shown for it");
    comments.toggle.set_active(false);
    pump();
    assert!(!comments.root.is_visible(), "the user hid the column");

    let menu = canvas.right_click(ON_THE_HIGHLIGHT);
    assert!(menu.is_enabled(&tr("comments-reply")));
    menu.choose(&tr("comments-reply"));
    pump();

    assert!(comments.root.is_visible(), "shown again");
    assert!(comments.toggle.is_active());
    let probe = || crate::app::comments::card_probe(canvas.viewer(), ROOT);
    assert!(
        wait_until(|| probe().is_some_and(|(focused, _, replying)| focused && replying)),
        "the card is focused on its reply field: {:?}",
        probe()
    );
    assert_eq!(canvas.undo_depth(), 0, "replying records nothing yet");
}

/// Edit on a comment opens its card's editor.
#[gtk::test]
fn gtk_ui_edit_opens_a_comments_card_editor() {
    let canvas = Canvas::new(900);
    canvas.make_comment(false);
    let menu = canvas.right_click(ON_THE_HIGHLIGHT);
    assert!(menu.is_enabled(&tr("annotate-menu-edit")));
    menu.choose(&tr("annotate-menu-edit"));
    pump();
    let probe = || crate::app::comments::card_probe(canvas.viewer(), ROOT);
    assert!(
        wait_until(|| probe().is_some_and(|(focused, editing, _)| focused && editing)),
        "the card's editor is open: {:?}",
        probe()
    );
}

/// Duplicate is Ctrl+D's copy, as one undo step.
#[gtk::test]
fn gtk_ui_duplicate_copies_the_annotation() {
    let canvas = Canvas::new(900);
    let menu = canvas.right_click(ON_THE_HIGHLIGHT);
    menu.choose(&tr("annotate-menu-duplicate"));
    pump();
    assert_eq!(canvas.annotation_count(), 2);
    assert_ne!(canvas.selected(), Some(ROOT), "the copy is selected");
    canvas.undo();
    assert_eq!(canvas.annotation_count(), 1);
}

/// Where the document withholds annotation edits, the Menu key on a
/// selected annotation still opens its menu, every entry greyed with the
/// document's refusal as its reason.
#[gtk::test]
fn gtk_ui_a_document_refusing_annotation_edits_greys_every_entry_with_its_reason() {
    let canvas = Canvas::new(900);
    canvas.make_comment(true);
    let refusal = {
        let mut state = canvas.viewer().state.borrow_mut();
        let session = state.session.as_mut().expect("a session");
        session.selected_annotation = Some(ROOT);
        session.annotation_access = AnnotationAccess::Forbidden;
        session.annotation_access.refusal().expect("a refusal")
    };
    crate::app::annotations::update_annotation_controls(canvas.viewer());
    assert!(press_menu_key(&canvas.viewer().scroll));
    let menu = take_opened().expect("the annotation's menu");
    // Edit, Recolor, Reply, Duplicate, Lock, the four of Order, Delete.
    assert_eq!(menu.labels().len(), 10);
    for label in menu.labels() {
        assert!(!menu.is_enabled(&label), "{label}");
        assert_eq!(menu.tooltip(&label), Some(refusal.clone()), "{label}");
    }
}

/// While annotations are hidden (#904) a right-click on one selects
/// nothing, and the page's own menu opens.
#[gtk::test]
fn gtk_ui_hidden_annotations_get_the_pages_menu() {
    let canvas = Canvas::new(900);
    crate::app::annotation_visibility::set_shown(canvas.viewer(), false);
    let menu = canvas.right_click(ON_THE_HIGHLIGHT);
    assert_eq!(canvas.selected(), None);
    assert!(menu.labels().contains(&tr("page-menu-organize")));
    assert!(!menu.labels().contains(&tr("annotate-menu-recolor")));
    drop(menu);
    crate::app::annotation_visibility::set_shown(canvas.viewer(), true);
}

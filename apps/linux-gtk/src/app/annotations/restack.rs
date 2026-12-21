//! Restacking the selected annotation (#935): moving it up or down the
//! page's paint order, which is the order the overlay paints the session's
//! annotations in and the order a save lists them in `/Annots`.
//!
//! Only annotations this session drew restack, among each other
//! (`pdf_annotate::restack_annotation`): one the file carried is drawn by
//! the page render in the file's own order. Replies and review states
//! paint nothing of their own, and a locked comment does not move. Each is
//! one `Command::RestackAnnotation` through [`command`], so one undo step
//! with the refusals every annotation edit has.

use pdf_annotate::RestackRefusal;
use pdf_document::{AnnotationId, Restack};

use crate::app::i18n::tr;
use crate::app::state::Viewer;
use crate::app::z_order;

use super::command::{command, model, record_checked};
use super::SELECTION_GONE;

/// The message for `refusal` of `to`.
pub(super) fn refusal_key(refusal: RestackRefusal, to: Restack) -> &'static str {
    match refusal {
        RestackRefusal::NotFound => SELECTION_GONE,
        RestackRefusal::FromFile => "restack-file-annotation",
        RestackRefusal::NotPainted => "restack-not-painted",
        RestackRefusal::Locked => "annotate-comment-locked-change",
        RestackRefusal::NothingAbove
        | RestackRefusal::NothingBelow
        | RestackRefusal::AlreadyFront
        | RestackRefusal::AlreadyBack => z_order::no_op_key(to),
    }
}

/// Every message this module may say.
#[cfg(test)]
pub(crate) fn refusal_keys() -> Vec<&'static str> {
    vec![
        SELECTION_GONE,
        "restack-file-annotation",
        "restack-not-painted",
        "annotate-comment-locked-change",
    ]
}

/// Restacks the selected annotation to `to` as one undo step, or says why
/// not. Does nothing without a selection or in content-edit mode.
pub(crate) fn restack(viewer: &Viewer, to: Restack) {
    let selected = {
        let state = viewer.state.borrow();
        if state.content_edit_mode {
            return;
        }
        state
            .session
            .as_ref()
            .and_then(|session| session.selected_annotation)
    };
    let Some(id) = selected else {
        return;
    };
    restack_id(viewer, id, to);
}

/// Restacks annotation `id` to `to` through [`command`].
pub(super) fn restack_id(viewer: &Viewer, id: AnnotationId, to: Restack) {
    command(viewer, |session| {
        let document = model(session)?;
        let restacked = pdf_annotate::restack_annotation(document, id, to)
            .map_err(|refused| tr(refusal_key(refused, to)))?;
        record_checked(document, restacked)?;
        Ok(tr(z_order::done_key(to)))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::annotations::update_annotation_controls;
    use crate::app::content_edit::test_support::Fixture;
    use crate::app::context_menu::{press_menu_key, take_opened};
    use crate::app::test_support::wait_until;
    use gtk::prelude::*;
    use pdf_document::{Color, Rect};
    use pdf_render::PageRotation;

    const RED: Color = Color { r: 255, g: 0, b: 0 };

    /// Out of content-edit mode: shapes 1 and 2 overlapping, 3 apart, drawn
    /// in that order, with 1 selected.
    fn fixture() -> Fixture {
        let fixture = Fixture::new(PageRotation::None);
        let viewer = fixture.viewer();
        {
            let mut state = viewer.state.borrow_mut();
            state.content_edit_mode = false;
            let session = state.session.as_mut().unwrap();
            let page = session.backend_page_id(0).unwrap();
            let annotations = &mut session.document_model.as_mut().unwrap().annotations;
            for (id, x) in [(1, 100.0), (2, 150.0), (3, 400.0)] {
                let area = Rect {
                    x,
                    y: 300.0,
                    width: 80.0,
                    height: 80.0,
                };
                annotations.insert(pdf_annotate::shape(AnnotationId(id), page, area, RED));
            }
            session.next_annotation_id = 10;
            session.selected_annotation = Some(AnnotationId(1));
        }
        update_annotation_controls(viewer);
        fixture
    }

    fn order(viewer: &Viewer) -> Vec<u64> {
        let state = viewer.state.borrow();
        let document = state.session.as_ref().unwrap().document_model.as_ref();
        document
            .unwrap()
            .annotations
            .iter()
            .map(|a| a.id.0)
            .collect()
    }

    fn press(viewer: &Viewer, to: Restack) {
        let index = Restack::ALL.iter().position(|it| *it == to).unwrap();
        let action = &viewer.annotation_buttons.restack_actions[index];
        assert!(action.is_enabled(), "{to:?} is live");
        action.activate(None);
    }

    #[gtk::test]
    fn gtk_ui_the_keys_restack_the_selected_annotation_one_undo_step_each() {
        let fixture = fixture();
        let viewer = fixture.viewer();
        let said = viewer.said_log();

        press(viewer, Restack::Forward);
        assert_eq!(order(viewer), [2, 1, 3], "past the overlapping one only");
        assert!(
            said.borrow().contains(&tr("restack-done-forward")),
            "{said:?}"
        );

        press(viewer, Restack::ToFront);
        assert_eq!(order(viewer), [2, 3, 1]);

        press(viewer, Restack::ToBack);
        assert_eq!(order(viewer), [1, 2, 3]);

        viewer.undo_action.activate(None);
        assert_eq!(order(viewer), [2, 3, 1]);
    }

    #[gtk::test]
    fn gtk_ui_a_direction_that_changes_nothing_is_refused_and_greyed() {
        let fixture = fixture();
        let viewer = fixture.viewer();
        let said = viewer.said_log();

        press(viewer, Restack::Backward);
        assert_eq!(order(viewer), [1, 2, 3]);
        assert!(
            said.borrow().contains(&tr("restack-nothing-below")),
            "{said:?}"
        );

        take_opened();
        assert!(press_menu_key(&viewer.scroll));
        let menu = take_opened().expect("the annotation's menu");
        for (to, reason) in [
            (Restack::Forward, None),
            (Restack::Backward, Some(tr("restack-nothing-below"))),
            (Restack::ToFront, None),
            (Restack::ToBack, Some(tr("restack-already-back"))),
        ] {
            let label = tr(z_order::label_key(to));
            assert_eq!(menu.accel(&label), Some(z_order::shortcut(to).accel));
            assert_eq!(menu.reason(&label), reason, "{to:?}");
        }
        menu.choose(&tr(z_order::label_key(Restack::ToFront)));
        drop(menu);
        assert!(wait_until(|| order(viewer) == [2, 3, 1]));
    }

    /// An annotation the file carried keeps the file's order.
    #[gtk::test]
    fn gtk_ui_an_annotation_from_the_file_is_not_restacked() {
        let fixture = fixture();
        let viewer = fixture.viewer();
        {
            let mut state = viewer.state.borrow_mut();
            let document = state
                .session
                .as_mut()
                .unwrap()
                .document_model
                .as_mut()
                .unwrap();
            let lifted = document.annotations.get(AnnotationId(1)).cloned().unwrap();
            document
                .file_annotations
                .insert(pdf_document::FileAnnotation {
                    object: pdf_document::FileObjectId {
                        number: 40,
                        generation: 0,
                    },
                    subtype: "Square".to_owned(),
                    lifted,
                    date: None,
                });
        }
        let said = viewer.said_log();

        press(viewer, Restack::ToFront);

        assert_eq!(order(viewer), [1, 2, 3]);
        assert!(
            said.borrow().contains(&tr("restack-file-annotation")),
            "{said:?}"
        );
    }
}

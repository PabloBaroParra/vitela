//! Ctrl+D in content-edit mode (issue #851): a copy of the selected text
//! block, image, shape or several items, a small step to the right of and
//! below them on the same page.
//!
//! Built from the content clipboard's own two halves (`clipboard`): the
//! selection is copied into a clip exactly as Ctrl+C copies it, and that clip
//! is pasted exactly as Ctrl+V pastes one — through `pdf_save`'s paste rules,
//! as one queued `PasteContent`, so it is one undo step and a drag of the
//! copy before a save moves the paste itself. Only the clip is local: the one
//! [`crate::app::state::ViewerState::content_clip`] holds for Ctrl+V is left
//! as it was.
//!
//! The copy lands [`DUPLICATE_STEP_PT`] right and down **as the page is
//! drawn** ([`step_in_pdf`], shared with the annotation Ctrl+D), kept inside
//! the page, and becomes the selection, so pressing the key again cascades.
//! It is refused where a paste is refused, and does nothing while a retype
//! box is open or nothing is selected.

use pdf_document::Rect;
use pdf_edit::Selection;
use pdf_render::{PagePlacement, PageRotation};

use crate::app::duplicate::{step_in_pdf, DUPLICATE_STEP_PT};
use crate::app::i18n::{tr, tr_args};
use crate::app::selection;
use crate::app::state::{DocumentSession, Viewer};
use crate::app::update_content_edit_controls;
use crate::app::write::refresh_preview;

use super::{clipboard, command, groups, multi};

/// Whether Ctrl+D has content to duplicate in `session`: something is
/// selected and no retype box is open. Permission is not part of it — a
/// protected document's selection keeps the key live so it can say why it
/// is refused.
pub(crate) fn can_duplicate(session: &DocumentSession) -> bool {
    session.content_editor.is_none() && clipboard::current_selection(session).is_some()
}

/// Records a copy of the selected content, offset and kept on its page, and
/// selects it. Does nothing outside content-edit mode, without a selection,
/// or while a retype box is open.
pub(crate) fn duplicate(viewer: &Viewer) {
    let ready = {
        let state = viewer.state.borrow();
        state.content_edit_mode && state.session.as_ref().is_some_and(can_duplicate)
    };
    if !ready {
        return;
    }
    // Paste's gate: a duplicate is a paste of a clip that never leaves the
    // document, so the text-extraction gate a copy also passes is not asked.
    if let Some(refusal) = viewer.content_edit_refusal() {
        viewer.refuse(&refusal);
        return;
    }
    let result = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        record_duplicate(session)
    };
    report(viewer, result);
}

/// Says how a duplicate went and shows its outcome.
fn report(viewer: &Viewer, result: Result<Option<usize>, String>) {
    match result {
        Ok(None) => return,
        Ok(Some(count)) => refresh_preview(
            viewer,
            tr_args("edit-clipboard-duplicated", &[("count", count.into())]),
        ),
        Err(error) => viewer.refuse(&error),
    }
    update_content_edit_controls(viewer);
    selection::redraw(viewer);
}

/// Records a copy of `members`, on page `page_index`, moved by `(dx, dy)`
/// in PDF space — where a Ctrl+drag of them was released
/// (`crate::app::drag_copy`) — and selects it. The same clip and paste as
/// Ctrl+D, so the same refusals and one undo step; not kept on the page,
/// because the move the same drag would have made is not either.
pub(crate) fn duplicate_by(
    viewer: &Viewer,
    page_index: usize,
    members: &Selection,
    (dx, dy): (f64, f64),
) {
    let ready = {
        let state = viewer.state.borrow();
        state.content_edit_mode
            && state
                .session
                .as_ref()
                .is_some_and(|session| session.content_editor.is_none())
    };
    if !ready {
        return;
    }
    if let Some(refusal) = viewer.content_edit_refusal() {
        viewer.refuse(&refusal);
        selection::redraw(viewer);
        return;
    }
    let result = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        record_copy(session, page_index, members, |bbox, _| {
            (bbox.x + dx, bbox.y + dy + bbox.height)
        })
    };
    report(viewer, result);
}

/// Copies the selection into a local clip, pastes it one step away and
/// selects the paste. `Ok(None)` when nothing is selected; the count of
/// items copied otherwise.
fn record_duplicate(session: &mut DocumentSession) -> Result<Option<usize>, String> {
    let Some((page_index, members)) = clipboard::current_selection(session) else {
        return Ok(None);
    };
    record_copy(session, page_index, &members, landing)
}

/// Copies `members` of page `page_index` into a local clip, pastes it at
/// the `(left, top)` `place` gives for the clip's box and the page's frame,
/// and selects the paste. A group among them is copied as a group of its
/// own. The count of items copied.
fn record_copy(
    session: &mut DocumentSession,
    page_index: usize,
    members: &Selection,
    place: impl FnOnce(Rect, Option<PagePlacement>) -> (f64, f64),
) -> Result<Option<usize>, String> {
    let page = super::content_page(session, page_index)
        .ok_or_else(|| tr("edit-clipboard-paste-off-page"))?;
    let frame = session.pages.get(page_index).map(|slot| slot.placement());
    let clip = command::copy(session, members)?;
    let grouped = groups::in_clip(session, members, &clip);
    let (left, top) = place(clip.bbox, frame);
    command::paste(session, page, clip, left, top)?;
    groups::group_pasted(session, &grouped);
    clipboard::select_pasted(session, page_index);
    Ok(Some(multi::item_count(members)))
}

/// Where a copy of content boxed by `bbox` lands — the `(left, top)` a paste
/// takes: one step right and down as `frame` draws the page, then kept on
/// the page when that is known.
fn landing(bbox: Rect, frame: Option<PagePlacement>) -> (f64, f64) {
    let rotation = frame.map_or(PageRotation::None, |frame| frame.rotation);
    let (dx, dy) = step_in_pdf(rotation, (DUPLICATE_STEP_PT, DUPLICATE_STEP_PT));
    let (mut x, mut y) = (bbox.x + dx, bbox.y + dy);
    if let Some(frame) = frame {
        let page = frame.visible();
        x = kept(x, bbox.x, bbox.width, (page.left, page.right));
        y = kept(y, bbox.y, bbox.height, (page.bottom, page.top));
    }
    (x, y + bbox.height)
}

/// `moved`, the copy's low edge on one axis, held between the page's `edges`
/// for content `extent` long. Never past an edge the original was inside of;
/// an original already hanging over an edge keeps its own position as the
/// limit, so its copy does not jump by more than the step.
fn kept(moved: f64, original: f64, extent: f64, edges: (f64, f64)) -> f64 {
    let low = original.min(edges.0);
    let high = (edges.1 - extent).max(original).max(low);
    moved.clamp(low, high)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A4: (f64, f64) = (595.0, 842.0);

    fn upright() -> Option<PagePlacement> {
        Some(PagePlacement {
            width_pt: A4.0 as f32,
            height_pt: A4.1 as f32,
            rotation: PageRotation::None,
            scale: 1.0,
            origin_x_pt: 0.0,
            origin_y_pt: 0.0,
        })
    }

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn an_upright_copy_lands_right_and_down() {
        let (left, top) = landing(rect(100.0, 300.0, 80.0, 40.0), upright());
        assert_eq!((left, top), (110.0, 330.0));
    }

    #[test]
    fn a_copy_at_the_page_edge_stays_on_the_page() {
        // Touching the right and bottom edges: the step would hang it off.
        let (left, top) = landing(rect(515.0, 0.0, 80.0, 40.0), upright());
        assert_eq!((left, top), (515.0, 40.0));
    }

    #[test]
    fn a_copy_stays_on_a_page_that_does_not_start_at_zero() {
        let page = upright().map(|page| PagePlacement {
            origin_x_pt: 100.0,
            origin_y_pt: 50.0,
            ..page
        });
        let (left, top) = landing(rect(615.0, 50.0, 80.0, 40.0), page);
        assert_eq!((left, top), (615.0, 90.0));
        let (left, top) = landing(rect(300.0, 55.0, 80.0, 40.0), page);
        assert_eq!((left, top), (310.0, 90.0));
    }

    #[test]
    fn content_already_over_an_edge_does_not_jump_further() {
        // Hanging off the left and bottom edges: it steps right and is not
        // pushed back up onto the page by more than the step.
        let (left, top) = landing(rect(-20.0, -10.0, 80.0, 40.0), upright());
        assert_eq!((left, top), (-10.0, 30.0));
    }

    #[test]
    fn a_turned_page_steps_in_its_own_pdf_direction() {
        let turned = Some(PagePlacement {
            width_pt: A4.1 as f32,
            height_pt: A4.0 as f32,
            rotation: PageRotation::Clockwise90,
            scale: 1.0,
            origin_x_pt: 0.0,
            origin_y_pt: 0.0,
        });
        let (left, top) = landing(rect(100.0, 300.0, 80.0, 40.0), turned);
        assert_eq!((left, top), (110.0, 350.0));
    }
}

#[cfg(test)]
mod gtk_tests {
    use super::*;
    use crate::app::content_edit::test_support::Fixture;
    use crate::app::state::{
        ContentEditAccess, ContentSelection, SelectedImage, SelectedPath, SelectedTextBlock,
    };
    use gtk::prelude::*;
    use pdf_document::{Command, PageContent, PageId};
    use pdf_edit::Selection;

    /// The page as the canvas shows it, pending edits layered on.
    fn shown(viewer: &Viewer) -> PageContent {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().expect("a session");
        let backing = session.save_backing.as_ref().expect("a backing");
        pdf_save::read_pending_page_content_of(
            session.document_model.as_ref().expect("a model"),
            PageId(0),
            &backing.base,
            pdf_save::ImportedSources::none(),
        )
        .expect("the page reads")
    }

    fn entries(viewer: &Viewer) -> Vec<Command> {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().expect("a session");
        session
            .document_model
            .as_ref()
            .expect("a model")
            .pending_edits
            .entries()
            .to_vec()
    }

    fn with_session(viewer: &Viewer, edit: impl FnOnce(&mut DocumentSession)) {
        {
            let mut state = viewer.state.borrow_mut();
            edit(state.session.as_mut().expect("a session"));
        }
        update_content_edit_controls(viewer);
    }

    /// Ctrl+D, as the window delivers it: through the action, which must be
    /// live for the accelerator to fire.
    fn press_ctrl_d(viewer: &Viewer) {
        let action = &viewer.annotation_buttons.duplicate_action;
        assert!(action.is_enabled(), "Ctrl+D is live");
        action.activate(None);
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 0.05, "{a} vs {b}");
    }

    /// `copy` sits one step right and down (upright) of `original`.
    fn stepped(original: Rect, copy: Rect, steps: f64) {
        close(copy.x, original.x + steps * DUPLICATE_STEP_PT);
        close(copy.y, original.y - steps * DUPLICATE_STEP_PT);
        close(copy.width, original.width);
        close(copy.height, original.height);
    }

    fn select_shape(viewer: &Viewer) -> Rect {
        let path = shown(viewer).paths.remove(0);
        let bbox = path.bbox;
        with_session(viewer, |session| {
            session.selected_path = Some(SelectedPath {
                page_index: 0,
                item: path,
            });
        });
        bbox
    }

    /// Whether the selection is exactly the items the last queued entry
    /// added — the copy.
    fn copy_is_selected(viewer: &Viewer) -> bool {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().expect("a session");
        let last = session
            .document_model
            .as_ref()
            .expect("a model")
            .pending_edits
            .entries()
            .len()
            .checked_sub(1);
        let of_copy = |id| super::super::model::pending_log_index(id) == last;
        if let Some(image) = session.selected_image.as_ref() {
            return of_copy(image.item.id);
        }
        session.content_selection.as_ref().is_some_and(|held| {
            !held.members.is_empty()
                && held.members.runs.iter().all(|run| of_copy(run.id))
                && held.members.images.iter().all(|image| of_copy(image.id))
                && held.members.paths.iter().all(|path| of_copy(path.id))
        })
    }

    #[gtk::test]
    fn gtk_ui_ctrl_d_duplicates_a_shape_as_one_step_and_selects_the_copy() {
        let fixture = Fixture::opened_shape_page(PageRotation::None);
        let viewer = fixture.viewer();
        let original = select_shape(viewer);

        press_ctrl_d(viewer);

        assert!(
            matches!(entries(viewer).as_slice(), [Command::PasteContent { .. }]),
            "{:?}",
            viewer.last_said()
        );
        let paths = shown(viewer).paths;
        assert_eq!(paths.len(), 2, "{paths:?}");
        assert_eq!(paths[0].bbox, original, "the original is untouched");
        stepped(original, paths[1].bbox, 1.0);
        assert!(copy_is_selected(viewer));
        assert_eq!(shown(viewer).text_runs.len(), 1, "the text is not copied");

        viewer.undo_action.activate(None);

        assert!(entries(viewer).is_empty());
        assert_eq!(shown(viewer).paths.len(), 1);
    }

    #[gtk::test]
    fn gtk_ui_ctrl_d_duplicates_an_image_and_selects_it_as_an_image() {
        let fixture = Fixture::opened_image_page();
        let viewer = fixture.viewer();
        let image = shown(viewer).images.remove(0);
        let original = image.bbox;
        with_session(viewer, |session| {
            session.selected_image = Some(SelectedImage {
                page_index: 0,
                item: image,
            });
        });

        press_ctrl_d(viewer);

        let images = shown(viewer).images;
        assert_eq!(images.len(), 2, "{:?}", viewer.last_said());
        assert_eq!(images[0].bbox, original);
        stepped(original, images[1].bbox, 1.0);
        assert_eq!(entries(viewer).len(), 1);
        let selected = viewer
            .state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.selected_image.as_ref().map(|image| image.item.id));
        assert_eq!(
            selected.and_then(super::super::model::pending_log_index),
            Some(0),
            "the copy is selected as an image"
        );
    }

    #[gtk::test]
    fn gtk_ui_ctrl_d_duplicates_a_text_block() {
        let fixture = Fixture::opened(PageRotation::None);
        let viewer = fixture.viewer();
        let run = fixture.runs[0].clone();
        let original = run.bbox;
        with_session(viewer, |session| {
            session.selected_text_block = Some(SelectedTextBlock {
                page_index: 0,
                run,
                block: Vec::new(),
            });
        });

        press_ctrl_d(viewer);

        let runs = shown(viewer).text_runs;
        assert_eq!(runs.len(), 3, "{:?}", viewer.last_said());
        let copy = runs
            .iter()
            .find(|run| super::super::model::pending_log_index(run.id).is_some())
            .expect("the copy is shown");
        assert_eq!(copy.text, "First line");
        stepped(original, copy.bbox, 1.0);
        assert_eq!(entries(viewer).len(), 1);
        assert!(copy_is_selected(viewer));
    }

    #[gtk::test]
    fn gtk_ui_ctrl_d_duplicates_a_several_item_selection_as_one_step() {
        let fixture = Fixture::opened_shape_page(PageRotation::None);
        let viewer = fixture.viewer();
        let content = shown(viewer);
        with_session(viewer, |session| {
            session.content_selection = Some(ContentSelection {
                page_index: 0,
                members: Selection {
                    runs: content.text_runs.clone(),
                    paths: content.paths.clone(),
                    ..Selection::default()
                },
            });
        });

        press_ctrl_d(viewer);

        assert_eq!(entries(viewer).len(), 1, "{:?}", viewer.last_said());
        let after = shown(viewer);
        assert_eq!(after.text_runs.len(), 2);
        assert_eq!(after.paths.len(), 2);
        stepped(content.paths[0].bbox, after.paths[1].bbox, 1.0);
        assert!(copy_is_selected(viewer));
    }

    #[gtk::test]
    fn gtk_ui_ctrl_d_leaves_the_held_clip_alone() {
        let fixture = Fixture::opened_shape_page(PageRotation::None);
        let viewer = fixture.viewer();
        let held = {
            let mut state = viewer.state.borrow_mut();
            let session = state.session.as_mut().expect("a session");
            let members = Selection {
                runs: crate::app::test_fixtures::shown_runs(session),
                ..Selection::default()
            };
            let clip = command::copy(session, &members).expect("the line copies");
            let held = groups::HeldClip::from(clip);
            state.content_clip = Some(held.clone());
            held
        };
        select_shape(viewer);

        press_ctrl_d(viewer);

        assert_eq!(entries(viewer).len(), 1);
        assert_eq!(viewer.state.borrow().content_clip.as_ref(), Some(&held));
    }

    #[gtk::test]
    fn gtk_ui_repeated_ctrl_d_cascades_from_the_last_copy() {
        let fixture = Fixture::opened_shape_page(PageRotation::None);
        let viewer = fixture.viewer();
        let original = select_shape(viewer);

        press_ctrl_d(viewer);
        press_ctrl_d(viewer);

        assert_eq!(entries(viewer).len(), 2, "{:?}", viewer.last_said());
        let paths = shown(viewer).paths;
        assert_eq!(paths.len(), 3, "{paths:?}");
        stepped(original, paths[2].bbox, 2.0);
        assert!(copy_is_selected(viewer));
    }

    #[gtk::test]
    fn gtk_ui_on_a_turned_page_the_copy_goes_right_and_down_as_drawn() {
        let fixture = Fixture::opened_shape_page(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        let original = select_shape(viewer);

        press_ctrl_d(viewer);

        let copy = shown(viewer).paths[1].bbox;
        let drawn = {
            let state = viewer.state.borrow();
            PagePlacement {
                scale: 1.0,
                ..state.session.as_ref().expect("a session").pages[0].placement()
            }
        };
        let (from, to) = (
            pdf_render::place_point((original.x, original.y), drawn),
            pdf_render::place_point((copy.x, copy.y), drawn),
        );
        close(to.0 - from.0, DUPLICATE_STEP_PT);
        close(to.1 - from.1, DUPLICATE_STEP_PT);
    }

    #[gtk::test]
    fn gtk_ui_a_protected_document_refuses_as_a_paste_does() {
        let fixture = Fixture::opened_shape_page(PageRotation::None);
        let viewer = fixture.viewer();
        select_shape(viewer);
        with_session(viewer, |session| {
            session.content_edit_access = ContentEditAccess::Forbidden;
        });
        let refusal = viewer.content_edit_refusal().expect("refused");

        press_ctrl_d(viewer);

        assert_eq!(viewer.last_said().as_str(), refusal);
        assert!(entries(viewer).is_empty());
        assert_eq!(shown(viewer).paths.len(), 1);
    }

    #[gtk::test]
    fn gtk_ui_without_a_selection_ctrl_d_does_nothing() {
        let fixture = Fixture::opened_shape_page(PageRotation::None);
        let viewer = fixture.viewer();
        update_content_edit_controls(viewer);

        assert!(!viewer.annotation_buttons.duplicate_action.is_enabled());
        crate::app::duplicate::duplicate(viewer);

        assert!(entries(viewer).is_empty());
    }

    #[gtk::test]
    fn gtk_ui_ctrl_d_does_nothing_while_a_retype_box_is_open() {
        let fixture = super::super::test_support::OpenRetype::new();
        let viewer = fixture.viewer();
        let run = crate::app::test_fixtures::shown_runs(
            viewer.state.borrow().session.as_ref().expect("a session"),
        )
        .remove(0);
        with_session(viewer, |session| {
            session.selected_text_block = Some(SelectedTextBlock {
                page_index: 0,
                run,
                block: Vec::new(),
            });
        });
        assert!(fixture.box_open());

        assert!(!viewer.annotation_buttons.duplicate_action.is_enabled());
        crate::app::duplicate::duplicate(viewer);

        assert!(entries(viewer).is_empty());
        assert!(fixture.box_open(), "the box is left as it was");
    }

    /// One key, two selections: in content-edit mode Ctrl+D copies the
    /// content even with an annotation selected; out of it, the annotation,
    /// even with a content selection left behind.
    #[gtk::test]
    fn gtk_ui_the_mode_decides_what_ctrl_d_duplicates() {
        let fixture = Fixture::opened_shape_page(PageRotation::None);
        let viewer = fixture.viewer();
        let annotations = |viewer: &Viewer| {
            let state = viewer.state.borrow();
            let document = state.session.as_ref().unwrap().document_model.as_ref();
            document.unwrap().annotations.iter().count()
        };
        with_session(viewer, |session| {
            let page = session.backend_page_id(0).unwrap();
            let document = session.document_model.as_mut().unwrap();
            document.annotations.insert(pdf_annotate::shape(
                pdf_document::AnnotationId(1),
                page,
                Rect {
                    x: 300.0,
                    y: 500.0,
                    width: 80.0,
                    height: 40.0,
                },
                pdf_document::Color { r: 255, g: 0, b: 0 },
            ));
            session.next_annotation_id = 2;
            session.selected_annotation = Some(pdf_document::AnnotationId(1));
        });
        select_shape(viewer);

        press_ctrl_d(viewer);
        assert_eq!(annotations(viewer), 1, "content mode copies content");
        assert_eq!(shown(viewer).paths.len(), 2);

        viewer.state.borrow_mut().content_edit_mode = false;
        update_content_edit_controls(viewer);
        press_ctrl_d(viewer);
        assert_eq!(annotations(viewer), 2, "out of it, the annotation");
        assert_eq!(shown(viewer).paths.len(), 2);
    }
}

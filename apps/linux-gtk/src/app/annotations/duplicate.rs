//! Ctrl+D: a copy of the selected annotation, a small step down and to the
//! right of it on the same page (issue #849).
//!
//! The copy is the original with a new id, moved through
//! `pdf_annotate::move_annotation` — the same move a Nudge or a drag makes —
//! so an ink stroke's every point moves with it and no kind is rebuilt by
//! hand. That move takes every kind the model has, so every annotation the
//! shell can select can be duplicated; nothing is refused for its kind.
//!
//! The step is "down and to the right" **as the page is drawn**: on a page
//! carrying `/Rotate` that is a different direction in the PDF space the
//! annotation lives in ([`step_in_pdf`]). The copy is then slid back inside
//! the page, so a cascade that reaches an edge piles up there instead of
//! walking off the page.
//!
//! It is recorded as one `AddAnnotation` through [`command`], which refuses
//! on a document whose permissions withhold annotating, and the copy becomes
//! the selection, so pressing Ctrl+D again cascades.
//!
//! Not in content-edit mode: there the page's own content is what is being
//! edited, duplicating a text run or an image is not offered yet, and the
//! annotation selection is not what the user is working on. The key does
//! nothing there. It does not touch the system clipboard either.

use gtk::prelude::*;
use pdf_document::{Annotation, AnnotationId, Command, Orientation, PageId, Rotation};
use pdf_render::PageRotation;

use crate::app::i18n::tr;
use crate::app::state::{DocumentSession, Viewer};

use super::command::{apply_command, command, model};
use super::geometry::{bounds, clamped_to_page};
use super::SELECTION_GONE;

/// How far the copy lands from the original, right and down as the page is
/// drawn, in PDF points.
pub(super) const DUPLICATE_STEP_PT: f64 = 10.0;

/// Wires Ctrl+D to duplicating the selected annotation.
///
/// A window action with an accelerator, gated the way Delete's is
/// (`toolbar::connect_delete_shortcut`): its enabled state is kept by
/// `update_annotation_controls`, off while a text field has the focus, so the
/// key is never taken from someone typing.
pub(crate) fn connect_duplicate_shortcut(
    application: &gtk::Application,
    window: &gtk::ApplicationWindow,
    viewer: &Viewer,
) {
    let action = &viewer.annotation_buttons.duplicate_action;
    action.set_enabled(false);
    action.connect_activate({
        let viewer = viewer.clone();
        move |_, _| duplicate(&viewer)
    });
    window.add_action(action);
    crate::app::shortcuts::DUPLICATE.install(application);
}

/// Whether Ctrl+D has something to act on: a selected annotation, outside
/// content-edit mode. Permission is not part of it — a read-only document's
/// selection keeps the key live so [`command`] can say why it is refused.
pub(super) fn can_duplicate(content_edit_mode: bool, selected: Option<&Annotation>) -> bool {
    selected.is_some() && !content_edit_mode
}

/// Records a copy of the selected annotation, offset and kept on its page,
/// and selects it. Does nothing without a selection or in content-edit mode.
pub(super) fn duplicate(viewer: &Viewer) {
    {
        let state = viewer.state.borrow();
        let selected = state
            .session
            .as_ref()
            .and_then(|session| session.selected_annotation);
        if selected.is_none() || state.content_edit_mode {
            return;
        }
    }
    command(viewer, |session| {
        let selected = session
            .selected_annotation
            .ok_or_else(|| tr(SELECTION_GONE))?;
        let original = model(session)?
            .annotations
            .get(selected)
            .cloned()
            .ok_or_else(|| tr(SELECTION_GONE))?;
        let (rotation, page) = match page_frame(session, original.page) {
            Some((rotation, size)) => (rotation, Some(size)),
            None => (PageRotation::None, None),
        };
        // Allocated the way a placement allocates (`gesture::finish_placement`).
        let id = AnnotationId(session.next_annotation_id);
        let copy = duplicated(&original, id, rotation, page)?;
        apply_command(model(session)?, Command::AddAnnotation(copy));
        session.next_annotation_id += 1;
        session.selected_annotation = Some(id);
        Ok(tr("annotate-duplicated"))
    });
}

/// The page `page` as drawn: its turn and its unrotated size, from the
/// canvas's slot when the page has one, else from the document model.
fn page_frame(session: &DocumentSession, page: PageId) -> Option<(PageRotation, (f64, f64))> {
    // The slot first: it is what the raster, and so the user, sees.
    let slot = (0..session.pages.len())
        .find(|index| session.backend_page_id(*index) == Some(page))
        .and_then(|index| session.pages.get(index));
    if let Some(slot) = slot {
        let placement = slot.placement();
        return Some((placement.rotation, placement.unrotated()));
    }
    let model = session.document_model.as_ref()?;
    let model_page = model.pages.iter().find(|candidate| candidate.id == page)?;
    let (width, height) = model_page.size.dimensions_pt();
    let size = match model_page.orientation {
        Orientation::Portrait => (width, height),
        Orientation::Landscape => (height, width),
    };
    let rotation = match model_page.rotation {
        Rotation::None => PageRotation::None,
        Rotation::Clockwise90 => PageRotation::Clockwise90,
        Rotation::Clockwise180 => PageRotation::Clockwise180,
        Rotation::Clockwise270 => PageRotation::Clockwise270,
    };
    Some((rotation, size))
}

/// A step of `(right, down)` as the page is drawn, in the unrotated PDF
/// space an annotation lives in: the inverse of `pdf_render::place_point`
/// for a difference, where the origin's offsets cancel out.
pub(super) fn step_in_pdf(rotation: PageRotation, (right, down): (f64, f64)) -> (f64, f64) {
    match rotation {
        PageRotation::None => (right, -down),
        PageRotation::Clockwise90 => (down, right),
        PageRotation::Clockwise180 => (-right, down),
        PageRotation::Clockwise270 => (-down, -right),
    }
}

/// `original` copied under `id`, one step down and right as drawn, and slid
/// back inside a page of unrotated size `page` when one is known.
pub(super) fn duplicated(
    original: &Annotation,
    id: AnnotationId,
    rotation: PageRotation,
    page: Option<(f64, f64)>,
) -> Result<Annotation, String> {
    let mut copy = original.clone();
    copy.id = id;
    let (dx, dy) = step_in_pdf(rotation, (DUPLICATE_STEP_PT, DUPLICATE_STEP_PT));
    pdf_annotate::move_annotation(&mut copy, dx, dy).map_err(|error| error.to_string())?;
    if let (Some((width, height)), Some(rect)) = (page, bounds(&copy)) {
        let inside = clamped_to_page(rect, width, height);
        let (dx, dy) = (inside.x - rect.x, inside.y - rect.y);
        if dx != 0.0 || dy != 0.0 {
            pdf_annotate::move_annotation(&mut copy, dx, dy).map_err(|error| error.to_string())?;
        }
    }
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::annotations::test_support::{built, drag, rect_of};
    use crate::app::state::Tool;
    use pdf_document::AnnotationKind;
    use pdf_render::{point_to_pdf, PagePlacement};

    const A4: (f64, f64) = (595.0, 842.0);

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} vs {b}");
    }

    /// The step matches what the canvas's own pointer transform makes of a
    /// move right and down, on every turn.
    #[test]
    fn the_step_is_right_and_down_as_drawn_on_every_turn() {
        for rotation in [
            PageRotation::None,
            PageRotation::Clockwise90,
            PageRotation::Clockwise180,
            PageRotation::Clockwise270,
        ] {
            let quarter = matches!(
                rotation,
                PageRotation::Clockwise90 | PageRotation::Clockwise270
            );
            let (width, height) = if quarter {
                (842.0, 595.0)
            } else {
                (595.0, 842.0)
            };
            let page = PagePlacement {
                width_pt: width,
                height_pt: height,
                rotation,
                scale: 1.0,
            };
            let from = point_to_pdf(100.0, 100.0, page);
            let to = point_to_pdf(110.0, 120.0, page);
            let expected = (f64::from(to.0 - from.0), f64::from(to.1 - from.1));
            let step = step_in_pdf(rotation, (10.0, 20.0));
            close(step.0, expected.0);
            close(step.1, expected.1);
        }
    }

    #[test]
    fn an_upright_copy_lands_right_and_down_with_a_new_id_and_the_same_style() {
        let original = built(&drag(Tool::Shape, (100.0, 400.0), (200.0, 460.0)));

        let copy = duplicated(&original, AnnotationId(9), PageRotation::None, Some(A4))
            .expect("a shape duplicates");

        assert_eq!(copy.id, AnnotationId(9));
        assert_eq!(copy.page, original.page);
        let (from, to) = (rect_of(&original), rect_of(&copy));
        close(to.x, from.x + DUPLICATE_STEP_PT);
        close(to.y, from.y - DUPLICATE_STEP_PT);
        assert_eq!((to.width, to.height), (from.width, from.height));
        // Everything but the position is the original's.
        let mut moved_back = copy.clone();
        pdf_annotate::move_annotation(&mut moved_back, -DUPLICATE_STEP_PT, DUPLICATE_STEP_PT)
            .unwrap();
        moved_back.id = original.id;
        assert_eq!(moved_back, original);
    }

    #[test]
    fn every_point_of_an_ink_stroke_moves_with_the_copy() {
        let original = built(&drag(Tool::Ink, (100.0, 400.0), (200.0, 460.0)));

        let copy = duplicated(&original, AnnotationId(2), PageRotation::None, Some(A4)).unwrap();

        let points = |annotation: &Annotation| match &annotation.kind {
            AnnotationKind::Ink { points, .. } => points.clone(),
            other => panic!("not ink: {other:?}"),
        };
        let (from, to) = (points(&original), points(&copy));
        assert_eq!(from.len(), to.len());
        for (a, b) in from.iter().zip(&to) {
            close(b.0, a.0 + DUPLICATE_STEP_PT);
            close(b.1, a.1 - DUPLICATE_STEP_PT);
        }
    }

    #[test]
    fn a_copy_at_the_page_edge_stays_on_the_page() {
        // Touching the right and bottom edges: the step would hang it off.
        let original = built(&drag(Tool::Shape, (495.0, 0.0), (595.0, 50.0)));

        let copy = duplicated(&original, AnnotationId(2), PageRotation::None, Some(A4)).unwrap();

        let rect = bounds(&copy).unwrap();
        assert!(rect.x >= 0.0 && rect.y >= 0.0, "{rect:?}");
        assert!(rect.x + rect.width <= A4.0 + 1e-9, "{rect:?}");
        assert!(rect.y + rect.height <= A4.1 + 1e-9, "{rect:?}");
        assert_eq!(
            (rect.width, rect.height),
            (rect_of(&original).width, rect_of(&original).height)
        );
    }

    #[test]
    fn a_rotated_page_steps_in_its_own_pdf_direction() {
        let original = built(&drag(Tool::Highlight, (100.0, 100.0), (200.0, 140.0)));

        let copy = duplicated(
            &original,
            AnnotationId(2),
            PageRotation::Clockwise90,
            Some(A4),
        )
        .unwrap();

        // A quarter turn clockwise: right on screen is up the PDF's y, down
        // on screen is along its x.
        let (from, to) = (rect_of(&original), rect_of(&copy));
        close(to.x, from.x + DUPLICATE_STEP_PT);
        close(to.y, from.y + DUPLICATE_STEP_PT);
    }
}

#[cfg(test)]
mod gtk_tests {
    use super::*;
    use crate::app::annotations::update_annotation_controls;
    use crate::app::content_edit::test_support::Fixture;
    use crate::app::state::AnnotationAccess;
    use pdf_document::{Color, Rect};

    const RED: Color = Color { r: 255, g: 0, b: 0 };

    fn area(x: f64, y: f64) -> Rect {
        Rect {
            x,
            y,
            width: 80.0,
            height: 40.0,
        }
    }

    /// A page shown upright (or turned), out of content-edit mode, holding a
    /// shape, an ink stroke, a highlight and a note, with the shape selected.
    fn fixture(rotation: PageRotation) -> Fixture {
        let fixture = Fixture::new(rotation);
        let viewer = fixture.viewer();
        {
            let mut state = viewer.state.borrow_mut();
            state.content_edit_mode = false;
            let session = state.session.as_mut().unwrap();
            let page = session.backend_page_id(0).unwrap();
            let annotations = &mut session.document_model.as_mut().unwrap().annotations;
            let mut shape = pdf_annotate::shape(AnnotationId(1), page, area(100.0, 400.0), RED);
            if let pdf_document::AnnotationKind::Shape { width_pt, .. } = &mut shape.kind {
                *width_pt = std::num::NonZeroU8::new(4).unwrap();
            }
            annotations.insert(shape);
            annotations.insert(pdf_annotate::ink(
                AnnotationId(2),
                page,
                vec![(300.0, 300.0), (340.0, 330.0), (360.0, 310.0)],
                RED,
            ));
            annotations.insert(pdf_annotate::highlight(
                AnnotationId(3),
                page,
                area(100.0, 200.0),
                RED,
            ));
            annotations.insert(pdf_annotate::text_note(
                AnnotationId(4),
                page,
                area(300.0, 600.0),
                "Remember",
            ));
            session.next_annotation_id = 10;
            session.selected_annotation = Some(AnnotationId(1));
        }
        update_annotation_controls(viewer);
        fixture
    }

    fn select(viewer: &Viewer, id: Option<AnnotationId>) {
        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .unwrap()
            .selected_annotation = id;
        update_annotation_controls(viewer);
    }

    fn selected(viewer: &Viewer) -> Option<AnnotationId> {
        viewer
            .state
            .borrow()
            .session
            .as_ref()
            .unwrap()
            .selected_annotation
    }

    fn annotation(viewer: &Viewer, id: AnnotationId) -> Option<Annotation> {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().unwrap();
        session
            .document_model
            .as_ref()
            .unwrap()
            .annotations
            .get(id)
            .cloned()
    }

    fn count(viewer: &Viewer) -> usize {
        let state = viewer.state.borrow();
        let document = state.session.as_ref().unwrap().document_model.as_ref();
        document.unwrap().annotations.iter().count()
    }

    fn log_len(viewer: &Viewer) -> usize {
        let state = viewer.state.borrow();
        let document = state.session.as_ref().unwrap().document_model.as_ref();
        document.unwrap().pending_edits.entries().len()
    }

    /// Ctrl+D, as the window delivers it: through the action, which must be
    /// live for the accelerator to fire.
    fn press_ctrl_d(viewer: &Viewer) {
        let action = &viewer.annotation_buttons.duplicate_action;
        assert!(action.is_enabled(), "Ctrl+D is live");
        action.activate(None);
    }

    #[gtk::test]
    fn gtk_ui_ctrl_d_duplicates_each_kind_with_a_new_id_offset_and_same_style() {
        let fixture = fixture(PageRotation::None);
        let viewer = fixture.viewer();

        for (expected, original) in [(10, 1), (11, 2), (12, 3), (13, 4)] {
            let original = AnnotationId(original);
            select(viewer, Some(original));
            let before = annotation(viewer, original).unwrap();

            press_ctrl_d(viewer);

            let id = AnnotationId(expected);
            assert_eq!(selected(viewer), Some(id), "the copy is selected");
            let copy = annotation(viewer, id).expect("the copy is recorded");
            assert_eq!(annotation(viewer, original).unwrap(), before, "untouched");
            let mut back = copy.clone();
            pdf_annotate::move_annotation(&mut back, -DUPLICATE_STEP_PT, DUPLICATE_STEP_PT)
                .unwrap();
            back.id = original;
            assert_eq!(back, before, "{original:?}: same kind, colour, style, text");
        }
        assert_eq!(count(viewer), 8);
    }

    #[gtk::test]
    fn gtk_ui_a_duplicate_is_one_undo_step_that_removes_only_the_copy() {
        let fixture = fixture(PageRotation::None);
        let viewer = fixture.viewer();
        let entries = log_len(viewer);

        press_ctrl_d(viewer);
        assert_eq!(log_len(viewer), entries + 1, "one step");
        assert_eq!(count(viewer), 5);

        viewer.undo_action.activate(None);

        assert_eq!(count(viewer), 4);
        assert!(annotation(viewer, AnnotationId(10)).is_none());
        assert!(annotation(viewer, AnnotationId(1)).is_some());
    }

    #[gtk::test]
    fn gtk_ui_repeated_ctrl_d_cascades_from_the_last_copy() {
        let fixture = fixture(PageRotation::None);
        let viewer = fixture.viewer();
        let origin = bounds(&annotation(viewer, AnnotationId(1)).unwrap()).unwrap();

        press_ctrl_d(viewer);
        press_ctrl_d(viewer);

        let second = bounds(&annotation(viewer, AnnotationId(11)).unwrap()).unwrap();
        assert_eq!(selected(viewer), Some(AnnotationId(11)));
        assert_eq!(second.x, origin.x + 2.0 * DUPLICATE_STEP_PT);
        assert_eq!(second.y, origin.y - 2.0 * DUPLICATE_STEP_PT);
    }

    #[gtk::test]
    fn gtk_ui_a_copy_near_the_edge_stays_on_the_page() {
        let fixture = fixture(PageRotation::None);
        let viewer = fixture.viewer();
        {
            let mut state = viewer.state.borrow_mut();
            let session = state.session.as_mut().unwrap();
            let page = session.backend_page_id(0).unwrap();
            let document = session.document_model.as_mut().unwrap();
            document.annotations.insert(pdf_annotate::shape(
                AnnotationId(5),
                page,
                area(515.0, 0.0),
                RED,
            ));
        }
        select(viewer, Some(AnnotationId(5)));

        press_ctrl_d(viewer);

        let rect = bounds(&annotation(viewer, AnnotationId(10)).unwrap()).unwrap();
        assert!(rect.x >= 0.0 && rect.y >= 0.0, "{rect:?}");
        assert!(rect.x + rect.width <= 595.0 && rect.y + rect.height <= 842.0);
    }

    #[gtk::test]
    fn gtk_ui_on_a_turned_page_the_copy_goes_right_and_down_as_drawn() {
        let fixture = fixture(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        let before = bounds(&annotation(viewer, AnnotationId(1)).unwrap()).unwrap();

        press_ctrl_d(viewer);

        let after = bounds(&annotation(viewer, AnnotationId(10)).unwrap()).unwrap();
        let drawn = {
            let state = viewer.state.borrow();
            pdf_render::PagePlacement {
                scale: 1.0,
                ..state.session.as_ref().unwrap().pages[0].placement()
            }
        };
        let (from, to) = (
            pdf_render::place_point((before.x, before.y), drawn),
            pdf_render::place_point((after.x, after.y), drawn),
        );
        assert!(
            (to.0 - from.0 - DUPLICATE_STEP_PT).abs() < 1e-6,
            "{from:?} {to:?}"
        );
        assert!(
            (to.1 - from.1 - DUPLICATE_STEP_PT).abs() < 1e-6,
            "{from:?} {to:?}"
        );
    }

    #[gtk::test]
    fn gtk_ui_without_a_selection_ctrl_d_does_nothing() {
        let fixture = fixture(PageRotation::None);
        let viewer = fixture.viewer();
        select(viewer, None);
        let entries = log_len(viewer);

        assert!(!viewer.annotation_buttons.duplicate_action.is_enabled());
        duplicate(viewer);

        assert_eq!(log_len(viewer), entries);
        assert_eq!(count(viewer), 4);
    }

    #[gtk::test]
    fn gtk_ui_a_read_only_document_refuses_and_records_nothing() {
        let fixture = fixture(PageRotation::None);
        let viewer = fixture.viewer();
        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .unwrap()
            .annotation_access = AnnotationAccess::Forbidden;
        update_annotation_controls(viewer);
        let entries = log_len(viewer);
        let refusal = viewer.annotation_editing_refusal().expect("refused");

        press_ctrl_d(viewer);

        assert_eq!(viewer.last_said().as_str(), refusal);
        assert_eq!(log_len(viewer), entries);
        assert_eq!(count(viewer), 4);
        assert_eq!(selected(viewer), Some(AnnotationId(1)));
    }

    #[gtk::test]
    fn gtk_ui_ctrl_d_stands_down_while_a_text_field_has_focus() {
        let fixture = fixture(PageRotation::None);
        let viewer = fixture.viewer();
        assert!(viewer.annotation_buttons.duplicate_action.is_enabled());

        let field = gtk::Entry::new();
        viewer.pages.append(&field);
        assert!(field.grab_focus(), "the test window takes focus");
        update_annotation_controls(viewer);

        assert!(!viewer.annotation_buttons.duplicate_action.is_enabled());
    }

    #[gtk::test]
    fn gtk_ui_ctrl_d_does_nothing_in_content_edit_mode() {
        let fixture = fixture(PageRotation::None);
        let viewer = fixture.viewer();
        viewer.state.borrow_mut().content_edit_mode = true;
        update_annotation_controls(viewer);
        let entries = log_len(viewer);

        assert!(!viewer.annotation_buttons.duplicate_action.is_enabled());
        duplicate(viewer);

        assert_eq!(log_len(viewer), entries);
        assert_eq!(count(viewer), 4);
    }
}

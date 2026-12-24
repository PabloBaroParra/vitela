//! Text selection and highlighting: dragging on a page to select text,
//! painting that selection and the search matches over it, and copying the
//! selected text to the clipboard.
//!
//! The geometry is not here — `pdf_render::selection` owns the arithmetic so
//! every shell answers "which character is under this point" the same way.
//! What lives here is the toolkit half: the gesture, the paint, and the
//! asynchronous text load the two depend on.

use crate::app::i18n::{coordinate, tr, tr_args};
use std::collections::HashMap;

use gtk::prelude::*;
use gtk::{cairo, gdk, gio, glib, DrawingArea, GestureDrag};
use pdf_document::{
    Annotation, AnnotationKind, Color, FieldValue, FontFamily, FontKind, FormField, Rect,
};
use pdf_render::{
    caret_range, line_rects, place_point, place_rect, point_to_pdf, DocumentHandle, PageCharacters,
    PagePlacement, PdfiumRenderer, PlacedRect, Priority, RenderError, TextRect, TextRun,
};

use super::annotations;
use super::content_edit;
use super::forms;
use super::freetext_overlay;
use super::signature;
use super::state::{DocumentSession, PageSlot, Selection, Viewer};

mod measurement;
pub(crate) use measurement::{draw_label, Vertices};

/// Selection fill. Alpha rather than an opaque box because the glyphs have to
/// stay legible underneath it.
const SELECTION_RGBA: (f64, f64, f64, f64) = (0.20, 0.45, 0.90, 0.35);
/// Every search match except the one the user is standing on.
const MATCH_RGBA: (f64, f64, f64, f64) = (0.95, 0.80, 0.20, 0.40);
/// The current match, distinct so Next/Previous visibly moves something.
const CURRENT_MATCH_RGBA: (f64, f64, f64, f64) = (0.95, 0.55, 0.10, 0.60);
/// An annotation the user is not standing on. Translucent for the same reason
/// the selection is: the page underneath has to stay readable.
const ANNOTATION_ALPHA: f64 = 0.45;
/// The selected annotation, distinct so the edit buttons visibly target it.
const SELECTED_ANNOTATION_ALPHA: f64 = 0.75;
/// The sticky-note icon's sheet, a warm yellow (#F5C518).
const NOTE_ICON_FILL_RGB: (f64, f64, f64) = (0.96, 0.77, 0.09);
/// Its folded corner, a shade darker so the fold reads as paper turned over.
const NOTE_ICON_FOLD_RGB: (f64, f64, f64) = (0.85, 0.66, 0.05);
/// Its edge and ruled lines: dark enough to hold the icon's shape on a white
/// page and on a yellow highlight alike.
const NOTE_ICON_INK_RGB: (f64, f64, f64) = (0.30, 0.24, 0.05);
/// Outline colour for annotation kinds this preview cannot draw faithfully
/// (an image stamp that did not decode), and the selection outline around a
/// text note or a free-text box — deliberately not one of their real colours.
/// Alpha comes from the selection state, like every other annotation.
const PLACEHOLDER_ANNOTATION_RGB: (f64, f64, f64) = (0.20, 0.40, 0.80);
/// How opaque the anchor of a resolved comment is drawn, against its own
/// look (comments panel spec §3.2: "drawn faded").
const RESOLVED_ANCHOR_ALPHA: f64 = 0.4;
/// The tint over a focused or hovered card's anchor: the shell's accent
/// (`vitela_accent`, #6B4EFF). Not the theme's dark-mode variant — the page
/// under it is white either way.
const ANCHOR_EMPHASIS_RGB: (f64, f64, f64) = (0.42, 0.31, 1.0);
/// Its wash, light enough to keep the text under it legible.
const ANCHOR_EMPHASIS_FILL_ALPHA: f64 = 0.18;
/// Its edge, in device pixels.
const ANCHOR_EMPHASIS_LINE_WIDTH: f64 = 2.0;
/// Thickness of an underline/strikeout rule, in device pixels. Deliberately
/// zoom-independent: a hairline that scales away is worse than one that stays
/// visible.
const RULE_THICKNESS: f64 = 2.0;
/// Side of a selection handle, in device pixels.
const HANDLE_PX: f64 = 8.0;
/// Handle fill. Solid, unlike the annotations, so a handle reads as chrome the
/// user can grab rather than as part of the mark.
pub(crate) const HANDLE_RGB: (f64, f64, f64) = (0.10, 0.35, 0.85);
/// The run being dragged or selected right now, solid and coloured so it
/// stands out above the grey dashes every resting item wears
/// (`content_edit::outline`).
const DRAGGED_CONTENT_RUN_RGBA: (f64, f64, f64, f64) = (0.20, 0.60, 0.30, 0.90);
/// A selected text block's outline is drawn this much heavier than a resting
/// one, in device pixels, the way Windows doubles its stroke: a block has no
/// handles to mark it, so the line itself has to.
const SELECTED_CONTENT_RUN_LINE_WIDTH: f64 = 3.0;
/// Outline for a composite-font run: distinct colour *and* a heavier, longer
/// dash than the resting grey one, so the difference reads even to a
/// colour-blind user — T-161's "shown
/// distinguishable" requirement for runs `pdf-edit` will never accept an edit
/// against.
const COMPOSITE_RUN_OUTLINE_RGBA: (f64, f64, f64, f64) = (0.75, 0.20, 0.20, 0.55);
const COMPOSITE_RUN_DASH: [f64; 2] = [4.0, 3.0];
/// The selected image's outline (T-162), solid and coloured above the grey
/// dashes an unselected one wears.
const SELECTED_CONTENT_IMAGE_RGBA: (f64, f64, f64, f64) = (0.55, 0.35, 0.85, 0.85);
/// The selected vector path (B25 T-206), solid and coloured, with its
/// handles; an unselected one wears the resting grey dashes.
const SELECTED_CONTENT_PATH_RGBA: (f64, f64, f64, f64) = (0.10, 0.55, 0.65, 0.90);
/// Several selected items and the box around them (B25 T-208): the handle
/// blue, so the selection reads as chrome the user can grab.
pub(crate) const SELECTED_CONTENT_SELECTION_RGBA: (f64, f64, f64, f64) = (0.10, 0.35, 0.85, 0.90);
pub(crate) const SELECTION_DASH: [f64; 2] = [5.0, 3.0];
/// How far the dashed box sits outside the members, in PDF points.
pub(crate) const SELECTION_MARGIN_PT: f64 = 2.0;
/// Outline for a form field in forms-edit mode (T-141) — an amber distinct
/// from every other overlay colour, so a field never reads as an annotation,
/// an image, or a content-run outline.
const FORM_FIELD_OUTLINE_RGBA: (f64, f64, f64, f64) = (0.85, 0.55, 0.10, 0.55);
/// The selected field's outline/handles, brighter than a resting one — same
/// posture as `SELECTED_CONTENT_IMAGE_RGBA` beside its own resting colour.
const SELECTED_FORM_FIELD_RGBA: (f64, f64, f64, f64) = (0.85, 0.55, 0.10, 0.85);

/// Builds the transparent layer that paints one page's highlights and
/// receives its drag gestures.
pub(crate) fn build_highlight_layer(viewer: &Viewer, page_index: usize) -> DrawingArea {
    let area = DrawingArea::new();
    let measurement = std::rc::Rc::new(measurement::Measurement::new(&area));
    area.set_draw_func({
        let viewer = viewer.clone();
        let measurement = measurement.clone();
        move |_, context, width, height| {
            draw_highlights(&viewer, page_index, context);
            measurement.draw(&viewer, page_index, context, width, height);
        }
    });

    // A text note is drawn only as an outline, so resting the pointer on one
    // shows what it says. The hit-test is `annotations::note_tooltip`'s, which
    // goes through the page placement and so holds on rotated pages.
    area.set_has_tooltip(true);
    area.connect_query_tooltip({
        let viewer = viewer.clone();
        move |_, x, y, keyboard_mode, tooltip| match tooltip_text(
            &viewer,
            page_index,
            x,
            y,
            keyboard_mode,
        ) {
            Some(text) => {
                tooltip.set_text(Some(&text));
                true
            }
            None => false,
        }
    });

    // Where Ctrl+V pastes content in content-edit mode (B25 T-209).
    let motion = gtk::EventControllerMotion::new();
    motion.connect_motion({
        let viewer = viewer.clone();
        move |_, x, y| {
            show_pointer_coordinates(&viewer, page_index, x, y);
            // Hovering a comment's anchor raises its card (spec §3.2).
            let point = pointer_to_pdf(&viewer, page_index, x, y);
            super::comments::hover_anchor_at(&viewer, page_index, point);
            if !content_edit::mode_is_active(&viewer) {
                return;
            }
            let Some(point) = pointer_to_pdf(&viewer, page_index, x, y) else {
                return;
            };
            if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
                session.content_pointer = Some((page_index, point));
            }
        }
    });
    motion.connect_leave({
        let viewer = viewer.clone();
        move |_| {
            clear_pointer_coordinates(&viewer);
            super::comments::hover_anchor_at(&viewer, page_index, None);
        }
    });
    area.add_controller(motion);
    // The outline round the content item under the pointer.
    content_edit::hover::connect(&area, viewer, page_index);

    let drag = GestureDrag::new();
    drag.connect_drag_begin({
        let viewer = viewer.clone();
        let measurement = measurement.clone();
        move |gesture, x, y| {
            if measurement.begin(&viewer, page_index, x, y) {
                return;
            }
            press(&viewer, page_index, (x, y), gesture.current_event_state());
        }
    });
    drag.connect_drag_update({
        let viewer = viewer.clone();
        let measurement = measurement.clone();
        move |gesture, offset_x, offset_y| {
            // `start_point` is in the widget's coordinates and the offsets are
            // relative to it, so the current pointer position is their sum.
            let Some((start_x, start_y)) = gesture.start_point() else {
                return;
            };
            let (x, y) = (start_x + offset_x, start_y + offset_y);
            // Shift at press toggles selection; during a move it locks an axis,
            // and while drawing a shape or pulling a corner it locks proportions.
            let modifiers = gesture.current_event_state();
            let shift = modifiers.contains(gtk::gdk::ModifierType::SHIFT_MASK);
            if !measurement.update(&viewer, page_index, x, y, shift) {
                drag_to(
                    &viewer,
                    page_index,
                    gesture.widget().as_ref(),
                    (x, y),
                    modifiers,
                );
            }
        }
    });
    drag.connect_drag_end({
        let viewer = viewer.clone();
        let measurement = measurement.clone();
        move |gesture, offset_x, offset_y| {
            if measurement.release(
                &viewer,
                page_index,
                gesture.start_point(),
                offset_x,
                offset_y,
                gesture
                    .current_event_state()
                    .contains(gtk::gdk::ModifierType::SHIFT_MASK),
            ) {
                return;
            }
            release(
                &viewer,
                page_index,
                gesture.widget().as_ref(),
                gesture.start_point(),
                (offset_x, offset_y),
                gesture.current_event_state(),
            );
        }
    });
    drag.connect_cancel({
        let viewer = viewer.clone();
        move |_, _| {
            measurement.cancel(&viewer);
            grab_lost(&viewer);
        }
    });
    area.connect_unmap({
        let grid = std::rc::Rc::downgrade(&viewer.page_grid);
        move |area| {
            if let Some(grid) = grid.upgrade() {
                if grid.vertices.belongs_to(area) {
                    grid.clear_vertex_tool();
                }
            }
        }
    });
    area.add_controller(drag);
    // A double click on text opens its inline editor in content-edit mode;
    // a single one selects it, through the drag gesture above.
    content_edit::block::connect_double_click(&area, viewer, page_index);
    super::input::connect_file_drop(&area, viewer, page_index);
    super::page_menu::connect_layer(&area, viewer, page_index);
    area
}

/// A press on page `page_index`'s layer at `(x, y)` in its coordinates,
/// with `modifiers` held — what the page's drag gesture does at
/// drag-begin once the measurement tools have passed on it.
pub(crate) fn press(
    viewer: &Viewer,
    page_index: usize,
    (x, y): (f64, f64),
    modifiers: gtk::gdk::ModifierType,
) {
    // Read at the press itself: SHIFT turns a content-edit press into a
    // toggle of the item under it (B25 T-208).
    let shift = modifiers.contains(gtk::gdk::ModifierType::SHIFT_MASK);
    super::drag_copy::begin(viewer);
    begin_selection(viewer, page_index, x, y, shift);
    // A drag may now be in flight, which Escape cancels.
    super::escape::update(viewer);
}

/// The pointer of the drag on `area`, page `page_index`'s layer, is at
/// `(x, y)` with `modifiers` held — the drag-update half of [`press`].
///
/// Shift locks a move to an axis and keeps proportions while drawing a
/// shape or pulling a corner; Ctrl makes a move a copy (`drag_copy`).
pub(crate) fn drag_to(
    viewer: &Viewer,
    page_index: usize,
    area: Option<&gtk::Widget>,
    (x, y): (f64, f64),
    modifiers: gtk::gdk::ModifierType,
) {
    // Escape let go of this drag: the rest of it is ignored.
    if super::drag_copy::cancelled(viewer) {
        return;
    }
    let shift = modifiers.contains(gtk::gdk::ModifierType::SHIFT_MASK);
    extend_selection(viewer, page_index, x, y, shift);
    // Re-read on every update, after the drag has its new place, so a copy
    // is painted where the pointer is.
    super::drag_copy::update(viewer, area, super::drag_copy::wants_copy(modifiers));
}

/// The drag on `area` that began at `start` is released `offset` away with
/// `modifiers` held — the drag-end half of [`press`].
pub(crate) fn release(
    viewer: &Viewer,
    page_index: usize,
    area: Option<&gtk::Widget>,
    start: Option<(f64, f64)>,
    (offset_x, offset_y): (f64, f64),
    modifiers: gtk::gdk::ModifierType,
) {
    if !super::drag_copy::cancelled(viewer) {
        // Ctrl at the release decides: a copy lands where the pointer is
        // and the move is never recorded.
        super::drag_copy::update(viewer, area, super::drag_copy::wants_copy(modifiers));
        if !super::drag_copy::finish(viewer, (offset_x, offset_y)) {
            finish_drag(viewer, page_index, start, offset_x, offset_y);
        }
    }
    super::drag_copy::end(viewer);
}

/// The page's drag was taken away from the pointer: something else has the
/// grab. GTK ends such a gesture too, as if it had been let go of there.
pub(crate) fn grab_lost(viewer: &Viewer) {
    content_edit::format_painter::lose_press(viewer);
    // Only the rotation handle's drag and the press of a copied format are
    // given up for it: every other goes
    // on to be recorded where it was.
    if content_edit::turning::in_flight(viewer) {
        super::drag_copy::cancel(viewer);
    }
}

/// Resolves a page drag's release that was neither a measurement nor a copy.
fn finish_drag(
    viewer: &Viewer,
    page_index: usize,
    start: Option<(f64, f64)>,
    offset_x: f64,
    offset_y: f64,
) {
    if content_edit::mode_is_active(viewer) {
        content_edit::handle_drag_end(viewer, page_index, start, offset_x, offset_y);
        return;
    }
    if forms::mode_is_active(viewer) {
        forms::finish_drag(viewer);
        return;
    }
    annotations::finish_placement(viewer);
    annotations::finish_annotation_drag(viewer);
    super::selection_toolbar::finish(viewer, page_index);
}

/// What the highlight layer's tooltip says at `(x, y)`, if anything.
///
/// GTK runs this not only from pointer motion but synchronously from any
/// tooltip change anywhere in the window (`gtk_widget_set_tooltip_text`
/// re-queries the widget under the pointer), so it can land in the middle of
/// a handler that holds the state mutably. A panic here would cross GTK's
/// `extern "C"` trampoline and abort the app, so a busy state shows no
/// tooltip this time instead; the next pointer motion asks again.
fn tooltip_text(
    viewer: &Viewer,
    page_index: usize,
    x: i32,
    y: i32,
    keyboard_mode: bool,
) -> Option<String> {
    // Keyboard-triggered tooltips carry no pointer position.
    if keyboard_mode || viewer.state.try_borrow().is_err() {
        return None;
    }
    annotations::note_tooltip(viewer, page_index, f64::from(x), f64::from(y))
}

/// A pointer position on a drawn page, in PDF page space.
///
/// `None` when the page is not laid out yet — there is no page-space answer to
/// give, and guessing one would place an annotation somewhere arbitrary.
pub(crate) fn pointer_to_pdf(
    viewer: &Viewer,
    page_index: usize,
    x: f64,
    y: f64,
) -> Option<(f64, f64)> {
    let state = viewer.state.borrow();
    let page = state.session.as_ref()?.pages.get(page_index)?;
    let (x, y) = point_to_pdf(x, y, page.placement());
    Some((f64::from(x), f64::from(y)))
}

fn clear_pointer_coordinates(viewer: &Viewer) {
    viewer.pointer_coordinates.set_text("");
    viewer.pointer_coordinates.set_visible(false);
}

/// The footer's readout counts in the rulers' frame — from the displayed
/// page's top-left corner, X right and Y down, the turn applied — so it
/// reads what the rulers, guides and the inspector's X/Y fields read.
fn show_pointer_coordinates(viewer: &Viewer, page_index: usize, x: f64, y: f64) {
    let page = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.pages.get(page_index))
        .map(PageSlot::placement);
    let Some(page) = page else {
        clear_pointer_coordinates(viewer);
        return;
    };
    let (x, y) = content_edit::inspector::frame::shown_point((x, y), page);
    let (width, height) = (f64::from(page.width_pt), f64::from(page.height_pt));
    if !(0.0..=width).contains(&x) || !(0.0..=height).contains(&y) {
        clear_pointer_coordinates(viewer);
        return;
    }
    let unit = viewer.page_grid.unit();
    viewer.pointer_coordinates.set_text(&tr_args(
        "editor-pointer-coordinates",
        &[
            ("x", coordinate(unit, x).into()),
            ("y", coordinate(unit, y).into()),
            ("unit", unit.symbol().into()),
        ],
    ));
    viewer
        .pointer_coordinates
        .set_visible(viewer.view_stack.visible_child_name().as_deref() == Some(super::EDITOR_PAGE));
}

#[cfg(test)]
thread_local! {
    /// How many times each page's highlight layer has been drawn — so a test
    /// can tell a layer that was asked to repaint from one left painted as it
    /// was.
    static HIGHLIGHT_DRAWS: std::cell::RefCell<HashMap<usize, usize>> =
        std::cell::RefCell::new(HashMap::new());
}

/// How many times page `page_index`'s highlight layer has been drawn on this
/// thread so far.
#[cfg(test)]
pub(crate) fn highlight_draws(page_index: usize) -> usize {
    HIGHLIGHT_DRAWS.with_borrow(|draws| draws.get(&page_index).copied().unwrap_or(0))
}

/// Paints one page's search matches and selection, in that order, so a
/// selection over a match stays visible.
pub(crate) fn draw_highlights(viewer: &Viewer, page_index: usize, context: &cairo::Context) {
    #[cfg(test)]
    HIGHLIGHT_DRAWS.with_borrow_mut(|draws| *draws.entry(page_index).or_default() += 1);
    // Draw funcs run from the frame clock, never re-entrantly from inside a
    // handler that already holds the state — a plain borrow is safe here.
    let state = viewer.state.borrow();
    let Some(session) = state.session.as_ref() else {
        return;
    };
    let Some(page) = session.pages.get(page_index) else {
        return;
    };
    let scale = page.budget.factor;
    viewer.page_grid.draw(context, scale);
    viewer.page_grid.draw_overlays(context, page);
    super::guides::draw(viewer, context, session, page_index, page);

    // Always on, independent of forms-edit mode (T-142): filling a field
    // happens from the side panel, not by clicking the page, so the value a
    // user just typed has to stay visible whether or not "Edit forms" is
    // armed. Drawn before the mode-gated layers below so a field's outline
    // and resize handles, when edit mode is on, paint on top of its value
    // rather than under it.
    draw_form_field_values(context, page, session, page_index, scale);

    if content_edit::mode_is_active(viewer) {
        // Paths first: a frame sits under the text and pictures it holds.
        draw_content_path_outlines(context, page, session, page_index);
        draw_content_run_outlines(context, page, session, page_index);
        draw_content_image_outlines(context, page, session, page_index);
        draw_content_selection(context, page, session, page_index);
        content_edit::locks::badge::draw_on_selection(context, page, session, page_index);
        content_edit::hover::draw(context, page, session, page_index);
        viewer
            .page_grid
            .draw_guide(context, session, page_index, page.placement());
        content_edit::spacing::draw(viewer, context, session, page_index, page);
        content_edit::turning::draw(viewer, context, &state, page_index);
    }

    if forms::mode_is_active(viewer) {
        draw_form_field_outlines(
            context,
            page,
            session,
            page_index,
            viewer.page_grid.snap_interval(),
        );
    }

    if let Some(search) = session.search.as_ref() {
        for (index, found) in search.matches.iter().enumerate() {
            if found.page_index as usize != page_index {
                continue;
            }
            let color = if index == search.current {
                CURRENT_MATCH_RGBA
            } else {
                MATCH_RGBA
            };
            fill_all(
                context,
                &line_rects(&found.character_bounds),
                page.placement(),
                color,
            );
        }
    }

    // Hidden for reading (`annotation_visibility`): no annotation, anchor
    // tint or placement preview — `None` paints none of them below.
    // `page_index` is pdfium's, so it names a page id only through the open
    // handle's own order — resolved once here rather than per annotation.
    // `None` (a page the handle no longer holds) draws nothing, which is what
    // an unmaterialized insert or a deleted page should look like.
    let page_id = session
        .backend_page_id(page_index)
        .filter(|_| !state.annotations_hidden);
    let anchors = super::comments::anchor_look(&viewer.comments, session);
    // A Ctrl+drag (`drag_copy`) leaves the original where it is and
    // carries a copy: both are painted, the copy as the selection.
    let carried_copy = session
        .annotation_drag
        .as_ref()
        .filter(|_| session.drag_copy.copying)
        .map(|drag| {
            (
                drag.id,
                (
                    drag.current.0 - drag.origin.0,
                    drag.current.1 - drag.origin.1,
                ),
            )
        });
    for annotation in session
        .document_model
        .iter()
        .flat_map(|document| document.annotations.iter())
        .filter(|annotation| Some(annotation.page) == page_id)
    {
        if let Some(copy) = carried_copy
            .filter(|(id, _)| *id == annotation.id)
            .and_then(|(_, offset)| annotations::shifted(annotation, annotation.id, offset).ok())
        {
            for (painted, selected) in [(annotation, false), (&copy, true)] {
                draw_comment_anchor(
                    context,
                    painted,
                    session.stamp_surfaces.get(&annotation.id),
                    page.placement(),
                    selected,
                    anchors.is_resolved(annotation.id),
                );
            }
            draw_handles(context, &copy, page.placement());
            continue;
        }
        let selected = session.selected_annotation == Some(annotation.id);
        // While an annotation is being dragged, paint where it is heading
        // rather than where it still sits in the model — nothing reaches the
        // model until the pointer comes up. A drag the core would refuse (a
        // locked comment) paints it where it is.
        let live = session
            .annotation_drag
            .as_ref()
            .filter(|drag| drag.id == annotation.id)
            .zip(session.document_model.as_ref())
            .and_then(|(drag, document)| annotations::drag_preview(&document.annotations, drag));
        let painted = live.as_ref().unwrap_or(annotation);
        draw_comment_anchor(
            context,
            painted,
            session.stamp_surfaces.get(&painted.id),
            page.placement(),
            selected,
            anchors.is_resolved(annotation.id),
        );
        if selected {
            draw_handles(context, painted, page.placement());
        }
    }
    // Over the annotations, so a tinted anchor reads whatever its kind —
    // and over a comment the file carried, which pdfium painted.
    for rect in page_id
        .into_iter()
        .flat_map(|page_id| anchors.emphasised_on(page_id))
    {
        draw_anchor_emphasis(context, place_annotation(rect, page.placement()));
    }

    // The annotation being dragged right now, painted through the same
    // function as a committed one — what the user drags is what they get.
    // Drawn selected, because it is about to become the selection.
    if let Some(preview) = session
        .placement
        .as_ref()
        .filter(|placement| placement.page_index == page_index && !state.annotations_hidden)
        .and_then(|raw| {
            let snapped = super::annotations::grid_placement(viewer, page, raw);
            super::annotations::placement_preview(snapped.as_ref().unwrap_or(raw))
        })
    {
        draw_annotation(context, &preview, None, page.placement(), true);
    }

    // A selection whose page has no text loaded yet paints nothing; the load
    // it kicked off calls `redraw` when it lands.
    let Some(selection) = session
        .selection
        .as_ref()
        .filter(|selection| selection.page_index == page_index)
    else {
        return;
    };
    let Some(characters) = page.characters.as_ref() else {
        return;
    };
    let Some(range) = resolve_range(characters, selection) else {
        return;
    };
    fill_all(
        context,
        &characters.rects_in(range),
        page.placement(),
        SELECTION_RGBA,
    );
}

/// Paints one outline per text block on `page`, while content-edit mode is on.
///
/// A no-op until the page's content has been parsed at least once
/// (`content_edit::load_visible_page_content` does this for the pages in view
/// while the mode is on) — draw funcs must not have side effects, so this never
/// triggers the parse itself.
fn draw_content_run_outlines(
    context: &cairo::Context,
    page: &PageSlot,
    session: &DocumentSession,
    page_index: usize,
) {
    let Some(content) = page.content.as_ref() else {
        return;
    };
    // The run being dragged is painted where the pointer has it, not where
    // the file still holds it — the same "what the user drags is what they
    // get" posture `draw_content_image_outlines` and `annotation_drag`
    // already use. A run refused a move deliberately gets no live rect: the
    // outline stays put, so nothing promises a move that will not happen.
    let dragged = session.text_drag.as_ref().filter(|drag| {
        // A copy leaves the run alone, so a run refused a move can
        // still be copied — and is painted carried (`drag_copy`).
        drag.page_index == page_index && (drag.refusal.is_none() || session.drag_copy.copying)
    });
    // The block a click selected. Its stand-in carries the first run's id,
    // as a dragged block's does.
    let selected_id = session
        .selected_text_block
        .as_ref()
        .filter(|selected| selected.page_index == page_index)
        .map(|selected| selected.run.id);
    let grouped = content_edit::multi::held_on(session, page_index);
    let resting_width = context.line_width();

    // The carried pixels go down before any outline, so no box is buried
    // under the patch that is meant to sit inside it.
    if let Some(drag) = dragged {
        draw_dragged_run(context, page, drag, session.drag_copy.copying);
    }

    // One outline per text block (B25 T-207), the unit a press grabs: a
    // phrase painted as several operators reads, and outlines, as one.
    for block in pdf_edit::group_text_runs(&content.text_runs) {
        let Some(first) = block.runs.first().and_then(|id| content.text_run(*id)) else {
            continue;
        };
        if grouped.is_some_and(|held| {
            block
                .runs
                .iter()
                .any(|id| held.runs.iter().any(|run| run.id == *id))
        }) {
            continue;
        }
        let composite = block.runs.iter().any(|id| {
            content
                .text_run(*id)
                .is_some_and(|run| run.font_kind == FontKind::EmbeddedComposite)
        });
        // A dragged block's stand-in carries its first run's id.
        let dragging = dragged.filter(|drag| drag.run.id == first.id);
        let rect = match dragging {
            Some(drag) => content_edit::text::dragged_origin(drag),
            None => block.bbox,
        };
        let placed = place_rect(
            TextRect {
                x_pt: rect.x as f32,
                y_pt: rect.y as f32,
                width_pt: rect.width as f32,
                height_pt: rect.height as f32,
            },
            page.placement(),
        );
        let selected = dragging.is_none() && selected_id == Some(first.id);
        if composite {
            let (red, green, blue, alpha) = COMPOSITE_RUN_OUTLINE_RGBA;
            context.set_source_rgba(red, green, blue, alpha);
            context.set_dash(&COMPOSITE_RUN_DASH, 0.0);
        } else if dragging.is_some() || selected {
            let (red, green, blue, alpha) = DRAGGED_CONTENT_RUN_RGBA;
            context.set_source_rgba(red, green, blue, alpha);
            context.set_dash(&[], 0.0);
        } else {
            content_edit::outline::stroke_resting(context, placed);
            continue;
        }
        context.set_line_width(if selected {
            SELECTED_CONTENT_RUN_LINE_WIDTH
        } else {
            resting_width
        });
        context.rectangle(placed.left, placed.top, placed.width, placed.height);
        let _ = context.stroke();
    }
    context.set_line_width(resting_width);
    context.set_dash(&[], 0.0);
}

/// Carries the dragged run's own pixels with the pointer: the page as
/// rendered is cut out under the run's box, the space it came from is filled
/// with the page's own colour, and the patch is drawn where the pointer has
/// it now.
///
/// This is why a drag shows *text* moving rather than an empty rectangle
/// sliding over stationary words. It is a preview and nothing more — the
/// real move happens in the file when the pointer comes up, and until then
/// the bitmap underneath is untouched.
///
/// Silently does nothing without a captured page (`DragPreview` is `None`
/// when the pixels could not be read). The outline still tracks the pointer
/// in that case, so the drag remains usable, just less vivid.
///
/// A Ctrl+drag copy (`copying`) leaves the run where it is: the place it is
/// carried from is not painted over.
fn draw_dragged_run(
    context: &cairo::Context,
    page: &PageSlot,
    drag: &crate::app::state::TextDrag,
    copying: bool,
) {
    let Some(preview) = drag.preview.as_ref() else {
        return;
    };
    let placed = |rect: Rect| {
        place_rect(
            TextRect {
                x_pt: rect.x as f32,
                y_pt: rect.y as f32,
                width_pt: rect.width as f32,
                height_pt: rect.height as f32,
            },
            page.placement(),
        )
    };
    // Both boxes come from one place, so neither can be grown differently
    // from the other — see `content_edit::text::preview_rects`.
    let (source, destination) = content_edit::text::preview_rects(drag);
    let (source, destination) = (placed(source), placed(destination));

    if !copying {
        let (red, green, blue) = preview.background;
        context.set_source_rgb(red, green, blue);
        context.rectangle(source.left, source.top, source.width, source.height);
        let _ = context.fill();
    }

    context.save().ok();
    context.rectangle(
        destination.left,
        destination.top,
        destination.width,
        destination.height,
    );
    context.clip();
    // The bitmap is in its own pixels; this puts one of its pixels on one
    // widget unit and slides the run's own corner under the destination.
    context.translate(destination.left, destination.top);
    context.scale(1.0 / preview.scale, 1.0 / preview.scale);
    let _ = context.set_source_surface(
        &preview.page,
        -source.left * preview.scale,
        -source.top * preview.scale,
    );
    let _ = context.paint();
    let _ = context.restore();
}

/// Paints one outline per image on `page`, while content-edit mode is on —
/// the image twin of [`draw_content_run_outlines`] (T-162).
///
/// The selected image (or the one being dragged) is painted at its live
/// rect — sourced from `content_edit::geometry::dragged_rect`, the same
/// "what the user drags is what they get" posture `draw_highlights` already
/// uses for `session.annotation_drag` — in the brighter colour, with its
/// handles; every other image is painted at its committed rect.
fn draw_content_image_outlines(
    context: &cairo::Context,
    page: &PageSlot,
    session: &DocumentSession,
    page_index: usize,
) {
    let Some(content) = page.content.as_ref() else {
        return;
    };
    let selected_id = session
        .selected_image
        .as_ref()
        .filter(|selected| selected.page_index == page_index)
        .map(|selected| selected.item.id);
    let live_rect = session
        .image_drag
        .as_ref()
        .filter(|drag| drag.page_index == page_index)
        .and_then(|drag| content_edit::geometry::dragged_rect(drag.item.bbox, drag));
    let grouped = content_edit::multi::held_on(session, page_index);
    let copying = session.drag_copy.copying;
    let locked = selected_id.is_some() && content_edit::locks::selected_refusal(session).is_some();

    for image in &content.images {
        if grouped.is_some_and(|held| held.images.iter().any(|item| item.id == image.id)) {
            continue;
        }
        let selected = selected_id == Some(image.id);
        let rect = if selected {
            live_rect.unwrap_or(image.bbox)
        } else {
            image.bbox
        };
        let placed = place_rect(
            TextRect {
                x_pt: rect.x as f32,
                y_pt: rect.y as f32,
                width_pt: rect.width as f32,
                height_pt: rect.height as f32,
            },
            page.placement(),
        );
        if !selected {
            content_edit::outline::stroke_resting(context, placed);
            continue;
        }
        // Turned, it is outlined with the rotation handle.
        if content_edit::turning::is_turning(session, page_index) {
            content_edit::outline::stroke_resting(context, placed);
            continue;
        }
        if copying && live_rect.is_some() {
            content_edit::outline::stroke_resting(context, resting(image.bbox, page));
        }
        let (red, green, blue, alpha) = SELECTED_CONTENT_IMAGE_RGBA;
        context.set_source_rgba(red, green, blue, alpha);
        context.set_dash(&[], 0.0);
        context.rectangle(placed.left, placed.top, placed.width, placed.height);
        let _ = context.stroke();
        if !locked {
            draw_corner_handles(context, rect, page.placement());
        }
    }
}

/// Paints one outline per vector path on `page` while content-edit mode is
/// on — the path twin of [`draw_content_image_outlines`] (B25 T-206). The
/// selected path is painted at its live rect, from the same
/// `content_edit::path::dragged_rect` the release records, with its handles.
fn draw_content_path_outlines(
    context: &cairo::Context,
    page: &PageSlot,
    session: &DocumentSession,
    page_index: usize,
) {
    let Some(content) = page.content.as_ref() else {
        return;
    };
    let selected_id = session
        .selected_path
        .as_ref()
        .filter(|selected| selected.page_index == page_index)
        .map(|selected| selected.item.id);
    let live_rect = session
        .path_drag
        .as_ref()
        .filter(|drag| drag.page_index == page_index)
        .map(content_edit::path::dragged_rect);
    let grouped = content_edit::multi::held_on(session, page_index);
    let copying = session.drag_copy.copying;
    let locked = selected_id.is_some() && content_edit::locks::selected_refusal(session).is_some();

    for path in &content.paths {
        if grouped.is_some_and(|held| held.paths.iter().any(|item| item.id == path.id)) {
            continue;
        }
        let selected = selected_id == Some(path.id);
        let rect = if selected {
            live_rect.unwrap_or(path.bbox)
        } else {
            path.bbox
        };
        let placed = place_rect(
            TextRect {
                x_pt: rect.x as f32,
                y_pt: rect.y as f32,
                width_pt: rect.width as f32,
                height_pt: rect.height as f32,
            },
            page.placement(),
        );
        if !selected {
            content_edit::outline::stroke_resting(context, placed);
            continue;
        }
        if content_edit::turning::is_turning(session, page_index) {
            content_edit::outline::stroke_resting(context, placed);
            continue;
        }
        if copying && live_rect.is_some() {
            content_edit::outline::stroke_resting(context, resting(path.bbox, page));
        }
        let (red, green, blue, alpha) = SELECTED_CONTENT_PATH_RGBA;
        context.set_source_rgba(red, green, blue, alpha);
        context.set_dash(&[], 0.0);
        context.rectangle(placed.left, placed.top, placed.width, placed.height);
        let _ = context.stroke();
        if !locked {
            draw_corner_handles(context, rect, page.placement());
        }
    }
}

/// Where `rect`, in PDF page space, sits on `page` as drawn.
fn resting(rect: Rect, page: &PageSlot) -> PlacedRect {
    place_rect(
        TextRect {
            x_pt: rect.x as f32,
            y_pt: rect.y as f32,
            width_pt: rect.width as f32,
            height_pt: rect.height as f32,
        },
        page.placement(),
    )
}

/// Paints several selected items (B25 T-208): the dashed box around all of
/// them a drag grabs, and the marquee being drawn. A group drag in flight
/// paints the box where the pointer has it.
///
/// The group reads as one object, so nothing is drawn inside the box: no
/// member box here, and no resting outline of a member either (see
/// [`content_edit::multi::held_on`]).
fn draw_content_selection(
    context: &cairo::Context,
    page: &PageSlot,
    session: &DocumentSession,
    page_index: usize,
) {
    use crate::app::state::SelectionGesture;

    let placed = |rect: Rect| {
        place_rect(
            TextRect {
                x_pt: rect.x as f32,
                y_pt: rect.y as f32,
                width_pt: rect.width as f32,
                height_pt: rect.height as f32,
            },
            page.placement(),
        )
    };
    let (red, green, blue, alpha) = SELECTED_CONTENT_SELECTION_RGBA;
    context.set_source_rgba(red, green, blue, alpha);

    let carried = content_edit::multi::moving(session)
        .filter(|moving| moving.page_index == page_index && session.drag_copy.copying);
    if let Some(
        SelectionGesture::Marquee {
            page_index: on,
            origin,
            current,
        }
        | SelectionGesture::Locked {
            page_index: on,
            origin,
            current,
            ..
        },
    ) = session.selection_gesture.as_ref()
    {
        if *on == page_index && carried.is_none() {
            let area = placed(content_edit::multi::marquee_rect(*origin, *current));
            context.set_dash(&SELECTION_DASH, 0.0);
            context.rectangle(area.left, area.top, area.width, area.height);
            let _ = context.stroke();
        }
    }

    let framed = |members: &pdf_edit::Selection| {
        if let Some(union) = content_edit::multi::union(members) {
            let rect = placed(Rect {
                x: union.x - SELECTION_MARGIN_PT,
                y: union.y - SELECTION_MARGIN_PT,
                width: union.width + 2.0 * SELECTION_MARGIN_PT,
                height: union.height + 2.0 * SELECTION_MARGIN_PT,
            });
            context.set_dash(&SELECTION_DASH, 0.0);
            context.rectangle(rect.left, rect.top, rect.width, rect.height);
            let _ = context.stroke();
        }
    };
    // Locked items stay, and only the copy being dragged out of them moves.
    if let Some(SelectionGesture::Locked { .. }) = session.selection_gesture.as_ref() {
        if let Some(moving) = &carried {
            let by = (
                moving.current.0 - moving.origin.0,
                moving.current.1 - moving.origin.1,
            );
            framed(&content_edit::multi::translated(moving.members, by.0, by.1));
        }
    }
    let Some(held) = session
        .content_selection
        .as_ref()
        .filter(|held| held.page_index == page_index)
    else {
        context.set_dash(&[], 0.0);
        return;
    };
    if content_edit::turning::is_turning(session, page_index) {
        return;
    }
    let moving = matches!(
        session.selection_gesture.as_ref(),
        Some(SelectionGesture::Move { page_index: on, .. }) if *on == page_index
    );
    // A Ctrl+drag copy leaves the selection where it is.
    if moving && session.drag_copy.copying {
        framed(&held.members);
    }
    let members = match session.selection_gesture.as_ref() {
        Some(SelectionGesture::Move {
            page_index: on,
            origin,
            current,
        }) if *on == page_index => content_edit::multi::translated(
            &held.members,
            current.0 - origin.0,
            current.1 - origin.1,
        ),
        _ => held.members.clone(),
    };
    framed(&members);
    context.set_dash(&[], 0.0);
}

/// Paints the four corner handles of a selected rect — shared by every
/// selectable kind this shell paints its own handles for (annotation, image,
/// form field): the geometry is identical regardless of what the rect
/// belongs to, so [`draw_handles`] (annotations) computes its rect from
/// `annotations::bounds` and calls this rather than repeating the paint.
fn draw_corner_handles(context: &cairo::Context, rect: Rect, page: PagePlacement) {
    let placed = place_rect(
        TextRect {
            x_pt: rect.x as f32,
            y_pt: rect.y as f32,
            width_pt: rect.width as f32,
            height_pt: rect.height as f32,
        },
        page,
    );
    let (red, green, blue) = HANDLE_RGB;
    context.set_source_rgb(red, green, blue);
    for (x, y) in [
        (placed.left, placed.top),
        (placed.left + placed.width, placed.top),
        (placed.left, placed.top + placed.height),
        (placed.left + placed.width, placed.top + placed.height),
    ] {
        context.rectangle(
            x - HANDLE_PX / 2.0,
            y - HANDLE_PX / 2.0,
            HANDLE_PX,
            HANDLE_PX,
        );
    }
    let _ = context.fill();
}

/// Turns the cairo context into `rect`'s own upright frame and hands back
/// the rect as it stands in that frame — origin `(0, 0)`, size the rect's own
/// PDF size at this zoom.
///
/// Every overlay that paints something with an *orientation* — glyphs, a
/// checkmark, a bitmap stamp — needs this rather than a placed rect. A placed
/// rect says where the content's box landed once the page was turned, which
/// is enough to stroke an outline around it but not enough to draw inside it:
/// text laid out along screen-x on a page turned 90 degrees reads across the
/// column it is supposed to run down. Turning the *context* instead puts the
/// drawing back in the content's own frame, where the existing paint code —
/// written when no page could be turned — is correct again as written.
///
/// The caller owns the `save`/`restore` around it: the transform outlives
/// this function by design, since that is the whole point of it.
fn enter_upright_frame(context: &cairo::Context, rect: Rect, page: PagePlacement) -> PlacedRect {
    // The PDF-space top-left corner — `y + height`, since PDF y grows upwards
    // — is the corner the content's own frame starts at, whichever way the
    // page is turned.
    let pose = freetext_overlay::upright_pose(rect, page);
    context.translate(pose.x, pose.y);
    context.rotate(pose.radians);
    PlacedRect {
        left: 0.0,
        top: 0.0,
        width: rect.width * page.scale,
        height: rect.height * page.scale,
    }
}

/// Maps a form field's Standard-14 font to a Cairo font family Pango can
/// resolve on any system — no embedded font backs these (decision 3,
/// `docs/batch-forms.md`), so a generic family stands in the same way it
/// does for `pdf-form::appearance`'s own `/AP` streams.
pub(super) fn cairo_font_family(font: FontFamily) -> &'static str {
    match font {
        FontFamily::Helvetica => "sans-serif",
        FontFamily::TimesRoman => "serif",
        FontFamily::Courier => "monospace",
    }
}

/// Draws `text` inside `placed`, one line per `\n`-separated line, clipped
/// to the field's own rect by the caller. A low-fidelity live preview, not
/// the real `/AP` appearance stream `pdf-form::appearance` builds at save
/// time (decision 4) — no word-wrap, so a line wider than the field simply
/// runs past its clip edge instead of reflowing.
fn draw_field_text(context: &cairo::Context, text: &str, placed: &PlacedRect, font_size: f64) {
    let line_height = font_size * 1.2;
    let mut baseline = placed.top + font_size;
    for line in text.split('\n') {
        if baseline > placed.top + placed.height {
            break;
        }
        context.move_to(placed.left + 2.0, baseline);
        let _ = context.show_text(line);
        baseline += line_height;
    }
}

/// Draws a checkmark inside `placed` for a checked checkbox — a live stand-in
/// for the ZapfDingbats glyph `pdf-form::appearance` writes into the real
/// `/AP /N` stream at save time. Not the glyph's outline, but the same ink
/// box, so the mark keeps its size and place when the field is saved.
fn draw_field_checkmark(context: &cairo::Context, placed: &PlacedRect) {
    let (points, line_width) = checkmark_stroke(placed);
    context.set_line_width(line_width);
    context.set_line_cap(cairo::LineCap::Round);
    context.set_line_join(cairo::LineJoin::Round);
    context.move_to(points[0].0, points[0].1);
    for &(x, y) in &points[1..] {
        context.line_to(x, y);
    }
    let _ = context.stroke();
}

/// The checkmark's three stroke points (short arm, elbow, long arm) in
/// `placed`'s top-down space, and its stroke width. The points are inset by
/// half the width so the round-capped stroke stays inside
/// `pdf_form::checkmark_ink_box`, which is bottom-up and is flipped here.
fn checkmark_stroke(placed: &PlacedRect) -> ([(f64, f64); 3], f64) {
    let ink = pdf_form::checkmark_ink_box(placed.width, placed.height);
    let line_width = 0.15 * ink.width.min(ink.height);
    let half = line_width / 2.0;
    let left = placed.left + ink.left + half;
    let top = placed.top + placed.height - ink.bottom - ink.height + half;
    let (width, height) = (ink.width - line_width, ink.height - line_width);
    let at = |fx: f64, fy: f64| (left + width * fx, top + height * fy);
    ([at(0.0, 0.55), at(0.38, 1.0), at(1.0, 0.0)], line_width)
}

/// Whether a value shows nothing when drawn — an empty text field, an unset
/// choice, an unchecked box.
///
/// The overlay's copy of `pdf-form::appearance`'s own "an unmarked control
/// paints nothing" rule for the real `/AP` stream, asked of both sides of the
/// canvas: of the model, to skip painting nothing, and of the raster, to know
/// whether pdfium has put anything there to collide with.
fn value_paints_nothing(value: &FieldValue) -> bool {
    match value {
        FieldValue::Text(text) => text.is_empty(),
        FieldValue::Choice(choice) => choice.is_none(),
        FieldValue::Checked(checked) => !checked,
    }
}

/// Whether `field`'s value is the overlay's to paint, or pdfium's.
///
/// **pdfium owns any field it can already draw.** `rendered` is the session's
/// `rendered_field_values`: what the bytes behind the current handle say each
/// field holds. pdfium rasterizes every widget in those bytes from the
/// widget's own `/AP` without being asked, and it does so properly — the real
/// `/DA` font, the real comb and multiline layout, appearances this overlay
/// can only approximate. So wherever pdfium is drawing something, the overlay
/// keeps out of the way, and every form-field command runs a preview refresh
/// (`Command::is_form_field_edit`) so that raster is never more than one
/// refresh behind the model.
///
/// The overlay is left with exactly the case pdfium has nothing for: a field
/// whose widget in those bytes paints nothing, either because it is blank
/// there or because it is not in them yet. That is what keeps filling an
/// *empty* field live on the canvas — the ordinary way a form gets filled in,
/// and the one case with nothing underneath to collide with.
///
/// Deliberately not "paint whenever the model and the raster disagree", which
/// is the same question asked one step too late: typing over a value the file
/// already had *is* a disagreement, but painting it puts the new text on top
/// of pdfium's copy of the old one, which is the doubling this rule exists to
/// stop.
fn overlay_owns_field_value(rendered: &HashMap<String, FieldValue>, field: &FormField) -> bool {
    rendered.get(&field.name).is_none_or(value_paints_nothing)
}

/// Paints every form field's current value on `page` — text content, a
/// checkmark, or the selected choice — using the field's own `style` for
/// font/size/color (T-142). Unlike [`draw_form_field_outlines`] this is not
/// gated on forms-edit mode: see the call site in [`draw_highlights`].
///
/// **Only the values pdfium is not already drawing.** A widget the open
/// handle's bytes carry is rasterized by pdfium from its own `/AP`, so this
/// paints a field's value only when `rendered_field_values` — the record of
/// what those bytes hold — does not already have it. Without that filter
/// every field of an opened form came out doubled, because
/// `pdf_form::read_form_fields` puts the file's own values in the model at
/// open time and this then drew each of them over pdfium's copy.
///
/// The two states the filter leaves the overlay owning are exactly the two
/// the raster cannot have: a field the user placed this session, and a value
/// they have typed since the current bytes were produced.
///
/// **The canvas can trail the fill panel by one edit.** Overwriting a value
/// the file already had leaves the canvas showing the old one until the
/// refresh lands, because pdfium owns that field and its raster has not caught
/// up yet. For a fill that wait is deliberate — see
/// `forms::fill::connect_settle`: `SetFieldValue` is recorded on every
/// keystroke, and a save→reopen→re-render per keystroke is neither affordable
/// nor survivable by the `Entry` being typed into. Filling an *empty* field
/// does not trail, because the overlay owns it.
fn draw_form_field_values(
    context: &cairo::Context,
    page: &PageSlot,
    session: &DocumentSession,
    page_index: usize,
    scale: f64,
) {
    let Some(document) = session.document_model.as_ref() else {
        return;
    };

    let page_id = session.backend_page_id(page_index);
    for field in document
        .form_fields
        .iter()
        .filter(|field| Some(field.page) == page_id)
    {
        if !overlay_owns_field_value(&session.rendered_field_values, field) {
            continue;
        }

        // Nothing to paint for an empty text field, an unset choice, or an
        // unchecked box — skip before touching the context at all.
        if value_paints_nothing(&field.value) {
            continue;
        }

        let _ = context.save();
        // The value reads along the page, not along the screen: a field on a
        // page turned 90 degrees holds text that runs down the screen, and
        // this is where that becomes true of the preview too.
        let placed = enter_upright_frame(context, field.rect, page.placement());
        context.rectangle(placed.left, placed.top, placed.width, placed.height);
        context.clip();
        context.set_source_rgba(
            f64::from(field.style.color.r) / 255.0,
            f64::from(field.style.color.g) / 255.0,
            f64::from(field.style.color.b) / 255.0,
            1.0,
        );

        match &field.value {
            FieldValue::Text(text) => {
                let font_size = (field.style.size_pt * scale).max(1.0);
                context.select_font_face(
                    cairo_font_family(field.style.font),
                    cairo::FontSlant::Normal,
                    cairo::FontWeight::Normal,
                );
                context.set_font_size(font_size);
                draw_field_text(context, text, &placed, font_size);
            }
            FieldValue::Choice(Some(chosen)) => {
                let font_size = (field.style.size_pt * scale).max(1.0);
                context.select_font_face(
                    cairo_font_family(field.style.font),
                    cairo::FontSlant::Normal,
                    cairo::FontWeight::Normal,
                );
                context.set_font_size(font_size);
                draw_field_text(context, chosen, &placed, font_size);
            }
            FieldValue::Checked(true) => draw_field_checkmark(context, &placed),
            _ => {}
        }
        let _ = context.restore();
    }
}

/// Paints one outline per form field on `page`, while forms-edit mode is on
/// (T-141) — the form-field twin of [`draw_content_image_outlines`].
///
/// The selected field (or the one being dragged) is painted at its live
/// rect — sourced from `forms::geometry::dragged_rect`, the same "what the
/// user drags is what they get" posture used throughout this function — with
/// its handles; every other field is painted at its committed rect. A
/// placement in progress previews as its own field, always at the traced
/// rect (`forms::geometry::traced_rect`), so the shape never pops as the
/// click/drag threshold is crossed.
fn draw_form_field_outlines(
    context: &cairo::Context,
    page: &PageSlot,
    session: &DocumentSession,
    page_index: usize,
    grid_step: Option<f64>,
) {
    let Some(document) = session.document_model.as_ref() else {
        return;
    };

    let page_id = session.backend_page_id(page_index);
    for field in document
        .form_fields
        .iter()
        .filter(|field| Some(field.page) == page_id)
    {
        let selected = session.selected_form_field == Some(field.id);
        // While the field is being dragged, paint where it is heading rather
        // than where it still sits in the model — mirrors `draw_highlights`'s
        // own `live` computation for `session.annotation_drag`, matched here
        // by id inside the loop rather than looked up once outside it, so a
        // drag in flight costs one extra comparison per field instead of a
        // second full-set lookup before the loop starts.
        let live = session
            .form_field_drag
            .as_ref()
            .filter(|drag| drag.id == field.id)
            .map(|drag| forms::geometry::dragged_rect(field.rect, drag));
        let rect = live.unwrap_or(field.rect);
        let placed = place_rect(
            TextRect {
                x_pt: rect.x as f32,
                y_pt: rect.y as f32,
                width_pt: rect.width as f32,
                height_pt: rect.height as f32,
            },
            page.placement(),
        );
        let (red, green, blue, alpha) = if selected {
            SELECTED_FORM_FIELD_RGBA
        } else {
            FORM_FIELD_OUTLINE_RGBA
        };
        context.set_source_rgba(red, green, blue, alpha);
        context.set_dash(&[], 0.0);
        context.rectangle(placed.left, placed.top, placed.width, placed.height);
        let _ = context.stroke();
        if selected {
            draw_corner_handles(context, rect, page.placement());
        }
    }

    if let Some(placement) = session
        .form_placement
        .as_ref()
        .filter(|placement| placement.page_index == page_index)
    {
        let rect = match grid_step {
            Some(step) => forms::geometry::grid_rect(placement, page.placement(), step),
            None => forms::geometry::traced_rect(placement),
        };
        let placed = place_rect(
            TextRect {
                x_pt: rect.x as f32,
                y_pt: rect.y as f32,
                width_pt: rect.width as f32,
                height_pt: rect.height as f32,
            },
            page.placement(),
        );
        let (red, green, blue, alpha) = SELECTED_FORM_FIELD_RGBA;
        context.set_source_rgba(red, green, blue, alpha);
        context.set_dash(&[], 0.0);
        context.rectangle(placed.left, placed.top, placed.width, placed.height);
        let _ = context.stroke();
    }
}

/// Paints one annotation from the editable model onto its page's layer.
///
/// These annotations are *not* in pdfium's raster of the page: they live only
/// in the document model's pending `EditLog` until a save writes them out, so
/// the shell previews them itself.
///
/// That is an invariant something has to keep, not a fact of nature. pdfium
/// renders annotations whenever a file carries them (`FPDF_ANNOT`, on by
/// default in `PdfRenderConfig`), so anything that hands pdfium bytes built
/// from this model has to leave the annotation layer out — which is why
/// `document::refresh_snapshot_and_reopen` calls `pdf_save::save_preview`
/// rather than `save_document`. Baking them in instead paints every one of
/// them twice, and the raster copy cannot be moved or undone until the next
/// refresh happens to run.
///
/// A kind this preview cannot draw is skipped
/// rather than approximated with a wrong shape.
fn draw_annotation(
    context: &cairo::Context,
    annotation: &Annotation,
    stamp: Option<&cairo::ImageSurface>,
    page: PagePlacement,
    selected: bool,
) {
    let alpha = if selected {
        SELECTED_ANNOTATION_ALPHA
    } else {
        ANNOTATION_ALPHA
    };
    match &annotation.kind {
        AnnotationKind::Highlight {
            rect,
            color,
            opacity,
            ..
        } => {
            let placed = place_annotation(*rect, page);
            set_annotation_color(context, *color, opacity.alpha());
            context.rectangle(placed.left, placed.top, placed.width, placed.height);
            let _ = context.fill();
        }
        AnnotationKind::Underline {
            rect,
            color,
            opacity,
        } => {
            let placed = place_annotation(*rect, page);
            set_annotation_color(context, *color, opacity.alpha());
            context.rectangle(
                placed.left,
                placed.top + placed.height - RULE_THICKNESS,
                placed.width,
                RULE_THICKNESS,
            );
            let _ = context.fill();
        }
        AnnotationKind::Strikeout {
            rect,
            color,
            opacity,
        } => {
            let placed = place_annotation(*rect, page);
            set_annotation_color(context, *color, opacity.alpha());
            context.rectangle(
                placed.left,
                placed.top + (placed.height - RULE_THICKNESS) / 2.0,
                placed.width,
                RULE_THICKNESS,
            );
            let _ = context.fill();
        }
        AnnotationKind::Shape {
            rect,
            color,
            width_pt,
            opacity,
            dash,
        } => {
            let placed = place_annotation(*rect, page);
            set_annotation_color(context, *color, opacity.alpha());
            let previous = context.line_width();
            set_stroke(context, *width_pt, *dash, page.scale);
            context.rectangle(placed.left, placed.top, placed.width, placed.height);
            let _ = context.stroke();
            context.set_dash(&[], 0.0);
            context.set_line_width(previous);
        }
        AnnotationKind::Ink {
            points,
            color,
            width_pt,
            opacity,
            dash,
        } => {
            let Some(&first) = points.first() else {
                return;
            };
            set_annotation_color(context, *color, opacity.alpha());
            let (x, y) = place_point(first, page);
            let previous = context.line_width();
            set_stroke(context, *width_pt, *dash, page.scale);
            context.move_to(x, y);
            for &point in &points[1..] {
                let (x, y) = place_point(point, page);
                context.line_to(x, y);
            }
            let _ = context.stroke();
            context.set_dash(&[], 0.0);
            context.set_line_width(previous);
        }
        AnnotationKind::Stamp { rect, .. } => {
            // A stamp is a bitmap, so it has an up — and once written out it
            // is page content, which a `/Rotate` turns along with everything
            // else. The preview goes through the same upright frame the form
            // values do, for the same reason: blitting it axis-aligned to the
            // screen would show the user a stamp standing upright on a page
            // where the saved file will lay it on its side.
            let _ = context.save();
            let upright = enter_upright_frame(context, *rect, page);
            match stamp {
                Some(surface) => draw_stamp_surface(context, surface, upright, alpha),
                None => draw_annotation_outline(context, upright, alpha),
            }
            let _ = context.restore();
        }
        AnnotationKind::FreeText { rect, .. } => {
            // Text with an orientation, so the same upright frame the stamp
            // uses. The lines come from the core's layout; nothing here wraps.
            // Opaque and unfaded, like the `/AP` it previews — only the
            // selection outline takes the annotation alpha.
            let _ = context.save();
            let upright = enter_upright_frame(context, *rect, page);
            freetext_overlay::paint_text(context, annotation, page.scale);
            if selected {
                draw_annotation_outline(context, upright, alpha);
            }
            let _ = context.restore();
        }
        // A sticky-note glyph in the rect's top-left corner, the way viewers
        // show a `/Text` annotation — a faint outline alone read as nothing
        // there. Opaque and unfaded like the free-text arm; only the selection
        // outline, around the whole rect a click selects, takes the alpha.
        // The icon's position follows the page's turn through
        // `place_annotation`, and the glyph stays upright on screen.
        AnnotationKind::TextNote { rect, .. } => {
            let icon = annotations::note_icon_rect(*rect);
            draw_note_icon(context, place_annotation(icon, page));
            if selected {
                draw_annotation_outline(context, place_annotation(*rect, page), alpha);
            }
        }
        // A comment the file carried is already in pdfium's bitmap, its look
        // the file's own: painting it again would double it. Selected, it
        // gets the outline a click on it needs to be seen.
        AnnotationKind::FileComment { rect, .. } if selected => {
            draw_annotation_outline(context, place_annotation(*rect, page), alpha);
        }
        _ => {}
    }
}

/// [`draw_annotation`], faded when it anchors a resolved comment thread
/// (comments panel spec §3.2). The whole mark is drawn into a group and
/// painted at one alpha, so a mark with an opaque part (a note's icon)
/// fades as one rather than piece by piece. A comment the file carried is
/// pdfium's to paint, so its own look is never faded here.
fn draw_comment_anchor(
    context: &cairo::Context,
    annotation: &Annotation,
    stamp: Option<&cairo::ImageSurface>,
    page: PagePlacement,
    selected: bool,
    resolved: bool,
) {
    if !resolved {
        draw_annotation(context, annotation, stamp, page, selected);
        return;
    }
    context.push_group();
    draw_annotation(context, annotation, stamp, page, selected);
    if context.pop_group_to_source().is_ok() {
        let _ = context.paint_with_alpha(RESOLVED_ANCHOR_ALPHA);
    }
}

/// The tint over the anchor of a focused or hovered comment card (spec
/// §3.2): a light accent wash with an accent edge, at a fixed width in
/// device pixels so it reads at every zoom. Drawn from the placed rect, so
/// it follows the page's turn like every other overlay.
fn draw_anchor_emphasis(context: &cairo::Context, placed: PlacedRect) {
    let (red, green, blue) = ANCHOR_EMPHASIS_RGB;
    let _ = context.save();
    context.rectangle(placed.left, placed.top, placed.width, placed.height);
    context.set_source_rgba(red, green, blue, ANCHOR_EMPHASIS_FILL_ALPHA);
    let _ = context.fill_preserve();
    context.set_source_rgba(red, green, blue, 1.0);
    context.set_line_width(ANCHOR_EMPHASIS_LINE_WIDTH);
    context.set_dash(&[], 0.0);
    let _ = context.stroke();
    let _ = context.restore();
}

/// Decodes stamp image bytes into a Cairo surface once, when the stamp is
/// created.
///
/// Deliberately not stored as a `gdk::Texture`: the draw function below runs
/// on every frame, so downloading the texture there would copy the entire
/// bitmap out of the GPU per redraw. Paying that once makes each later paint a
/// blit.
///
/// `None` when GTK cannot decode the bytes. The caller keeps the valid PDF
/// annotation and falls back to the outline preview.
pub(crate) fn stamp_surface(image_bytes: Vec<u8>) -> Option<cairo::ImageSurface> {
    let texture = gdk::Texture::from_bytes(&glib::Bytes::from_owned(image_bytes)).ok()?;
    let (width, height) = (texture.width(), texture.height());
    if width <= 0 || height <= 0 {
        return None;
    }
    let stride = width.checked_mul(4)?;
    let mut pixels = vec![0; (stride as usize).checked_mul(height as usize)?];
    texture.download(&mut pixels, stride as usize);
    // `Texture::download` produces Cairo ARGB32 premultiplied pixels. Giving
    // them to Cairo directly preserves both native channel order and alpha.
    downloaded_texture_surface(pixels, width, height, stride)
}

/// Paints a decoded stamp into the current PDF-space annotation rect. The clip
/// prevents source pixels leaking beyond a resized rect, while the current
/// placement geometry makes move, resize, and zoom updates automatic.
fn draw_stamp_surface(
    context: &cairo::Context,
    surface: &cairo::ImageSurface,
    placed: PlacedRect,
    alpha: f64,
) {
    let (width, height) = (surface.width(), surface.height());
    if width <= 0 || height <= 0 || placed.width <= 0.0 || placed.height <= 0.0 {
        draw_annotation_outline(context, placed, alpha);
        return;
    }

    let _ = context.save();
    context.rectangle(placed.left, placed.top, placed.width, placed.height);
    context.clip();
    context.translate(placed.left, placed.top);
    context.scale(
        placed.width / f64::from(width),
        placed.height / f64::from(height),
    );
    let _ = context.set_source_surface(surface, 0.0, 0.0);
    let _ = context.paint();
    let _ = context.restore();
}

/// Wraps GTK's Cairo-native downloaded pixels without reinterpreting them as
/// straight RGBA data.
fn downloaded_texture_surface(
    pixels: Vec<u8>,
    width: i32,
    height: i32,
    stride: i32,
) -> Option<cairo::ImageSurface> {
    cairo::ImageSurface::create_for_data(pixels, cairo::Format::ARgb32, width, height, stride).ok()
}

/// Paints the sticky-note glyph filling `placed`: a yellow sheet with a dark
/// edge, its bottom-right corner folded over, and three ruled lines standing
/// for text. Every length is a fraction of the icon, so it scales with the
/// zoom the way `placed` does.
fn draw_note_icon(context: &cairo::Context, placed: PlacedRect) {
    let side = placed.width.min(placed.height);
    if side <= 0.0 {
        return;
    }
    let line = (side / 20.0).max(1.0);
    // Inset by half the stroke so the edge stays inside the icon's rect.
    let inset = line / 2.0;
    let (left, top) = (placed.left + inset, placed.top + inset);
    let (right, bottom) = (
        placed.left + placed.width - inset,
        placed.top + placed.height - inset,
    );
    let fold = side * 0.3;

    let _ = context.save();
    context.set_line_width(line);
    context.set_line_join(cairo::LineJoin::Round);

    context.move_to(left, top);
    context.line_to(right, top);
    context.line_to(right, bottom - fold);
    context.line_to(right - fold, bottom);
    context.line_to(left, bottom);
    context.close_path();
    let (red, green, blue) = NOTE_ICON_FILL_RGB;
    context.set_source_rgb(red, green, blue);
    let _ = context.fill_preserve();
    let (red, green, blue) = NOTE_ICON_INK_RGB;
    context.set_source_rgb(red, green, blue);
    let _ = context.stroke();

    context.move_to(right, bottom - fold);
    context.line_to(right - fold, bottom - fold);
    context.line_to(right - fold, bottom);
    context.close_path();
    let (red, green, blue) = NOTE_ICON_FOLD_RGB;
    context.set_source_rgb(red, green, blue);
    let _ = context.fill_preserve();
    let (red, green, blue) = NOTE_ICON_INK_RGB;
    context.set_source_rgb(red, green, blue);
    let _ = context.stroke();

    // The last line stops short of the fold.
    let lines_left = placed.left + side * 0.2;
    for (row, end) in [(0.3, 0.8), (0.48, 0.8), (0.66, 0.55)] {
        let y = placed.top + side * row;
        context.move_to(lines_left, y);
        context.line_to(placed.left + side * end, y);
    }
    let _ = context.stroke();
    let _ = context.restore();
}

fn draw_annotation_outline(context: &cairo::Context, placed: PlacedRect, alpha: f64) {
    let (red, green, blue) = PLACEHOLDER_ANNOTATION_RGB;
    context.set_source_rgba(red, green, blue, alpha);
    context.rectangle(placed.left, placed.top, placed.width, placed.height);
    let _ = context.stroke();
}

/// Paints the four corner handles of the selected annotation.
///
/// Drawn at a fixed size in device pixels rather than scaled with the page:
/// a handle that shrank with the zoom would become impossible to hit exactly
/// when the user has zoomed out to see the whole page.
fn draw_handles(context: &cairo::Context, annotation: &Annotation, page: PagePlacement) {
    // A comment the file carried cannot be resized: no handles to pull.
    if matches!(annotation.kind, AnnotationKind::FileComment { .. }) {
        return;
    }
    let Some(rect) = annotations::bounds(annotation) else {
        return;
    };
    draw_corner_handles(context, rect, page);
}

/// How far, in PDF points, a press may land from a corner and still count as
/// grabbing its handle. Derived from the zoom so the grab area matches the
/// handle the user can see.
pub(crate) fn handle_reach(viewer: &Viewer, page_index: usize) -> f64 {
    let state = viewer.state.borrow();
    let scale = state
        .session
        .as_ref()
        .and_then(|session| session.pages.get(page_index))
        .map_or(1.0, |page| page.budget.factor);
    if scale.is_finite() && scale > 0.0 {
        HANDLE_PX / scale
    } else {
        HANDLE_PX
    }
}

/// The annotation twin of [`place_rect`]: the same PDF→screen transform, for
/// the `f64` [`Rect`] the document model uses rather than pdfium's `f32`
/// [`TextRect`].
///
/// Delegates rather than re-deriving, so the transform stays defined exactly
/// once — in `pdf_render::selection`, which all four shells share.
fn place_annotation(rect: Rect, page: PagePlacement) -> PlacedRect {
    place_rect(
        TextRect {
            x_pt: rect.x as f32,
            y_pt: rect.y as f32,
            width_pt: rect.width as f32,
            height_pt: rect.height as f32,
        },
        page,
    )
}

/// Stroke width and dash for an ink or shape, in device units at `scale` so
/// the preview keeps the saved `/BS` proportions at every zoom.
fn set_stroke(
    context: &cairo::Context,
    width_pt: std::num::NonZeroU8,
    dash: pdf_document::annotation::DashPattern,
    scale: f64,
) {
    let width = f64::from(width_pt.get()) * scale;
    context.set_line_width(width);
    let lengths = dash
        .units()
        .map(|units| units.map(|unit| f64::from(unit) * width));
    context.set_dash(lengths.as_ref().map_or(&[][..], |l| &l[..]), 0.0);
}

fn set_annotation_color(context: &cairo::Context, color: Color, alpha: f64) {
    context.set_source_rgba(
        f64::from(color.r) / 255.0,
        f64::from(color.g) / 255.0,
        f64::from(color.b) / 255.0,
        alpha,
    );
}

/// The current text selection as one rect per line, in PDF page space,
/// alongside the page it is on.
///
/// One rect per line rather than one box around the lot: a selection spanning
/// three lines is three bands of text, and a single bounding box would swallow
/// the margins and both ragged ends. `line_rects` is the same union the search
/// highlighter uses, so a marked-up selection lines up with a search hit over
/// the same words.
///
/// `None` when nothing is selected, when the page's text has not loaded yet,
/// or when the selection is empty — a click that selected no characters must
/// not become a zero-width annotation.
pub(crate) fn selected_line_rects(viewer: &Viewer) -> Option<(usize, Vec<TextRect>)> {
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let selection = session.selection.as_ref()?;
    let page = session.pages.get(selection.page_index)?;
    let characters = page.characters.as_ref()?;
    let rects = line_rects(&characters.rects_in(resolve_range(characters, selection)?));

    (!rects.is_empty()).then_some((selection.page_index, rects))
}

/// The selection's page and a point (PDF page space) just inside its first
/// character, wherever the drag started.
pub(crate) fn selection_start(viewer: &Viewer) -> Option<(usize, (f64, f64))> {
    let state = viewer.state.borrow();
    let selection = state.session.as_ref()?.selection.as_ref()?;
    let page = state.session.as_ref()?.pages.get(selection.page_index)?;
    let characters = page.characters.as_ref()?;
    let first = *characters
        .rects_in(resolve_range(characters, selection)?)
        .first()?;
    let x = first.x_pt + (first.width_pt / 2.0).min(1.0);
    let y = first.y_pt + first.height_pt / 2.0;
    Some((selection.page_index, (f64::from(x), f64::from(y))))
}

/// Resolves a selection's two PDF-space points into a caret range.
fn resolve_range(
    characters: &PageCharacters,
    selection: &Selection,
) -> Option<std::ops::Range<usize>> {
    let anchor = characters.caret_at(selection.anchor.0, selection.anchor.1)?;
    let focus = characters.caret_at(selection.focus.0, selection.focus.1)?;
    Some(caret_range(anchor, focus))
}

fn fill_all(
    context: &cairo::Context,
    rects: &[TextRect],
    page: PagePlacement,
    color: (f64, f64, f64, f64),
) {
    let (red, green, blue, alpha) = color;
    context.set_source_rgba(red, green, blue, alpha);
    for rect in rects {
        let PlacedRect {
            left,
            top,
            width,
            height,
        } = place_rect(*rect, page);
        context.rectangle(left, top, width, height);
    }
    // One fill for the whole batch: overlapping rects in a single path merge
    // instead of compounding their alpha into darker seams at the joins.
    let _ = context.fill();
}

fn begin_selection(viewer: &Viewer, page_index: usize, x: f64, y: f64, shift: bool) {
    super::selection_toolbar::dismiss(viewer);
    // Content-edit mode claims the whole gesture. An image press is
    // live-claimed right here (T-162's `content_edit::begin_drag`, so its
    // drag has a live preview); a text-run click still has none and only
    // resolves later, on `drag_end` (`content_edit::handle_drag_end`).
    if content_edit::mode_is_active(viewer) {
        if let Some(point) = pointer_to_pdf(viewer, page_index, x, y) {
            content_edit::begin_drag(
                viewer,
                page_index,
                point,
                handle_reach(viewer, page_index),
                shift,
            );
        }
        return;
    }
    // Forms-edit mode (T-141) claims the whole gesture the same way
    // content-edit mode does, just above: placing a new field or dragging an
    // existing one both live-claim the press here, at press time.
    if forms::mode_is_active(viewer) {
        if let Some(point) = pointer_to_pdf(viewer, page_index, x, y) {
            forms::begin_drag(viewer, page_index, point, handle_reach(viewer, page_index));
        }
        return;
    }
    // An armed creation tool claims the drag: the user is drawing an
    // annotation, not selecting text. Checked before the extraction refusal
    // below, because placing an annotation extracts nothing — a document may
    // forbid copying its text and still permit being annotated.
    if let Some(point) = pointer_to_pdf(viewer, page_index, x, y) {
        // A drawn signature waiting for its page (T-088) claims the press the
        // same way, and is mutually exclusive with an armed tool, so the
        // order between the two is immaterial.
        if signature::place_armed(viewer, page_index, point) {
            return;
        }
        if annotations::begin_placement(viewer, page_index, point) {
            return;
        }
        // Then an annotation already on the page: its corner handles resize
        // it, its body moves it, and any other one becomes the selection.
        // Ahead of text selection, because a press that lands on an
        // annotation is aimed at the annotation.
        if annotations::begin_annotation_drag(
            viewer,
            page_index,
            point,
            handle_reach(viewer, page_index),
        ) {
            return;
        }
    }
    // A document that withholds extraction gets no selection at all: loading
    // its text runs is itself extraction, so the refusal belongs here rather
    // than only at the clipboard. Reporting it on the first drag also tells
    // the user why the pointer appears to do nothing.
    if let Some(refusal) = viewer.text_extraction_refusal() {
        viewer.refuse(&refusal);
        return;
    }
    let needs_text = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        let Some(page) = session.pages.get(page_index) else {
            return;
        };
        let point = point_to_pdf(x, y, page.placement());
        let needs_text = page.characters.is_none() && !page.characters_requested;
        session.selection = Some(Selection {
            page_index,
            anchor: point,
            focus: point,
        });
        needs_text
    };
    if needs_text {
        load_page_text(viewer, page_index);
    }
    viewer.selection_toolbar.dragging.set(Some(page_index));
    redraw(viewer);
}

fn extend_selection(viewer: &Viewer, page_index: usize, x: f64, y: f64, shift: bool) {
    // The gesture belongs to the page the drag started on, so the placement
    // stays in that page's space even if the pointer wanders past its edge.
    if let Some(point) = pointer_to_pdf(viewer, page_index, x, y) {
        if annotations::extend_placement(viewer, point, shift)
            || annotations::extend_annotation_drag(viewer, point, shift)
            || content_edit::extend_drag(viewer, point, shift)
            || forms::extend_drag(viewer, point, shift)
        {
            return;
        }
    }
    // Content-edit mode never selects text, and `begin_selection` already
    // returns before starting one. That alone is not enough: a selection made
    // *before* the mode was armed is still on the session, and without this
    // guard a drag here would go on moving its focus — the text visibly
    // re-selecting under a pointer the user thinks is moving a run, and
    // collapsing again only if they drag back to where it started.
    if content_edit::mode_is_active(viewer) {
        return;
    }
    // Forms-edit mode never selects text either — same guard, same reason.
    if forms::mode_is_active(viewer) {
        return;
    }
    {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        let Some(page_index) = session
            .selection
            .as_ref()
            .map(|selection| selection.page_index)
        else {
            return;
        };
        let Some(page) = session.pages.get(page_index) else {
            return;
        };
        let point = point_to_pdf(x, y, page.placement());
        if let Some(selection) = session.selection.as_mut() {
            selection.focus = point;
        }
    }
    redraw(viewer);
}

/// Loads one page's text runs off the GTK thread and flattens them into the
/// page slot.
fn load_page_text(viewer: &Viewer, page_index: usize) {
    let document = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        let Some(page) = session.pages.get_mut(page_index) else {
            return;
        };
        page.characters_requested = true;
        session.document
    };

    glib::spawn_future_local({
        let viewer = viewer.clone();
        async move {
            let result = gio::spawn_blocking(move || {
                PdfiumRenderer::new()
                    .text_runs(document, page_index as u32, Priority::Visible)
                    .wait()
            })
            .await
            .expect("text-run task panicked");
            apply_page_text(&viewer, document, page_index, result);
        }
    });
}

fn apply_page_text(
    viewer: &Viewer,
    document: DocumentHandle,
    page_index: usize,
    result: Result<Vec<TextRun>, RenderError>,
) {
    {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        // The document was replaced while the load ran: these runs describe a
        // page that is no longer on screen.
        if session.document != document {
            return;
        }
        let Some(page) = session.pages.get_mut(page_index) else {
            return;
        };
        match result {
            Ok(runs) => page.characters = Some(PageCharacters::from_runs(&runs)),
            // Leave `characters_requested` set: a page whose text pdfium
            // refuses once will refuse again, and retrying on every motion
            // event of an ongoing drag would flood the actor.
            Err(_) => return,
        }
    }
    redraw(viewer);
}

/// Copies the selected text, reporting through the status label either way.
pub(crate) fn copy_selection(viewer: &Viewer) {
    // Checked again even though `begin_selection` already refuses, so there
    // should be nothing selected to copy. This is the call that actually hands
    // the document's text to the user, and the one place the permission most
    // needs to hold; it must not depend on another function having held the
    // line earlier.
    if let Some(refusal) = viewer.text_extraction_refusal() {
        viewer.refuse(&refusal);
        return;
    }
    let text = selected_text(viewer).unwrap_or_default();

    if text.is_empty() {
        viewer.refuse(&tr("selection-copy-empty"));
        return;
    }
    let count = text.chars().count();
    viewer.scroll.clipboard().set_text(&text);
    viewer.info(&tr_args("selection-copied", &[("count", count.into())]));
}

/// The selected text as the page's characters read it, line breaks
/// included; `None` with no selection or no characters for its page yet.
///
/// Asks no permission: a caller that hands the text on answers to
/// [`Viewer::text_extraction_refusal`] itself, as [`copy_selection`] does.
pub(crate) fn selected_text(viewer: &Viewer) -> Option<String> {
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let selection = session.selection.as_ref()?;
    let page = session.pages.get(selection.page_index)?;
    let characters = page.characters.as_ref()?;
    Some(characters.text_in(resolve_range(characters, selection)?))
}

/// Requests a repaint of every page's highlight layer.
///
/// All pages, not just the visible ones: `queue_draw` on an off-screen widget
/// costs a dirty flag, whereas working out which pages are on screen would
/// duplicate `PageStack::visible_range` for no gain.
pub(crate) fn redraw(viewer: &Viewer) {
    // Every selection change and every drag step ends here, so this is where
    // the quick-action bar learns to move, hide or come back.
    content_edit::quick_actions::sync(viewer);
    let state = viewer.state.borrow();
    let Some(session) = state.session.as_ref() else {
        return;
    };
    for page in &session.pages {
        page.highlights.queue_draw();
    }
}

/// Wires Ctrl+C to the selection copy, as a window action with an
/// application accelerator.
///
/// Not an `EventControllerKey` on the window: that runs in the bubble phase,
/// so the focused widget gets the key first and the search `Entry` — which
/// has its own Ctrl+C — swallows it before the window ever sees it. An
/// accelerator is resolved by the window's shortcut manager instead of by the
/// focus chain, which is also the extension point T-052 hangs the rest of the
/// standard shortcuts off.
pub(crate) fn connect_copy(
    application: &gtk::Application,
    window: &gtk::ApplicationWindow,
    viewer: &Viewer,
) {
    let copy = gio::SimpleAction::new(crate::app::shortcuts::COPY.action, None);
    copy.connect_activate({
        let viewer = viewer.clone();
        // Content-edit mode's selection is copied as content (B25 T-209);
        // otherwise Ctrl+C copies the selected page text, as before.
        move |_, _| {
            if !content_edit::clipboard::try_copy(&viewer) {
                copy_selection(&viewer);
            }
        }
    });
    window.add_action(&copy);
    crate::app::shortcuts::COPY.install(application);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::measure_unit::MeasureUnit;
    use pdf_document::{FormFieldId, FormFieldKind, PageId, TextStyle};

    #[test]
    fn stroke_dash_scales_with_width_and_zoom() {
        use pdf_document::annotation::DashPattern;
        let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 4, 4).unwrap();
        let context = cairo::Context::new(&surface).unwrap();
        let width = std::num::NonZeroU8::new(2).unwrap();
        set_stroke(&context, width, DashPattern::Dashed, 1.5);
        assert_eq!(context.line_width(), 3.0);
        assert_eq!(context.dash().0, vec![9.0, 9.0]);
        set_stroke(&context, width, DashPattern::Dotted, 2.0);
        assert_eq!(context.dash().0, vec![4.0, 8.0]);
        set_stroke(&context, width, DashPattern::Solid, 2.0);
        assert!(context.dash().0.is_empty());
    }

    /// The footer's readout for `x`, `y` points in `unit`, as the rulers
    /// would count them.
    fn readout(unit: MeasureUnit, x: f64, y: f64) -> String {
        tr_args(
            "editor-pointer-coordinates",
            &[
                ("x", coordinate(unit, x).into()),
                ("y", coordinate(unit, y).into()),
                ("unit", unit.symbol().into()),
            ],
        )
    }

    /// Issue #890: the readout counts from the displayed page's top-left
    /// corner, X right and Y down, with the turn applied — the rulers'
    /// frame — not from PDF space's bottom-left corner.
    #[gtk::test]
    fn gtk_ui_pointer_coordinates_follow_rotation_and_leave_without_touching_status() {
        let fixture = crate::app::content_edit::test_support::Fixture::new(
            pdf_render::PageRotation::Clockwise90,
        );
        let viewer = fixture.viewer();
        // PDF (100, 200) on a page turned a quarter clockwise is drawn 200 pt
        // from the left edge and 100 pt from the top.
        let (screen_x, screen_y) = fixture.on_screen((100.0, 200.0));
        viewer.info("Saved");
        let status = viewer.status.text();
        show_pointer_coordinates(viewer, 0, screen_x, screen_y);
        assert_eq!(
            viewer.pointer_coordinates.text(),
            readout(MeasureUnit::Mm, 200.0, 100.0)
        );
        assert_eq!(viewer.pointer_coordinates.text(), "X: 70.6 mm · Y: 35.3 mm");
        assert!(viewer.pointer_coordinates.is_visible());
        // Issue #853: the next readout speaks the chosen unit.
        for (unit, text) in [
            (MeasureUnit::In, "X: 2.78 in · Y: 1.39 in"),
            (MeasureUnit::Cm, "X: 7.06 cm · Y: 3.53 cm"),
            (MeasureUnit::Pt, "X: 200.0 pt · Y: 100.0 pt"),
            (MeasureUnit::Mm, "X: 70.6 mm · Y: 35.3 mm"),
        ] {
            viewer.page_grid.set_unit(unit);
            show_pointer_coordinates(viewer, 0, screen_x, screen_y);
            assert_eq!(viewer.pointer_coordinates.text(), text);
        }
        assert_eq!(viewer.status.text(), status);
        clear_pointer_coordinates(viewer);
        assert!(viewer.pointer_coordinates.text().is_empty());
        assert!(!viewer.pointer_coordinates.is_visible());
    }

    #[gtk::test]
    fn gtk_ui_pointer_coordinates_read_zero_at_the_upright_top_left_corner() {
        let fixture =
            crate::app::content_edit::test_support::Fixture::new(pdf_render::PageRotation::None);
        let viewer = fixture.viewer();
        show_pointer_coordinates(viewer, 0, 0.0, 0.0);
        assert_eq!(viewer.pointer_coordinates.text(), "X: 0.0 mm · Y: 0.0 mm");
        // PDF (100, 200) on an upright A4 page is 642 pt below its top edge.
        let (x, y) = fixture.on_screen((100.0, 200.0));
        show_pointer_coordinates(viewer, 0, x, y);
        assert_eq!(
            viewer.pointer_coordinates.text(),
            "X: 35.3 mm · Y: 226.5 mm"
        );
    }

    #[gtk::test]
    fn gtk_ui_pointer_coordinates_follow_a_270_degree_turn() {
        let fixture = crate::app::content_edit::test_support::Fixture::new(
            pdf_render::PageRotation::Clockwise270,
        );
        let viewer = fixture.viewer();
        // Turned three quarters, the 842 x 595 pt drawing puts PDF (72, 144)
        // 842 - 144 pt from the left and 595 - 72 pt from the top.
        let (x, y) = fixture.on_screen((72.0, 144.0));
        show_pointer_coordinates(viewer, 0, x, y);
        assert_eq!(
            viewer.pointer_coordinates.text(),
            readout(MeasureUnit::Mm, 698.0, 523.0)
        );
        assert_eq!(
            viewer.pointer_coordinates.text(),
            "X: 246.2 mm · Y: 184.5 mm"
        );
        // The displayed page is 842 pt wide, wider than the unrotated one.
        let scale = viewer.state.borrow().session.as_ref().unwrap().pages[0]
            .placement()
            .scale;
        show_pointer_coordinates(viewer, 0, 700.0 * scale, 10.0 * scale);
        assert_eq!(
            viewer.pointer_coordinates.text(),
            readout(MeasureUnit::Mm, 700.0, 10.0)
        );
        show_pointer_coordinates(viewer, 0, 10.0 * scale, 700.0 * scale);
        assert!(viewer.pointer_coordinates.text().is_empty());
    }

    /// The pointer resting on a ruler guide reads the guide's own offset —
    /// the number the ruler shows there.
    #[gtk::test]
    fn gtk_ui_pointer_coordinates_match_the_ruler_guides() {
        use crate::app::guides::{place_for_test, Axis, Guide};
        for rotation in [
            pdf_render::PageRotation::None,
            pdf_render::PageRotation::Clockwise90,
        ] {
            let fixture = crate::app::content_edit::test_support::Fixture::new(rotation);
            let viewer = fixture.viewer();
            let column = Guide {
                page_index: 0,
                axis: Axis::Vertical,
                offset: 150.0,
            };
            let row = Guide {
                page_index: 0,
                axis: Axis::Horizontal,
                offset: 400.0,
            };
            place_for_test(viewer, column);
            place_for_test(viewer, row);
            let scale = viewer.state.borrow().session.as_ref().unwrap().pages[0]
                .placement()
                .scale;
            show_pointer_coordinates(viewer, 0, column.offset * scale, row.offset * scale);
            assert_eq!(
                viewer.pointer_coordinates.text(),
                readout(MeasureUnit::Mm, column.offset, row.offset),
                "{rotation:?}"
            );
        }
    }

    /// The pointer on a selected shape's displayed top-left corner reads
    /// what the inspector's X and Y fields read.
    #[gtk::test]
    fn gtk_ui_pointer_coordinates_match_the_inspector() {
        use crate::app::content_edit::inspector::frame::Field;
        for rotation in [
            pdf_render::PageRotation::None,
            pdf_render::PageRotation::Clockwise90,
            pdf_render::PageRotation::Clockwise270,
        ] {
            let fixture =
                crate::app::content_edit::test_support::Fixture::opened_shape_page(rotation);
            let viewer = fixture.viewer();
            let (path, placement) = {
                let state = viewer.state.borrow();
                let page = &state.session.as_ref().unwrap().pages[0];
                let path = page.content.as_ref().unwrap().paths[0].clone();
                (path, page.placement())
            };
            let corner = place_rect(
                TextRect {
                    x_pt: path.bbox.x as f32,
                    y_pt: path.bbox.y as f32,
                    width_pt: path.bbox.width as f32,
                    height_pt: path.bbox.height as f32,
                },
                placement,
            );
            {
                let mut state = viewer.state.borrow_mut();
                state.session.as_mut().unwrap().selected_path =
                    Some(crate::app::state::SelectedPath {
                        page_index: 0,
                        item: path,
                    });
            }
            crate::app::update_content_edit_controls(viewer);
            let inspector = &viewer.edit_panel.inspector;
            let (x, y) = (
                inspector.field(Field::X).text(),
                inspector.field(Field::Y).text(),
            );
            assert!(!x.is_empty() && !y.is_empty(), "{rotation:?}");
            show_pointer_coordinates(viewer, 0, corner.left, corner.top);
            assert_eq!(
                viewer.pointer_coordinates.text(),
                format!("X: {x} mm · Y: {y} mm"),
                "{rotation:?}"
            );
        }
    }

    #[gtk::test]
    fn gtk_ui_pointer_coordinates_clear_outside_page_and_on_screen_change() {
        let fixture =
            crate::app::content_edit::test_support::Fixture::new(pdf_render::PageRotation::None);
        let viewer = fixture.viewer();
        show_pointer_coordinates(viewer, 0, 50.0, 50.0);
        assert!(!viewer.pointer_coordinates.text().is_empty());
        show_pointer_coordinates(viewer, 0, -20.0, 50.0);
        assert!(viewer.pointer_coordinates.text().is_empty());
        show_pointer_coordinates(viewer, 0, 50.0, 50.0);
        viewer
            .view_stack
            .set_visible_child_name(crate::app::home::HOME_PAGE);
        assert!(viewer.pointer_coordinates.text().is_empty());
        assert!(!viewer.pointer_coordinates.is_visible());
    }

    #[gtk::test]
    fn gtk_ui_pointer_coordinates_use_spanish_decimal_separator() {
        let fixture =
            crate::app::content_edit::test_support::Fixture::new(pdf_render::PageRotation::None);
        let _spanish = crate::app::i18n::speak(crate::app::i18n::Language::Spanish);
        let (x, y) = fixture.on_screen((100.0, 200.0));
        show_pointer_coordinates(fixture.viewer(), 0, x, y);
        assert_eq!(
            fixture.viewer().pointer_coordinates.text(),
            "X: 35,3 mm · Y: 226,5 mm"
        );
    }

    /// A tooltip query that lands while a handler holds the state — a
    /// status change re-queries the tooltip under the pointer on the spot —
    /// shows nothing rather than panicking inside GTK's trampoline, which
    /// would abort the app.
    #[gtk::test]
    fn gtk_ui_the_page_tooltip_stands_down_while_the_state_is_held() {
        let built = crate::app::ui_tests::built_ui();
        {
            let _held = built.viewer.state.borrow_mut();
            assert_eq!(tooltip_text(&built.viewer, 0, 10, 10, false), None);
        }
        built.window.close();
    }

    /// Several selected items read as one object: the dashed group frame is
    /// the only thing painted around them. No member box, and no resting
    /// outline of a member, may draw a seam inside it — after a marquee, a
    /// paste or anything else that selects a group.
    #[gtk::test]
    fn gtk_ui_a_group_selection_paints_only_its_outer_frame() {
        let fixture =
            crate::app::content_edit::test_support::Fixture::new(pdf_render::PageRotation::None);
        let members = pdf_edit::Selection {
            runs: fixture.runs.clone(),
            ..pdf_edit::Selection::default()
        };
        let union = content_edit::multi::union(&members).expect("two runs");
        {
            let mut state = fixture.viewer().state.borrow_mut();
            let session = state.session.as_mut().expect("a session");
            session.content_selection = Some(crate::app::state::ContentSelection {
                page_index: 0,
                members,
            });
            // Resting the pointer on one member does not outline it either.
            session.content_hover = Some(content_edit::hover::Hover {
                page_index: 0,
                member: content_edit::multi::Member::Runs(vec![fixture.runs[0].clone()]),
                zone: content_edit::hover::Zone::Inside,
            });
        }

        let mut surface =
            cairo::ImageSurface::create(cairo::Format::ARgb32, 595, 842).expect("surface");
        {
            let context = cairo::Context::new(&surface).expect("context");
            draw_highlights(fixture.viewer(), 0, &context);
        }

        let (left, top) = fixture.on_screen((union.x, union.y + union.height));
        let (right, bottom) = fixture.on_screen((union.x + union.width, union.y));
        let stride = surface.stride() as usize;
        let data = surface.data().expect("surface data");
        // ARGB32 is a native-endian u32 per pixel: alpha is byte 3 here.
        let alpha = |x: usize, y: usize| data[y * stride + x * 4 + 3];
        // Strictly inside the members' union, clear of the frame's own line.
        let inside = (left.ceil() as usize + 2..right.floor() as usize - 1).flat_map(|x| {
            (top.ceil() as usize + 2..bottom.floor() as usize - 1).map(move |y| (x, y))
        });
        let seams = inside.filter(|&(x, y)| alpha(x, y) > 0).count();
        assert_eq!(seams, 0, "pixels inked inside the group frame");
        // The frame itself is there, just outside the union.
        let frame_row = (top - SELECTION_MARGIN_PT).round() as usize;
        assert!(
            (left as usize..right as usize).any(|x| alpha(x, frame_row) > 0),
            "the group frame is painted"
        );
    }

    fn a_field(name: &str, value: &str) -> FormField {
        FormField {
            id: FormFieldId(0),
            page: PageId(0),
            name: name.to_string(),
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 20.0,
            },
            style: TextStyle {
                font: FontFamily::Helvetica,
                size_pt: 12.0,
                color: Color { r: 0, g: 0, b: 0 },
            },
            value: FieldValue::Text(value.to_string()),
            kind: FormFieldKind::Text {
                multiline: false,
                max_len: None,
            },
            origin: pdf_document::FieldOrigin::Existing((7, 0)),
        }
    }

    /// The live checkmark inks the same centered box the saved glyph does,
    /// in a square box and in boxes far from square.
    #[test]
    fn the_live_checkmark_is_centered_in_the_saved_glyphs_box() {
        for (width, height) in [(24.0, 24.0), (80.0, 24.0), (24.0, 80.0)] {
            let placed = PlacedRect {
                left: 10.0,
                top: 5.0,
                width,
                height,
            };
            let (points, line_width) = checkmark_stroke(&placed);
            let half = line_width / 2.0;
            let xs = points.iter().map(|point| point.0);
            let ys = points.iter().map(|point| point.1);
            let left = xs.clone().fold(f64::MAX, f64::min) - half;
            let right = xs.fold(f64::MIN, f64::max) + half;
            let top = ys.clone().fold(f64::MAX, f64::min) - half;
            let bottom = ys.fold(f64::MIN, f64::max) + half;

            let ink = pdf_form::checkmark_ink_box(width, height);
            assert!((right - left - ink.width).abs() < 1e-9);
            assert!((bottom - top - ink.height).abs() < 1e-9);
            assert!(((left + right) / 2.0 - (10.0 + width / 2.0)).abs() < 1e-9);
            assert!(((top + bottom) / 2.0 - (5.0 + height / 2.0)).abs() < 1e-9);
        }
    }

    /// The bug this rule exists for: at open every filled field is in the
    /// model *and* in the bytes pdfium holds, so the overlay leaves it alone.
    #[test]
    fn a_field_pdfium_is_already_drawing_is_not_the_overlays_to_paint() {
        let field = a_field("Name", "Ada");
        let rendered = HashMap::from([("Name".to_string(), FieldValue::Text("Ada".to_string()))]);

        assert!(!overlay_owns_field_value(&rendered, &field));
    }

    /// The case that separates this rule from "paint whenever they disagree".
    /// Typing over a value the file already had must *not* hand the field to
    /// the overlay: pdfium is still drawing the old text, so the new text
    /// would land on top of it. The refresh moves the raster instead.
    #[test]
    fn overwriting_a_value_pdfium_draws_stays_pdfiums_until_the_raster_moves() {
        let field = a_field("Name", "Bob");
        let rendered = HashMap::from([("Name".to_string(), FieldValue::Text("Ada".to_string()))]);

        assert!(!overlay_owns_field_value(&rendered, &field));
    }

    /// Filling an *empty* field, the ordinary way a form gets filled in.
    /// pdfium draws nothing there, so the overlay paints it live and there is
    /// nothing underneath to collide with.
    #[test]
    fn filling_a_field_pdfium_draws_nothing_for_is_the_overlays_to_paint() {
        let field = a_field("Name", "Bob");
        let rendered = HashMap::from([("Name".to_string(), FieldValue::Text(String::new()))]);

        assert!(overlay_owns_field_value(&rendered, &field));
    }

    /// An unchecked box paints nothing either, so ticking one is the
    /// overlay's the same way filling a blank line is.
    #[test]
    fn an_unmarked_control_leaves_its_field_to_the_overlay() {
        let mut field = a_field("Agree", "");
        field.value = FieldValue::Checked(true);
        let rendered = HashMap::from([("Agree".to_string(), FieldValue::Checked(false))]);

        assert!(overlay_owns_field_value(&rendered, &field));
    }

    /// A field the user placed has no widget in those bytes under any name,
    /// so nothing rasterizes it and the overlay is all there is.
    #[test]
    fn a_field_absent_from_the_open_bytes_is_the_overlays_to_paint() {
        let field = a_field("Placed", "Hi");

        assert!(overlay_owns_field_value(&HashMap::new(), &field));
    }

    /// Names, not ids: `pdf_form::read_form_fields` hands out ids per parse,
    /// so bytes holding a different number of fields renumber them all.
    #[test]
    fn a_renumbered_field_is_still_matched_by_name() {
        let rendered = HashMap::from([("Name".to_string(), FieldValue::Text("Ada".to_string()))]);
        let mut field = a_field("Name", "Ada");
        field.id = FormFieldId(41);

        assert!(!overlay_owns_field_value(&rendered, &field));
    }

    #[test]
    fn downloaded_texture_surface_preserves_premultiplied_orange_alpha() {
        let source = downloaded_texture_surface(0x8080_4000_u32.to_ne_bytes().to_vec(), 1, 1, 4)
            .expect("valid ARGB32 source surface");
        let mut destination =
            cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1).expect("destination surface");
        let context = cairo::Context::new(&destination).expect("destination context");

        context
            .set_source_surface(&source, 0.0, 0.0)
            .expect("source surface");
        context.paint().expect("paint source");
        drop(context);

        let pixels = destination.data().expect("destination pixels");
        assert_eq!(
            u32::from_ne_bytes(pixels[..4].try_into().unwrap()),
            0x8080_4000
        );
    }

    /// A 144 x 36 pt note — the size notes used to be made at — with its
    /// top-left corner at PDF (50, 186), on a 300 x 300 pt page.
    fn a_wide_note() -> Annotation {
        pdf_annotate::text_note(
            pdf_document::AnnotationId(1),
            PageId(0),
            Rect {
                x: 50.0,
                y: 150.0,
                width: 144.0,
                height: 36.0,
            },
            "Call back",
        )
    }

    /// Paints `note` alone on a 300 x 300 pt page at `scale`, and returns a
    /// reader for the straight `(red, green, blue, alpha)` of a device pixel.
    fn paint_note(
        note: &Annotation,
        page: PagePlacement,
        selected: bool,
    ) -> impl Fn(f64, f64) -> (u8, u8, u8, u8) {
        paint(page, &|context| {
            draw_annotation(context, note, None, page, selected)
        })
    }

    /// Runs `draw` on a blank 300 x 300 pt page at `page`'s scale, and
    /// returns a reader for the straight `(red, green, blue, alpha)` of a
    /// device pixel.
    fn paint(
        page: PagePlacement,
        draw: &dyn Fn(&cairo::Context),
    ) -> impl Fn(f64, f64) -> (u8, u8, u8, u8) + use<> {
        let side = (300.0 * page.scale) as i32;
        let mut surface =
            cairo::ImageSurface::create(cairo::Format::ARgb32, side, side).expect("surface");
        {
            let context = cairo::Context::new(&surface).expect("context");
            draw(&context);
        }
        surface.flush();
        let stride = surface.stride() as usize;
        let data = surface.data().expect("surface data").to_vec();
        move |x: f64, y: f64| {
            let at = y as usize * stride + x as usize * 4;
            // ARGB32 is a native-endian premultiplied u32 per pixel.
            let pixel = u32::from_ne_bytes(data[at..at + 4].try_into().unwrap());
            let alpha = (pixel >> 24) as u8;
            let straight = |shift: u32| {
                let channel = (pixel >> shift) & 0xff;
                if alpha == 0 {
                    0
                } else {
                    (channel * 255 / u32::from(alpha)) as u8
                }
            };
            (straight(16), straight(8), straight(0), alpha)
        }
    }

    fn is_note_yellow((red, green, blue, alpha): (u8, u8, u8, u8)) -> bool {
        alpha == 255 && red > 200 && green > 150 && blue < 100
    }

    /// The bug: a note was a faint blue outline the size of its rect, and
    /// its text only a hover tooltip. Now it is a solid sticky-note glyph in
    /// its top-left corner, and the rest of the rect stays clear.
    #[test]
    fn a_note_paints_an_opaque_icon_at_its_top_left() {
        let page = PagePlacement::upright(300.0, 300.0, 2.0);
        let pixel = paint_note(&a_wide_note(), page, false);
        // The icon's top-left on screen: x = 50 pt, y = 300 - 186 = 114 pt,
        // and it is 20 pt (40 px at this zoom) on each side.
        let (left, top) = (100.0, 228.0);

        assert!(
            is_note_yellow(pixel(left + 6.0, top + 35.0)),
            "the icon body, clear of its outline, fold and lines: {:?}",
            pixel(left + 6.0, top + 35.0)
        );
        assert_eq!(
            pixel(left + 200.0, top + 35.0).3,
            0,
            "nothing is painted in the rest of an unselected note's rect"
        );
        assert_eq!(pixel(left + 200.0, top).3, 0, "nor around its edge");
    }

    /// Selection still needs to be seen: the note's whole rect is outlined,
    /// since that rect is what a click selects and a handle resizes.
    #[test]
    fn a_selected_note_is_outlined_around_its_whole_rect() {
        let page = PagePlacement::upright(300.0, 300.0, 2.0);
        let pixel = paint_note(&a_wide_note(), page, true);

        // The rect's top edge, well right of the icon.
        assert!(pixel(300.0, 228.0).3 > 0, "the selection outline");
        assert!(is_note_yellow(pixel(106.0, 263.0)), "and the icon");
    }

    /// A comment the file carried is in pdfium's bitmap already: the overlay
    /// paints nothing over it until it is selected, then only an outline
    /// around its rect — and no corner handles, since it cannot be resized.
    #[test]
    fn a_file_comment_is_only_outlined_when_selected_and_has_no_handles() {
        let page = PagePlacement::upright(300.0, 300.0, 2.0);
        let comment = crate::app::test_fixtures::a_file_comment(
            1,
            PageId(0),
            Rect {
                x: 50.0,
                y: 150.0,
                width: 40.0,
                height: 40.0,
            },
            "From the file",
        );
        // On screen: left 100 px, top (300 - 190) * 2 = 220 px, 80 px square.
        let unselected = paint_note(&comment, page, false);
        for (x, y) in [(100.0, 220.0), (140.0, 260.0), (179.0, 299.0)] {
            assert_eq!(unselected(x, y).3, 0, "nothing painted at {x},{y}");
        }

        let selected = paint_note(&comment, page, true);
        assert!(selected(140.0, 220.0).3 > 0, "the outline's top edge");
        assert_eq!(selected(140.0, 260.0).3, 0, "the icon is pdfium's to draw");

        let side = (300.0 * page.scale) as i32;
        let mut surface =
            cairo::ImageSurface::create(cairo::Format::ARgb32, side, side).expect("surface");
        {
            let context = cairo::Context::new(&surface).expect("context");
            draw_handles(&context, &comment, page);
        }
        surface.flush();
        assert!(
            surface.data().expect("data").iter().all(|byte| *byte == 0),
            "no resize handles"
        );
    }

    /// On a turned page the icon follows the note's corner through the same
    /// transform every annotation uses, and stays upright on screen.
    #[test]
    fn a_note_icon_follows_the_page_rotation() {
        let note = a_wide_note();
        let AnnotationKind::TextNote { rect, .. } = note.kind else {
            unreachable!("a text note")
        };
        let page = PagePlacement {
            rotation: pdf_render::PageRotation::Clockwise90,
            ..PagePlacement::upright(300.0, 300.0, 2.0)
        };
        let icon = place_annotation(annotations::note_icon_rect(rect), page);
        let pixel = paint_note(&note, page, false);

        assert!((icon.width - 40.0).abs() < 1e-9 && (icon.height - 40.0).abs() < 1e-9);
        assert!(is_note_yellow(pixel(icon.left + 6.0, icon.top + 35.0)));
    }

    /// A yellow highlight carrying a comment, over PDF (50, 150)-(194, 186).
    fn a_commented_highlight() -> Annotation {
        pdf_annotate::highlight_comment(
            pdf_document::AnnotationId(1),
            PageId(0),
            Rect {
                x: 50.0,
                y: 150.0,
                width: 144.0,
                height: 36.0,
            },
            Color {
                r: 255,
                g: 220,
                b: 0,
            },
            "Check this",
            pdf_document::CommentMeta::default(),
        )
    }

    /// Comments panel spec §3.2: "A resolved comment's anchor is drawn
    /// faded" — a highlight and a note icon alike, and only when resolved.
    #[test]
    fn a_resolved_comments_anchor_is_drawn_faded() {
        let page = PagePlacement::upright(300.0, 300.0, 2.0);
        for (anchor, (x, y)) in [
            // The highlight's middle; the note icon's body.
            (a_commented_highlight(), (240.0, 264.0)),
            (a_wide_note(), (106.0, 263.0)),
        ] {
            let alpha = |resolved| {
                paint(page, &|context| {
                    draw_comment_anchor(context, &anchor, None, page, false, resolved)
                })(x, y)
                .3
            };
            let (open, resolved) = (alpha(false), alpha(true));
            assert!(open > 0, "{anchor:?} is painted");
            let expected = f64::from(open) * RESOLVED_ANCHOR_ALPHA;
            assert!(
                (f64::from(resolved) - expected).abs() <= 2.0,
                "{anchor:?}: open {open}, resolved {resolved}"
            );
        }
    }

    /// Focusing or hovering a card tints its anchor: an accent edge round
    /// the anchor's placed rect and a light wash inside it, nothing outside.
    #[test]
    fn an_emphasised_anchor_is_edged_and_washed_in_the_accent() {
        let page = PagePlacement::upright(300.0, 300.0, 2.0);
        let rect = Rect {
            x: 50.0,
            y: 150.0,
            width: 144.0,
            height: 36.0,
        };
        let placed = place_annotation(rect, page);
        let pixel = paint(page, &|context| draw_anchor_emphasis(context, placed));
        // On screen: left 100 px, top (300 - 186) * 2 = 228 px, 288 x 72 px.
        let (red, green, blue, alpha) = pixel(200.0, 228.0);
        assert_eq!(alpha, 255, "the edge is solid");
        assert!(blue > 200 && red < 150 && green < 120, "the accent");
        let inside = pixel(200.0, 264.0).3;
        assert!(inside > 0 && inside < 100, "a light wash: {inside}");
        assert_eq!(pixel(200.0, 210.0).3, 0, "nothing above it");
        assert_eq!(pixel(80.0, 264.0).3, 0, "nothing left of it");
    }

    /// On a turned page the tint follows the anchor through the page
    /// placement, as every overlay does.
    #[test]
    fn an_emphasised_anchor_follows_the_page_rotation() {
        let page = PagePlacement {
            rotation: pdf_render::PageRotation::Clockwise90,
            ..PagePlacement::upright(300.0, 300.0, 2.0)
        };
        let rect = Rect {
            x: 50.0,
            y: 150.0,
            width: 144.0,
            height: 36.0,
        };
        let placed = place_annotation(rect, page);
        // A quarter turn stands the wide rect on end.
        assert!(placed.height > placed.width);
        let pixel = paint(page, &|context| draw_anchor_emphasis(context, placed));
        let (middle_x, middle_y) = (
            placed.left + placed.width / 2.0,
            placed.top + placed.height / 2.0,
        );
        assert!(pixel(middle_x, middle_y).3 > 0, "washed where it is turned");
        assert_eq!(
            pixel(placed.left + placed.width + 10.0, middle_y).3,
            0,
            "and not beside it"
        );
    }
}

//! Undoable annotation colour, width, opacity and dash changes, and the
//! "Recent colors" swatches that re-apply a colour Restyle applied before.

use std::num::NonZeroU8;

use gtk::prelude::*;
use gtk::{gdk, ColorDialog};
use pdf_annotate::AnnotationChange;
use pdf_document::annotation::{DashPattern, Opacity};
use pdf_document::{Annotation, AnnotationId, AnnotationKind, Color};

use crate::app::i18n::tr;
use crate::app::state::{DrawingStyle, SessionToken, Tool, Viewer, ViewerState};

use super::command::{annotate_refusal, command, model, record_checked};
use super::edit::COMMENT_LOCKED_CHANGE;
use super::recent_colors::color_hex;
use super::SELECTION_GONE;

pub(super) fn stroke_width(annotation: &Annotation) -> Option<NonZeroU8> {
    match annotation.kind {
        AnnotationKind::Ink { width_pt, .. } | AnnotationKind::Shape { width_pt, .. } => {
            Some(width_pt)
        }
        _ => None,
    }
}

pub(super) fn stroke_width_mut(annotation: &mut Annotation) -> Option<&mut NonZeroU8> {
    match &mut annotation.kind {
        AnnotationKind::Ink { width_pt, .. } | AnnotationKind::Shape { width_pt, .. } => {
            Some(width_pt)
        }
        _ => None,
    }
}

pub(super) fn stroke_dash(annotation: &Annotation) -> Option<DashPattern> {
    match annotation.kind {
        AnnotationKind::Ink { dash, .. } | AnnotationKind::Shape { dash, .. } => Some(dash),
        _ => None,
    }
}

pub(super) fn drawing_style(state: &ViewerState) -> Option<DrawingStyle> {
    state
        .active_tool
        .and_then(|tool| state.drawing_styles.get(tool))
}

pub(super) fn annotation_opacity(annotation: &Annotation) -> Option<Opacity> {
    match annotation.kind {
        AnnotationKind::Highlight { opacity, .. }
        | AnnotationKind::Underline { opacity, .. }
        | AnnotationKind::Strikeout { opacity, .. }
        | AnnotationKind::Ink { opacity, .. }
        | AnnotationKind::Shape { opacity, .. } => Some(opacity),
        _ => None,
    }
}

pub(super) fn connect_style_menus(viewer: &Viewer) {
    let buttons = &viewer.annotation_buttons;
    connect_presets(
        viewer,
        &buttons.stroke_width,
        DrawingStyle::WIDTH_PRESETS
            .into_iter()
            .filter_map(NonZeroU8::new)
            .map(|w| (w, format!("{w} pt"))),
        change_width,
    );
    connect_presets(
        viewer,
        &buttons.opacity,
        DrawingStyle::OPACITY_PRESETS
            .into_iter()
            .filter_map(Opacity::from_percent)
            .map(|o| (o, format!("{}%", o.percent()))),
        change_opacity,
    );
    connect_presets(
        viewer,
        &buttons.dash,
        DashPattern::ALL
            .into_iter()
            .map(|dash| (dash, dash_label(dash))),
        change_dash,
    );
}

/// The "Smooth strokes" toggle writes the ink preset. A flip that already
/// agrees with it — `update_annotation_controls` syncing the button — is not
/// a change.
pub(super) fn connect_smooth_toggle(viewer: &Viewer) {
    viewer.annotation_buttons.smooth.connect_toggled({
        let viewer = viewer.clone();
        move |button| change_smooth(&viewer, button.is_active())
    });
}

/// Turns ink smoothing on or off for the next stroke, while ink is armed.
/// Anything else puts the button back on the preset.
fn change_smooth(viewer: &Viewer, smooth: bool) {
    let (tool, current) = {
        let state = viewer.state.borrow();
        (state.active_tool, state.drawing_styles.ink.smooth)
    };
    if current == smooth {
        return;
    }
    if tool == Some(Tool::Ink) {
        change_drawing_style(viewer, |style| style.smooth = smooth);
    }
    // Refused (no ink armed, or the document forbids annotating): the
    // button goes back to what the preset says.
    if viewer.state.borrow().drawing_styles.ink.smooth != smooth {
        super::update_annotation_controls(viewer);
    }
}

fn connect_presets<T: Copy + 'static>(
    viewer: &Viewer,
    menu: &gtk::MenuButton,
    presets: impl Iterator<Item = (T, String)>,
    apply: fn(&Viewer, T),
) {
    let popover = gtk::Popover::new();
    let choices = gtk::Box::new(gtk::Orientation::Vertical, 4);
    for (value, label) in presets {
        let button = gtk::Button::with_label(&label);
        let weak = popover.downgrade();
        let viewer = viewer.clone();
        button.connect_clicked(move |_| {
            if let Some(menu) = weak.upgrade() {
                menu.popdown();
            }
            apply(&viewer, value);
        });
        choices.append(&button);
    }
    popover.set_child(Some(&choices));
    menu.set_popover(Some(&popover));
}

pub(super) fn annotation_opacity_mut(annotation: &mut Annotation) -> Option<&mut Opacity> {
    match &mut annotation.kind {
        AnnotationKind::Highlight { opacity, .. }
        | AnnotationKind::Underline { opacity, .. }
        | AnnotationKind::Strikeout { opacity, .. }
        | AnnotationKind::Ink { opacity, .. }
        | AnnotationKind::Shape { opacity, .. } => Some(opacity),
        _ => None,
    }
}

/// Changes the preset of the armed drawing tool only (issue #839).
fn change_drawing_style(viewer: &Viewer, update: impl FnOnce(&mut DrawingStyle)) {
    if viewer.annotation_editing_refusal().is_some() {
        return;
    }
    {
        let mut state = viewer.state.borrow_mut();
        let Some(tool) = state.active_tool else {
            return;
        };
        let Some(style) = state.drawing_styles.get_mut(tool) else {
            return;
        };
        update(style);
    }
    super::update_annotation_controls(viewer);
    crate::app::session_state::drawing_styles_changed(viewer);
}

fn change_opacity(viewer: &Viewer, opacity: Opacity) {
    let tool = viewer.state.borrow().active_tool;
    match tool {
        Some(Tool::Ink | Tool::Shape) => {
            change_drawing_style(viewer, |style| style.opacity = opacity)
        }
        None => change_selected(viewer, opacity, annotation_opacity, annotation_opacity_mut),
        _ => {}
    }
}

pub(super) fn stroke_dash_mut(annotation: &mut Annotation) -> Option<&mut DashPattern> {
    match &mut annotation.kind {
        AnnotationKind::Ink { dash, .. } | AnnotationKind::Shape { dash, .. } => Some(dash),
        _ => None,
    }
}

pub(super) fn dash_label(dash: DashPattern) -> String {
    tr(match dash {
        DashPattern::Solid => "annotate-dash-solid",
        DashPattern::Dashed => "annotate-dash-dashed",
        DashPattern::Dotted => "annotate-dash-dotted",
    })
}

/// The next ink or shape while one of those tools is armed, otherwise the
/// selected ink or shape. Markup tools have no line to break up.
fn change_dash(viewer: &Viewer, dash: DashPattern) {
    let tool = viewer.state.borrow().active_tool;
    match tool {
        Some(Tool::Ink | Tool::Shape) => change_drawing_style(viewer, |style| style.dash = dash),
        None => change_selected(viewer, dash, stroke_dash, stroke_dash_mut),
        _ => {}
    }
}

fn change_width(viewer: &Viewer, width: NonZeroU8) {
    if drawing_style(&viewer.state.borrow()).is_some() {
        change_drawing_style(viewer, |style| style.width_pt = width);
        return;
    }
    change_selected(viewer, width, stroke_width, stroke_width_mut);
}

fn change_selected<T: PartialEq>(
    viewer: &Viewer,
    value: T,
    read: fn(&Annotation) -> Option<T>,
    field: fn(&mut Annotation) -> Option<&mut T>,
) {
    // A successful command marks the document dirty, even for an empty edit.
    let before = {
        let state = viewer.state.borrow();
        let Some(session) = state.session.as_ref() else {
            return;
        };
        let Some(selected) = session
            .selected_annotation
            .and_then(|id| session.document_model.as_ref()?.annotations.get(id))
        else {
            return;
        };
        if !read(selected).is_some_and(|old| old != value) {
            return;
        }
        selected.clone()
    };
    command(viewer, move |session| {
        let mut after = before;
        *field(&mut after).ok_or_else(|| tr(SELECTION_GONE))? = value;
        let document = model(session)?;
        // Built by the core, which refuses a locked comment; a refusal
        // leaves the menus showing the style it really has, because
        // `command` re-reads them from the model either way.
        let built = pdf_annotate::replace_annotation(&document.annotations, after)
            .map_err(|error| annotate_refusal(error, COMMENT_LOCKED_CHANGE, SELECTION_GONE))?
            .ok_or_else(|| tr(SELECTION_GONE))?;
        record_checked(document, built)?;
        Ok(tr("annotate-restyled"))
    });
}

/// Converts GTK's normalized RGB representation to the model's RGB-only color.
fn color_from_rgba(red: f64, green: f64, blue: f64, _alpha: f64) -> Option<Color> {
    fn channel(value: f64) -> Option<u8> {
        value
            .is_finite()
            .then(|| (value.clamp(0.0, 1.0) * 255.0).round() as u8)
    }

    Some(Color {
        r: channel(red)?,
        g: channel(green)?,
        b: channel(blue)?,
    })
}

fn selected_color(annotation: &Annotation) -> Option<Color> {
    match annotation.kind {
        AnnotationKind::Highlight { color, .. }
        | AnnotationKind::Underline { color, .. }
        | AnnotationKind::Strikeout { color, .. }
        | AnnotationKind::Ink { color, .. }
        | AnnotationKind::Shape { color, .. } => Some(color),
        _ => None,
    }
}

/// The selected annotation as Restyle found it: what a chosen colour is
/// applied to, and what it must still be by then.
struct RestyleTarget {
    token: SessionToken,
    id: AnnotationId,
    before: Annotation,
    /// The colour it has now.
    color: Color,
}

/// The selected annotation, when it is one Restyle can recolour.
fn restyle_target(viewer: &Viewer) -> Option<RestyleTarget> {
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let id = session.selected_annotation?;
    let before = session
        .document_model
        .as_ref()
        .and_then(|document| document.annotations.get(id))
        .cloned()?;
    let color = selected_color(&before)?;
    Some(RestyleTarget {
        token: SessionToken {
            generation: state.generation,
            edit_revision: session.edit_revision,
        },
        id,
        before,
        color,
    })
}

pub(super) fn choose_restyle_color(viewer: &Viewer) {
    let Some(target) = restyle_target(viewer) else {
        return;
    };
    let parent = viewer
        .status
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok());
    let dialog = ColorDialog::builder()
        .title(tr("annotate-color-title"))
        .modal(true)
        .with_alpha(false)
        .build();
    let initial = gdk::RGBA::new(
        f32::from(target.color.r) / 255.0,
        f32::from(target.color.g) / 255.0,
        f32::from(target.color.b) / 255.0,
        1.0,
    );
    dialog.choose_rgba(
        parent.as_ref(),
        Some(&initial),
        None::<&gtk::gio::Cancellable>,
        {
            let viewer = viewer.clone();
            move |result| {
                let Ok(chosen) = result else {
                    return;
                };
                let Some(color) = color_from_rgba(
                    f64::from(chosen.red()),
                    f64::from(chosen.green()),
                    f64::from(chosen.blue()),
                    f64::from(chosen.alpha()),
                ) else {
                    return;
                };
                apply_restyle_color(&viewer, &target, color);
            }
        },
    );
}

/// Recolours `target` with `color` as one undoable replace — the one way a
/// colour reaches an annotation, from Restyle's dialog or from a recent
/// swatch. A colour it already has is not an edit and records nothing. A
/// colour that is applied becomes the newest recent one (issue #845).
fn apply_restyle_color(viewer: &Viewer, target: &RestyleTarget, color: Color) {
    if color == target.color {
        return;
    }
    // The dialog is modeless as far as the model is concerned: anything
    // could have replaced the document or edited it while it was open.
    let current = {
        let state = viewer.state.borrow();
        state.session.as_ref().is_some_and(|session| {
            target
                .token
                .matches(state.generation, session.edit_revision)
        })
    };
    if !current {
        return;
    }
    let (id, before) = (target.id, target.before.clone());
    let mut applied = false;
    command(viewer, |session| {
        let current = session
            .document_model
            .as_ref()
            .and_then(|document| document.annotations.get(id));
        if current != Some(&before) {
            return Ok(tr("annotate-color-stale"));
        }
        let document = model(session)?;
        let built = pdf_annotate::change_annotation(
            &document.annotations,
            id,
            AnnotationChange::Restyle(color),
        )
        .map_err(|error| annotate_refusal(error, COMMENT_LOCKED_CHANGE, SELECTION_GONE))?
        .ok_or_else(|| tr(SELECTION_GONE))?;
        record_checked(document, built)?;
        applied = true;
        Ok(tr("annotate-restyled"))
    });
    if applied {
        remember_recent_color(viewer, color);
    }
}

/// `color` was just used: it becomes the newest recent colour, and the
/// "Recent colors" menu and the session state follow. Restyle and the
/// reading toolbar's markup colour (issue #865) both remember through here.
pub(crate) fn remember_recent_color(viewer: &Viewer, color: Color) {
    if !viewer.state.borrow_mut().recent_colors.remember(color) {
        return;
    }
    show_recent_colors(viewer);
    // The menu may just have gained its first colour.
    super::update_annotation_controls(viewer);
    crate::app::session_state::recent_colors_changed(viewer);
}

/// A recent swatch was picked: the selection now, recoloured exactly as the
/// dialog would.
pub(super) fn pick_recent_color(viewer: &Viewer, color: Color) {
    if let Some(target) = restyle_target(viewer) {
        apply_restyle_color(viewer, &target, color);
    }
}

/// Rebuilds the "Recent colors" popover from `ViewerState::recent_colors`:
/// one swatch per colour, newest first. An empty list leaves the popover
/// empty, and `update_annotation_controls` keeps the menu insensitive then.
pub(crate) fn show_recent_colors(viewer: &Viewer) {
    let Some(popover) = viewer.annotation_buttons.recent_colors.popover() else {
        return;
    };
    let colors = viewer.state.borrow().recent_colors.colors().to_vec();
    let swatches = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    for color in colors {
        let viewer = viewer.clone();
        swatches.append(&color_swatch(&popover, color, move |color| {
            pick_recent_color(&viewer, color);
        }));
    }
    popover.set_child(Some(&swatches));
}

/// Paints a colour chip: `color` filling the area, with a grey outline so
/// white and near-white still show. The swatches and the reading toolbar's
/// colour button share it.
pub(crate) fn paint_color_chip(cairo: &gtk::cairo::Context, width: i32, height: i32, color: Color) {
    let (width, height) = (f64::from(width), f64::from(height));
    cairo.rectangle(0.5, 0.5, width - 1.0, height - 1.0);
    cairo.set_source_rgb(
        f64::from(color.r) / 255.0,
        f64::from(color.g) / 255.0,
        f64::from(color.b) / 255.0,
    );
    // A failed fill or stroke only costs this chip's paint.
    let _ = cairo.fill_preserve();
    cairo.set_source_rgba(0.5, 0.5, 0.5, 0.8);
    cairo.set_line_width(1.0);
    let _ = cairo.stroke();
}

/// A button showing `color`, named and labelled by its `#RRGGBB` so a screen
/// reader and a hover both say which colour it is. A plain button: Tab
/// reaches it, and Space or Enter picks it — which closes `popover` first,
/// then hands the colour to `on_pick`.
pub(crate) fn color_swatch(
    popover: &gtk::Popover,
    color: Color,
    on_pick: impl Fn(Color) + 'static,
) -> gtk::Button {
    let hex = color_hex(color);
    let chip = gtk::DrawingArea::new();
    chip.set_content_width(20);
    chip.set_content_height(20);
    chip.set_draw_func(move |_, cairo, width, height| {
        paint_color_chip(cairo, width, height, color);
    });
    let button = gtk::Button::builder()
        .child(&chip)
        .tooltip_text(hex.as_str())
        .build();
    button.update_property(&[gtk::accessible::Property::Label(&hex)]);
    let weak = popover.downgrade();
    button.connect_clicked(move |_| {
        if let Some(menu) = weak.upgrade() {
            menu.popdown();
        }
        on_pick(color);
    });
    button
}

pub(super) fn supports_restyle(annotation: &Annotation) -> bool {
    matches!(
        &annotation.kind,
        AnnotationKind::Highlight { .. }
            | AnnotationKind::Underline { .. }
            | AnnotationKind::Strikeout { .. }
            | AnnotationKind::Ink { .. }
            | AnnotationKind::Shape { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gtk::test]
    fn gtk_ui_drawing_style_follows_preview_and_commit_without_restyling_selection() {
        use super::super::{
            begin_placement, extend_placement, finish_placement, placement_preview,
        };
        use crate::app::signature::test_support::{open_document, Built};

        let built = Built::new();
        let viewer = built.viewer();
        open_document(viewer);
        let menu = &viewer.annotation_buttons.stroke_width;
        let revision = || {
            viewer
                .state
                .borrow()
                .session
                .as_ref()
                .unwrap()
                .edit_revision
        };
        let opacity_menu = &viewer.annotation_buttons.opacity;
        for (tool, points, percent) in [(Tool::Ink, 6, 25), (Tool::Shape, 3, 75)] {
            let before = revision();
            let (_, button) = viewer
                .annotation_buttons
                .create
                .iter()
                .find(|(t, _)| *t == tool)
                .unwrap();
            button.set_active(true);
            assert!(menu.is_sensitive());
            assert!(opacity_menu.is_sensitive());
            let opacity = Opacity::from_percent(percent).unwrap();
            change_opacity(viewer, opacity);
            assert_eq!(
                opacity_menu.label().unwrap().as_str(),
                format!("Opacity: {percent}%")
            );
            let width = NonZeroU8::new(points).unwrap();
            change_width(viewer, width);
            assert_eq!(revision(), before);
            assert!(begin_placement(viewer, 0, (30., 40.)));
            assert!(extend_placement(viewer, (120., 140.), false));
            {
                let state = viewer.state.borrow();
                let session = state.session.as_ref().unwrap();
                let preview = placement_preview(session.placement.as_ref().unwrap()).unwrap();
                assert_eq!(stroke_width(&preview), Some(width));
                assert_eq!(annotation_opacity(&preview), Some(opacity));
            }
            finish_placement(viewer);
            assert_eq!(revision(), before + 1);
            let state = viewer.state.borrow();
            let session = state.session.as_ref().unwrap();
            let annotations = &session.document_model.as_ref().unwrap().annotations;
            let selected = annotations
                .get(session.selected_annotation.unwrap())
                .unwrap();
            assert_eq!(stroke_width(selected), Some(width));
            assert_eq!(annotation_opacity(selected), Some(opacity));
            let ink = annotations
                .iter()
                .find(|a| matches!(a.kind, AnnotationKind::Ink { .. }))
                .unwrap();
            assert_eq!(stroke_width(ink), NonZeroU8::new(6));
            assert_eq!(annotation_opacity(ink), Opacity::from_percent(25));
        }
    }

    #[gtk::test]
    fn gtk_ui_markup_opacity_tracks_selection_and_undo() {
        use super::super::{begin_placement, extend_placement, finish_placement};
        use crate::app::signature::test_support::{open_document, Built};

        let built = Built::new();
        let viewer = built.viewer();
        open_document(viewer);
        let menu = &viewer.annotation_buttons.opacity;
        for (tool, initial) in [
            (Tool::Highlight, "Opacity: 50%"),
            (Tool::Underline, "Opacity: 100%"),
            (Tool::Strikeout, "Opacity: 100%"),
        ] {
            let (_, button) = viewer
                .annotation_buttons
                .create
                .iter()
                .find(|(t, _)| *t == tool)
                .unwrap();
            button.set_active(true);
            assert!(begin_placement(viewer, 0, (20., 60.)));
            assert!(extend_placement(viewer, (140., 75.), false));
            finish_placement(viewer);
            assert!(menu.is_sensitive());
            assert_eq!(menu.label().as_deref(), Some(initial));
            change_opacity(viewer, Opacity::from_percent(25).unwrap());
            assert_eq!(menu.label().as_deref(), Some("Opacity: 25%"));
            viewer.undo_action.activate(None);
            assert_eq!(menu.label().as_deref(), Some(initial));
            viewer.redo_action.activate(None);
            assert_eq!(menu.label().as_deref(), Some("Opacity: 25%"));
        }
    }

    #[gtk::test]
    fn gtk_ui_ink_width_and_opacity_are_independently_undoable_and_ignore_repeats() {
        use crate::app::signature::test_support::{open_document, Built};
        use pdf_document::{AnnotationId, PageId};
        let built = Built::new();
        let viewer = built.viewer();
        open_document(viewer);
        let id = AnnotationId(1);
        {
            let mut state = viewer.state.borrow_mut();
            let session = state.session.as_mut().unwrap();
            session
                .document_model
                .as_mut()
                .unwrap()
                .annotations
                .insert(pdf_annotate::ink(
                    id,
                    PageId(0),
                    vec![(10., 20.), (40., 30.)],
                    Color { r: 0, g: 0, b: 0 },
                ));
            session.selected_annotation = Some(id);
        }
        super::super::update_annotation_controls(viewer);
        let menu = &viewer.annotation_buttons.stroke_width;
        assert!(menu.is_sensitive());
        let width = NonZeroU8::new(6).unwrap();
        change_width(viewer, width);
        change_width(viewer, width);
        assert_eq!(menu.label().as_deref(), Some("Stroke width: 6 pt"));
        viewer.undo_action.activate(None);
        assert_eq!(menu.label().as_deref(), Some("Stroke width: 1 pt"));
        viewer.redo_action.activate(None);
        assert_eq!(menu.label().as_deref(), Some("Stroke width: 6 pt"));
        let opacity = &viewer.annotation_buttons.opacity;
        assert!(opacity.is_sensitive());
        let half = Opacity::from_percent(50).unwrap();
        change_opacity(viewer, half);
        change_opacity(viewer, half);
        assert_eq!(opacity.label().as_deref(), Some("Opacity: 50%"));
        viewer.undo_action.activate(None);
        assert_eq!(opacity.label().as_deref(), Some("Opacity: 100%"));
        assert_eq!(menu.label().as_deref(), Some("Stroke width: 6 pt"));
        viewer.redo_action.activate(None);
        assert_eq!(opacity.label().as_deref(), Some("Opacity: 50%"));
    }

    #[gtk::test]
    fn gtk_ui_selected_ink_and_shape_dash_is_undoable_and_ignores_repeats() {
        use crate::app::signature::test_support::{open_document, Built};
        use pdf_document::{AnnotationId, PageId, Rect};

        let built = Built::new();
        let viewer = built.viewer();
        open_document(viewer);
        let black = Color { r: 0, g: 0, b: 0 };
        let area = Rect {
            x: 50.,
            y: 60.,
            width: 80.,
            height: 40.,
        };
        {
            let mut state = viewer.state.borrow_mut();
            let session = state.session.as_mut().unwrap();
            let annotations = &mut session.document_model.as_mut().unwrap().annotations;
            annotations.insert(pdf_annotate::ink(
                AnnotationId(1),
                PageId(0),
                vec![(10., 20.), (40., 30.)],
                black,
            ));
            annotations.insert(pdf_annotate::shape(AnnotationId(2), PageId(0), area, black));
        }
        let revision = || {
            viewer
                .state
                .borrow()
                .session
                .as_ref()
                .unwrap()
                .edit_revision
        };
        let dash_of = |id| {
            let state = viewer.state.borrow();
            let session = state.session.as_ref().unwrap();
            let annotations = &session.document_model.as_ref().unwrap().annotations;
            stroke_dash(annotations.get(id).unwrap())
        };
        let menu = &viewer.annotation_buttons.dash;
        for (id, pattern, label) in [
            (AnnotationId(1), DashPattern::Dashed, "Line style: Dashed"),
            (AnnotationId(2), DashPattern::Dotted, "Line style: Dotted"),
        ] {
            viewer
                .state
                .borrow_mut()
                .session
                .as_mut()
                .unwrap()
                .selected_annotation = Some(id);
            super::super::update_annotation_controls(viewer);
            assert!(menu.is_sensitive());
            assert_eq!(menu.label().as_deref(), Some("Line style: Solid"));
            let before = revision();
            change_dash(viewer, DashPattern::Solid);
            assert_eq!(revision(), before, "picking the current pattern is a no-op");
            change_dash(viewer, pattern);
            change_dash(viewer, pattern);
            assert_eq!(revision(), before + 1, "one history entry per change");
            assert_eq!(dash_of(id), Some(pattern));
            assert_eq!(menu.label().as_deref(), Some(label));
            viewer.undo_action.activate(None);
            assert_eq!(dash_of(id), Some(DashPattern::Solid));
            assert_eq!(menu.label().as_deref(), Some("Line style: Solid"));
            viewer.redo_action.activate(None);
            assert_eq!(dash_of(id), Some(pattern));
            assert_eq!(menu.label().as_deref(), Some(label));
        }
    }

    #[gtk::test]
    fn gtk_ui_dash_is_offered_only_for_a_selected_ink_or_shape() {
        use super::super::{begin_placement, extend_placement, finish_placement};
        use crate::app::signature::test_support::{open_document, Built};
        use pdf_document::{AnnotationId, PageId};

        let built = Built::new();
        let viewer = built.viewer();
        open_document(viewer);
        let menu = &viewer.annotation_buttons.dash;
        {
            let mut state = viewer.state.borrow_mut();
            let session = state.session.as_mut().unwrap();
            session
                .document_model
                .as_mut()
                .unwrap()
                .annotations
                .insert(crate::app::test_fixtures::a_highlight(7, PageId(0)));
            session.selected_annotation = Some(AnnotationId(7));
        }
        super::super::update_annotation_controls(viewer);
        assert!(!menu.is_sensitive());
        assert_eq!(menu.label().as_deref(), Some("Line style"));
        let revision = viewer
            .state
            .borrow()
            .session
            .as_ref()
            .unwrap()
            .edit_revision;
        change_dash(viewer, DashPattern::Dashed);
        assert_eq!(
            viewer
                .state
                .borrow()
                .session
                .as_ref()
                .unwrap()
                .edit_revision,
            revision
        );

        // A markup tool has no line to break up: the menu stays off and a
        // pattern picked anyway never reaches the next ink or shape.
        for tool in [Tool::Highlight, Tool::Underline, Tool::Strikeout] {
            let (_, button) = viewer
                .annotation_buttons
                .create
                .iter()
                .find(|(t, _)| *t == tool)
                .unwrap();
            button.set_active(true);
            assert!(!menu.is_sensitive());
            assert_eq!(menu.label().as_deref(), Some("Line style"));
            change_dash(viewer, DashPattern::Dotted);
        }
        {
            let state = viewer.state.borrow();
            assert_eq!(state.drawing_styles.ink.dash, DashPattern::Solid);
            assert_eq!(state.drawing_styles.shape.dash, DashPattern::Solid);
        }

        // Solid stays the default for a freshly drawn ink.
        let (_, ink) = viewer
            .annotation_buttons
            .create
            .iter()
            .find(|(t, _)| *t == Tool::Ink)
            .unwrap();
        ink.set_active(true);
        assert!(menu.is_sensitive());
        assert_eq!(menu.label().as_deref(), Some("Line style: Solid"));
        assert!(begin_placement(viewer, 0, (30., 40.)));
        assert!(extend_placement(viewer, (120., 140.), false));
        finish_placement(viewer);
        let state = viewer.state.borrow();
        let session = state.session.as_ref().unwrap();
        let drawn = session
            .document_model
            .as_ref()
            .unwrap()
            .annotations
            .get(session.selected_annotation.unwrap())
            .unwrap();
        assert_eq!(stroke_dash(drawn), Some(DashPattern::Solid));
    }

    #[gtk::test]
    fn gtk_ui_drawing_dash_follows_preview_commit_and_undo() {
        use super::super::{
            begin_placement, extend_placement, finish_placement, placement_preview,
        };
        use crate::app::signature::test_support::{open_document, Built};

        let built = Built::new();
        let viewer = built.viewer();
        open_document(viewer);
        let menu = &viewer.annotation_buttons.dash;
        let revision = || {
            viewer
                .state
                .borrow()
                .session
                .as_ref()
                .unwrap()
                .edit_revision
        };
        let count = || {
            viewer
                .state
                .borrow()
                .session
                .as_ref()
                .unwrap()
                .document_model
                .as_ref()
                .unwrap()
                .annotations
                .iter()
                .count()
        };
        for (tool, pattern, label) in [
            (Tool::Ink, DashPattern::Dashed, "Line style: Dashed"),
            (Tool::Shape, DashPattern::Dotted, "Line style: Dotted"),
        ] {
            let (_, button) = viewer
                .annotation_buttons
                .create
                .iter()
                .find(|(t, _)| *t == tool)
                .unwrap();
            button.set_active(true);
            assert!(menu.is_sensitive());
            let before = revision();
            change_dash(viewer, pattern);
            assert_eq!(revision(), before, "a drawing preset is not an edit");
            assert_eq!(menu.label().as_deref(), Some(label));
            assert!(begin_placement(viewer, 0, (30., 40.)));
            assert!(extend_placement(viewer, (120., 140.), false));
            {
                let state = viewer.state.borrow();
                let session = state.session.as_ref().unwrap();
                let preview = placement_preview(session.placement.as_ref().unwrap()).unwrap();
                assert_eq!(stroke_dash(&preview), Some(pattern));
            }
            let annotations_before = count();
            finish_placement(viewer);
            assert_eq!(revision(), before + 1);
            assert_eq!(count(), annotations_before + 1);
            let drawn = {
                let state = viewer.state.borrow();
                let session = state.session.as_ref().unwrap();
                session
                    .document_model
                    .as_ref()
                    .unwrap()
                    .annotations
                    .get(session.selected_annotation.unwrap())
                    .cloned()
                    .unwrap()
            };
            assert_eq!(stroke_dash(&drawn), Some(pattern));

            // Committing disarms the tool: the label now reads the selection.
            // Re-armed, it reads the next stroke's pattern, which a change
            // leaves the selected annotation alone for.
            assert_eq!(menu.label().as_deref(), Some(label));
            button.set_active(true);
            assert_eq!(menu.label().as_deref(), Some(label), "preset persists");
            change_dash(viewer, DashPattern::Solid);
            assert_eq!(menu.label().as_deref(), Some("Line style: Solid"));
            assert_eq!(revision(), before + 1);
            button.set_active(false);
            assert_eq!(
                viewer
                    .state
                    .borrow()
                    .session
                    .as_ref()
                    .unwrap()
                    .selected_annotation,
                Some(drawn.id)
            );
            assert_eq!(menu.label().as_deref(), Some(label));

            viewer.undo_action.activate(None);
            assert_eq!(count(), annotations_before);
            viewer.redo_action.activate(None);
            assert_eq!(count(), annotations_before + 1);
        }
    }

    /// Issue #839: ink and rectangles each remember their own width, opacity
    /// and line style; arming one shows its preset and never touches the
    /// other's.
    #[gtk::test]
    fn gtk_ui_ink_and_shape_keep_their_own_drawing_presets() {
        use super::super::{begin_placement, extend_placement, finish_placement};
        use crate::app::signature::test_support::{open_document, Built};

        let built = Built::new();
        let viewer = built.viewer();
        open_document(viewer);
        let buttons = &viewer.annotation_buttons;
        let arm = |tool: Tool| {
            let (_, button) = buttons.create.iter().find(|(t, _)| *t == tool).unwrap();
            button.set_active(true);
        };
        let labels = || {
            (
                buttons.stroke_width.label().unwrap().to_string(),
                buttons.opacity.label().unwrap().to_string(),
                buttons.dash.label().unwrap().to_string(),
            )
        };
        let shown = |width: &str, opacity: &str, dash: &str| {
            (
                format!("Stroke width: {width}"),
                format!("Opacity: {opacity}"),
                format!("Line style: {dash}"),
            )
        };
        let draw = || {
            assert!(begin_placement(viewer, 0, (30., 40.)));
            assert!(extend_placement(viewer, (120., 140.), false));
            finish_placement(viewer);
            let state = viewer.state.borrow();
            let session = state.session.as_ref().unwrap();
            session
                .document_model
                .as_ref()
                .unwrap()
                .annotations
                .get(session.selected_annotation.unwrap())
                .cloned()
                .unwrap()
        };

        // Defaults are unchanged for both tools.
        for tool in [Tool::Ink, Tool::Shape] {
            arm(tool);
            assert_eq!(labels(), shown("1 pt", "100%", "Solid"));
        }

        arm(Tool::Ink);
        change_width(viewer, NonZeroU8::new(4).unwrap());
        change_opacity(viewer, Opacity::from_percent(50).unwrap());
        change_dash(viewer, DashPattern::Dashed);
        assert_eq!(labels(), shown("4 pt", "50%", "Dashed"));

        arm(Tool::Shape);
        assert_eq!(
            labels(),
            shown("1 pt", "100%", "Solid"),
            "the ink preset does not leak into rectangles"
        );
        change_width(viewer, NonZeroU8::new(8).unwrap());
        change_dash(viewer, DashPattern::Dotted);
        assert_eq!(labels(), shown("8 pt", "100%", "Dotted"));

        arm(Tool::Ink);
        assert_eq!(
            labels(),
            shown("4 pt", "50%", "Dashed"),
            "the rectangle preset does not overwrite ink's"
        );

        let ink = draw();
        assert!(matches!(ink.kind, AnnotationKind::Ink { .. }));
        assert_eq!(stroke_width(&ink), NonZeroU8::new(4));
        assert_eq!(annotation_opacity(&ink), Opacity::from_percent(50));
        assert_eq!(stroke_dash(&ink), Some(DashPattern::Dashed));

        arm(Tool::Shape);
        assert_eq!(labels(), shown("8 pt", "100%", "Dotted"));
        let shape = draw();
        assert!(matches!(shape.kind, AnnotationKind::Shape { .. }));
        assert_eq!(stroke_width(&shape), NonZeroU8::new(8));
        assert_eq!(annotation_opacity(&shape), Some(Opacity::OPAQUE));
        assert_eq!(stroke_dash(&shape), Some(DashPattern::Dotted));

        // With no tool armed the menus restyle the selection (the shape just
        // drawn) and leave both presets alone.
        assert_eq!(viewer.state.borrow().active_tool, None);
        change_width(viewer, NonZeroU8::new(2).unwrap());
        assert_eq!(labels(), shown("2 pt", "100%", "Dotted"));
        let restyled = {
            let state = viewer.state.borrow();
            let session = state.session.as_ref().unwrap();
            session
                .document_model
                .as_ref()
                .unwrap()
                .annotations
                .get(shape.id)
                .cloned()
                .unwrap()
        };
        assert_eq!(stroke_width(&restyled), NonZeroU8::new(2));
        arm(Tool::Shape);
        assert_eq!(labels(), shown("8 pt", "100%", "Dotted"));
        arm(Tool::Ink);
        assert_eq!(labels(), shown("4 pt", "50%", "Dashed"));
    }

    fn ink_points(annotation: &Annotation) -> Vec<(f64, f64)> {
        match &annotation.kind {
            AnnotationKind::Ink { points, .. } => points.clone(),
            other => panic!("not an ink: {other:?}"),
        }
    }

    /// Issue #843: "Smooth strokes" belongs to the ink preset, so only an
    /// armed ink tool may change it; anything else puts the button back.
    #[gtk::test]
    fn gtk_ui_smooth_strokes_is_offered_only_while_ink_is_armed() {
        use crate::app::signature::test_support::{open_document, Built};

        let built = Built::new();
        let viewer = built.viewer();
        let toggle = &viewer.annotation_buttons.smooth;
        assert!(!toggle.is_sensitive(), "no document");
        open_document(viewer);
        assert!(!toggle.is_sensitive(), "no tool armed");
        let arm = |tool: Tool| {
            let (_, button) = viewer
                .annotation_buttons
                .create
                .iter()
                .find(|(t, _)| *t == tool)
                .unwrap();
            button.set_active(true);
        };
        for tool in [Tool::Shape, Tool::Highlight, Tool::TextNote] {
            arm(tool);
            assert!(!toggle.is_sensitive(), "{tool:?} has no stroke to smooth");
            toggle.set_active(true);
            assert!(!toggle.is_active(), "{tool:?} refused the change");
            let state = viewer.state.borrow();
            assert!(!state.drawing_styles.ink.smooth);
            assert!(!state.drawing_styles.shape.smooth);
        }
        arm(Tool::Ink);
        assert!(toggle.is_sensitive());
        assert!(!toggle.is_active(), "off by default");
        toggle.set_active(true);
        assert!(viewer.state.borrow().drawing_styles.ink.smooth);
        assert!(!viewer.state.borrow().drawing_styles.shape.smooth);
        arm(Tool::Shape);
        assert!(!toggle.is_sensitive());
        assert!(toggle.is_active(), "it still shows the ink preset");
        arm(Tool::Ink);
        assert!(toggle.is_active(), "the preset persists");
    }

    /// Issue #843: with smoothing on, the stroke drawn while the pointer is
    /// down is the stroke recorded — fewer points than were sampled, the
    /// same ends — as one undo step. Off, the samples are recorded as is.
    #[gtk::test]
    fn gtk_ui_smoothed_ink_preview_equals_commit_and_off_keeps_the_samples() {
        use super::super::{
            begin_placement, extend_placement, finish_placement, placement_preview,
        };
        use crate::app::signature::test_support::{open_document, Built};

        let built = Built::new();
        let viewer = built.viewer();
        open_document(viewer);
        let toggle = &viewer.annotation_buttons.smooth;
        let (_, ink) = viewer
            .annotation_buttons
            .create
            .iter()
            .find(|(t, _)| *t == Tool::Ink)
            .unwrap();
        let revision = || {
            viewer
                .state
                .borrow()
                .session
                .as_ref()
                .unwrap()
                .edit_revision
        };
        let count = || {
            viewer
                .state
                .borrow()
                .session
                .as_ref()
                .unwrap()
                .document_model
                .as_ref()
                .unwrap()
                .annotations
                .iter()
                .count()
        };
        let wobble = [0.0, 0.3, -0.2, 0.4, -0.4, 0.1, -0.3];
        let samples: Vec<(f64, f64)> = (0..=120)
            .map(|i| {
                (
                    30.0 + f64::from(i),
                    40.0 + wobble[i as usize % wobble.len()],
                )
            })
            .collect();
        // Draws `samples`, returning the preview's points and the recorded
        // annotation's.
        let draw = || {
            assert!(begin_placement(viewer, 0, samples[0]));
            for &point in &samples[1..] {
                assert!(extend_placement(viewer, point, false));
            }
            let preview = {
                let state = viewer.state.borrow();
                let session = state.session.as_ref().unwrap();
                ink_points(&placement_preview(session.placement.as_ref().unwrap()).unwrap())
            };
            finish_placement(viewer);
            let state = viewer.state.borrow();
            let session = state.session.as_ref().unwrap();
            let drawn = session
                .document_model
                .as_ref()
                .unwrap()
                .annotations
                .get(session.selected_annotation.unwrap())
                .unwrap();
            (preview, ink_points(drawn))
        };

        ink.set_active(true);
        let before = revision();
        toggle.set_active(true);
        assert_eq!(revision(), before, "a drawing preset is not an edit");
        let annotations_before = count();
        let (preview, committed) = draw();
        assert_eq!(committed, preview, "preview == commit");
        assert!(
            committed.len() < samples.len() / 4,
            "{} points from {} samples",
            committed.len(),
            samples.len()
        );
        assert_eq!(committed.first(), samples.first());
        assert_eq!(committed.last(), samples.last());
        assert_eq!(revision(), before + 1, "one undo step");
        viewer.undo_action.activate(None);
        assert_eq!(count(), annotations_before);
        viewer.redo_action.activate(None);
        assert_eq!(count(), annotations_before + 1);

        ink.set_active(true);
        toggle.set_active(false);
        assert!(!viewer.state.borrow().drawing_styles.ink.smooth);
        let (preview, committed) = draw();
        assert_eq!(committed, samples, "off records every sample");
        assert_eq!(preview, samples);
    }

    const BLACK: Color = Color { r: 0, g: 0, b: 0 };
    const RED: Color = Color { r: 255, g: 0, b: 0 };
    const BLUE: Color = Color { r: 0, g: 0, b: 255 };

    /// An open document holding a black ink (id 1), a text note (id 2) and
    /// a text box (id 3), with the ink selected.
    fn open_with_ink(viewer: &Viewer) {
        use crate::app::signature::test_support::open_document;
        use pdf_document::{PageId, Rect};

        open_document(viewer);
        let area = Rect {
            x: 100.,
            y: 600.,
            width: 200.,
            height: 50.,
        };
        {
            let mut state = viewer.state.borrow_mut();
            let session = state.session.as_mut().unwrap();
            let annotations = &mut session.document_model.as_mut().unwrap().annotations;
            annotations.insert(pdf_annotate::ink(
                AnnotationId(1),
                PageId(0),
                vec![(10., 20.), (40., 30.)],
                BLACK,
            ));
            annotations.insert(pdf_annotate::text_note(
                AnnotationId(2),
                PageId(0),
                area,
                "n",
            ));
            annotations.insert(
                pdf_annotate::free_text(AnnotationId(3), PageId(0), area, "Hello").unwrap(),
            );
            session.selected_annotation = Some(AnnotationId(1));
        }
        super::super::update_annotation_controls(viewer);
    }

    fn select(viewer: &Viewer, id: Option<AnnotationId>) {
        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .unwrap()
            .selected_annotation = id;
        super::super::update_annotation_controls(viewer);
    }

    fn revision(viewer: &Viewer) -> u64 {
        viewer
            .state
            .borrow()
            .session
            .as_ref()
            .unwrap()
            .edit_revision
    }

    fn color_of(viewer: &Viewer, id: u64) -> Option<Color> {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().unwrap();
        let annotations = &session.document_model.as_ref().unwrap().annotations;
        selected_color(annotations.get(AnnotationId(id)).unwrap())
    }

    fn recent(viewer: &Viewer) -> Vec<Color> {
        viewer.state.borrow().recent_colors.colors().to_vec()
    }

    /// The swatches the "Recent colors" popover shows, in order.
    fn swatches(viewer: &Viewer) -> Vec<gtk::Button> {
        let popover = viewer.annotation_buttons.recent_colors.popover().unwrap();
        let mut found = Vec::new();
        let mut child = popover.child().and_then(|row| row.first_child());
        while let Some(widget) = child {
            found.push(widget.clone().downcast::<gtk::Button>().unwrap());
            child = widget.next_sibling();
        }
        found
    }

    fn swatch_names(viewer: &Viewer) -> Vec<String> {
        swatches(viewer)
            .iter()
            .map(|swatch| swatch.tooltip_text().unwrap().to_string())
            .collect()
    }

    fn pick(viewer: &Viewer, hex: &str) {
        swatches(viewer)
            .into_iter()
            .find(|swatch| swatch.tooltip_text().as_deref() == Some(hex))
            .unwrap_or_else(|| panic!("a {hex} swatch"))
            .emit_clicked();
    }

    /// Issue #845: a colour the dialog's callback applies is one undo step
    /// and becomes the newest recent colour; the colour the annotation
    /// already has changes nothing and is not remembered.
    #[gtk::test]
    fn gtk_ui_an_applied_restyle_color_becomes_the_newest_recent_one() {
        use crate::app::signature::test_support::Built;

        let built = Built::new();
        let viewer = built.viewer();
        open_with_ink(viewer);
        let menu = &viewer.annotation_buttons.recent_colors;
        assert!(viewer.annotation_buttons.restyle_selection.is_sensitive());
        assert!(!menu.is_sensitive(), "no colour to offer yet");
        assert!(swatches(viewer).is_empty());

        let before = revision(viewer);
        apply_restyle_color(viewer, &restyle_target(viewer).unwrap(), BLACK);
        assert_eq!(revision(viewer), before, "the colour it has is no edit");
        assert!(recent(viewer).is_empty());
        assert!(!menu.is_sensitive());

        apply_restyle_color(viewer, &restyle_target(viewer).unwrap(), RED);
        assert_eq!(revision(viewer), before + 1, "one history entry");
        assert_eq!(color_of(viewer, 1), Some(RED));
        assert_eq!(recent(viewer), [RED]);
        assert!(menu.is_sensitive());
        assert_eq!(swatch_names(viewer), ["#FF0000"]);

        apply_restyle_color(viewer, &restyle_target(viewer).unwrap(), RED);
        assert_eq!(revision(viewer), before + 1, "same colour again: no-op");

        apply_restyle_color(viewer, &restyle_target(viewer).unwrap(), BLUE);
        assert_eq!(revision(viewer), before + 2);
        assert_eq!(recent(viewer), [BLUE, RED]);
        assert_eq!(swatch_names(viewer), ["#0000FF", "#FF0000"]);

        viewer.undo_action.activate(None);
        assert_eq!(color_of(viewer, 1), Some(RED));
        assert_eq!(recent(viewer), [BLUE, RED], "undo keeps what was used");
    }

    /// A colour chosen for a selection that has since changed is refused by
    /// the session token: nothing applied, nothing remembered.
    #[gtk::test]
    fn gtk_ui_a_stale_restyle_color_is_neither_applied_nor_remembered() {
        use crate::app::signature::test_support::Built;

        let built = Built::new();
        let viewer = built.viewer();
        open_with_ink(viewer);
        let stale = restyle_target(viewer).unwrap();
        apply_restyle_color(viewer, &restyle_target(viewer).unwrap(), BLUE);
        let before = revision(viewer);

        apply_restyle_color(viewer, &stale, RED);

        assert_eq!(revision(viewer), before);
        assert_eq!(color_of(viewer, 1), Some(BLUE));
        assert_eq!(recent(viewer), [BLUE]);
    }

    /// Issue #845: a swatch recolours the selection through the same
    /// undoable replace as the dialog and moves its colour to the front;
    /// the colour the selection already has is a no-op.
    #[gtk::test]
    fn gtk_ui_a_recent_swatch_recolours_the_selection_as_one_undo_step() {
        use crate::app::signature::test_support::Built;

        let built = Built::new();
        let viewer = built.viewer();
        open_with_ink(viewer);
        apply_restyle_color(viewer, &restyle_target(viewer).unwrap(), RED);
        apply_restyle_color(viewer, &restyle_target(viewer).unwrap(), BLUE);
        assert_eq!(swatch_names(viewer), ["#0000FF", "#FF0000"]);
        let before = revision(viewer);

        pick(viewer, "#FF0000");

        assert_eq!(revision(viewer), before + 1, "one history entry");
        assert_eq!(color_of(viewer, 1), Some(RED));
        assert_eq!(recent(viewer), [RED, BLUE]);
        assert_eq!(swatch_names(viewer), ["#FF0000", "#0000FF"]);

        pick(viewer, "#FF0000");
        assert_eq!(revision(viewer), before + 1, "its own colour: no-op");
        assert_eq!(recent(viewer), [RED, BLUE]);

        viewer.undo_action.activate(None);
        assert_eq!(color_of(viewer, 1), Some(BLUE));
        viewer.redo_action.activate(None);
        assert_eq!(color_of(viewer, 1), Some(RED));
    }

    /// The menu follows Restyle: off with nothing selected, with a selection
    /// Restyle cannot recolour, and on a document that forbids annotating.
    #[gtk::test]
    fn gtk_ui_recent_colors_are_offered_only_when_restyle_is() {
        use crate::app::signature::test_support::Built;
        use crate::app::state::AnnotationAccess;

        let built = Built::new();
        let viewer = built.viewer();
        let menu = &viewer.annotation_buttons.recent_colors;
        assert!(!menu.is_sensitive(), "no document");
        open_with_ink(viewer);
        apply_restyle_color(viewer, &restyle_target(viewer).unwrap(), RED);
        assert!(menu.is_sensitive());

        select(viewer, None);
        assert!(!menu.is_sensitive(), "nothing selected");
        for unsupported in [AnnotationId(2), AnnotationId(3)] {
            select(viewer, Some(unsupported));
            assert!(!viewer.annotation_buttons.restyle_selection.is_sensitive());
            assert!(!menu.is_sensitive(), "{unsupported:?} has no colour");
            let before = revision(viewer);
            pick(viewer, "#FF0000");
            assert_eq!(revision(viewer), before);
        }

        select(viewer, Some(AnnotationId(1)));
        assert!(menu.is_sensitive());
        apply_restyle_color(viewer, &restyle_target(viewer).unwrap(), BLUE);
        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .unwrap()
            .annotation_access = AnnotationAccess::Forbidden;
        super::super::update_annotation_controls(viewer);
        assert!(!menu.is_sensitive(), "read-only");
        let before = revision(viewer);
        pick(viewer, "#FF0000");
        assert_eq!(revision(viewer), before, "refused");
        assert_eq!(color_of(viewer, 1), Some(BLUE));
        assert_eq!(recent(viewer), [BLUE, RED], "a refusal is not remembered");
    }

    /// Each swatch is a focusable button named by its colour.
    #[gtk::test]
    fn gtk_ui_a_recent_swatch_is_named_by_its_hex() {
        use crate::app::signature::test_support::Built;

        let built = Built::new();
        let viewer = built.viewer();
        open_with_ink(viewer);
        let orange = Color {
            r: 0xFF,
            g: 0x88,
            b: 0x00,
        };
        apply_restyle_color(viewer, &restyle_target(viewer).unwrap(), orange);

        let [swatch] = swatches(viewer).try_into().unwrap();
        assert_eq!(swatch.tooltip_text().as_deref(), Some("#FF8800"));
        assert!(swatch.is_focusable());
        assert_eq!(
            viewer.annotation_buttons.recent_colors.label().as_deref(),
            Some("Recent colors")
        );
    }

    #[test]
    fn rgba_conversion_rounds_rgb_and_ignores_alpha() {
        let converted = color_from_rgba(0.0, 0.5, 1.0, 0.05).expect("finite RGB converts");

        assert_eq!(
            converted,
            Color {
                r: 0,
                g: 128,
                b: 255
            }
        );
    }

    #[test]
    fn rgba_conversion_rejects_non_finite_channels() {
        assert_eq!(color_from_rgba(f64::NAN, 0.5, 1.0, 1.0), None);
    }

    #[test]
    fn rgba_conversion_clamps_out_of_range_channels_before_rounding() {
        assert_eq!(
            color_from_rgba(-0.25, 0.501, 1.25, 0.0),
            Some(Color {
                r: 0,
                g: 128,
                b: 255
            })
        );
    }

    /// A locked comment refuses every style control, and each refusal
    /// leaves the controls showing the style it really has.
    #[gtk::test]
    fn gtk_ui_a_locked_highlight_comment_refuses_recolour_and_opacity() {
        use crate::app::signature::test_support::{open_document, Built};
        use pdf_document::{AnnotationId, CommentMeta, MarkupComment, PageId};

        let built = Built::new();
        let viewer = built.viewer();
        open_document(viewer);
        let mut locked = crate::app::test_fixtures::a_highlight(1, PageId(0));
        if let AnnotationKind::Highlight { comment, .. } = &mut locked.kind {
            *comment = Some(MarkupComment {
                contents: "comment".to_owned(),
                meta: CommentMeta {
                    locked: true,
                    ..Default::default()
                },
            });
        }
        {
            let mut state = viewer.state.borrow_mut();
            let session = state.session.as_mut().unwrap();
            session
                .document_model
                .as_mut()
                .unwrap()
                .annotations
                .insert(locked.clone());
            session.selected_annotation = Some(AnnotationId(1));
        }
        super::super::update_annotation_controls(viewer);
        let opacity = &viewer.annotation_buttons.opacity;
        assert_eq!(opacity.label().as_deref(), Some("Opacity: 100%"));
        let recorded = || {
            let state = viewer.state.borrow();
            let session = state.session.as_ref().unwrap();
            let document = session.document_model.as_ref().unwrap();
            (
                document.annotations.get(AnnotationId(1)).cloned(),
                document.pending_edits.undo_depth(),
                session.unsaved_to_disk,
            )
        };
        let before = recorded();

        change_opacity(viewer, Opacity::from_percent(25).unwrap());
        assert_eq!(recorded(), before);
        assert_eq!(viewer.last_said(), tr("annotate-comment-locked-change"));
        assert_eq!(opacity.label().as_deref(), Some("Opacity: 100%"));

        // The log skips a repeat of what is showing; clear it first.
        viewer.info("");
        let said = viewer.said_log();
        let blue = Color { r: 0, g: 0, b: 255 };
        pick_recent_color(viewer, blue);
        assert_eq!(recorded(), before);
        assert_eq!(*said.borrow(), [tr("annotate-comment-locked-change")]);
        assert!(
            !viewer.state.borrow().recent_colors.colors().contains(&blue),
            "a refused colour is not remembered"
        );
    }
}

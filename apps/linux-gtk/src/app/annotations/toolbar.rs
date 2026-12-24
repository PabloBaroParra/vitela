//! The annotation toolbar: the controls themselves, the keyboard shortcuts
//! that stand in for them, arming a creation tool, and the single place that
//! decides when each control is sensitive.

use gtk::prelude::*;
use gtk::{gio, Button, FlowBox, PolicyType, ScrolledWindow, SelectionMode, ToggleButton};
use pdf_document::{AnnotationId, Command, Rect};
use pdf_render::TextRect;

use crate::app::content_edit::{groups, locks};
use crate::app::i18n::{tr, tr_args};
use crate::app::selection;
use crate::app::state::{AnnotationToolbar, Tool, Viewer};

use super::appearance::{self, AppearanceCard};
use super::builder::markup_annotation;
use super::command::{apply_command, command, model};
use super::edit::{delete, edit_move, edit_resize, select_previous, supports_resize};
use super::freetext::{edit_selected_text, is_text_box};
use super::style::{choose_restyle_color, connect_smooth_toggle, connect_style_menus};

/// Builds the annotation toolbar and the row that carries it.
///
/// The row wraps a `FlowBox`, not a plain `GtkBox`, and that is load-bearing,
/// not decoration. A horizontal `GtkBox` reports its natural width as the sum
/// of its children's — the window's *minimum* width — and these twelve
/// labelled controls need more of it than a laptop screen has, or than the
/// panel gets once the tools/canvas divider (T-165) is dragged narrow. On
/// maximize the compositor hands the window a fixed size; a GTK window that
/// cannot shrink to it commits an oversized buffer and Wayland kills the
/// client outright:
///
/// ```text
/// xdg_surface buffer (2039 x 1032) does not match
/// the configured maximized state (1920 x 1032)
/// ```
///
/// A `FlowBox` reports only its widest single child as a minimum and wraps
/// the rest onto more rows as the width shrinks, so the window (and now the
/// resizable tools panel) can always reach the size it is told to be. The
/// outer `ScrolledWindow` is `propagate_natural_height` — it grows with
/// however many rows the `FlowBox` currently needs, and the *panel's own*
/// outer scroller (`tools_panel::build_tools_panel`) absorbs that instead of
/// this row growing forever — with `Automatic` horizontal scrolling kept as a
/// last-resort fallback for a single button wider than the panel gets. Do not
/// swap the `FlowBox` back for a bare box, and do not "fix" a future overflow
/// by widening the window.
pub(crate) fn add_annotation_toolbar() -> (AnnotationToolbar, ScrolledWindow) {
    let annotation_toolbar = FlowBox::new();
    annotation_toolbar.set_selection_mode(SelectionMode::None);
    annotation_toolbar.set_row_spacing(4);
    annotation_toolbar.set_column_spacing(4);
    annotation_toolbar.set_homogeneous(false);
    // Nothing is editable until a document opens and reports that it permits
    // annotation changes — `update_annotation_controls` owns every transition
    // out of that state, for both button kinds.
    let toggle = |tool: Tool| {
        let button = ToggleButton::with_label(&tool.label());
        button.set_sensitive(false);
        annotation_toolbar.append(&button);
        (tool, button)
    };
    let button = |label: &str| {
        let button = Button::with_label(label);
        button.set_sensitive(false);
        annotation_toolbar.append(&button);
        button
    };

    let style_menu = |key| {
        let menu = gtk::MenuButton::builder().label(tr(key)).build();
        menu.set_tooltip_text(Some(&tr("annotate-drawing-style-tooltip")));
        menu.set_sensitive(false);
        annotation_toolbar.append(&menu);
        menu
    };
    let create = Tool::ALL.iter().map(|&tool| toggle(tool)).collect();
    // Not on the toolbar: `tools_panel` puts it under this row.
    let appearance = AppearanceCard::build();
    let keep_tool = keep_tool_toggle();
    annotation_toolbar.append(&keep_tool);
    let toolbar_buttons = AnnotationToolbar {
        create,
        keep_tool,
        select_previous: button(&tr("annotate-previous")),
        // Named for what they actually do. These are fixed-step fine
        // adjustments; dragging the annotation itself is how you place it.
        move_selection: button(&tr("annotate-nudge")),
        resize_selection: button(&tr("annotate-grow")),
        restyle_selection: appearance.color.clone(),
        recent_colors: appearance.recent_colors.clone(),
        appearance,
        stroke_width: style_menu("annotate-stroke-width"),
        opacity: style_menu("annotate-opacity"),
        dash: style_menu("annotate-dash"),
        smooth: {
            let toggle = smooth_toggle();
            annotation_toolbar.append(&toggle);
            toggle
        },
        edit_text_selection: button(&tr("annotate-edit-text")),
        delete_selection: {
            let delete = button(&tr("annotate-delete"));
            delete.set_tooltip_text(Some(&crate::app::shortcuts::tooltip_for(
                "annotate-delete",
                crate::app::shortcuts::DELETE,
            )));
            delete
        },
        delete_action: gio::SimpleAction::new("delete-annotation", None),
        duplicate_action: gio::SimpleAction::new(crate::app::shortcuts::DUPLICATE.action, None),
        restack_actions: crate::app::z_order::new_actions(),
        group_actions: groups::act::new_actions(),
        lock_action: locks::act::new_action(),
    };

    let row = ScrolledWindow::builder()
        .child(&annotation_toolbar)
        .hscrollbar_policy(PolicyType::Automatic)
        .vscrollbar_policy(PolicyType::Never)
        .propagate_natural_height(true)
        .build();
    (toolbar_buttons, row)
}

/// "Keep tool selected" (issue #835): an opt-in that leaves a creation tool
/// armed after each placement. Always sensitive — it is a preference about
/// the next placement, not an edit, so it needs no document.
fn keep_tool_toggle() -> ToggleButton {
    let label = tr("annotate-keep-tool");
    let button = ToggleButton::with_label(&label);
    button.set_tooltip_text(Some(&tr("annotate-keep-tool-tooltip")));
    button.update_property(&[gtk::accessible::Property::Label(&label)]);
    button
}

/// "Smooth strokes" (issue #843): part of the ink preset, so it starts off
/// and is only sensitive while the ink tool is armed —
/// [`update_annotation_controls`] owns that, like it owns the style menus.
/// A toggle button, so Tab reaches it and Space flips it.
fn smooth_toggle() -> ToggleButton {
    let label = tr("annotate-smooth");
    let button = ToggleButton::with_label(&label);
    button.set_sensitive(false);
    button.set_tooltip_text(Some(&tr("annotate-smooth-tooltip")));
    button.update_property(&[gtk::accessible::Property::Label(&label)]);
    button
}

pub(crate) fn connect_annotation_toolbar(viewer: &Viewer) {
    viewer.annotation_buttons.keep_tool.connect_toggled({
        let viewer = viewer.clone();
        // Only the preference: an armed tool stays armed until its next
        // placement, which then follows the new setting.
        move |button| viewer.state.borrow_mut().keep_tool_armed = button.is_active()
    });
    for (tool, button) in &viewer.annotation_buttons.create {
        button.connect_toggled({
            let viewer = viewer.clone();
            let tool = *tool;
            move |button| arm_tool(&viewer, tool, button.is_active())
        });
    }

    let buttons = &viewer.annotation_buttons;
    connect(viewer, &buttons.select_previous, select_previous);
    connect(viewer, &buttons.move_selection, edit_move);
    connect(viewer, &buttons.resize_selection, edit_resize);
    connect(viewer, &buttons.restyle_selection, choose_restyle_color);
    connect_style_menus(viewer);
    connect_smooth_toggle(viewer);
    appearance::connect(viewer);
    connect(viewer, &buttons.edit_text_selection, edit_selected_text);
    connect(viewer, &buttons.delete_selection, delete);
}

/// Wires the Delete key to removing the selected annotation.
///
/// A window action with an accelerator, not an `EventControllerKey` — the same
/// reason Ctrl+C is one (see `selection::connect_copy`): a key controller runs
/// in the bubble phase, so whichever widget holds focus swallows the key
/// first.
///
/// An accelerator has the opposite hazard: it is resolved ahead of the focus
/// chain, so a live `Delete` accel would take the key away from any text
/// field mid-word. Hence the enabled state, maintained by
/// [`update_annotation_controls`] — a *disabled* action does not consume its
/// accelerator, so the key travels on to the entry exactly as before.
pub(crate) fn connect_delete_shortcut(
    application: &gtk::Application,
    window: &gtk::ApplicationWindow,
    viewer: &Viewer,
) {
    let action = &viewer.annotation_buttons.delete_action;
    action.set_enabled(false);
    action.connect_activate({
        let viewer = viewer.clone();
        // In content-edit mode the same key deletes the selected shape
        // (B25 T-206); otherwise it is the selected annotation's.
        move |_, _| {
            if !crate::app::content_edit::delete_selection(&viewer) {
                delete(&viewer);
            }
        }
    });
    window.add_action(action);
    crate::app::shortcuts::DELETE.install(application);

    // Watched on the window, not on the entry: focus moving anywhere changes
    // whether the accelerator may fire, and the entry's own focus signal never
    // reports the case that matters (see [`text_input_has_focus`]).
    window.connect_focus_widget_notify({
        let viewer = viewer.clone();
        move |_| update_annotation_controls(&viewer)
    });
}

/// Whether the keyboard focus is in a text field of the main window — the
/// search entry, the inline content editor, a form-fill or metadata entry, a
/// spin button.
///
/// Deliberately not `Entry::has_focus`. A `GtkEntry` delegates focus to an
/// internal `GtkText` child, so the entry itself never reports holding it —
/// the guard built on that call was dead, and Delete deleted the selected
/// annotation out from under someone typing a search term. Ask the window who
/// actually holds focus and whether it edits text: that inner `GtkText` is a
/// `GtkEditable`, and so is every other single-line field.
pub(crate) fn text_input_has_focus(viewer: &Viewer) -> bool {
    let focused = viewer
        .search_entry
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok())
        // `focus` is ambiguous here: `RootExt` has one too, and it is the
        // window's notion of the focus widget that is wanted.
        .and_then(|window| gtk::prelude::GtkWindowExt::focus(&window));
    focused.is_some_and(|focused| focused.is::<gtk::Editable>() || focused.is::<gtk::TextView>())
}

fn connect(viewer: &Viewer, button: &Button, action: fn(&Viewer)) {
    button.connect_clicked({
        let viewer = viewer.clone();
        move |_| action(&viewer)
    });
}

/// Arms or disarms a creation tool, keeping at most one armed.
///
/// Switching tools untoggles the previous button, which re-enters this
/// function with `active = false`. That call is a no-op because the tool it
/// names is no longer the armed one — which is why the guard compares against
/// `active_tool` instead of just clearing it.
fn arm_tool(viewer: &Viewer, tool: Tool, active: bool) {
    // Text already selected plus a markup tool is not a request to arm
    // anything — it is the annotation itself. Applied here, before arming, so
    // the button never latches for a click that is already finished.
    if active && markup_text_selection(viewer, tool) {
        disarm(viewer);
        return;
    }
    if active {
        // A tool places what it makes on the canvas, so it has to be seen
        // (`annotation_visibility`).
        crate::app::annotation_visibility::show(viewer);
        // Mutual exclusion with content-edit mode, the other direction from
        // `content_edit::set_mode`'s call to `disarm` — one mode claims a
        // page click at a time. Forms-edit mode (T-141) is the third.
        crate::app::content_edit::set_mode(viewer, false);
        crate::app::forms::set_mode(viewer, false);
    }
    {
        let mut state = viewer.state.borrow_mut();
        if active {
            state.active_tool = Some(tool);
            // One armed thing claims a page click: a waiting drawn signature
            // gives way to the tool just chosen.
            state.signature.armed = None;
        } else if state.active_tool == Some(tool) {
            state.active_tool = None;
        } else {
            return;
        }
    }
    if active {
        for (other, button) in &viewer.annotation_buttons.create {
            if *other != tool {
                button.set_active(false);
            }
        }
        viewer.info(&tr_args(
            "annotate-tool-armed",
            &[("tool", tool.label().into())],
        ));
    } else {
        viewer.info(&tr_args(
            "annotate-tool-disarmed",
            &[("tool", tool.label().into())],
        ));
    }
    update_annotation_controls(viewer);
    crate::app::arming::sync(viewer);
}

/// Releases `tool` the way a click on its own lit button would — Escape's
/// way out of an armed tool (`arming::disarm`). Through the button when it
/// is the one lit, so the toggle, the state and the status line all follow
/// from the same handler a click runs.
pub(crate) fn release_tool(viewer: &Viewer, tool: Tool) {
    let lit = viewer
        .annotation_buttons
        .create
        .iter()
        .find(|(candidate, button)| *candidate == tool && button.is_active())
        .map(|(_, button)| button.clone());
    match lit {
        Some(button) => button.set_active(false),
        None => arm_tool(viewer, tool, false),
    }
}

/// Marks up the current text selection, when there is one and `tool` is a
/// text-markup kind. Returns whether it handled the click.
///
/// One annotation per selected line, because `AnnotationKind` carries a single
/// rect: the PDF way to say "these three lines" in one annotation is
/// `/QuadPoints`, which the model does not express yet. Until it does, three
/// bands beat one box swallowing the margins between them.
pub(crate) fn markup_text_selection(viewer: &Viewer, tool: Tool) -> bool {
    if !tool.marks_up_text() {
        return false;
    }
    // Read before `command` takes its own mutable borrow of the state.
    let Some((page_index, rects)) = selection::selected_line_rects(viewer) else {
        return false;
    };
    // Every caller marks in the current markup colour (issue #865).
    let color = viewer.state.borrow().markup_color;
    command(viewer, move |session| {
        // See `DocumentSession::backend_pages`.
        let page = session
            .backend_page_id(page_index)
            .ok_or_else(crate::app::state::page_no_longer_present)?;
        for rect in &rects {
            let id = AnnotationId(session.next_annotation_id);
            let annotation = markup_annotation(tool, id, page, text_rect_to_pdf(*rect), color)?;
            {
                let document = model(session)?;
                apply_command(document, Command::AddAnnotation(annotation));
            }
            session.next_annotation_id += 1;
            session.selected_annotation = Some(id);
        }
        // The selection has become the annotation; leaving it live would let a
        // second click stack an identical one over the same words.
        session.selection = None;
        Ok(tr_args(
            "annotate-markup-applied",
            &[("tool", tool.label().into())],
        ))
    });
    true
}

/// Widens a renderer-space text rect into the document model's `f64` rect.
pub(super) fn text_rect_to_pdf(rect: TextRect) -> Rect {
    Rect {
        x: f64::from(rect.x_pt),
        y: f64::from(rect.y_pt),
        width: f64::from(rect.width_pt),
        height: f64::from(rect.height_pt),
    }
}

/// Clears the armed tool and releases its button.
///
/// `pub(crate)`, not `pub(super)`: `content_edit::set_mode` also calls this,
/// to keep an armed creation tool and content-edit mode mutually exclusive.
pub(crate) fn disarm(viewer: &Viewer) {
    {
        let mut state = viewer.state.borrow_mut();
        state.active_tool = None;
        // A waiting drawn signature claims the next page click exactly as an
        // armed tool does, so releasing "whatever is armed" releases it too —
        // which is what keeps content-edit and forms-edit mode (both call
        // this when they arm) mutually exclusive with it.
        state.signature.armed = None;
    }
    for (_, button) in &viewer.annotation_buttons.create {
        button.set_active(false);
    }
    update_annotation_controls(viewer);
    crate::app::arming::sync(viewer);
}

pub(crate) fn update_annotation_controls(viewer: &Viewer) {
    update_toolbar(viewer);
    appearance::refresh(viewer);
    // While the selection's own width, opacity and line style are on the
    // card, the menus say something else only with a tool armed to draw with.
    let drawing = super::style::drawing_style(&viewer.state.borrow()).is_some();
    let buttons = &viewer.annotation_buttons;
    show_style_menus(buttons, drawing || !buttons.appearance.root.get_visible());
}

fn update_toolbar(viewer: &Viewer) {
    // Every command, undo, redo and reopen comes through here, so this is
    // where a tab's unsaved marker learns that its document changed.
    crate::app::tabs::schedule_sync(viewer);
    // And where the comments column learns that its threads, or the
    // canvas selection it follows, may have changed.
    crate::app::comments::schedule_refresh(viewer);
    let state = viewer.state.borrow();
    let buttons = &viewer.annotation_buttons;
    let Some(session) = state.session.as_ref() else {
        // No document — the last tab closed: back to how the toolbar is
        // built, every tool and selection command off.
        disable_annotation_controls(buttons);
        return;
    };
    let enabled = session.annotation_access.refusal().is_none();
    for (_, button) in &buttons.create {
        button.set_sensitive(enabled);
    }

    let selected = session
        .selected_annotation
        .and_then(|id| session.document_model.as_ref()?.annotations.get(id));
    let has_selection = enabled && selected.is_some();
    buttons.select_previous.set_sensitive(has_selection);
    buttons.move_selection.set_sensitive(has_selection);
    buttons
        .resize_selection
        .set_sensitive(enabled && selected.is_some_and(supports_resize));
    let drawing = super::style::drawing_style(&state);
    let width = drawing.map(|style| style.width_pt);
    buttons
        .stroke_width
        .set_sensitive(enabled && width.is_some());
    let name = tr("annotate-stroke-width");
    buttons.stroke_width.set_label(&match width {
        Some(value) => format!("{name}: {value} pt"),
        None => name,
    });
    let opacity = drawing.map(|style| style.opacity);
    buttons.opacity.set_sensitive(enabled && opacity.is_some());
    let name = tr("annotate-opacity");
    buttons.opacity.set_label(&match opacity {
        Some(value) => format!("{name}: {}%", value.percent()),
        None => name,
    });
    let dash = drawing.map(|style| style.dash);
    buttons.dash.set_sensitive(enabled && dash.is_some());
    let name = tr("annotate-dash");
    buttons.dash.set_label(&match dash {
        Some(value) => format!("{name}: {}", super::style::dash_label(value)),
        None => name,
    });
    // Shows the ink preset whether or not ink is armed; only ink may change
    // it. Set before the handler can read it back: `toggled` finds the state
    // already agreeing and does nothing.
    buttons.smooth.set_active(state.drawing_styles.ink.smooth);
    buttons
        .smooth
        .set_sensitive(enabled && state.active_tool == Some(Tool::Ink));
    buttons
        .edit_text_selection
        .set_sensitive(enabled && selected.is_some_and(is_text_box));
    buttons.delete_selection.set_sensitive(has_selection);
    // The key and the button delete the same thing, so they light up together
    // — except while a text field has focus, where Delete belongs to the
    // text being typed and the accelerator must stand down. A selected shape
    // or several selected items in content-edit mode (B25 T-206, T-208) are
    // the key's too, and so are a selected image the Edit card could delete
    // and a text block a click selected.
    let deletable = has_selection
        || session.selected_text_block.is_some()
        || session.selected_path.is_some()
        || session.content_selection.is_some()
        // A locked image too: the key is what says why it stays.
        || locks::selected_refusal(session).is_some()
        || crate::app::content_edit::image_controls(Some(session)).delete_enabled();
    buttons
        .delete_action
        .set_enabled(deletable && !text_input_has_focus(viewer));
    // Ctrl+D stands down the same way. In content-edit mode it duplicates
    // the page content selected there instead of the annotation.
    buttons.duplicate_action.set_enabled(
        crate::app::duplicate::enabled(
            state.content_edit_mode,
            selected.is_some(),
            crate::app::content_edit::duplicate::can_duplicate(session),
        ) && !text_input_has_focus(viewer),
    );
    let restackable = crate::app::z_order::enabled(
        state.content_edit_mode,
        selected.is_some(),
        crate::app::content_edit::restack::can_restack(session),
    ) && !text_input_has_focus(viewer);
    for action in &buttons.restack_actions {
        action.set_enabled(restackable);
    }
    let groupable = state.content_edit_mode
        && groups::act::refusals(session).is_some()
        && !text_input_has_focus(viewer);
    for action in &buttons.group_actions {
        action.set_enabled(groupable);
    }
    buttons.lock_action.set_enabled(
        state.content_edit_mode
            && locks::act::offered(session).is_some()
            && !text_input_has_focus(viewer),
    );
    // Through the checkpoints too: once the core has written the queue into
    // an in-memory base (`content_edit::checkpoint`), the live log can be
    // empty while there is still an edit to undo and to save.
    let can_undo = crate::app::content_edit::checkpoint::can_undo(session);
    viewer.undo_action.set_enabled(can_undo);
    viewer
        .redo_action
        .set_enabled(crate::app::content_edit::checkpoint::can_redo(session));
    // A restored document's base is unsaved work with no history behind it.
    viewer
        .save_button
        .set_sensitive(can_undo || session.unsaved_base);
}

/// Shows or hides the drawing presets. Through each menu's `FlowBoxChild`,
/// which would otherwise keep its place on the row.
fn show_style_menus(buttons: &AnnotationToolbar, shown: bool) {
    for menu in [&buttons.stroke_width, &buttons.opacity, &buttons.dash] {
        if let Some(cell) = menu.parent() {
            cell.set_visible(shown);
        }
    }
}

/// Every annotation control off, as `add_annotation_toolbar` builds them.
fn disable_annotation_controls(buttons: &AnnotationToolbar) {
    buttons.stroke_width.set_sensitive(false);
    buttons.stroke_width.set_label(&tr("annotate-stroke-width"));
    buttons.opacity.set_sensitive(false);
    buttons.opacity.set_label(&tr("annotate-opacity"));
    buttons.dash.set_sensitive(false);
    buttons.dash.set_label(&tr("annotate-dash"));
    buttons.smooth.set_sensitive(false);
    for (_, button) in &buttons.create {
        button.set_sensitive(false);
    }
    for button in [
        &buttons.select_previous,
        &buttons.move_selection,
        &buttons.resize_selection,
        &buttons.edit_text_selection,
        &buttons.delete_selection,
    ] {
        button.set_sensitive(false);
    }
    buttons.delete_action.set_enabled(false);
    buttons.duplicate_action.set_enabled(false);
    buttons.lock_action.set_enabled(false);
    for action in buttons.restack_actions.iter().chain(&buttons.group_actions) {
        action.set_enabled(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_toolbar_offers_one_button_per_annotation_type() {
        // Seven annotation types plus the text box; the buttons and the
        // handler wiring both read from `Tool::ALL`, so this pins the count.
        assert_eq!(Tool::ALL.len(), 8);
    }

    #[test]
    fn every_tool_has_its_own_label() {
        let mut labels: Vec<_> = Tool::ALL.iter().map(|tool| tool.label()).collect();
        labels.sort_unstable();
        labels.dedup();

        assert_eq!(labels.len(), Tool::ALL.len());
    }

    /// Exactly the PDF text-markup kinds, and nothing else: a Shape or a Stamp
    /// applied to a text selection would be a guess about what the user meant.
    #[test]
    fn only_the_text_markup_tools_apply_to_a_selection() {
        let marking: Vec<_> = Tool::ALL
            .iter()
            .filter(|tool| tool.marks_up_text())
            .copied()
            .collect();

        assert_eq!(
            marking,
            vec![Tool::Highlight, Tool::Underline, Tool::Strikeout]
        );
    }

    #[test]
    fn a_text_rect_widens_into_the_model_rect_unchanged() {
        let converted = text_rect_to_pdf(TextRect {
            x_pt: 12.5,
            y_pt: 700.25,
            width_pt: 88.0,
            height_pt: 11.5,
        });

        assert_eq!(
            (converted.x, converted.y, converted.width, converted.height),
            (12.5, 700.25, 88.0, 11.5)
        );
    }

    #[test]
    fn the_text_box_has_its_own_toolbar_button() {
        assert!(Tool::ALL.contains(&Tool::FreeText));
        assert_eq!(Tool::FreeText.label(), "Text box");
    }

    #[gtk::test]
    fn gtk_ui_edit_text_is_offered_only_for_a_selected_text_box() {
        use crate::app::signature::test_support::{open_document, Built};
        use pdf_document::PageId;

        let built = Built::new();
        let viewer = built.viewer();
        open_document(viewer);
        let area = Rect {
            x: 100.0,
            y: 600.0,
            width: 200.0,
            height: 50.0,
        };
        {
            let mut state = viewer.state.borrow_mut();
            let session = state.session.as_mut().expect("a document is open");
            let document = session.document_model.as_mut().expect("a model");
            document.annotations.insert(
                pdf_annotate::free_text(AnnotationId(1), PageId(0), area, "Hello")
                    .expect("valid text box"),
            );
            document.annotations.insert(pdf_annotate::text_note(
                AnnotationId(2),
                PageId(0),
                area,
                "n",
            ));
            session.selected_annotation = Some(AnnotationId(2));
        }
        update_annotation_controls(viewer);
        assert!(!viewer.annotation_buttons.edit_text_selection.is_sensitive());
        assert!(!viewer.annotation_buttons.stroke_width.is_sensitive());
        assert!(!viewer.annotation_buttons.opacity.is_sensitive());
        assert!(!viewer.annotation_buttons.dash.is_sensitive());

        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .expect("a document is open")
            .selected_annotation = Some(AnnotationId(1));
        update_annotation_controls(viewer);

        assert!(viewer.annotation_buttons.edit_text_selection.is_sensitive());
    }
}

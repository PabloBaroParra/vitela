//! Bold, italic and underline for existing text: three toggles on the Edit
//! page's text card, and Ctrl+B / Ctrl+I / Ctrl+U.
//!
//! They act on the text content-edit mode is pointed at — the open editor's
//! run or block, else the selected block, else every run of a
//! multi-selection — and record one `Command::RestyleTextRun` per run that
//! changes, a batch when there are several, through the same queue every
//! content edit takes (`command::record`). How the style reaches the page
//! (a sibling face, a stroked outline, a slant, a line) is the core's call:
//! see `pdf_edit::restyle`.
//!
//! With text selected in the open editor, only the runs the selection
//! covers whole are restyled (`selection`): the core restyles whole runs,
//! so a selection inside a run is refused rather than rounded out. A caret
//! alone, or the whole text selected, restyles every run. Once the reader
//! has typed in the editor its runs can no longer be found in its text, so
//! a selection of part of it is refused until the edit is committed.
//!
//! When every run of the open editor was restyled it stays open — the
//! buttons refuse the focus a click would give them, like "Delete text" —
//! and is redrawn in the new weight and slant, so the reader sees what they
//! typed in the face it will be saved in. When only some were, it closes
//! and leaves its block selected. It could not show that restyle (the
//! camouflage draws the whole field in one face, a stylesheet and not a
//! per-character tag), and a retype committed from it afterwards would drop
//! it: the core rewrites a retyped block line by line in each line's first
//! font (`pdf_edit::retype_block`). Its text is unchanged by then — a
//! partial selection of edited text is refused — so closing it loses
//! nothing.
//!
//! A bold (or italic) that is the run's own font, with no regular sibling on
//! the page, cannot be taken off: the button stays pressed and insensitive,
//! with a tooltip saying why, rather than faking a regular face.

mod follow;
mod model;
mod reselect;
mod selection;

use gtk::prelude::*;
use gtk::{gio, Box as GtkBox, Label, Orientation, ToggleButton};
use pdf_document::TextRun;

use crate::app::annotations;
use crate::app::i18n::tr;
use crate::app::shortcuts::{self, Shortcut};
use crate::app::state::{DocumentSession, Viewer, ViewerState};
use crate::app::write::refresh_preview;

use super::{block, command, editor, locks};
pub(crate) use follow::wire as follow_editor_selection;
pub(crate) use model::{run_states, RunState, Style, BOLD_FIXED, ITALIC_FIXED};
pub(crate) use reselect::restore as restore_selection;

/// Selects the block at `point` (PDF page space) on `page_index` again once
/// the refresh of the edit that made `edit_revision` lands — what a toggle
/// does for its block, for a block the inspector moved (#884).
pub(crate) fn reselect_block_at(
    viewer: &Viewer,
    page_index: usize,
    point: (f64, f64),
    edit_revision: u64,
) {
    viewer
        .style_toggles
        .reselect
        .remember_at(page_index, point, edit_revision);
}

/// Selects the very runs `session` has as its block again once the refresh of
/// the edit just recorded lands: for text given another size (#958).
pub(crate) fn keep_block(viewer: &Viewer, session: &DocumentSession) {
    viewer.style_toggles.reselect.remember_only(session);
}

/// The three buttons. Held on the `Viewer`; every field is a widget handle.
#[derive(Clone)]
pub(crate) struct StyleToggles {
    pub(crate) bold: ToggleButton,
    pub(crate) italic: ToggleButton,
    pub(crate) underline: ToggleButton,
    /// The selected block to select again once a toggle's refresh lands.
    reselect: reselect::Pending,
    /// What the buttons were last drawn for (`update`), so a moved editor
    /// selection redraws them only when it changes the target (`follow`).
    shown: follow::Shown,
}

impl StyleToggles {
    /// Whether a block an edit let go of is about to be selected again.
    pub(crate) fn is_reselecting(&self, viewer: &Viewer) -> bool {
        let state = viewer.state.borrow();
        let session = state.session.as_ref();
        session.is_some_and(|session| self.reselect.is_due(session))
    }

    fn button(&self, style: Style) -> &ToggleButton {
        match style {
            Style::Bold => &self.bold,
            Style::Italic => &self.italic,
            Style::Underline => &self.underline,
        }
    }
}

const STYLES: [Style; 3] = [Style::Bold, Style::Italic, Style::Underline];

fn shortcut(style: Style) -> Shortcut {
    match style {
        Style::Bold => shortcuts::BOLD,
        Style::Italic => shortcuts::ITALIC,
        Style::Underline => shortcuts::UNDERLINE,
    }
}

fn tooltip_key(style: Style) -> &'static str {
    match style {
        Style::Bold => "edit-style-bold-tooltip",
        Style::Italic => "edit-style-italic-tooltip",
        Style::Underline => "edit-style-underline-tooltip",
    }
}

/// Builds the three toggles, insensitive, in a row of their own.
///
/// Each shows its letter in its own style — no icon of the shell's says
/// "bold", and the icon theme is off limits (`quick_actions`' cut and copy
/// are words for the same reason).
pub(crate) fn build() -> (StyleToggles, GtkBox) {
    let row = GtkBox::new(Orientation::Horizontal, 4);
    row.add_css_class("edit-style-toggles");
    let make = |markup: &str, name: &str, tooltip: &str| {
        let label = Label::new(None);
        label.set_markup(markup);
        let button = ToggleButton::new();
        button.set_child(Some(&label));
        button.add_css_class("edit-tile");
        button.set_tooltip_text(Some(tooltip));
        button.update_property(&[gtk::accessible::Property::Label(name)]);
        // A click must not take the focus from an open editor: it commits on
        // focus-out, and the press would close the box it restyles.
        button.set_focus_on_click(false);
        button.set_sensitive(false);
        row.append(&button);
        button
    };
    let toggles = StyleToggles {
        bold: make(
            "<b>B</b>",
            &tr("edit-style-bold"),
            &shortcuts::tooltip_for(tooltip_key(Style::Bold), shortcut(Style::Bold)),
        ),
        italic: make(
            "<i>I</i>",
            &tr("edit-style-italic"),
            &shortcuts::tooltip_for(tooltip_key(Style::Italic), shortcut(Style::Italic)),
        ),
        underline: make(
            "<u>U</u>",
            &tr("edit-style-underline"),
            &shortcuts::tooltip_for(tooltip_key(Style::Underline), shortcut(Style::Underline)),
        ),
        reselect: reselect::Pending::default(),
        shown: follow::Shown::default(),
    };
    (toggles, row)
}

/// Wires the buttons and registers the three window shortcuts.
pub(crate) fn connect(
    application: &gtk::Application,
    window: &gtk::ApplicationWindow,
    viewer: &Viewer,
) {
    for style in STYLES {
        viewer.style_toggles.button(style).connect_clicked({
            let viewer = viewer.clone();
            move |_| toggle(&viewer, style)
        });
        let shortcut = shortcut(style);
        let action = gio::SimpleAction::new(shortcut.action, None);
        action.set_enabled(false);
        action.connect_activate({
            let viewer = viewer.clone();
            move |_, _| toggle(&viewer, style)
        });
        window.add_action(&action);
        shortcut.install(application);
    }
    // Whether a key may fire follows the focus, as for F2 and Delete.
    window.connect_focus_widget_notify({
        let viewer = viewer.clone();
        move |_| update(&viewer)
    });
}

/// The runs a toggle acts on, and where they come from.
struct Target {
    runs: Vec<TextRun>,
    scope: Scope,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    /// A selected block or a multi-selection on the page; no editor is open.
    CanvasSelection,
    /// Every run of the open editor.
    Editor,
    /// Some of the open editor's runs: the ones its selection covers.
    EditorSelection,
    /// The open editor's selection covers no run whole. `runs` are all of
    /// the editor's, for the buttons to show; a press is refused.
    NoWholeRun,
    /// Part of the open editor's text is selected, but the reader has typed
    /// in it, so the runs under the selection cannot be told; `runs` as
    /// for `NoWholeRun`.
    TextEdited,
}

impl Scope {
    /// Whether the target is the open editor's text, or some of it.
    fn is_editor(self) -> bool {
        self != Scope::CanvasSelection
    }
}

/// The runs a toggle acts on: the open editor's (those its selection
/// covers, when text is selected), else the selected block's, else a
/// multi-selection's. An editor composing an insertion has none.
fn target_runs(session: &DocumentSession) -> Option<Target> {
    if let Some(editor) = session.content_editor.as_ref() {
        if editor.is_insertion {
            return None;
        }
        let runs = runs_of(&editor.run, &editor.block);
        let texts: Vec<&str> = runs.iter().map(|run| run.text.as_str()).collect();
        let selected = selection::selected_runs(
            &editor.field.text(),
            &editor.run.text,
            &texts,
            editor.field.selection(),
        );
        return Some(match selected {
            selection::Selected::Whole => Target {
                runs,
                scope: Scope::Editor,
            },
            selection::Selected::Runs(indices) => Target {
                runs: indices
                    .into_iter()
                    .map(|index| runs[index].clone())
                    .collect(),
                scope: Scope::EditorSelection,
            },
            selection::Selected::NoWholeRun => Target {
                runs,
                scope: Scope::NoWholeRun,
            },
            selection::Selected::TextEdited => Target {
                runs,
                scope: Scope::TextEdited,
            },
        });
    }
    if let Some(selected) = session.selected_text_block.as_ref() {
        return Some(Target {
            runs: runs_of(&selected.run, &selected.block),
            scope: Scope::CanvasSelection,
        });
    }
    let runs = &session.content_selection.as_ref()?.members.runs;
    (!runs.is_empty()).then(|| Target {
        runs: runs.clone(),
        scope: Scope::CanvasSelection,
    })
}

/// Why the target cannot be restyled, when it is locked, or when the
/// selection it is the text of is.
fn lock_refusal(session: &DocumentSession, target: &Target) -> Option<String> {
    if target.scope == Scope::CanvasSelection {
        return locks::selected_refusal(session);
    }
    locks::text_refusal(session, &target.runs)
}

/// The target the buttons show, when content-edit mode may restyle at all.
fn shown_target(state: &ViewerState) -> Option<Target> {
    let session = state.session.as_ref()?;
    if !state.content_edit_mode || session.content_edit_access.refusal().is_some() {
        return None;
    }
    target_runs(session)
}

/// A block's runs, or the run standing alone.
pub(super) fn runs_of(run: &TextRun, block: &[TextRun]) -> Vec<TextRun> {
    if block.is_empty() {
        vec![run.clone()]
    } else {
        block.to_vec()
    }
}

/// Shows the target's state on the buttons, and enables the shortcuts while
/// there is one. A text field other than the content editor keeps the keys.
pub(crate) fn update(viewer: &Viewer) {
    let (toggles, editing, locked) = {
        let state = viewer.state.borrow();
        let target = shown_target(&state);
        let locked = target
            .as_ref()
            .zip(state.session.as_ref())
            .and_then(|(target, session)| lock_refusal(session, target));
        viewer
            .style_toggles
            .shown
            .set(target.as_ref().map(follow::key));
        let found = target.and_then(|target| {
            let session = state.session.as_ref()?;
            // The first targeted run only: what the buttons show is its
            // state, and a read parses the page, which this runs on every
            // selection change. A press reads them all (`record`).
            let states = model::run_states(session, &target.runs[..1])?;
            Some((model::toggles(&states)?, target.scope.is_editor()))
        });
        match found {
            Some((toggles, editing)) => (Some(toggles), editing, locked),
            None => (None, false, None),
        }
    };
    let keys = toggles.is_some() && (editing || !annotations::text_input_has_focus(viewer));
    for style in STYLES {
        let button = viewer.style_toggles.button(style);
        let (active, removable) = match (toggles, style) {
            (None, _) => (false, true),
            (Some(toggles), Style::Bold) => (toggles.look.bold, toggles.bold_removable),
            (Some(toggles), Style::Italic) => (toggles.look.italic, toggles.italic_removable),
            (Some(toggles), Style::Underline) => (toggles.look.underline, true),
        };
        button.set_active(active);
        button.set_sensitive(toggles.is_some() && removable && locked.is_none());
        let named = shortcuts::tooltip_for(tooltip_key(style), shortcut(style));
        button.set_tooltip_text(Some(&if removable || locked.is_some() {
            shortcuts::tooltip_with(named, locked.as_deref())
        } else if style == Style::Bold {
            tr(model::BOLD_FIXED)
        } else {
            tr(model::ITALIC_FIXED)
        }));
        if let Some(action) = viewer
            .window()
            .and_then(|window| window.lookup_action(shortcut(style).action))
            .and_then(|action| action.downcast::<gio::SimpleAction>().ok())
        {
            action.set_enabled(keys);
        }
    }
}

/// Turns `style` on or off for the target, recording the restyle. An open
/// editor whose every run was restyled stays open, redrawn in the new face;
/// one with only some restyled closes, leaving its block selected.
pub(crate) fn toggle(viewer: &Viewer, style: Style) {
    if let Some(refusal) = viewer.content_edit_refusal() {
        viewer.refuse(&refusal);
        update(viewer);
        return;
    }
    let outcome = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        record(session, style)
    };
    match outcome {
        Ok(Some(Recorded { restyle, close })) => {
            // Its text is the text it opened with, so the commit `select`
            // starts with closes it without recording anything.
            if let Some(Close {
                page_index,
                run,
                block,
            }) = close
            {
                block::select(viewer, page_index, run, block);
            }
            // The refresh drops the selected block; it is selected again
            // when the refresh lands, so the next toggle stacks on this one.
            if let Some(session) = viewer.state.borrow().session.as_ref() {
                viewer.style_toggles.reselect.remember(session);
            }
            if let Some((provider, css)) = restyle {
                provider.load_from_data(&css);
                editor::refit(viewer);
            }
            refresh_preview(viewer, tr("edit-text-restyled"));
        }
        Ok(None) => {}
        Err(error) => viewer.refuse(&error),
    }
    update(viewer);
}

/// The CSS that redraws an open editor after a restyle, when its face
/// changed.
type EditorRestyle = Option<(gtk::CssProvider, String)>;

/// The open editor a restyle of only some of its runs closes, and the block
/// left selected in its place.
struct Close {
    page_index: usize,
    run: TextRun,
    block: Vec<TextRun>,
}

/// What a recorded press leaves for the widgets to do.
struct Recorded {
    restyle: EditorRestyle,
    close: Option<Close>,
}

/// Records the press on `session`: `Ok(None)` when there was nothing to do.
fn record(session: &mut DocumentSession, style: Style) -> Result<Option<Recorded>, String> {
    let Some(target) = target_runs(session) else {
        return Ok(None);
    };
    if let Some(locked) = lock_refusal(session, &target) {
        return Err(locked);
    }
    let Target { runs, scope } = target;
    match scope {
        Scope::NoWholeRun => return Err(tr("edit-style-select-whole-run")),
        Scope::TextEdited => return Err(tr("edit-style-commit-edit-first")),
        _ => {}
    }
    let states = model::run_states(session, &runs).ok_or_else(|| tr("edit-style-unavailable"))?;
    let Some(command) = model::command(&states, style).map_err(tr)? else {
        return Ok(None);
    };
    let face = model::pressed(&states, style);
    if matches!(command, pdf_document::Command::Batch(_)) {
        command::record_batch(session, Some(command))?;
    } else {
        command::record(session, command)?;
    }
    // Only a restyle of every run changes the face the editor shows.
    let restyle = (scope == Scope::Editor)
        .then(|| {
            session
                .content_editor
                .as_mut()?
                .camouflage
                .as_mut()?
                .restyle_face(face.bold, face.italic)
        })
        .flatten();
    let close = (scope == Scope::EditorSelection)
        .then_some(session.content_editor.as_ref())
        .flatten()
        .map(|editor| Close {
            page_index: editor.page_index,
            run: editor.run.clone(),
            block: editor.block.clone(),
        });
    Ok(Some(Recorded { restyle, close }))
}

#[cfg(test)]
mod tests;

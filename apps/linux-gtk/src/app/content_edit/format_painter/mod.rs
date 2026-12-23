//! The format of one text given to another (#972): "Copy format" on the Edit
//! page's text card, and Ctrl+Alt+C and Ctrl+Alt+V.
//!
//! The button copies the format of the selected text ([`CopiedFormat`]) and
//! arms the painter: the next press on a text, on any page of the document,
//! gives it the format, selects it and lets go. Which text that is is told as
//! for a click, a whole block or a line on its own. A press where there is no
//! text, or on one that cannot take the format, changes nothing and leaves it
//! armed, as an armed insert stays until it is let go of: with the button
//! again, with Escape, or by doing something else ([`release`]).
//!
//! The keys do the two halves one at a time and arm nothing. The format is
//! the window's, not the document's, so it can be given to text in another
//! tab; the armed painter is of the document it was armed in.
//!
//! Giving it is one undo step, whatever changes, and goes to all of the
//! selected text. The core records it whole or not at all
//! (`pdf_save::record_text_format`).

mod copied;
#[cfg(test)]
mod tests;

use gtk::prelude::*;
use gtk::{gio, Label, ToggleButton};
use pdf_document::{Command, TextRun};
use pdf_edit::TextStyleRefusal;

use crate::app::annotations::{self, release_focus};
use crate::app::i18n::{tr, tr_args};
use crate::app::shortcuts::{self, Shortcut, COPY_FORMAT, PASTE_FORMAT};
use crate::app::state::{DocumentSession, Viewer, ViewerState};
use crate::app::{selection, update_content_edit_controls};

use super::{block, command, groups, hover, locks, style_toggles, text_look};
use copied::CopiedFormat;

/// What the window keeps of it.
#[derive(Default)]
pub(crate) struct Painter {
    copied: Option<CopiedFormat>,
    /// The `session_id` of the document it is armed in. That id moves on with
    /// every other document that comes to the front, and with it the painter
    /// is let go of.
    armed_in: Option<u64>,
    /// The press on the page was taken away from the pointer, by a scroll that
    /// began with it.
    press_lost: bool,
    /// The click that gave the format, whose second press is no double click
    /// on the text.
    click_spent: bool,
}

/// Whether the next press on a page gives a text the copied format.
pub(crate) fn is_armed(state: &ViewerState) -> bool {
    state.session.is_some() && state.format_painter.armed_in == Some(state.session_id)
}

/// Whether it is armed, asked before the document it is armed in is installed
/// again as a new session: after a save, or with other pages.
pub(crate) fn hold(viewer: &Viewer) -> bool {
    is_armed(&viewer.state.borrow())
}

/// Arms it again in that same document, when it was `held`.
pub(crate) fn carry_over(viewer: &Viewer, held: bool) {
    if !held {
        return;
    }
    {
        let mut state = viewer.state.borrow_mut();
        state.format_painter.armed_in = Some(state.session_id);
    }
    update_content_edit_controls(viewer);
}

/// A press on the page begins. Returns whether it is the painter's.
pub(super) fn press_begins(viewer: &Viewer) -> bool {
    let mut state = viewer.state.borrow_mut();
    state.format_painter.press_lost = false;
    is_armed(&state)
}

/// The press on the page is another's now; its end is not a release.
pub(crate) fn lose_press(viewer: &Viewer) {
    viewer.state.borrow_mut().format_painter.press_lost = true;
}

/// A click sequence on the page begins.
pub(super) fn clicks_begin(viewer: &Viewer) {
    viewer.state.borrow_mut().format_painter.click_spent = false;
}

/// Whether the click sequence there is has given the format to a text.
pub(super) fn click_is_spent(viewer: &Viewer) -> bool {
    viewer.state.borrow().format_painter.click_spent
}

/// Whether a press on the page in content-edit mode is for something armed
/// and not for what lies there.
pub(super) fn press_is_taken(state: &ViewerState) -> bool {
    state.content_insert_mode.is_some() || is_armed(state)
}

/// The button, insensitive. A word, as those of the alignment: the shell has
/// no icon for this.
pub(super) fn build() -> ToggleButton {
    let button = ToggleButton::with_label(&tr("edit-format-copy"));
    button.add_css_class("edit-tile");
    button.add_css_class("edit-copy-format");
    if let Some(label) = button.child().and_downcast::<Label>() {
        // Cut short rather than widen the panel.
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    }
    button.set_tooltip_text(Some(&tooltip()));
    button.update_property(&[gtk::accessible::Property::Label(&tr("edit-format-copy"))]);
    // The page keeps its keys, and an open editor its cursor.
    button.set_focus_on_click(false);
    button.set_sensitive(false);
    button
}

fn tooltip() -> String {
    shortcuts::tooltip_for("edit-format-copy-tooltip", COPY_FORMAT)
}

/// Wires the button and registers the two window shortcuts.
pub(crate) fn connect(
    application: &gtk::Application,
    window: &gtk::ApplicationWindow,
    viewer: &Viewer,
) {
    viewer.copy_format.connect_clicked({
        let viewer = viewer.clone();
        move |_| {
            // Bound first: both arms borrow the state again.
            let armed = is_armed(&viewer.state.borrow());
            if armed {
                disarm(&viewer);
            } else {
                arm(&viewer);
            }
        }
    });
    type Act = fn(&Viewer);
    let keys: [(Shortcut, Act); 2] = [
        (COPY_FORMAT, |viewer| {
            if copy(viewer) {
                viewer.info(&with_keys("edit-format-copied", PASTE_FORMAT));
            }
        }),
        (PASTE_FORMAT, |viewer| {
            give(viewer);
        }),
    ];
    for (shortcut, act) in keys {
        let action = gio::SimpleAction::new(shortcut.action, None);
        action.set_enabled(false);
        action.connect_activate({
            let viewer = viewer.clone();
            move |_, _| act(&viewer)
        });
        window.add_action(&action);
        shortcut.install(application);
    }
    // Whether a key may fire follows the focus, as for bold.
    window.connect_focus_widget_notify({
        let viewer = viewer.clone();
        move |_| update(&viewer)
    });
}

/// `key`'s message, naming the keys of `shortcut`.
fn with_keys(key: &str, shortcut: Shortcut) -> String {
    let keys = shortcuts::accel_label(shortcut.accel).unwrap_or_default();
    tr_args(key, &[("keys", keys.into())])
}

/// Shows on the button whether it is armed, and offers it and the keys while
/// there is text to copy from. Run by every update of the page's controls, so
/// it asks the page nothing. A text field other than the content editor keeps
/// the keys.
pub(crate) fn update(viewer: &Viewer) {
    let (armed, has_text, editing, refusal) = {
        let state = viewer.state.borrow();
        let armed = is_armed(&state);
        let session = state.session.as_ref();
        let refused = session.and_then(|session| session.content_edit_access.refusal());
        let has_text = refused.is_none()
            && state.content_edit_mode
            && session.is_some_and(|session| text_look::target(session).is_some());
        let editing = session.is_some_and(|session| session.content_editor.is_some());
        let no_text = session
            .is_some_and(|_| !has_text)
            .then(|| tr("edit-format-no-text"));
        (armed, has_text, editing, refused.or(no_text))
    };
    let button = &viewer.copy_format;
    let open = armed || has_text;
    if !open {
        release_focus(button.upcast_ref());
    }
    button.set_active(armed);
    button.set_sensitive(open);
    let refusal = refusal.filter(|_| !open);
    button.set_tooltip_text(Some(&shortcuts::tooltip_with(
        tooltip(),
        refusal.as_deref(),
    )));
    let keys = has_text && (editing || !annotations::text_input_has_focus(viewer));
    for shortcut in [COPY_FORMAT, PASTE_FORMAT] {
        let action = viewer
            .window()
            .and_then(|window| window.lookup_action(shortcut.action))
            .and_then(|action| action.downcast::<gio::SimpleAction>().ok());
        if let Some(action) = action {
            action.set_enabled(keys);
        }
    }
}

/// Copies the format of the selected text and waits for the text to give it
/// to.
fn arm(viewer: &Viewer) {
    if !copy(viewer) {
        // The press moved the button.
        return update(viewer);
    }
    // One thing waits for the next press; the text stays selected, so that
    // the reader sees what was copied. An editor it was read from is closed:
    // it has the text it opened with, so nothing is recorded.
    let edited = {
        let state = viewer.state.borrow();
        let session = state.session.as_ref();
        let editor = session.and_then(|session| session.content_editor.as_ref());
        editor.map(|editor| (editor.page_index, editor.run.clone(), editor.block.clone()))
    };
    if let Some((page_index, run, runs)) = edited {
        block::select(viewer, page_index, run, runs);
    }
    if viewer.state.borrow().content_insert_mode.is_some() {
        super::set_insert_mode(viewer, None);
    }
    {
        let mut state = viewer.state.borrow_mut();
        state.format_painter.armed_in = Some(state.session_id);
    }
    hover::clear(viewer);
    viewer.info(&tr("edit-format-armed"));
    update_content_edit_controls(viewer);
    selection::redraw(viewer);
}

/// Lets go of the armed painter and says so. The format stays copied.
pub(crate) fn disarm(viewer: &Viewer) {
    if release(viewer) {
        viewer.info(&tr("edit-mode-armed"));
    }
}

/// Lets go of the armed painter, if it is armed, for something else that
/// takes the page or replaces it.
pub(super) fn release(viewer: &Viewer) -> bool {
    let armed = {
        let mut state = viewer.state.borrow_mut();
        let armed = is_armed(&state);
        state.format_painter.armed_in = None;
        armed
    };
    if armed {
        update_content_edit_controls(viewer);
        selection::redraw(viewer);
    }
    armed
}

/// Copies the format of the selected or open text. Returns whether it did; a
/// refusal is said. A value still being typed for the text is its own first.
fn copy(viewer: &Viewer) -> bool {
    if !text_look::commit_fields(viewer) {
        return false;
    }
    let copied = {
        let state = viewer.state.borrow();
        match state.session.as_ref() {
            Some(session) => read(viewer, session),
            None => return false,
        }
    };
    match copied {
        Ok(copied) => {
            viewer.state.borrow_mut().format_painter.copied = Some(copied);
            true
        }
        Err(reason) => {
            viewer.refuse(&reason);
            false
        }
    }
}

/// Only reads, so what is locked can be copied from.
fn read(viewer: &Viewer, session: &DocumentSession) -> Result<CopiedFormat, String> {
    let editor = session.content_editor.as_ref();
    if editor.is_some_and(|editor| editor.field.text() != editor.run.text) {
        return Err(tr("edit-format-editing"));
    }
    let (_, look, states) = looks(viewer, session)?;
    CopiedFormat::of(&look, &states).ok_or_else(|| tr("edit-format-mixed"))
}

type Looks = (Vec<TextRun>, text_look::Look, Vec<style_toggles::RunState>);

/// The runs of the selected or open text and what they look like.
fn looks(viewer: &Viewer, session: &DocumentSession) -> Result<Looks, String> {
    let members = text_look::target(session).ok_or_else(|| tr("edit-format-no-text"))?;
    let look = viewer.edit_panel.inspector.text_look(session, &members);
    let states = style_toggles::run_states(session, &members.runs);
    look.zip(states)
        .map(|(look, states)| (members.runs, look, states))
        .ok_or_else(|| tr("edit-style-unavailable"))
}

/// A press at `point` (PDF page space) while the painter is armed: selects the
/// text there, gives it the format and lets go.
pub(super) fn press(viewer: &Viewer, page_index: usize, point: (f64, f64)) {
    if viewer.state.borrow().format_painter.press_lost {
        return;
    }
    if let Some(refusal) = viewer.content_edit_refusal() {
        viewer.refuse(&refusal);
        return;
    }
    if let Some(locked) = block::lock_at(viewer, page_index, point) {
        viewer.refuse(&locked);
        return;
    }
    let found = match block::text_block_at(viewer, page_index, point) {
        block::TextHit::Block(run, runs) => Some((run, runs)),
        // The border band round a block is the block's, as for a click.
        block::TextHit::Miss => hover::banded_block(viewer, page_index, point),
        block::TextHit::Unreadable(error) => {
            viewer.refuse(&error);
            return;
        }
        block::TextHit::Unavailable => None,
    };
    let Some((run, runs)) = found else {
        viewer.refuse(&tr("edit-no-text-there"));
        return;
    };
    block::select(viewer, page_index, run, runs);
    let given = give(viewer);
    if given {
        viewer.state.borrow_mut().format_painter.click_spent = true;
        release(viewer);
    }
    // Text of a group is given the format on its own, and is selected as a
    // click on it leaves it: with the group.
    if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
        groups::promote(session);
    }
    update_content_edit_controls(viewer);
    selection::redraw(viewer);
}

/// Gives the copied format to the selected text, as one undo step. Returns
/// whether the text has it now; a refusal is said.
fn give(viewer: &Viewer) -> bool {
    if let Some(refusal) = viewer.content_edit_refusal() {
        viewer.refuse(&refusal);
        return false;
    }
    let plan = {
        let state = viewer.state.borrow();
        match (state.session.as_ref(), &state.format_painter.copied) {
            (None, _) => return false,
            (_, None) => Err(with_keys("edit-format-none", COPY_FORMAT)),
            (Some(session), Some(copied)) => plan(viewer, session, copied),
        }
    };
    match plan {
        Ok((runs, Some(command))) => {
            text_look::record_keeping(viewer, &runs, "edit-format-done", |session| {
                command::record_text_format(session, command).map_err(|failure| match failure {
                    Ok(refusal) => tr(refusal_key(refusal)),
                    Err(message) => message,
                })
            })
        }
        Ok((_, None)) => {
            viewer.info(&tr("edit-format-same"));
            true
        }
        Err(reason) => {
            viewer.refuse(&reason);
            false
        }
    }
}

/// The text that `copied` goes to, and the edit that gives it to it.
fn plan(
    viewer: &Viewer,
    session: &DocumentSession,
    copied: &CopiedFormat,
) -> Result<(Vec<TextRun>, Option<Command>), String> {
    if session.content_editor.is_some() {
        return Err(tr("edit-text-look-editing"));
    }
    if let Some(locked) = locks::selected_refusal(session) {
        return Err(locked);
    }
    let (runs, look, states) = looks(viewer, session)?;
    let command = copied.onto(&look, &states).map_err(tr)?;
    Ok((runs, command))
}

/// Why the text does not take the format. The two that are about the value
/// say it of a field elsewhere, and there is none here.
fn refusal_key(refusal: TextStyleRefusal) -> &'static str {
    match refusal {
        TextStyleRefusal::SizeOutOfRange => "edit-format-size-out-of-range",
        TextStyleRefusal::LetterSpacingOutOfRange => "edit-format-letters-out-of-range",
        other => text_look::refusal_key(other),
    }
}

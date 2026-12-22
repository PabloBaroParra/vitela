//! The Lock command: one toggle, with one key, one menu entry and one
//! button. It unlocks the selection when any of it is locked, so that
//! "unlock it first" is always one press away, and locks it otherwise.

use gtk::gio;
use gtk::prelude::*;

use super::is_locked;
use crate::app::content_edit::groups::units;
use crate::app::content_edit::image::pending_content;
use crate::app::content_edit::tracked::{all_of, keys, note_edits, page_of, shows};
use crate::app::content_edit::{clipboard, hover, mode_is_active, multi};
use crate::app::context_menu::Entry;
use crate::app::i18n::{tr, tr_args};
use crate::app::shortcuts;
use crate::app::state::{DocumentSession, Viewer};

/// Said when the selection is not what the page shows any more.
pub(crate) const CHANGED: &str = "lock-selection-changed";

/// What the toggle does to the selection as it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Lock,
    Unlock,
}

impl Act {
    /// The message naming it in menus and on its button.
    pub(crate) fn label_key(self) -> &'static str {
        match self {
            Self::Lock => "lock-lock",
            Self::Unlock => "lock-unlock",
        }
    }

    /// Its button's tooltip: name and key.
    pub(crate) fn tooltip(self) -> String {
        shortcuts::tooltip_for(self.label_key(), shortcuts::LOCK)
    }
}

/// What the toggle offers: Unlock when anything selected is locked, Lock
/// when nothing is. `None` when nothing is selected, or while a retype box
/// owns the page.
pub(crate) fn offered(session: &DocumentSession) -> Option<Act> {
    if session.content_editor.is_some() || !clipboard::anything_selected(session) {
        return None;
    }
    if !session.content_tracked.has_locks() {
        return Some(Act::Lock);
    }
    let (_, members) = clipboard::current_selection(session)?;
    Some(if is_locked(session, &members) {
        Act::Unlock
    } else {
        Act::Lock
    })
}

/// Locks or unlocks the selection, which stays as it is, and says what was
/// done. Nothing is recorded: the document has not changed.
pub(crate) fn toggle(viewer: &Viewer) {
    if !mode_is_active(viewer) {
        return;
    }
    let done = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        // What the last edits added has to be known before it is locked.
        note_edits(session);
        let Some(act) = offered(session) else {
            return;
        };
        match act {
            Act::Lock => lock(session).map(|count| ("lock-locked", count)),
            Act::Unlock => unlock(session).map(|count| ("lock-unlocked", count)),
        }
    };
    match done {
        Some((key, count)) => viewer.info(&tr_args(key, &[("count", count.into())])),
        None => viewer.refuse(&tr(CHANGED)),
    }
    multi::selection_changed(viewer);
    // The pointer may rest on it, with the cursor that said it would move.
    hover::restore_soon(viewer);
}

/// Locks every selected item, and answers how many there are. `None` when
/// the page does not show them as they are held: a lock on an id that names
/// nothing, or something else, would hold nothing the reader sees.
fn lock(session: &mut DocumentSession) -> Option<usize> {
    let (page_index, members) = clipboard::current_selection(session)?;
    let page = page_of(&members)?;
    let read = session.pages.get(page_index)?.content.as_ref();
    let shown = read.is_some_and(|content| shows(content, &members))
        // Not read again yet since the last edit.
        || pending_content(session, page).is_some_and(|content| shows(&content, &members));
    if !shown {
        return None;
    }
    let items: Vec<_> = units(&members, &[])
        .iter()
        .map(|unit| unit.items().collect())
        .collect();
    let count = session.content_tracked.lock(page, &items);
    (count > 0).then_some(count)
}

/// Unlocks what is selected, and answers how many of its items were locked.
fn unlock(session: &mut DocumentSession) -> Option<usize> {
    let (_, members) = clipboard::current_selection(session)?;
    let page = page_of(&members)?;
    let log = &session.document_model.as_ref()?.pending_edits;
    // A group is locked by any of its items, one that is gone from the
    // selection included.
    let mut items = session
        .content_tracked
        .with_groups(page, log, keys(&members));
    // Nor can a line be selected that the page does not show just now, one a
    // redone retype removed. Left locked, it would come back so.
    let rest = session.content_tracked.locked_with(page, &items);
    if !rest.is_empty() {
        if let Some(content) = pending_content(session, page) {
            let on_page = keys(&all_of(&content));
            items.extend(rest.difference(&on_page));
        }
    }
    let count = session.content_tracked.unlock(page, &items);
    (count > 0).then_some(count)
}

/// The menu's entry for `act`. `guard` wraps a command so it runs only on
/// the selection the menu was opened over.
pub(crate) fn entry(act: Act, guard: impl Fn(Box<dyn Fn(&Viewer)>) -> Box<dyn Fn()>) -> Entry {
    Entry::new(tr(act.label_key()), guard(Box::new(toggle))).shortcut(shortcuts::LOCK)
}

pub(crate) fn new_action() -> gio::SimpleAction {
    gio::SimpleAction::new(shortcuts::LOCK.action, None)
}

/// Wires the key to the selection.
pub(crate) fn connect_shortcut(
    application: &gtk::Application,
    window: &gtk::ApplicationWindow,
    viewer: &Viewer,
) {
    let action = &viewer.annotation_buttons.lock_action;
    action.set_enabled(false);
    action.connect_activate({
        let viewer = viewer.clone();
        move |_, _| toggle(&viewer)
    });
    window.add_action(action);
    shortcuts::LOCK.install(application);
}

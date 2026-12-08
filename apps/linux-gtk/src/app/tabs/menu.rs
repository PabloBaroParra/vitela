//! A tab's right-click menu: Save, Close and Close other tabs.
//!
//! Each entry is a door that already exists. Save brings the tab forward
//! (the switch a click on it makes, refused the same way) and then runs what
//! Ctrl+S runs; Close is the tab's close button; Close other tabs closes the
//! rest one at a time through the same close, asking about each unsaved one
//! in turn — see [`super::close::close_others`].

use super::close::{close_others, close_tab};
use super::{activate_then, session_of, Arrival, TabId};
use crate::app::context_menu::{self, Entry, Sections};
use crate::app::i18n::tr;
use crate::app::shortcuts;
use crate::app::state::Viewer;

/// Wires `tab`'s menu: the secondary button anywhere on it, and the Menu key
/// or Shift+F10 while its buttons have the focus.
pub(super) fn connect(tab: &gtk::Box, viewer: &Viewer, id: TabId) {
    context_menu::on_secondary_click(tab, {
        let viewer = viewer.clone();
        move |tab, x, y| {
            context_menu::popup(tab, (x, y), entries(&viewer, id));
        }
    });
    context_menu::on_menu_key(tab, {
        let viewer = viewer.clone();
        move |tab| {
            context_menu::popup(tab, context_menu::middle_of(tab), entries(&viewer, id)).is_some()
        }
    });
}

/// The menu for tab `id`, as things stand when it opens.
///
/// The keys are shown only on the active tab's menu: Ctrl+S and Ctrl+W act
/// on the document on screen, so beside a background tab they would name a
/// key that does something else.
pub(super) fn entries(viewer: &Viewer, id: TabId) -> Sections {
    let (active, dirty, others) = {
        let state = viewer.state.borrow();
        let tabs = viewer.tabs.borrow();
        let active = tabs.list.active() == Some(id);
        let dirty = session_of(state.session.as_ref(), &tabs, id)
            .is_some_and(|session| session.unsaved_to_disk);
        let others = tabs.list.ids().iter().any(|other| *other != id);
        (active, dirty, others)
    };
    let with_key = |entry: Entry, shortcut| {
        if active {
            entry.shortcut(shortcut)
        } else {
            entry
        }
    };

    let save = with_key(
        Entry::new(tr("editor-save"), {
            let viewer = viewer.clone();
            move || save_tab(&viewer, id)
        }),
        shortcuts::SAVE,
    )
    .enabled(dirty);
    let close = with_key(
        Entry::new(tr("tabs-menu-close"), {
            let viewer = viewer.clone();
            move || {
                if let Some(window) = viewer.window() {
                    close_tab(&window, &viewer, id);
                }
            }
        }),
        shortcuts::CLOSE_TAB,
    );
    let close_rest = Entry::new(tr("tabs-menu-close-others"), {
        let viewer = viewer.clone();
        move || {
            if let Some(window) = viewer.window() {
                close_others(&window, &viewer, id);
            }
        }
    })
    .enabled(others);
    vec![vec![save], vec![close, close_rest]]
}

/// Brings tab `id` forward, as a click on it does, then saves it as Ctrl+S
/// does. A refused switch is said on the status line, and nothing is saved.
fn save_tab(viewer: &Viewer, id: TabId) {
    let activated = activate_then(
        viewer,
        id,
        Arrival::Strip,
        Box::new(|viewer: &Viewer| {
            if let Some(window) = viewer.window() {
                crate::app::write::save(&window, viewer);
            }
        }),
    );
    if let Err(reason) = activated {
        viewer.refuse(&reason);
    }
}

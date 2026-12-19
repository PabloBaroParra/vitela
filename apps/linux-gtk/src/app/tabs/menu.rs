//! A tab's right-click menu: Save; Close, Close other tabs and Close tabs to
//! the right; Reveal in file manager and Copy file path.
//!
//! Each entry is a door that already exists. Save brings the tab forward
//! (the switch a click on it makes, refused the same way) and then runs what
//! Ctrl+S runs; Close is the tab's close button; Close other tabs and Close
//! tabs to the right close theirs one at a time through the same close,
//! asking about each unsaved one in turn — see [`super::close::close_tabs`].
//! Reveal and Copy file path act on the tab's file without bringing it
//! forward — see [`super::reveal`].
//!
//! Not here, each waiting on its own item rather than shown dead: a second
//! view of the same document (a tab owns its whole session, which is moved
//! out of the window when it is parked), and detaching a tab into a window
//! of its own (the app has one window).

use std::path::PathBuf;

use super::close::{close_others, close_tab, close_to_the_right};
use super::reveal::{copy_path, reveal};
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
    let (active, dirty, others, right, path) = {
        let state = viewer.state.borrow();
        let tabs = viewer.tabs.borrow();
        let active = tabs.list.active() == Some(id);
        let session = session_of(state.session.as_ref(), &tabs, id);
        let dirty = session.is_some_and(|session| session.unsaved_to_disk);
        let path = session.and_then(|session| session.origin_path.clone());
        let ids = tabs.list.ids();
        let others = ids.iter().any(|other| *other != id);
        let right = ids
            .iter()
            .skip_while(|other| **other != id)
            .nth(1)
            .is_some();
        (active, dirty, others, right, path)
    };
    let with_key = |entry: Entry, shortcut| {
        if active {
            entry.shortcut(shortcut)
        } else {
            entry
        }
    };
    let on_window = |act: fn(&gtk::ApplicationWindow, &Viewer, TabId)| {
        let viewer = viewer.clone();
        move || {
            if let Some(window) = viewer.window() {
                act(&window, &viewer, id);
            }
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
        Entry::new(tr("tabs-menu-close"), on_window(close_tab)),
        shortcuts::CLOSE_TAB,
    );
    let close_rest = Entry::new(tr("tabs-menu-close-others"), on_window(close_others))
        .refused((!others).then(|| tr("tabs-menu-no-other-tabs")));
    let close_right = Entry::new(tr("tabs-menu-close-right"), on_window(close_to_the_right))
        .refused((!right).then(|| tr("tabs-menu-no-tabs-right")));

    let file_refusal = path.is_none().then(|| tr("tabs-menu-no-file"));
    let reveal_refusal = file_refusal.clone().or_else(|| {
        path.as_ref()
            .filter(|path| !path.exists())
            .map(|_| tr("tabs-menu-file-missing"))
    });
    let with_path = |act: fn(&Viewer, &std::path::Path)| {
        let viewer = viewer.clone();
        let path: Option<PathBuf> = path.clone();
        move || {
            if let Some(path) = path.as_deref() {
                act(&viewer, path);
            }
        }
    };
    let reveal_file = Entry::new(tr("tabs-menu-reveal"), with_path(reveal)).refused(reveal_refusal);
    let copy_file_path =
        Entry::new(tr("tabs-menu-copy-path"), with_path(copy_path)).refused(file_refusal);

    vec![
        vec![save],
        vec![close, close_rest, close_right],
        vec![reveal_file, copy_file_path],
    ]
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

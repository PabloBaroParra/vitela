//! The Group and Ungroup commands: what they do to the selection, the keys,
//! and why they are greyed.
//!
//! The menu, the inspector and the keys all run [`run`] and read
//! [`refusals`], so they agree on when each is offered and say the same.

use gtk::gio;
use gtk::prelude::*;

use super::{partition, units};
use crate::app::content_edit::tracked::{keys, note_edits, page_of};
use crate::app::content_edit::{clipboard, locks, mode_is_active, multi};
use crate::app::context_menu::Entry;
use crate::app::i18n::{tr, tr_args};
use crate::app::shortcuts::{self, Shortcut};
use crate::app::state::{DocumentSession, Viewer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Group,
    Ungroup,
}

const NEEDS_ITEMS: &str = "group-needs-items";
const ALREADY: &str = "group-already";
const NOTHING_GROUPED: &str = "group-nothing-grouped";
/// Groups are left as they are while anything in them is locked.
const LOCKED: &str = "group-locked";

impl Act {
    pub(crate) const ALL: [Self; 2] = [Self::Group, Self::Ungroup];

    pub(crate) fn shortcut(self) -> Shortcut {
        match self {
            Self::Group => shortcuts::GROUP,
            Self::Ungroup => shortcuts::UNGROUP,
        }
    }

    /// The message naming it in menus, on buttons and in the shortcuts
    /// window.
    pub(crate) fn label_key(self) -> &'static str {
        match self {
            Self::Group => "group-group",
            Self::Ungroup => "group-ungroup",
        }
    }

    /// Its button's tooltip: name and key, and why it is greyed when it is.
    pub(crate) fn tooltip(self, refusal: Option<&str>) -> String {
        let named = shortcuts::tooltip_for(self.label_key(), self.shortcut());
        shortcuts::tooltip_with(named, refusal.map(tr).as_deref())
    }
}

/// The message saying why each of [`Act::ALL`] has nothing to do, or `None`
/// for one that does. `None` for both when nothing is selected, or while a
/// retype box owns the page.
pub(crate) fn refusals(session: &DocumentSession) -> Option<[Option<&'static str>; 2]> {
    if session.content_editor.is_some() {
        return None;
    }
    let (_, members) = clipboard::current_selection(session)?;
    let groups = partition(session, &members);
    let group = if multi::item_count(&members) < 2 || !members.is_on_one_page() {
        Some(NEEDS_ITEMS)
    } else if !groups.is_empty() && units(&members, &groups).len() == 1 {
        Some(ALREADY)
    } else {
        None
    };
    let ungroup = groups.is_empty().then_some(NOTHING_GROUPED);
    let locked = locks::is_locked(session, &members).then_some(LOCKED);
    Some([group.or(locked), ungroup.or(locked)])
}

/// Groups or ungroups the selection, which stays as it is, or says why not.
/// Nothing is recorded: the document has not changed.
pub(crate) fn run(viewer: &Viewer, act: Act) {
    if !mode_is_active(viewer) {
        return;
    }
    let result = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        // What the last edits added has to be known before it is grouped.
        note_edits(session);
        let Some([group, ungroup]) = refusals(session) else {
            return;
        };
        let Some((_, members)) = clipboard::current_selection(session) else {
            return;
        };
        let refusal = match act {
            Act::Group => group,
            Act::Ungroup => ungroup,
        };
        let Some(page) = page_of(&members) else {
            return;
        };
        match (refusal, act) {
            (Some(key), _) => Err(tr(key)),
            (None, Act::Group) => {
                session.content_tracked.group(page, &keys(&members));
                let count = multi::item_count(&members);
                Ok(tr_args("group-grouped", &[("count", count.into())]))
            }
            (None, Act::Ungroup) => {
                session.content_tracked.ungroup(page, &keys(&members));
                Ok(tr("group-ungrouped"))
            }
        }
    };
    match result {
        Ok(done) => viewer.info(&done),
        Err(reason) => viewer.refuse(&reason),
    }
    multi::selection_changed(viewer);
}

/// The menu's entries for [`Act::ALL`], each greyed with its reason in
/// `refusals`. `guard` wraps a command so it runs only on the selection the
/// menu was opened over.
pub(crate) fn entries(
    refusals: [Option<&'static str>; 2],
    guard: impl Fn(Box<dyn Fn(&Viewer)>) -> Box<dyn Fn()>,
) -> Vec<Entry> {
    let commands = Act::ALL.into_iter().zip(refusals);
    commands
        .map(|(act, refused)| {
            let run = guard(Box::new(move |viewer| run(viewer, act)));
            Entry::new(tr(act.label_key()), run)
                .shortcut(act.shortcut())
                .refused(refused.map(tr))
        })
        .collect()
}

/// The window action of each of [`Act::ALL`].
pub(crate) fn new_actions() -> [gio::SimpleAction; 2] {
    Act::ALL.map(|act| gio::SimpleAction::new(act.shortcut().action, None))
}

/// Wires the two keys to the selection.
pub(crate) fn connect_shortcuts(
    application: &gtk::Application,
    window: &gtk::ApplicationWindow,
    viewer: &Viewer,
) {
    for (act, action) in Act::ALL
        .into_iter()
        .zip(&viewer.annotation_buttons.group_actions)
    {
        action.set_enabled(false);
        action.connect_activate({
            let viewer = viewer.clone();
            move |_, _| run(&viewer, act)
        });
        window.add_action(action);
        act.shortcut().install(application);
    }
}

/// Every message this module may say.
#[cfg(test)]
pub(crate) const MESSAGE_KEYS: [&str; 9] = [
    "group-title",
    "group-group",
    "group-ungroup",
    "group-grouped",
    "group-ungrouped",
    NEEDS_ITEMS,
    ALREADY,
    NOTHING_GROUPED,
    LOCKED,
];

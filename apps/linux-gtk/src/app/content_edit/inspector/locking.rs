//! The Lock row of the Edit PDF inspector (issue #942): one button that
//! unlocks the selection when anything in it is locked, and locks it
//! otherwise.

use gtk::prelude::*;
use gtk::{Box as GtkBox, Button, Label, Orientation};

use crate::app::content_edit::locks::act::{self, Act};
use crate::app::i18n::tr;
use crate::app::state::Viewer;

/// Shown whenever something is selected and no retype box is open.
#[derive(Clone)]
pub(crate) struct LockingRow {
    pub(crate) root: GtkBox,
    pub(crate) button: Button,
}

impl LockingRow {
    pub(crate) fn build() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 2);
        root.set_visible(false);
        let caption = Label::new(Some(&tr("lock-title")));
        caption.set_xalign(0.0);
        caption.add_css_class("edit-hint");
        root.append(&caption);
        let button = Button::new();
        root.append(&button);
        let row = Self { root, button };
        row.name(Act::Lock);
        row
    }

    pub(super) fn show(&self, offered: Option<Act>) {
        self.root.set_visible(offered.is_some());
        if let Some(act) = offered {
            self.name(act);
        }
    }

    fn name(&self, act: Act) {
        self.button.set_label(&tr(act.label_key()));
        self.button.set_tooltip_text(Some(&act.tooltip()));
    }
}

pub(super) fn connect(viewer: &Viewer) {
    viewer.edit_panel.inspector.locking.button.connect_clicked({
        let viewer = viewer.clone();
        move |_| act::toggle(&viewer)
    });
}

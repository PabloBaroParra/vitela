//! The inspector's Group row (#940): Group and Ungroup for the selection,
//! each greyed with its reason (`content_edit::groups`).

use gtk::prelude::*;
use gtk::{Box as GtkBox, Button, Label, Orientation};

use crate::app::content_edit::groups::act::{self, Act};
use crate::app::i18n::tr;
use crate::app::state::Viewer;

#[derive(Clone)]
pub(crate) struct GroupingRow {
    pub(crate) root: GtkBox,
    buttons: [Button; 2],
}

impl GroupingRow {
    pub(crate) fn build() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 2);
        root.set_visible(false);
        let caption = Label::new(Some(&tr("group-title")));
        caption.set_xalign(0.0);
        caption.add_css_class("edit-hint");
        root.append(&caption);
        let row = GtkBox::new(Orientation::Horizontal, 2);
        row.set_homogeneous(true);
        row.update_property(&[gtk::accessible::Property::Label(&tr("group-title"))]);
        let buttons = Act::ALL.map(|act| {
            let button = Button::with_label(&tr(act.label_key()));
            // So the narrowest tools panel still fits both.
            if let Some(label) = button.child().and_downcast::<Label>() {
                label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            }
            button.set_tooltip_text(Some(&act.tooltip(None)));
            row.append(&button);
            button
        });
        root.append(&row);
        Self { root, buttons }
    }

    #[cfg(test)]
    pub(crate) fn button(&self, act: Act) -> &Button {
        &self.buttons[act as usize]
    }

    /// `None` hides the row; otherwise it shows, each button greyed with its
    /// reason when it has one.
    pub(super) fn show(&self, refusals: Option<[Option<&'static str>; 2]>) {
        self.root.set_visible(refusals.is_some());
        let refusals = refusals.unwrap_or_default();
        for ((button, refused), act) in self.buttons.iter().zip(refusals).zip(Act::ALL) {
            button.set_sensitive(refused.is_none());
            button.set_tooltip_text(Some(&act.tooltip(refused)));
        }
    }
}

pub(super) fn connect(viewer: &Viewer) {
    let row = &viewer.edit_panel.inspector.grouping;
    for (button, act) in row.buttons.iter().zip(Act::ALL) {
        button.connect_clicked({
            let viewer = viewer.clone();
            move |_| act::run(&viewer, act)
        });
    }
}

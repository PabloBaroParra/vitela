//! The inspector's Mirror row (#946): the selected images and shapes turned
//! over left to right or top to bottom, both greyed with the reason when
//! they cannot be (`content_edit::offers`).
//!
//! Text buttons, as the Order row's under it: they fit the narrowest tools
//! panel and need no new icon.

use gtk::prelude::*;
use gtk::{Box as GtkBox, Button, Label, Orientation};

use crate::app::content_edit::transform::{self, Change, Direction};
use crate::app::i18n::tr;
use crate::app::shortcuts::tooltip_with;
use crate::app::state::Viewer;

/// Shown whenever something is selected and no retype box is open.
#[derive(Clone)]
pub(crate) struct MirrorRow {
    pub(crate) root: GtkBox,
    buttons: [Button; 2],
}

impl MirrorRow {
    pub(crate) fn build() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 2);
        root.set_visible(false);
        let caption = Label::new(Some(&tr("mirror-title")));
        caption.set_xalign(0.0);
        caption.add_css_class("edit-hint");
        root.append(&caption);
        let line = GtkBox::new(Orientation::Horizontal, 2);
        line.set_homogeneous(true);
        let buttons = Direction::ALL.map(|direction| {
            let button = Button::with_label(&tr(label_key(direction)));
            if let Some(label) = button.child().and_downcast::<Label>() {
                label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            }
            let name = tr(direction.name_key());
            button.update_property(&[gtk::accessible::Property::Label(&name)]);
            line.append(&button);
            button
        });
        root.append(&line);
        Self { root, buttons }
    }

    pub(crate) fn button(&self, direction: Direction) -> &Button {
        &self.buttons[direction as usize]
    }

    /// `None` hides the row; otherwise it shows, greyed with the reason when
    /// there is one.
    pub(super) fn show(&self, offered: Option<Option<String>>) {
        self.root.set_visible(offered.is_some());
        let refusal = offered.flatten();
        for direction in Direction::ALL {
            let button = self.button(direction);
            button.set_sensitive(refusal.is_none());
            let tooltip = tooltip_with(tr(direction.name_key()), refusal.as_deref());
            button.set_tooltip_text(Some(&tooltip));
        }
    }
}

/// What a button reads under the row's caption.
fn label_key(direction: Direction) -> &'static str {
    match direction {
        Direction::Horizontal => "mirror-button-horizontal",
        Direction::Vertical => "mirror-button-vertical",
    }
}

pub(super) fn connect(viewer: &Viewer) {
    for direction in Direction::ALL {
        let button = viewer.edit_panel.inspector.mirror.button(direction);
        button.connect_clicked({
            let viewer = viewer.clone();
            move |_| transform::transform(&viewer, Change::Mirror(direction))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::i18n::{has_message, Language};

    #[test]
    fn every_mirror_message_exists_in_both_languages() {
        let row = ["mirror-title"].into_iter();
        let keys = row
            .chain(Direction::ALL.map(label_key))
            .chain(transform::message_keys());
        for key in keys {
            for language in [Language::English, Language::Spanish] {
                assert!(has_message(language, key), "{key} in {language:?}");
            }
        }
    }
}

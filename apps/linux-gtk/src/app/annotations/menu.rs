//! The selected annotation's right-click menu: the toolbar's Edit text,
//! Restyle and Delete, without a trip to the tools panel.
//!
//! Each entry clicks the toolbar's own button, and is greyed out exactly when
//! that button is — [`super::update_annotation_controls`] stays the one place
//! that decides which edits the selection and the document allow.

use gtk::prelude::*;
use gtk::Button;

use crate::app::context_menu::{Entry, Sections};
use crate::app::i18n::tr;
use crate::app::shortcuts;
use crate::app::state::Viewer;

/// The menu of the annotation selected now.
pub(crate) fn entries(viewer: &Viewer) -> Sections {
    let buttons = &viewer.annotation_buttons;
    let entry = |label: &str, button: &Button| {
        Entry::new(tr(label), {
            let button = button.clone();
            move || button.emit_clicked()
        })
        .enabled(button.is_sensitive())
    };
    vec![
        vec![
            entry("annotate-edit-text", &buttons.edit_text_selection),
            entry("annotate-restyle", &buttons.restyle_selection),
        ],
        vec![entry("annotate-delete", &buttons.delete_selection).shortcut(shortcuts::DELETE)],
    ]
}

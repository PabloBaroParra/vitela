//! Bring forward, Send backward, Bring to front and Send to back (#935):
//! four keys, two selections.
//!
//! In content-edit mode they restack the page content selected there — a
//! text block, an image, a shape or several items (`content_edit::restack`),
//! repainted elsewhere in the page's content stream. Everywhere else they
//! restack the selected annotation among the ones this session drew
//! (`annotations::restack`). One window action per direction carries its
//! accelerator and routes by the mode, so no key is bound twice; their
//! enabled state is kept beside Ctrl+D's by
//! `annotations::update_annotation_controls`, off while a text field has
//! the focus.
//!
//! Both kinds are one undo step, keep the selection, and say why when the
//! selection cannot go that way. The menus and the inspector offer the same
//! four, greyed with the reason.

use gtk::gio;
use gtk::prelude::*;
use pdf_document::Restack;

use crate::app::shortcuts::{self, Shortcut};
use crate::app::state::Viewer;

/// The window action of each direction, in [`Restack::ALL`]'s order.
pub(crate) fn new_actions() -> [gio::SimpleAction; 4] {
    Restack::ALL.map(|to| gio::SimpleAction::new(shortcut(to).action, None))
}

/// The key of `to`.
pub(crate) fn shortcut(to: Restack) -> Shortcut {
    match to {
        Restack::Forward => shortcuts::BRING_FORWARD,
        Restack::Backward => shortcuts::SEND_BACKWARD,
        Restack::ToFront => shortcuts::BRING_TO_FRONT,
        Restack::ToBack => shortcuts::SEND_TO_BACK,
    }
}

/// The message naming `to`, as menus, buttons and the shortcuts window say it.
pub(crate) fn label_key(to: Restack) -> &'static str {
    match to {
        Restack::Forward => "restack-forward",
        Restack::Backward => "restack-backward",
        Restack::ToFront => "restack-to-front",
        Restack::ToBack => "restack-to-back",
    }
}

/// What the status line says once `to` is recorded.
pub(crate) fn done_key(to: Restack) -> &'static str {
    match to {
        Restack::Forward => "restack-done-forward",
        Restack::Backward => "restack-done-backward",
        Restack::ToFront => "restack-done-to-front",
        Restack::ToBack => "restack-done-to-back",
    }
}

/// The reason for a direction that would change nothing, shared by both
/// kinds of selection.
pub(crate) fn no_op_key(to: Restack) -> &'static str {
    match to {
        Restack::Forward => "restack-nothing-above",
        Restack::Backward => "restack-nothing-below",
        Restack::ToFront => "restack-already-front",
        Restack::ToBack => "restack-already-back",
    }
}

/// Whether the keys have something to act on in the current mode: the
/// content selection in content-edit mode, the selected annotation
/// otherwise, as Ctrl+D decides it.
pub(crate) fn enabled(
    content_edit_mode: bool,
    annotation_selected: bool,
    content_selected: bool,
) -> bool {
    crate::app::duplicate::enabled(content_edit_mode, annotation_selected, content_selected)
}

/// Wires the four keys to restacking the current selection.
pub(crate) fn connect_shortcuts(
    application: &gtk::Application,
    window: &gtk::ApplicationWindow,
    viewer: &Viewer,
) {
    for (to, action) in Restack::ALL
        .into_iter()
        .zip(&viewer.annotation_buttons.restack_actions)
    {
        action.set_enabled(false);
        action.connect_activate({
            let viewer = viewer.clone();
            move |_, _| restack(&viewer, to)
        });
        window.add_action(action);
        shortcut(to).install(application);
    }
}

/// Restacks whatever the current mode has selected.
pub(crate) fn restack(viewer: &Viewer, to: Restack) {
    if crate::app::content_edit::mode_is_active(viewer) {
        crate::app::content_edit::restack::restack(viewer, to);
    } else {
        crate::app::annotations::restack(viewer, to);
    }
}

/// A tooltip for `to`'s button: its name and key, and the reason it is
/// greyed when it is.
pub(crate) fn tooltip(to: Restack, refusal: Option<&str>) -> String {
    let named = shortcuts::tooltip_for(label_key(to), shortcut(to));
    match refusal {
        Some(reason) => format!("{named}\n{reason}"),
        None => named,
    }
}

/// The message keys this module and its two halves say.
#[cfg(test)]
pub(crate) fn message_keys() -> Vec<&'static str> {
    Restack::ALL
        .into_iter()
        .flat_map(|to| [label_key(to), done_key(to), no_op_key(to)])
        .chain(["restack-order"])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::i18n::{has_message, Language};

    #[test]
    fn every_restack_message_exists_in_both_languages() {
        for key in message_keys()
            .into_iter()
            .chain(crate::app::content_edit::restack::refusal_keys())
            .chain(crate::app::annotations::restack_refusal_keys())
        {
            for language in [Language::English, Language::Spanish] {
                assert!(has_message(language, key), "{key} in {language:?}");
            }
        }
    }

    #[test]
    fn each_direction_has_its_own_key_and_words() {
        for (index, to) in Restack::ALL.into_iter().enumerate() {
            for other in &Restack::ALL[index + 1..] {
                assert_ne!(shortcut(to).accel, shortcut(*other).accel);
                assert_ne!(label_key(to), label_key(*other));
            }
        }
    }
}

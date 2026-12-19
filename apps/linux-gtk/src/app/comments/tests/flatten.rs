//! The export menu's "Flatten annotations into a copy…" (issue #916): the
//! entry is there, pressing it closes the menu and starts the write chain,
//! and the palette offers the same action under the same gate.

use gtk::prelude::*;

use super::{plain, Window};
use crate::app::i18n::{speak, tr, Language};
use crate::app::palette::entries::{catalog, Availability, ClickTool, PaletteEntry, Target};
use crate::app::test_fixtures::one_password_security;
use crate::app::test_support::{find_button, wait_until};

/// A one-comment window whose document was opened with one of its two
/// passwords, so the chain refuses before any chooser — the visible proof
/// that a press reached it.
fn unrewritable() -> Window {
    let window = Window::new(1, vec![plain(1, 0, 100.0, "Totals")]);
    let mut state = window.viewer().state.borrow_mut();
    let session = state.session.as_mut().expect("a session");
    session.document_model.as_mut().expect("a model").security = Some(one_password_security());
    drop(state);
    window
}

fn flatten_entry() -> PaletteEntry {
    catalog()
        .into_iter()
        .find(|entry| entry.target == Target::Click(ClickTool::FlattenAnnotations))
        .expect("a palette entry")
}

#[gtk::test]
fn gtk_ui_the_export_menu_offers_a_flattened_copy() {
    let window = unrewritable();
    let export = window.column().export.clone();
    let popover = export.popover().expect("the export menu");
    let button = find_button(
        popover.child().expect("the menu's entries").upcast_ref(),
        &tr("comments-flatten"),
    )
    .expect("a flatten entry");
    assert_eq!(
        button.label().as_deref(),
        Some("Flatten annotations into a copy…")
    );

    export.popup();
    assert!(wait_until(|| popover.is_visible()), "the menu opened");
    button.emit_clicked();

    assert!(wait_until(|| !popover.is_visible()), "the menu closed");
    let refusal = window
        .viewer()
        .full_rewrite_refusal()
        .expect("a one-password document cannot be rewritten");
    assert_eq!(window.viewer().last_said().as_str(), refusal);
}

#[gtk::test]
fn gtk_ui_the_palette_flattens_under_the_menu_s_gate() {
    let entry = flatten_entry();
    let window = Window::new(1, vec![plain(1, 0, 100.0, "Totals")]);
    assert_eq!(entry.availability(window.viewer()), Availability::Available);
    drop(window);
    let window = unrewritable();
    assert_eq!(
        entry.availability(window.viewer()),
        Availability::Refused(
            window
                .viewer()
                .full_rewrite_refusal()
                .expect("a one-password document cannot be rewritten")
        )
    );
}

#[gtk::test]
fn gtk_ui_the_flatten_entry_reads_in_spanish() {
    let _spanish = speak(Language::Spanish);
    let window = Window::new(1, vec![plain(1, 0, 100.0, "Totals")]);
    let popover = window.column().export.popover().expect("the export menu");
    assert!(find_button(
        popover.child().expect("the menu's entries").upcast_ref(),
        "Aplanar anotaciones en una copia…",
    )
    .is_some());
    assert_eq!(
        tr(flatten_entry().label_key),
        "Aplanar anotaciones en una copia"
    );
}

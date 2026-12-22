//! Shortcuts as the user reads them: [`accel_label`], [`key_label`] and
//! [`tooltip_for`].

use gtk::gdk;

use super::Shortcut;
use crate::app::i18n::{tr, tr_args};

/// An accelerator in GTK syntax as the user reads it, e.g. `"Ctrl+O"` or
/// `"Ctrl+Shift+S"`, or `None` when GTK cannot parse it.
///
/// The one formatter for every place a shortcut is shown — the tooltips,
/// the command palette's rows, Home's shortcut card and the keyboard
/// shortcuts window — so no two of them can spell the same key differently.
/// See [`key_label`] for the shape.
pub(crate) fn accel_label(accel: &str) -> Option<String> {
    let (key, modifiers) = gtk::accelerator_parse(accel)?;
    Some(key_label(key, modifiers))
}

/// `key` held with `modifiers`, as the user reads it: the modifiers in a
/// fixed order — Ctrl, Alt, Shift — then the key, joined by `+`.
///
/// The modifier names are the window's own words (Fluent), so they follow
/// the language the rest of the window speaks; GTK's label put Shift first
/// and spoke the system locale. The key itself is GTK's label for it alone
/// — `+`, `Page Up`, `F9` — which names keys the way the rest of the desktop
/// does. Other modifiers are not used by any binding here and are left out.
pub(crate) fn key_label(key: gdk::Key, modifiers: gdk::ModifierType) -> String {
    let names = modifier_keys(
        modifiers.contains(gdk::ModifierType::CONTROL_MASK),
        modifiers.contains(gdk::ModifierType::ALT_MASK),
        modifiers.contains(gdk::ModifierType::SHIFT_MASK),
    )
    .into_iter()
    .map(tr);
    let key = gtk::accelerator_get_label(key, gdk::ModifierType::empty());
    compose(names, &key)
}

/// The message keys of the modifiers held, in the order they are printed.
fn modifier_keys(control: bool, alt: bool, shift: bool) -> Vec<&'static str> {
    [
        (control, "shortcut-modifier-ctrl"),
        (alt, "shortcut-modifier-alt"),
        (shift, "shortcut-modifier-shift"),
    ]
    .into_iter()
    .filter_map(|(held, key)| held.then_some(key))
    .collect()
}

/// `modifiers` and `key` joined by `+`.
fn compose(modifiers: impl IntoIterator<Item = String>, key: &str) -> String {
    modifiers
        .into_iter()
        .chain(std::iter::once(key.to_owned()))
        .collect::<Vec<_>>()
        .join("+")
}

/// The tooltip of a control that has a key: the catalog's `label_key`
/// message and the shortcut's key, e.g. `"Undo (Ctrl+Z)"`.
///
/// Every tooltip that names a key is built here. The key is read from the
/// table rather than typed into the translation, where it could go on
/// naming a key that has since moved, or spell it unlike the palette; the
/// two are put together by the catalog's `shortcut-tooltip` message, so the
/// order and the punctuation are the translator's. The control's accessible
/// name stays the bare label.
pub(crate) fn tooltip_for(label_key: &str, shortcut: Shortcut) -> String {
    let label = tr(label_key);
    match accel_label(shortcut.accel) {
        Some(keys) => tr_args(
            "shortcut-tooltip",
            &[("label", label.into()), ("keys", keys.into())],
        ),
        None => label,
    }
}

/// A greyed control's tooltip: what it says when it is live, then why it is
/// not. Just the first while it is.
pub(crate) fn tooltip_with(named: String, refusal: Option<&str>) -> String {
    match refusal {
        Some(reason) => format!("{named}\n{reason}"),
        None => named,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::shortcuts::{COMMAND_PALETTE, OPEN, SAVE, SAVE_AS, TOGGLE_TOOLS};

    #[gtk::test]
    fn gtk_ui_accel_label_is_what_the_user_reads() {
        assert_eq!(accel_label(OPEN.accel).as_deref(), Some("Ctrl+O"));
        assert_eq!(accel_label(SAVE_AS.accel).as_deref(), Some("Ctrl+Shift+S"));
        assert_eq!(
            accel_label(COMMAND_PALETTE.accel).as_deref(),
            Some("Ctrl+K")
        );
        assert_eq!(accel_label(TOGGLE_TOOLS.accel).as_deref(), Some("Shift+F9"));
        assert_eq!(
            accel_label("<Shift><Alt><Control>x").as_deref(),
            Some("Ctrl+Alt+Shift+X")
        );
        assert_eq!(accel_label("not an accelerator"), None);
    }

    /// Spanish names Shift as its keyboards print it.
    #[gtk::test]
    fn gtk_ui_the_modifier_names_speak_the_window_s_language() {
        use crate::app::i18n::{speak, Language};
        let _spanish = speak(Language::Spanish);

        assert_eq!(accel_label(SAVE_AS.accel).as_deref(), Some("Ctrl+Mayús+S"));
        assert_eq!(accel_label("<Alt>F4").as_deref(), Some("Alt+F4"));
        assert_eq!(
            tooltip_for("editor-save-as", SAVE_AS),
            "Guardar como… (Ctrl+Mayús+S)"
        );
    }

    /// The label and the key are put together by the catalog, so a
    /// translation decides their order and punctuation.
    #[gtk::test]
    fn gtk_ui_a_tooltip_is_composed_by_the_catalog_s_message() {
        use crate::app::i18n::{speak, tr_args, Language};

        for language in [Language::English, Language::Spanish] {
            let _language = speak(language);
            let composed = tr_args(
                "shortcut-tooltip",
                &[("label", "LABEL".into()), ("keys", "KEYS".into())],
            );

            assert!(
                composed.contains("LABEL") && composed.contains("KEYS"),
                "{language:?}: {composed:?}"
            );
            assert_eq!(
                tooltip_for("editor-save", SAVE),
                tr_args(
                    "shortcut-tooltip",
                    &[
                        ("label", tr("editor-save").into()),
                        ("keys", accel_label(SAVE.accel).expect("it parses").into()),
                    ],
                ),
                "{language:?}"
            );
        }
    }

    #[test]
    fn the_modifiers_are_printed_ctrl_alt_shift_then_the_key() {
        assert_eq!(
            modifier_keys(true, true, true),
            [
                "shortcut-modifier-ctrl",
                "shortcut-modifier-alt",
                "shortcut-modifier-shift"
            ]
        );
        assert_eq!(
            modifier_keys(false, false, true),
            ["shortcut-modifier-shift"]
        );
        assert!(modifier_keys(false, false, false).is_empty());
        assert_eq!(
            compose(["Ctrl".to_owned(), "Shift".to_owned()], "S"),
            "Ctrl+Shift+S"
        );
        assert_eq!(compose(Vec::new(), "F9"), "F9");
    }
}

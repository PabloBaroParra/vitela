//! User-facing text, in the user's language.
//!
//! Strings live in Fluent files under `apps/linux-gtk/locales/`, embedded at
//! compile time. The language is chosen once per thread from the POSIX locale
//! environment ([`locale`]); GTK is single-threaded, so in practice that is
//! once per process.
//!
//! ```ignore
//! label.set_text(&tr("home-recent-title"));
//! meta.set_text(&tr_args("home-recent-page-count", &[("count", pages.into())]));
//! ```
//!
//! A message missing from the active language falls back to English, and one
//! missing from English too falls back to its own key — never a panic in a
//! release build. A debug build panics instead, so a typo in a key fails the
//! first test that renders it.
//!
//! Tests always run in English, whatever the developer's locale; a test that
//! needs Spanish takes a [`speak`] guard.
//!
//! Every user-facing string the shell itself writes is localized: labels,
//! buttons, tooltips, accessible names, dialogs, file choosers, status and
//! refusal messages across every screen and panel, including the shared
//! document-permission refusals.
//!
//! Deliberate exceptions, which stay as they are in every language:
//! - technical details from the core crates, the renderer, GTK and the file
//!   system, which arrive inside a localized sentence as `{ $error }`;
//! - the product name, font names, keyboard shortcuts, page-range examples
//!   (`1-3,7`) and number formats such as `3 / 12` or `100%`;
//! - a new dropdown field's default options, which are written into the PDF.
//!
//! The default watermark text is localized even though it is stamped into
//! the PDF: the user sees it pre-filled and is expected to keep it.

mod bundle;
mod locale;

use std::cell::{Cell, OnceCell};

use fluent_bundle::{FluentBundle, FluentResource};

pub(crate) use fluent_bundle::FluentValue;
pub(crate) use locale::Language;

use bundle::Rendered;

use super::measure_unit::MeasureUnit;

thread_local! {
    static ACTIVE: Cell<Language> = Cell::new(initial_language());
    static ENGLISH: OnceCell<FluentBundle<FluentResource>> = const { OnceCell::new() };
    static SPANISH: OnceCell<FluentBundle<FluentResource>> = const { OnceCell::new() };
}

#[cfg(not(test))]
fn initial_language() -> Language {
    locale::from_env()
}

/// Deterministic tests: English, regardless of `LANG` on the machine.
#[cfg(test)]
fn initial_language() -> Language {
    Language::English
}

/// Physical dimensions in `unit` from PDF points, independent of display zoom.
pub(crate) fn dimensions(
    unit: MeasureUnit,
    width_pt: f64,
    height_pt: f64,
    decimals: usize,
) -> String {
    format!(
        "{} × {} {}",
        fixed(unit.of_points(width_pt), decimals),
        fixed(unit.of_points(height_pt), decimals),
        unit.symbol()
    )
}

/// The live cursor readout in `unit`, at that unit's precision.
pub(crate) fn coordinate(unit: MeasureUnit, points: f64) -> String {
    fixed(unit.of_points(points), unit.coordinate_decimals())
}

/// A length in `unit` with its symbol, at the cursor readout's precision.
pub(crate) fn length(unit: MeasureUnit, points: f64) -> String {
    format!("{} {}", coordinate(unit, points), unit.symbol())
}

/// An area in the squared `unit` with its symbol.
pub(crate) fn area(unit: MeasureUnit, square_points: f64) -> String {
    format!(
        "{} {}",
        fixed(
            unit.of_points(unit.of_points(square_points)),
            unit.area_decimals()
        ),
        unit.area_symbol()
    )
}

pub(crate) fn decimal(value: f64) -> String {
    fixed(value, 1)
}

/// `value` with `decimals` decimals and the active decimal separator.
pub(crate) fn fixed(value: f64, decimals: usize) -> String {
    let value = format!("{value:.decimals$}");
    match ACTIVE.with(Cell::get) {
        Language::English => value,
        Language::Spanish => value.replace('.', ","),
    }
}

/// [`fixed`] without the zeros at its end.
pub(crate) fn shortest(value: f64, decimals: usize) -> String {
    let text = fixed(value, decimals);
    if decimals == 0 {
        return text;
    }
    text.trim_end_matches('0')
        .trim_end_matches(['.', ','])
        .to_string()
}

/// Message `key` in the active language.
pub(crate) fn tr(key: &str) -> String {
    tr_args(key, &[])
}

/// Message `key` in the active language, with Fluent arguments.
pub(crate) fn tr_args(key: &str, args: &[(&str, FluentValue<'_>)]) -> String {
    tr_args_in(ACTIVE.with(Cell::get), key, args)
}

/// Message `key` in `language` rather than the active one — how the command
/// palette searches its English labels while the window speaks Spanish. The
/// same fallbacks as [`tr`].
pub(crate) fn tr_in(language: Language, key: &str) -> String {
    tr_args_in(language, key, &[])
}

/// Whether `language`'s own bundle has `key`, without the English fallback
/// [`tr`] would quietly take.
#[cfg(test)]
pub(crate) fn has_message(language: Language, key: &str) -> bool {
    with_bundle(language, |bundle| bundle.has_message(key))
}

fn tr_args_in(language: Language, key: &str, args: &[(&str, FluentValue<'_>)]) -> String {
    if let Rendered::Complete(text) =
        with_bundle(language, |bundle| bundle::render(bundle, key, args))
    {
        return text;
    }
    match with_bundle(Language::English, |bundle| {
        bundle::render(bundle, key, args)
    }) {
        Rendered::Complete(text) => text,
        Rendered::Partial(text) => {
            if cfg!(debug_assertions) {
                panic!("i18n: message {key:?} did not format cleanly: {text:?}");
            }
            text
        }
        Rendered::Missing => {
            if cfg!(debug_assertions) {
                panic!("i18n: no English message {key:?}");
            }
            key.to_owned()
        }
    }
}

/// Runs `f` against this thread's bundle for `language`, building it on
/// first use.
fn with_bundle<T>(language: Language, f: impl FnOnce(&FluentBundle<FluentResource>) -> T) -> T {
    let slot = match language {
        Language::English => &ENGLISH,
        Language::Spanish => &SPANISH,
    };
    slot.with(|cell| f(cell.get_or_init(|| bundle::build(language))))
}

/// Switches this thread to `language` until the guard drops.
///
/// A guard rather than a setter because `#[gtk::test]` cases share one
/// thread: a language left switched would leak into every later case.
#[cfg(test)]
pub(crate) fn speak(language: Language) -> LanguageGuard {
    let previous = ACTIVE.with(|active| active.replace(language));
    LanguageGuard { previous }
}

#[cfg(test)]
#[must_use = "the language reverts as soon as the guard drops"]
pub(crate) struct LanguageGuard {
    previous: Language,
}

#[cfg(test)]
impl Drop for LanguageGuard {
    fn drop(&mut self) {
        ACTIVE.with(|active| active.set(self.previous));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tests_speak_english_by_default() {
        assert_eq!(tr("home-recent-title"), "Recent");
        assert_eq!(tr("home-welcome-title"), "Welcome to Vitela");
    }

    #[test]
    fn coordinate_limits_precision_and_uses_the_active_decimal_separator() {
        assert_eq!(coordinate(MeasureUnit::Mm, 100.0), "35.3");
        assert_eq!(coordinate(MeasureUnit::Mm, 0.0), "0.0");
        let _spanish = speak(Language::Spanish);
        assert_eq!(coordinate(MeasureUnit::Mm, 100.0), "35,3");
        assert_eq!(coordinate(MeasureUnit::Mm, 0.0), "0,0");
    }

    #[test]
    fn square_inch_uses_squared_conversion_and_local_decimal_separator() {
        assert_eq!(area(MeasureUnit::Mm, 72.0 * 72.0), "645.2 mm²");
        let _spanish = speak(Language::Spanish);
        assert_eq!(area(MeasureUnit::Mm, 72.0 * 72.0), "645,2 mm²");
        assert_eq!(length(MeasureUnit::Cm, 72.0), "2,54 cm");
    }

    /// Issue #855: an inch, and a square inch, in every unit.
    #[test]
    fn lengths_and_areas_read_in_the_chosen_unit() {
        for (unit, inch, square_inch) in [
            (MeasureUnit::Mm, "25.4 mm", "645.2 mm²"),
            (MeasureUnit::Cm, "2.54 cm", "6.45 cm²"),
            (MeasureUnit::In, "1.00 in", "1.00 in²"),
            (MeasureUnit::Pt, "72.0 pt", "5184 pt²"),
        ] {
            assert_eq!(length(unit, 72.0), inch);
            assert_eq!(area(unit, 72.0 * 72.0), square_inch);
        }
    }

    #[test]
    fn english_plurals_and_placeables() {
        assert_eq!(
            tr_args("home-recent-page-count", &[("count", 1.into())]),
            "1 page"
        );
        assert_eq!(
            tr_args("home-recent-page-count", &[("count", 12.into())]),
            "12 pages"
        );
        assert_eq!(
            tr_args("home-recent-remove-failed", &[("name", "a.pdf".into())]),
            "Could not remove a.pdf from Recent."
        );
    }

    #[test]
    fn spanish_plurals_and_placeables() {
        let _spanish = speak(Language::Spanish);
        assert_eq!(tr("home-recent-title"), "Recientes");
        assert_eq!(
            tr_args("home-recent-page-count", &[("count", 1.into())]),
            "1 página"
        );
        assert_eq!(
            tr_args("home-recent-page-count", &[("count", 0.into())]),
            "0 páginas"
        );
        assert_eq!(
            tr_args("home-recent-page-count", &[("count", 12.into())]),
            "12 páginas"
        );
        assert_eq!(
            tr_args("home-recent-opened-today", &[("time", "10:45".into())]),
            "Abierto hoy, 10:45"
        );
    }

    #[test]
    fn footer_page_reads_in_both_languages() {
        let args = [("page", 3.into()), ("total", 12.into())];
        assert_eq!(tr_args("editor-footer-page", &args), "Page 3 of 12");
        let _spanish = speak(Language::Spanish);
        assert_eq!(tr_args("editor-footer-page", &args), "Página 3 de 12");
        assert!(has_message(Language::Spanish, "editor-footer-page-tooltip"));
        assert!(has_message(Language::English, "editor-footer-page-tooltip"));
    }

    #[test]
    fn the_guard_restores_the_previous_language() {
        {
            let _spanish = speak(Language::Spanish);
            assert_eq!(tr("home-tools-title"), "Herramientas");
            {
                let _english = speak(Language::English);
                assert_eq!(tr("home-tools-title"), "Tools");
            }
            assert_eq!(tr("home-tools-title"), "Herramientas");
        }
        assert_eq!(tr("home-tools-title"), "Tools");
    }

    #[test]
    fn tr_in_ignores_the_active_language() {
        let _spanish = speak(Language::Spanish);
        assert_eq!(tr_in(Language::English, "home-tools-title"), "Tools");
        assert_eq!(tr_in(Language::Spanish, "home-tools-title"), "Herramientas");
        assert!(has_message(Language::Spanish, "home-tools-title"));
        assert!(!has_message(Language::Spanish, "no-such-message"));
    }

    #[test]
    fn spanish_search_messages_keep_arguments_verbatim() {
        let _spanish = speak(Language::Spanish);
        for (key, expected) in [
            ("search-running", "Buscando «{PDF} á»..."),
            ("search-no-matches", "No hay coincidencias para «{PDF} á»."),
        ] {
            assert_eq!(tr_args(key, &[("query", "{PDF} á".into())]), expected);
        }
        assert_eq!(
            tr_args("search-failed", &[("error", "PDFium: {detail}".into())]),
            "No se pudo buscar: PDFium: {detail}"
        );
    }
}

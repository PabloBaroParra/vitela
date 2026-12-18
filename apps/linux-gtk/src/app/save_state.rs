//! The footer's save state: whether the document in front matches its file,
//! said all the time rather than once in a status message the next one
//! replaces.
//!
//! Read from the same place as the tab strip's unsaved marker and the window
//! title's `•` (`tabs::sync`), so the three cannot disagree. The one input
//! they do not share is whether a write is in flight, which only the footer
//! says.

use gtk::prelude::*;
use gtk::Label;

use crate::app::i18n::tr;
use crate::app::state::{DocumentSession, Viewer};

/// What the footer says about the active document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SaveState {
    /// The document matches the file it was opened from or last saved to.
    Saved,
    /// It carries changes its file does not.
    Unsaved,
    /// A write of it (save, save as, sign, protect) has started and has not
    /// landed yet.
    Saving,
    /// It has no file behind it — a new blank document, a sample — and no
    /// changes either: "Saved" would claim a file that does not exist.
    NotSavedYet,
}

/// The active document as the footer sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ActiveDocument {
    pub(crate) has_file: bool,
    pub(crate) unsaved: bool,
}

impl SaveState {
    /// The state for `active`, or `None` with no document in front. A write
    /// in flight outranks the rest: what is being written is about to be
    /// the file, whatever it was a moment ago.
    pub(crate) fn of(active: Option<ActiveDocument>, writing: bool) -> Option<Self> {
        let active = active?;
        Some(if writing {
            Self::Saving
        } else if active.unsaved {
            Self::Unsaved
        } else if active.has_file {
            Self::Saved
        } else {
            Self::NotSavedYet
        })
    }

    fn key(self) -> &'static str {
        match self {
            Self::Saved => "save-state-saved",
            Self::Unsaved => "save-state-unsaved",
            Self::Saving => "save-state-saving",
            Self::NotSavedYet => "save-state-not-saved-yet",
        }
    }

    /// The style class the label carries in this state, so the theme can
    /// set the unsaved one apart without a second widget.
    fn css_class(self) -> &'static str {
        match self {
            Self::Saved => "saved",
            Self::Unsaved => "unsaved",
            Self::Saving => "saving",
            Self::NotSavedYet => "not-saved-yet",
        }
    }
}

const STATE_CLASSES: [&str; 4] = ["saved", "unsaved", "saving", "not-saved-yet"];

pub(crate) const SAVE_STATE_CSS: &str = r#"
.status-bar .save-state.unsaved {
  color: @vitela_accent;
  font-weight: 600;
}
"#;

/// The footer label, empty and hidden until a document is shown.
pub(crate) fn build_label() -> Label {
    let label = Label::new(None);
    label.add_css_class("save-state");
    label.set_tooltip_text(Some(&tr("save-state-tooltip")));
    label.set_visible(false);
    label
}

/// Whether `session`'s document still differs from its file once its
/// history has been stepped: something left to undo (a checkpoint behind
/// included) or a base that never was the file (a crash-recovery restore).
///
/// The same test the toolbar's Save button is lit by
/// (`annotations::toolbar`), so a history walked back to where the file is
/// clears the unsaved mark exactly when Save goes grey. Only the history's
/// own steps and the preview refresh behind them ask it: every new edit
/// marks the document unsaved by itself, before anything is refreshed.
pub(crate) fn differs_from_file(session: &DocumentSession) -> bool {
    session.unsaved_base || crate::app::content_edit::checkpoint::can_undo(session)
}

/// Writes `state` into the footer, or empties it with no document in front.
/// Whether it is shown is `tabs::sync`'s to say, as it is for the strip: an
/// empty label never is.
pub(crate) fn show(viewer: &Viewer, state: Option<SaveState>) {
    let label = &viewer.save_state;
    let text = state.map(|state| tr(state.key())).unwrap_or_default();
    if label.text() != text {
        label.set_text(&text);
    }
    for class in STATE_CLASSES {
        if state.is_some_and(|state| state.css_class() == class) {
            label.add_css_class(class);
        } else {
            label.remove_css_class(class);
        }
    }
}

/// The footer's state, as last written.
#[cfg(test)]
pub(crate) fn shown_text(viewer: &Viewer) -> Option<String> {
    let label = &viewer.save_state;
    label.is_visible().then(|| label.text().to_string())
}

#[cfg(test)]
mod tests;

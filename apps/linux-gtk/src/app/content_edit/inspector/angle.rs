//! The inspector's angle (#948), in degrees clockwise as the reader sees it.
//!
//! One image has an angle, read off the matrix that paints it: "Angle" shows
//! it and sets it. A shape is only its points, and several items have as
//! many angles as there are of them, so for those the field is "Rotate by":
//! it turns them by what is typed and goes back to 0.
//!
//! Enter or leaving the field commits, as in the fields above it. Leaving
//! after Enter commits nothing more: by then the field reads what it was
//! last written with, a turn's 0 included.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{Box as GtkBox, Entry, InputPurpose, Label, Orientation};

use super::frame::parse_length;
use super::Target;
use crate::app::content_edit::transform::{self, Change};
use crate::app::i18n::{fixed, tr};
use crate::app::shortcuts::tooltip_with;
use crate::app::state::Viewer;

/// Finer than an eye tells, and what an angle worked out elsewhere is
/// usually given to.
const DECIMALS: usize = 2;

/// What the field stands for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Reading {
    /// The angle an image is at.
    At(f64),
    /// How far to turn what has no angle of its own.
    By,
}

impl Reading {
    fn text(self) -> String {
        match self {
            Self::At(degrees) => shown(degrees),
            Self::By => shown(0.0),
        }
    }

    fn caption_key(self) -> &'static str {
        match self {
            Self::At(_) => "rotate-angle",
            Self::By => "rotate-by",
        }
    }

    fn name_key(self) -> &'static str {
        match self {
            Self::At(_) => "rotate-angle-name",
            Self::By => "rotate-by-name",
        }
    }
}

/// `degrees` over -180 and up to 180, with no zeros at the end and one way
/// of writing a half turn and none.
fn shown(degrees: f64) -> String {
    let scale = 10f64.powi(DECIMALS as i32);
    let turn = ((degrees * scale).round() / scale).rem_euclid(360.0);
    let turn = if turn > 180.0 { turn - 360.0 } else { turn };
    // Adding it leaves no minus on a zero.
    let text = fixed(turn + 0.0, DECIMALS);
    let text = text.trim_end_matches('0').trim_end_matches(['.', ',']);
    text.to_string()
}

/// What was typed, in degrees. The sign the unit is written with may be
/// typed too.
fn parsed(typed: &str) -> Option<f64> {
    parse_length(typed.trim().trim_end_matches('°'))
}

/// Shown whenever something is selected and no retype box is open.
#[derive(Clone)]
pub(crate) struct AngleRow {
    pub(crate) root: GtkBox,
    pub(crate) caption: Label,
    pub(crate) entry: Entry,
    /// What the field was last written for, and its text then.
    written: Rc<Written>,
}

#[derive(Default)]
struct Written {
    of: Cell<Option<(Target, Reading)>>,
    text: RefCell<String>,
}

impl AngleRow {
    pub(crate) fn build() -> Self {
        let root = GtkBox::new(Orientation::Horizontal, 4);
        root.set_visible(false);
        let caption = Label::new(None);
        let entry = Entry::new();
        entry.set_width_chars(4);
        entry.set_max_width_chars(8);
        entry.set_hexpand(true);
        entry.set_input_purpose(InputPurpose::Number);
        caption.set_mnemonic_widget(Some(&entry));
        let unit = Label::new(Some("°"));
        unit.add_css_class("edit-hint");
        root.append(&caption);
        root.append(&entry);
        root.append(&unit);
        Self {
            root,
            caption,
            entry,
            written: Rc::default(),
        }
    }

    /// `offered` as the Mirror row's: `None` hides the row, and a refusal
    /// greys it with the reason.
    pub(super) fn show(
        &self,
        offered: Option<Option<String>>,
        target: Option<Target>,
        reading: Reading,
    ) {
        let Some((refusal, target)) = offered.zip(target) else {
            self.root.set_visible(false);
            self.written.of.set(None);
            return;
        };
        let of = Some((target, reading));
        let mut text = self.written.text.borrow_mut();
        // As in the fields above: what is being typed stays while it is
        // about what is still there.
        let typing = self.written.of.get() == of && refusal.is_none() && self.entry.text() != *text;
        *text = reading.text();
        if !typing {
            self.entry.set_text(&text);
        }
        drop(text);
        self.written.of.set(of);
        self.caption.set_text(&tr(reading.caption_key()));
        let name = tr(reading.name_key());
        self.entry.set_sensitive(refusal.is_none());
        let tooltip = tooltip_with(name.clone(), refusal.as_deref());
        self.entry.set_tooltip_text(Some(&tooltip));
        self.entry
            .update_property(&[gtk::accessible::Property::Label(&name)]);
        self.root.set_visible(true);
    }

    fn revert(&self) {
        self.entry.set_text(&self.written.text.borrow());
    }
}

pub(super) fn connect(viewer: &Viewer) {
    super::on_commit(viewer, &viewer.edit_panel.inspector.angle.entry, commit);
}

/// Turns the selection as the field says, or puts the field back.
pub(crate) fn commit(viewer: &Viewer) {
    let row = &viewer.edit_panel.inspector.angle;
    let typed = row.entry.text();
    if typed == *row.written.text.borrow() || !row.entry.is_sensitive() {
        return;
    }
    let Some((target, reading)) = row.written.of.get() else {
        return row.revert();
    };
    let selected = {
        let state = viewer.state.borrow();
        state.session.as_ref().and_then(super::selected)
    };
    // Typed for a selection that is no longer there.
    if selected != Some(target) {
        return row.revert();
    }
    let Some(value) = parsed(&typed) else {
        viewer.refuse(&tr("rotate-invalid"));
        return row.revert();
    };
    let by = match reading {
        // The angle it reads as is where it is, to the field's precision.
        Reading::At(_) if shown(value) == *row.written.text.borrow() => return row.revert(),
        Reading::At(now) => value - now,
        Reading::By => value,
    } % 360.0;
    if by == 0.0 {
        return row.revert();
    }
    // Before the edit, which refreshes the panel: what was typed is spent.
    row.written.of.set(None);
    transform::transform(viewer, Change::Rotate(by));
    super::refresh(viewer);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::i18n::{has_message, speak, Language};

    #[test]
    fn an_angle_is_written_one_way() {
        for (degrees, text) in [
            (0.0, "0"),
            (-0.0, "0"),
            (-0.001, "0"),
            (359.999, "0"),
            (30.0, "30"),
            (100.0, "100"),
            (-12.5, "-12.5"),
            (0.125, "0.13"),
            (180.0, "180"),
            (-180.0, "180"),
            (-179.999, "180"),
            (180.004, "180"),
            (270.0, "-90"),
            (-725.0, "-5"),
        ] {
            assert_eq!(shown(degrees), text, "{degrees}");
        }
        let _spanish = speak(Language::Spanish);
        assert_eq!(shown(-12.5), "-12,5");
    }

    #[test]
    fn an_angle_may_be_typed_with_its_sign() {
        assert_eq!(parsed(" 12,5° "), Some(12.5));
        assert_eq!(parsed("45 °"), Some(45.0));
        assert_eq!(parsed("°"), None);
        assert_eq!(parsed("a45"), None);
    }

    #[test]
    fn every_angle_message_exists_in_both_languages() {
        let keys = [Reading::By, Reading::At(1.0)]
            .into_iter()
            .flat_map(|reading| [reading.caption_key(), reading.name_key()])
            .chain(["rotate-invalid", "edit-inspector-lock-oblique"]);
        for key in keys {
            for language in [Language::English, Language::Spanish] {
                assert!(has_message(language, key), "{key} in {language:?}");
            }
        }
    }
}

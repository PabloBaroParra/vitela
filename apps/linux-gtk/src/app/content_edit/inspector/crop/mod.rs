//! The inspector's Crop card (#963): how much of the selected image is hidden
//! on each side, and a button that shows all of it again.
//!
//! The sides are the reader's: on a turned page, or of a picture that is
//! turned or mirrored, Left is what is seen on the left
//! (`pdf_edit::ImageFrame`). A length runs along the picture's own edge, in
//! the panel's unit. The part that stays in sight does not move.
//!
//! Enter or leaving a field commits, as in the fields above it. Under the
//! fields the card says that what is hidden stays in the file, or why this
//! image cannot be cropped.

#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::accessible::Relation;
use gtk::prelude::*;
use gtk::{Box as GtkBox, Button, Entry, Grid, InputPurpose, Label, Orientation};
use pdf_document::ImageCrop;
use pdf_edit::{CropRefusal, ImageFrame, SeenSide};

use super::frame::parse_length;
use super::Target;
use crate::app::content_edit::crop;
use crate::app::i18n::{coordinate, tr, tr_args};
use crate::app::measure_unit::MeasureUnit;
use crate::app::shortcuts::tooltip_with;
use crate::app::state::Viewer;

const TITLE: &str = "crop-title";
const NOTE: &str = "crop-note";
const RESET: &str = "crop-reset";
const NOT_CROPPED: &str = "crop-none";
const INVALID: &str = "crop-invalid";

fn caption_key(side: SeenSide) -> &'static str {
    match side {
        SeenSide::Left => "crop-left",
        SeenSide::Top => "crop-top",
        SeenSide::Right => "crop-right",
        SeenSide::Bottom => "crop-bottom",
    }
}

fn name_key(side: SeenSide) -> &'static str {
    match side {
        SeenSide::Left => "crop-left-name",
        SeenSide::Top => "crop-top-name",
        SeenSide::Right => "crop-right-name",
        SeenSide::Bottom => "crop-bottom-name",
    }
}

/// What the fields are read from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Reading {
    /// The document's: another tab may have an image just like it in the same
    /// place.
    pub(super) session_id: u64,
    pub(super) target: Target,
    pub(super) unit: MeasureUnit,
    /// The page's turn, in degrees clockwise.
    pub(super) page: f64,
    /// `None` where the image cannot be measured.
    pub(super) frame: Option<ImageFrame>,
}

impl Reading {
    fn text(self, side: SeenSide) -> String {
        let hidden = self
            .frame
            .map_or(0.0, |frame| frame.hidden(side, self.page));
        coordinate(self.unit, hidden)
    }

    /// Why the image cannot be cropped, whoever may edit it.
    fn refusal(self) -> Option<String> {
        let refusal = match self.frame {
            Some(frame) => frame.refusal()?,
            None => CropRefusal::Unmeasured,
        };
        Some(crop::reason(refusal))
    }
}

/// Shown while one image is selected.
#[derive(Clone)]
pub(crate) struct CropCard {
    pub(crate) root: GtkBox,
    title: Label,
    entries: [Entry; 4],
    pub(crate) reset: Button,
    pub(crate) note: Label,
    written: Rc<Written>,
}

/// What the fields were last written for, and their texts then.
#[derive(Default)]
struct Written {
    of: Cell<Option<Reading>>,
    texts: RefCell<[String; 4]>,
}

impl CropCard {
    pub(crate) fn build() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 4);
        root.set_visible(false);
        let hint = || {
            let label = Label::new(None);
            label.set_xalign(0.0);
            label.set_wrap(true);
            label.add_css_class("edit-hint");
            label
        };
        let title = hint();
        root.append(&title);
        let grid = Grid::new();
        grid.set_column_spacing(4);
        grid.set_row_spacing(2);
        grid.set_column_homogeneous(true);
        let entries = SeenSide::ALL.map(|side| {
            let entry = Entry::new();
            // Narrow, and under its caption, so that two fit the narrowest
            // tools panel in every language.
            entry.set_width_chars(4);
            entry.set_max_width_chars(8);
            entry.set_hexpand(true);
            entry.set_input_purpose(InputPurpose::Number);
            let caption = Label::new(Some(&tr(caption_key(side))));
            caption.set_xalign(0.0);
            caption.set_mnemonic_widget(Some(&entry));
            let (column, row) = match side {
                SeenSide::Left => (0, 0),
                SeenSide::Top => (1, 0),
                SeenSide::Right => (0, 2),
                SeenSide::Bottom => (1, 2),
            };
            grid.attach(&caption, column, row, 1, 1);
            grid.attach(&entry, column, row + 1, 1, 1);
            entry
        });
        root.append(&grid);
        let reset = Button::with_label(&tr(RESET));
        if let Some(label) = reset.child().and_downcast::<Label>() {
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        }
        root.append(&reset);
        let note = hint();
        root.append(&note);
        for entry in &entries {
            entry.update_relation(&[Relation::DescribedBy(&[note.upcast_ref()])]);
        }
        Self {
            root,
            title,
            entries,
            reset,
            note,
            written: Rc::default(),
        }
    }

    pub(crate) fn entry(&self, side: SeenSide) -> &Entry {
        &self.entries[side as usize]
    }

    /// `None` hides the card. `refusal` is why nothing of this image may be
    /// changed; one of its own the card finds itself.
    pub(super) fn show(&self, reading: Option<Reading>, refusal: Option<&str>) {
        self.root.set_visible(reading.is_some());
        let Some(reading) = reading else {
            self.written.of.set(None);
            return;
        };
        let own = reading.refusal();
        let refusal = refusal.or(own.as_deref());
        // As in the fields above: what is being typed stays while it is about
        // what is still there.
        let same = self.written.of.get() == Some(reading) && refusal.is_none();
        let unit = [("unit", reading.unit.symbol().into())];
        let mut texts = self.written.texts.borrow_mut();
        for side in SeenSide::ALL {
            let entry = self.entry(side);
            let written = &mut texts[side as usize];
            let typing = same && entry.text() != *written;
            *written = reading.text(side);
            if !typing {
                entry.set_text(written);
            }
            let name = tr_args(name_key(side), &unit);
            entry.set_sensitive(refusal.is_none());
            entry.set_tooltip_text(Some(&tooltip_with(name.clone(), refusal)));
            entry.update_property(&[gtk::accessible::Property::Label(&name)]);
        }
        drop(texts);
        self.written.of.set(Some(reading));
        self.title.set_text(&tr_args(TITLE, &unit));
        let cropped = reading.frame.is_some_and(|frame| !frame.crop().is_none());
        self.reset.set_sensitive(refusal.is_none() && cropped);
        let not_cropped = (!cropped).then(|| tr(NOT_CROPPED));
        let reason = refusal.or(not_cropped.as_deref());
        self.reset
            .set_tooltip_text(Some(&tooltip_with(tr(RESET), reason)));
        self.note.set_text(&own.unwrap_or_else(|| tr(NOTE)));
    }

    fn revert(&self, side: SeenSide) {
        let text = self.written.texts.borrow()[side as usize].clone();
        self.entry(side).set_text(&text);
    }
}

pub(super) fn connect(viewer: &Viewer) {
    for side in SeenSide::ALL {
        let entry = viewer.edit_panel.inspector.crop.entry(side);
        super::on_commit(viewer, entry, move |viewer| commit(viewer, side));
    }
    let card = &viewer.edit_panel.inspector.crop;
    card.reset.connect_clicked({
        let viewer = viewer.clone();
        move |reset| {
            let focused = reset.is_focus();
            crop::crop(&viewer, ImageCrop::NONE);
            // Greyed now, it would drop the focus out of the card.
            if focused && !reset.is_sensitive() {
                let first = viewer.edit_panel.inspector.crop.entry(SeenSide::Left);
                first.grab_focus_without_selecting();
            }
        }
    });
}

/// Hides on `side` what its field says, or puts the field back.
pub(crate) fn commit(viewer: &Viewer, side: SeenSide) {
    let card = &viewer.edit_panel.inspector.crop;
    let entry = card.entry(side);
    let typed = entry.text();
    let shown = card.written.texts.borrow()[side as usize].clone();
    if typed == shown || !entry.is_sensitive() {
        return;
    }
    let Some((reading, frame)) =
        (card.written.of.get()).and_then(|reading| Some((reading, reading.frame?)))
    else {
        return card.revert(side);
    };
    let (session_id, selected) = {
        let state = viewer.state.borrow();
        let selected = state.session.as_ref().and_then(super::selected);
        (state.session_id, selected)
    };
    // Typed for a selection that is no longer there, or in another document.
    if session_id != reading.session_id || selected != Some(reading.target) {
        return card.revert(side);
    }
    let length = parse_length(&typed).map(|value| reading.unit.to_points(value));
    let Some(length) = length.filter(|length| *length >= 0.0) else {
        viewer.refuse(&tr(INVALID));
        return card.revert(side);
    };
    // As it reads already, to the field's precision.
    if coordinate(reading.unit, length) == shown {
        return card.revert(side);
    }
    let hidden = frame.hiding(side, reading.page, length);
    if !hidden.is_valid() {
        viewer.refuse(&crop::reason(CropRefusal::OutOfRange));
        return card.revert(side);
    }
    // Before the edit, which refreshes the panel: what was typed is spent.
    card.written.of.set(None);
    crop::crop(viewer, hidden);
    super::refresh(viewer);
}

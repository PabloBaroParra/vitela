//! What the selected text looks like (#958): its font, size and colour, and
//! for one paragraph its alignment and line spacing, on the Edit page's text
//! card under Bold, Italic and Underline. The size and the colour can be
//! changed; the rest is there to be read.
//!
//! It is about the same text the three toggles act on: the selected block, or
//! the texts among several selected items, whatever else is selected with
//! them. Where they differ the row says so, and a value set there goes to all
//! of them.
//!
//! While text is open in the inline editor the values stay readable and
//! greyed. Changing them would mean redrawing the box under the cursor or
//! closing it on text half typed; the toggles can, because a face changes
//! neither the text's place nor its box.
//!
//! The fields commit as the position fields do: on Enter or when the focus
//! leaves, one undo step per change, none for the value already there, and
//! what is no value puts the field back and says why. What cannot change is
//! greyed, with the reason on it and under the rows.
//!
//! The values come from what the inspector asks the page once per selection
//! and edit (`offers`), pending edits and all.

mod read;
#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{Box as GtkBox, Button, DrawingArea, Entry, Grid, InputPurpose, Label, Orientation};
use pdf_document::{Color, Command, StyledText, TextRun};
use pdf_edit::Selection;

use crate::app::annotations::{
    choose_color, color_hex, name_control, paint_color_chip, release_focus, remember_recent_color,
};
use crate::app::i18n::{shortest, tr, tr_args};
use crate::app::state::{
    ContentSelection, DocumentSession, SelectedTextBlock, SessionToken, Viewer,
};
use crate::app::write::refresh_preview;
use crate::app::{selection, update_content_edit_controls};

use super::inspector::on_commit;
use super::{command, image, locks, model, style_toggles};
pub(crate) use read::Look;
use read::{Shared, UNIT};

/// What the card was last written with, so a refresh can tell a size being
/// typed from one that is stale, and a commit what it was typed for.
#[derive(Default)]
struct Written {
    of: RefCell<Option<(Subject, Look)>>,
    size: RefCell<String>,
}

/// Which text the card is about: the session id moves on with every tab
/// switch, so the same runs in another document are other ones.
type Subject = (u64, Vec<TextRun>);

/// A caption and a value that is only read.
#[derive(Clone)]
struct Reading {
    caption: Label,
    value: Label,
}

impl Reading {
    /// Shows `text`, or hides the row.
    fn show(&self, key: &str, text: Option<String>) {
        self.caption.set_visible(text.is_some());
        self.value.set_visible(text.is_some());
        let text = text.unwrap_or_default();
        self.value.set_text(&text);
        // Its end may be cut off for want of room.
        self.value.set_tooltip_text(Some(&text));
        let name = tr_args(
            "edit-text-look-reading",
            &[("caption", tr(key).into()), ("value", text.into())],
        );
        self.value
            .update_property(&[gtk::accessible::Property::Label(&name)]);
    }
}

#[derive(Clone)]
pub(crate) struct TextLookRows {
    pub(crate) root: GtkBox,
    font: Reading,
    pub(crate) size: Entry,
    pub(crate) color: Button,
    color_text: Label,
    chip: DrawingArea,
    chip_color: Rc<Cell<Option<Color>>>,
    alignment: Reading,
    spacing: Reading,
    /// Why what is greyed above is.
    refusal: Label,
    written: Rc<Written>,
}

const FONT: &str = "edit-text-look-font";
const SIZE: &str = "edit-text-look-size";
const COLOR: &str = "edit-text-look-color";
const ALIGNMENT: &str = "edit-text-look-alignment";
const SPACING: &str = "edit-text-look-spacing";
const MIXED: &str = "edit-text-look-mixed";
const UNKNOWN: &str = "edit-text-look-unknown";

impl TextLookRows {
    pub(super) fn build() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 4);
        root.set_visible(false);
        let grid = Grid::new();
        grid.set_column_spacing(4);
        grid.set_row_spacing(4);
        root.append(&grid);
        let caption = |key: &str, row: i32| {
            let caption = Label::new(Some(&tr(key)));
            caption.set_xalign(0.0);
            // A long caption wraps rather than widen the panel.
            caption.set_wrap(true);
            caption.set_max_width_chars(12);
            grid.attach(&caption, 0, row, 1, 1);
            caption
        };
        let ellipsized = || {
            let label = Label::new(None);
            label.set_xalign(0.0);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            label
        };
        let reading = |key: &str, row: i32| {
            let caption = caption(key, row);
            let value = ellipsized();
            value.set_hexpand(true);
            grid.attach(&value, 1, row, 2, 1);
            Reading { caption, value }
        };

        let font = reading(FONT, 0);
        let size = Entry::new();
        // Narrow, so the grid fits the narrowest tools panel.
        size.set_width_chars(4);
        size.set_max_width_chars(8);
        size.set_hexpand(true);
        size.set_input_purpose(InputPurpose::Number);
        caption(SIZE, 1).set_mnemonic_widget(Some(&size));
        grid.attach(&size, 1, 1, 1, 1);
        let unit = Label::new(Some(UNIT));
        unit.add_css_class("edit-hint");
        grid.attach(&unit, 2, 1, 1, 1);

        let chip_color = Rc::new(Cell::new(None));
        let chip = DrawingArea::new();
        chip.set_content_width(20);
        chip.set_content_height(20);
        chip.set_draw_func({
            let color = chip_color.clone();
            move |_, cairo, width, height| {
                if let Some(color) = color.get() {
                    paint_color_chip(cairo, width, height, color);
                }
            }
        });
        let color_text = ellipsized();
        let content = GtkBox::new(Orientation::Horizontal, 6);
        content.append(&chip);
        content.append(&color_text);
        let color = Button::builder().child(&content).hexpand(true).build();
        caption(COLOR, 2).set_mnemonic_widget(Some(&color));
        grid.attach(&color, 1, 2, 2, 1);
        let alignment = reading(ALIGNMENT, 3);
        let spacing = reading(SPACING, 4);

        let refusal = Label::new(None);
        refusal.set_xalign(0.0);
        refusal.set_wrap(true);
        refusal.add_css_class("edit-hint");
        refusal.set_visible(false);
        root.append(&refusal);

        Self {
            root,
            font,
            size,
            color,
            color_text,
            chip,
            chip_color,
            alignment,
            spacing,
            refusal,
            written: Rc::default(),
        }
    }

    /// Whether the cursor is in the size field.
    pub(super) fn has_cursor(&self) -> bool {
        let focused = self.size.root().and_then(|root| root.focus());
        focused.is_some_and(|focused| focused.is_ancestor(&self.size))
    }

    /// Whether what is shown is of the document `session_id`.
    fn is_about(&self, session_id: u64) -> bool {
        let shown = self.written.of.borrow();
        shown.as_ref().is_some_and(|((id, _), _)| *id == session_id)
    }

    fn revert(&self) {
        let text = self.written.size.borrow().clone();
        self.size.set_text(&text);
    }

    fn show(&self, subject: Subject, look: Look, refusal: Option<String>) {
        let own = |own| {
            refusal
                .clone()
                .or_else(|| Some(tr(read::refusal_key(own?))))
        };
        let (no_size, no_color) = (own(look.size_refusal), own(look.color_refusal));
        let note = no_size.as_ref().or(no_color.as_ref());
        self.refusal
            .set_text(note.map(String::as_str).unwrap_or_default());
        self.refusal.set_visible(note.is_some());

        let mixed = || tr(MIXED);
        let font = match &look.font {
            Shared::One(name) if name.is_empty() => tr(UNKNOWN),
            Shared::One(name) => name.clone(),
            Shared::Mixed => mixed(),
        };
        self.font.show(FONT, Some(font));

        // The same text with the same look: a size that differs from what was
        // written is being typed. Anything else is a new reading, and wins
        // over a half-typed value.
        let text = look.size_text();
        let was = self.written.size.replace(text.clone());
        let shown = (subject, look);
        let same = self.written.of.borrow().as_ref() == Some(&shown);
        if !(same && no_size.is_none() && self.size.text() != was) {
            self.size.set_text(&text);
        }
        let look = &shown.1;
        let several = look.size == Shared::Mixed;
        let placeholder = several.then(mixed);
        self.size.set_placeholder_text(placeholder.as_deref());
        let name = tr(if several {
            "edit-text-look-size-name-mixed"
        } else {
            "edit-text-look-size-name"
        });
        name_control(self.size.upcast_ref(), name, no_size.as_deref());

        let (chip, color) = match look.color {
            Shared::One(Some(color)) => (Some(color), color_hex(color)),
            Shared::One(None) => (None, tr(UNKNOWN)),
            Shared::Mixed => (None, mixed()),
        };
        self.chip_color.set(chip);
        self.chip.set_visible(chip.is_some());
        self.chip.queue_draw();
        self.color_text.set_text(&color);
        let name = tr_args("edit-text-look-color-name", &[("color", color.into())]);
        name_control(self.color.upcast_ref(), name, no_color.as_deref());

        let paragraph = look.paragraph;
        let alignment = paragraph.map(|lines| tr(read::alignment_key(lines.alignment)));
        self.alignment.show(ALIGNMENT, alignment);
        let spacing = paragraph.map(|lines| format!("{} {UNIT}", shortest(lines.spacing, 2)));
        self.spacing.show(SPACING, spacing);

        *self.written.of.borrow_mut() = Some(shown);
        self.root.set_visible(true);
    }

    fn hide(&self) {
        *self.written.of.borrow_mut() = None;
        release_focus(self.root.upcast_ref());
        self.root.set_visible(false);
    }
}

/// The text the card is about: the open editor's, which an insertion has
/// none of yet, or the selection's.
fn target(session: &DocumentSession) -> Option<Selection> {
    if let Some(editor) = session.content_editor.as_ref() {
        let runs = if editor.block.is_empty() {
            vec![editor.run.clone()]
        } else {
            editor.block.clone()
        };
        return (!editor.is_insertion).then(|| Selection {
            runs,
            ..Selection::default()
        });
    }
    let (_, members) = super::clipboard::current_selection(session)?;
    (!members.runs.is_empty()).then_some(members)
}

/// Why nothing about the text can be changed now, whatever it is.
fn refusal(viewer: &Viewer, session: &DocumentSession, members: &Selection) -> Option<String> {
    viewer
        .content_edit_refusal()
        .or_else(|| locks::refusal(session, members))
        .or_else(|| (session.content_editor.is_some()).then(|| tr("edit-text-look-editing")))
}

/// Shows the look of the text that is selected or being edited, or nothing.
/// Run by every update of the page's controls, so it asks the page only what
/// was not asked yet.
pub(crate) fn refresh(viewer: &Viewer) {
    let rows = &viewer.edit_panel.text_look;
    let session_id = viewer.state.borrow().session_id;
    let shown = {
        let state = viewer.state.borrow();
        state.session.as_ref().and_then(|session| {
            let members = target(session)?;
            let look = viewer.edit_panel.inspector.text_look(session, &members)?;
            let refusal = refusal(viewer, session, &members);
            Some(((session_id, members.runs), look, refusal))
        })
    };
    match shown {
        Some((subject, look, refusal)) => rows.show(subject, look, refusal),
        // The refresh of an edit lets the block go and selects it again right
        // after: what is being typed by then is not to be lost in between.
        None if rows.is_about(session_id) && viewer.style_toggles.is_reselecting(viewer) => {}
        None => rows.hide(),
    }
}

/// Wires the size field and the colour button.
pub(crate) fn connect(viewer: &Viewer) {
    let rows = &viewer.edit_panel.text_look;
    on_commit(viewer, &rows.size, commit_size);
    rows.color.connect_clicked({
        let viewer = viewer.clone();
        move |_| pick_color(&viewer)
    });
}

/// Records the size that was typed, or puts the field back.
fn commit_size(viewer: &Viewer) {
    let rows = &viewer.edit_panel.text_look;
    let typed = rows.size.text();
    if typed == rows.written.size.borrow().as_str() || !rows.size.is_sensitive() {
        return;
    }
    let Some((runs, look)) = still_selected(viewer) else {
        return rows.revert();
    };
    let Some(size) = read::parse_size(&typed) else {
        viewer.refuse(&tr("edit-text-look-size-invalid"));
        return rows.revert();
    };
    if look.size != Shared::One(size) {
        change(viewer, &runs, Some(size), None);
    }
    // Whatever came of it, the field reads the text again.
    rows.revert();
}

/// The text the card was written for and its look, unless something else is
/// selected by now: a value typed for one text must not land on another.
fn still_selected(viewer: &Viewer) -> Option<(Vec<TextRun>, Look)> {
    let written = viewer.edit_panel.text_look.written.of.borrow();
    let ((id, runs), look) = written.as_ref()?;
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let members = target(session).filter(|_| session.content_editor.is_none())?;
    (state.session_id == *id && members.runs == *runs).then(|| (runs.clone(), look.clone()))
}

/// Asks for a colour and gives it to the text.
fn pick_color(viewer: &Viewer) {
    let Some((runs, look)) = still_selected(viewer) else {
        return;
    };
    let Some(token) = token(viewer) else {
        return;
    };
    let now = match look.color {
        Shared::One(color) => color,
        Shared::Mixed => None,
    };
    let initial = now.unwrap_or(Color { r: 0, g: 0, b: 0 });
    choose_color(
        viewer,
        &tr("edit-text-look-color-title"),
        initial,
        move |viewer, color| {
            // Anything could have been edited or opened while the dialog was up.
            if self::token(viewer) == Some(token) {
                apply_color(viewer, &runs, now, color);
            }
        },
    );
}

/// Gives `runs` the colour `color`, unless `now` says all of them have it.
fn apply_color(viewer: &Viewer, runs: &[TextRun], now: Option<Color>, color: Color) {
    if now != Some(color) && change(viewer, runs, None, Some(color)) {
        remember_recent_color(viewer, color);
    }
}

fn token(viewer: &Viewer) -> Option<SessionToken> {
    let state = viewer.state.borrow();
    Some(SessionToken {
        generation: state.generation,
        edit_revision: state.session.as_ref()?.edit_revision,
    })
}

/// Gives `runs` a size, a colour or both as one undo step, and keeps what is
/// selected selected. Returns whether it was done; a refusal is said.
fn change(viewer: &Viewer, runs: &[TextRun], size: Option<f64>, fill: Option<Color>) -> bool {
    if let Some(refusal) = viewer.content_edit_refusal() {
        viewer.refuse(&refusal);
        return false;
    }
    let result = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return false;
        };
        queue(session, runs, size, fill)
    };
    let done = result.is_ok();
    match result {
        Ok(()) => {
            if let Some(session) = viewer.state.borrow().session.as_ref() {
                style_toggles::keep_block(viewer, session);
            }
            refresh_preview(viewer, tr("edit-text-look-done"));
        }
        Err(reason) => viewer.refuse(&reason),
    }
    update_content_edit_controls(viewer);
    selection::redraw(viewer);
    done
}

/// Records the edit, and has what was selected selected as it is after it:
/// the same runs, however they read together with the rest by now.
fn queue(
    session: &mut DocumentSession,
    runs: &[TextRun],
    size: Option<f64>,
    fill: Option<Color>,
) -> Result<(), String> {
    // A lock on anything selected holds the rest, as for every other edit.
    if let Some(locked) = locks::selected_refusal(session) {
        return Err(locked);
    }
    let command = Command::SetTextStyle {
        texts: runs.iter().cloned().map(StyledText::single).collect(),
        size,
        fill: fill.map(read::rgb_of),
        boxes: Vec::new(),
        lines: Vec::new(),
    };
    let block = session.selected_text_block.as_ref();
    let block = block.map(|selected| selected.page_index);
    let held = Selection {
        runs: runs.to_vec(),
        ..Selection::default()
    };
    let several = session.content_selection.as_ref();
    let several = several.map(|held| (held.page_index, held.members.clone()));
    let generation = session.content_checkpoints.generation();
    command::record_text_style(session, command).map_err(|failure| match failure {
        Ok(refusal) => tr(read::refusal_key(refusal)),
        Err(message) => message,
    })?;
    if let Some((page_index, members)) = several {
        let same_base = session.content_checkpoints.generation() == generation;
        session.content_selection =
            shown_now(session, &members, same_base).map(|members| ContentSelection {
                page_index,
                members,
            });
    }
    if let Some(page_index) = block {
        let now = shown_now(session, &held, true).map(|now| model::as_block(now.runs));
        session.selected_text_block = now.map(|(run, block)| SelectedTextBlock {
            page_index,
            run,
            block,
        });
        // Read before the edit, and hit-tested by the next press.
        if let Some(page) = session.pages.get_mut(page_index) {
            page.content = None;
        }
    }
    Ok(())
}

type Queued<'a> = (
    &'a [StyledText],
    &'a [(pdf_document::PathItem, pdf_document::Rect)],
);

/// The edit just recorded, as the queue has it: measured, and by the names of
/// the base it is on.
fn queued(session: &DocumentSession) -> Option<Queued<'_>> {
    let entries = session.document_model.as_ref()?.pending_edits.entries();
    match entries.last()? {
        Command::SetTextStyle { texts, lines, .. } => Some((texts, lines)),
        _ => None,
    }
}

/// `held` as the page shows it after the edit just recorded. The text is read
/// off the queue, which knows what became of each run; the rest goes by its
/// id, or by where it is once a checkpoint gave it another. `None` when one
/// of them cannot be told.
fn shown_now(session: &DocumentSession, held: &Selection, same_base: bool) -> Option<Selection> {
    let (texts, lines) = queued(session)?;
    let page = texts.first()?.runs().next()?.page;
    let content = image::pending_content(session, page)?;
    let runs = texts.iter().flat_map(|text| text.runs());
    let runs = runs.map(|run| content.text_run(run.id).cloned());
    let images = held.images.iter().map(|item| {
        if same_base {
            return content.image(item.id).cloned();
        }
        only(content.images.iter().filter(|now| now.bbox == item.bbox))
    });
    let paths = held.paths.iter().map(|item| {
        if same_base {
            return content.path(item.id).cloned();
        }
        // A line under the text went along with it.
        let moved = lines.iter().find(|(line, _)| line.bbox == item.bbox);
        let bbox = moved.map_or(item.bbox, |(_, bbox)| *bbox);
        only(content.paths.iter().filter(|now| now.bbox == bbox))
    });
    Some(Selection {
        runs: runs.collect::<Option<_>>()?,
        images: images.collect::<Option<_>>()?,
        paths: paths.collect::<Option<_>>()?,
    })
}

fn only<'a, T: Clone + 'a>(mut items: impl Iterator<Item = &'a T>) -> Option<T> {
    let first = items.next()?;
    items.next().is_none().then(|| first.clone())
}

/// The messages this module picks by what the text is; those it names
/// outright are not among them.
#[cfg(test)]
pub(crate) fn message_keys() -> Vec<&'static str> {
    use pdf_edit::{Alignment, TextStyleRefusal};
    let refusals = [
        TextStyleRefusal::Invisible,
        TextStyleRefusal::Clips,
        TextStyleRefusal::OutlineOnly,
        TextStyleRefusal::DrawnGlyphs,
        TextStyleRefusal::DrawnAgain,
        TextStyleRefusal::NoSize,
        TextStyleRefusal::BorrowedColour,
        TextStyleRefusal::SizeOutOfRange,
    ];
    let alignments = [Alignment::Left, Alignment::Center, Alignment::Right];
    let rows = [FONT, SIZE, COLOR, ALIGNMENT, SPACING, MIXED, UNKNOWN];
    (rows.into_iter())
        .chain(refusals.map(read::refusal_key))
        .chain(alignments.map(read::alignment_key))
        .collect()
}

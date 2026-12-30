//! What the selected text looks like (#958): its font, size, letter spacing
//! (#970) and colour, and for one paragraph its alignment and line spacing
//! (#967), on the Edit page's text card under Bold, Italic and Underline.
//!
//! The font can become one of the three a text can be given (#1072). One it has
//! that is none of them comes before them in the list, and is there only while
//! the text has it.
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
//! Which of Left, Center, Right and Justified is down is where the lines are,
//! so a press that moves none of them leaves the buttons as they were.
//!
//! The fields commit as the position fields do: on Enter or when the focus
//! leaves, one undo step per change, none for the value already there, and
//! what is no value puts the field back and says why. A press of an edge
//! leaves the focus in the field, so it commits what was typed there first.
//! What cannot change is greyed, with the reason on it and under the rows.
//!
//! The values come from what the inspector asks the page once per selection
//! and edit (`offers`), pending edits and all.

mod read;
#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{
    Box as GtkBox, Button, DrawingArea, DropDown, Entry, Grid, InputPurpose, Label, Orientation,
    StringList, ToggleButton,
};
use pdf_document::{
    Arrange, Color, Command, FontFamily, LineAlign, LineAnchor, StyledText, TextRun,
};
use pdf_edit::Selection;

use crate::app::annotations::{
    choose_color, color_hex, font_label, name_control, narrow_list, paint_color_chip,
    release_focus, remember_recent_color,
};
use crate::app::i18n::{tr, tr_args};
use crate::app::state::{
    ContentSelection, DocumentSession, SelectedTextBlock, SessionToken, Viewer,
};
use crate::app::write::refresh_preview;
use crate::app::{selection, update_content_edit_controls};

use super::inspector::{on_commit, on_leave};
use super::{command, image, locks, model, style_toggles};
#[cfg(test)]
pub(crate) use read::color_of;
pub(crate) use read::{refusal_key, rgb_of, Look, Shared};
use read::{Font, UNIT};

/// What the card was last written with, so a refresh can tell a size being
/// typed from one that is stale, and a commit what it was typed for.
#[derive(Default)]
struct Written {
    of: RefCell<Option<(Subject, Look)>>,
    size: RefCell<String>,
    letters: RefCell<String>,
    spacing: RefCell<String>,
    /// Whether the list of fonts is being written, and nobody chooses from it.
    is_listing: Cell<bool>,
}

/// Which text the card is about: the session id moves on with every tab
/// switch, so the same runs in another document are other ones.
type Subject = (u64, Vec<TextRun>);

#[derive(Clone)]
pub(crate) struct TextLookRows {
    pub(crate) root: GtkBox,
    /// The three fonts a text can be given, after an entry for what it has
    /// when that is another one, several, or not known.
    pub(crate) font: DropDown,
    fonts: StringList,
    pub(crate) size: Entry,
    /// What is added between the letters.
    pub(crate) letters: Entry,
    pub(crate) color: Button,
    color_text: Label,
    chip: DrawingArea,
    chip_color: Rc<Cell<Option<Color>>>,
    /// One for each of [`ALIGNMENTS`].
    pub(crate) alignment: [ToggleButton; 4],
    pub(crate) spacing: Entry,
    /// What is only there for a paragraph.
    paragraph: Vec<gtk::Widget>,
    /// Why what is greyed above is.
    refusal: Label,
    written: Rc<Written>,
}

const ALIGNMENTS: [LineAlign; 4] = [
    LineAlign::To(LineAnchor::Left),
    LineAlign::To(LineAnchor::Center),
    LineAlign::To(LineAnchor::Right),
    LineAlign::Justified,
];

const FONT: &str = "edit-text-look-font";
const SIZE: &str = "edit-text-look-size";
const LETTERS: &str = "edit-text-look-letters";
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

        let fonts = StringList::new(&FontFamily::ALL.map(font_label));
        let font = narrow_list(&fonts);
        caption(FONT, 0).set_mnemonic_widget(Some(&font));
        grid.attach(&font, 1, 0, 2, 1);
        let field = |key: &str, row: i32| {
            let entry = Entry::new();
            // Narrow, so the grid fits the narrowest tools panel.
            entry.set_width_chars(4);
            entry.set_max_width_chars(8);
            entry.set_hexpand(true);
            entry.set_input_purpose(InputPurpose::Number);
            let caption = caption(key, row);
            caption.set_mnemonic_widget(Some(&entry));
            grid.attach(&entry, 1, row, 1, 1);
            let unit = Label::new(Some(UNIT));
            unit.add_css_class("edit-hint");
            grid.attach(&unit, 2, row, 1, 1);
            (entry, caption, unit)
        };
        let (size, ..) = field(SIZE, 1);
        let (letters, ..) = field(LETTERS, 2);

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
        let color_text = Label::new(None);
        color_text.set_xalign(0.0);
        color_text.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let content = GtkBox::new(Orientation::Horizontal, 6);
        content.append(&chip);
        content.append(&color_text);
        let color = Button::builder().child(&content).hexpand(true).build();
        caption(COLOR, 3).set_mnemonic_widget(Some(&color));
        grid.attach(&color, 1, 3, 2, 1);

        // Words, below their caption: the shell has no icons for these. Two
        // by two, since four in a row would cut off most of each.
        let aligned = caption(ALIGNMENT, 4);
        let buttons = Grid::builder()
            .row_spacing(2)
            .column_spacing(2)
            .column_homogeneous(true)
            .accessible_role(gtk::AccessibleRole::Group)
            .build();
        buttons.add_css_class("edit-align-buttons");
        buttons.update_property(&[gtk::accessible::Property::Label(&tr(ALIGNMENT))]);
        let mut cells = (0..2).flat_map(|row| [(0, row), (1, row)]);
        let alignment = ALIGNMENTS.map(|align| {
            let button = ToggleButton::with_label(&tr(read::alignment_key(align)));
            button.add_css_class("edit-tile");
            if let Some(label) = button.child().and_downcast::<Label>() {
                label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            }
            // The page keeps its keys, as when text is made bold.
            button.set_focus_on_click(false);
            let (column, row) = cells.next().unwrap_or_default();
            buttons.attach(&button, column, row, 1, 1);
            button
        });
        grid.attach(&buttons, 0, 5, 3, 1);
        let (spacing, spaced, unit) = field(SPACING, 6);
        let paragraph = vec![
            aligned.upcast(),
            buttons.upcast(),
            spaced.upcast(),
            spacing.clone().upcast(),
            unit.upcast(),
        ];

        let refusal = Label::new(None);
        refusal.set_xalign(0.0);
        refusal.set_wrap(true);
        refusal.add_css_class("edit-hint");
        refusal.set_visible(false);
        root.append(&refusal);

        Self {
            root,
            font,
            fonts,
            size,
            letters,
            color,
            color_text,
            chip,
            chip_color,
            alignment,
            spacing,
            paragraph,
            refusal,
            written: Rc::default(),
        }
    }

    /// Whether the cursor is in one of the fields, or in the list of fonts:
    /// taken from there, that would close under whoever has it open.
    pub(super) fn has_cursor(&self) -> bool {
        let focused = self.size.root().and_then(|root| root.focus());
        focused.is_some_and(|focused| {
            let list: &gtk::Widget = self.font.upcast_ref();
            let fields = [&self.size, &self.letters, &self.spacing];
            let fields = fields.map(|field| field.upcast_ref());
            ([list].into_iter().chain(fields))
                .any(|field| focused == *field || focused.is_ancestor(field))
        })
    }

    /// Whether what is shown is of the document `session_id`.
    fn is_about(&self, session_id: u64) -> bool {
        let shown = self.written.of.borrow();
        shown.as_ref().is_some_and(|((id, _), _)| *id == session_id)
    }

    fn revert_size(&self) {
        let text = self.written.size.borrow().clone();
        self.size.set_text(&text);
    }

    fn revert_letters(&self) {
        let text = self.written.letters.borrow().clone();
        self.letters.set_text(&text);
    }

    fn revert_spacing(&self) {
        let text = self.written.spacing.borrow().clone();
        self.spacing.set_text(&text);
    }

    /// Has the list say the font the text has, whatever was chosen in it.
    fn show_font(&self) {
        let shown = self.written.of.borrow();
        let Some((_, look)) = shown.as_ref() else {
            return;
        };
        let family = match look.font {
            Shared::One(Font::Family(family)) => Some(family),
            _ => None,
        };
        let own = family.is_none().then(|| font_text(look));
        let own: Vec<&str> = own.iter().map(String::as_str).collect();
        let had = self.own_font_count();
        self.written.is_listing.set(true);
        if (0..had)
            .map(|at| self.fonts.string(at))
            .ne(own.iter().map(|own| Some((*own).into())))
        {
            self.fonts.splice(0, had, &own);
        }
        let at = FontFamily::ALL.iter().position(|of| Some(*of) == family);
        self.font.set_selected(at.unwrap_or_default() as u32);
        self.written.is_listing.set(false);
    }

    /// How many entries of the list come before the fonts a text can be given.
    fn own_font_count(&self) -> u32 {
        self.fonts.n_items() - FontFamily::ALL.len() as u32
    }

    /// The font that is chosen in the list; `None` for the text's own.
    fn chosen_font(&self) -> Option<FontFamily> {
        let at = self.font.selected().checked_sub(self.own_font_count())?;
        FontFamily::ALL.get(at as usize).copied()
    }

    /// Has the button down that says where the lines are. A press moves it,
    /// whatever comes of the press.
    fn show_alignment(&self) {
        let shown = self.written.of.borrow();
        let align = shown.as_ref().and_then(|(_, look)| look.align());
        for (button, of) in self.alignment.iter().zip(ALIGNMENTS) {
            button.set_active(align == Some(of));
        }
    }

    fn show(&self, subject: Subject, look: Look, refusal: Option<String>) {
        let own = |own| {
            refusal
                .clone()
                .or_else(|| Some(tr(read::refusal_key(own?))))
        };
        let (no_size, no_color) = (own(look.size_refusal), own(look.color_refusal));
        let no_lines = own(look.paragraph.as_ref().and_then(|lines| lines.refusal));
        let no_lines = no_lines.filter(|_| look.paragraph.is_some());
        let no_spacing = no_lines.clone().or_else(|| {
            let lines = look.paragraph.as_ref()?;
            Some(tr(read::refusal_key(lines.spacing_refusal?)))
        });
        let no_justifying = no_lines.clone().or_else(|| {
            let lines = look.paragraph.as_ref()?;
            Some(tr(read::refusal_key(lines.justify_refusal?)))
        });
        let no_edge = no_lines.clone().or_else(|| {
            let lines = look.paragraph.as_ref()?;
            Some(tr(read::refusal_key(lines.edge_refusal?)))
        });
        let notes = [&no_size, &no_color, &no_spacing, &no_justifying, &no_edge];
        let note = notes.into_iter().find_map(Option::as_ref);
        self.refusal
            .set_text(note.map(String::as_str).unwrap_or_default());
        self.refusal.set_visible(note.is_some());

        let mixed = || tr(MIXED);
        // The same text with the same look: a value that differs from what was
        // written is being typed. Anything else is a new reading, and wins
        // over a half-typed value.
        let texts = (look.size_text(), look.letters_text(), look.spacing_text());
        let shown = (subject, look);
        let same = self.written.of.borrow().as_ref() == Some(&shown);
        for (entry, written, text, refused) in [
            (&self.size, &self.written.size, texts.0, &no_size),
            (&self.letters, &self.written.letters, texts.1, &no_size),
            (&self.spacing, &self.written.spacing, texts.2, &no_spacing),
        ] {
            let was = written.replace(text.clone());
            if !(same && refused.is_none() && entry.text() != was) {
                entry.set_text(&text);
            }
        }
        let look = &shown.1;
        // Its end may be cut off for want of room, and its name has all of it.
        let name = tr_args(
            "edit-text-look-font-name",
            &[("font", font_text(look).into())],
        );
        name_control(self.font.upcast_ref(), name, no_size.as_deref());
        // Both change what the letters take up, so the text takes both or none.
        for (entry, value, name, mixed_name) in [
            (
                &self.size,
                &look.size,
                "edit-text-look-size-name",
                "edit-text-look-size-name-mixed",
            ),
            (
                &self.letters,
                &look.letters,
                "edit-text-look-letters-name",
                "edit-text-look-letters-name-mixed",
            ),
        ] {
            let several = *value == Shared::Mixed;
            let placeholder = several.then(mixed);
            entry.set_placeholder_text(placeholder.as_deref());
            let name = tr(if several { mixed_name } else { name });
            name_control(entry.upcast_ref(), name, no_size.as_deref());
        }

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

        for widget in &self.paragraph {
            if look.paragraph.is_none() {
                release_focus(widget);
            }
            widget.set_visible(look.paragraph.is_some());
        }
        for (button, align) in self.alignment.iter().zip(ALIGNMENTS) {
            let name = tr(read::align_key(align));
            let refused = match align {
                LineAlign::To(_) => &no_edge,
                LineAlign::Justified => &no_justifying,
            };
            name_control(button.upcast_ref(), name, refused.as_deref());
        }
        let name = tr("edit-text-look-spacing-name");
        name_control(self.spacing.upcast_ref(), name, no_spacing.as_deref());

        *self.written.of.borrow_mut() = Some(shown);
        self.show_font();
        self.show_alignment();
        self.root.set_visible(true);
    }

    fn hide(&self) {
        *self.written.of.borrow_mut() = None;
        release_focus(self.root.upcast_ref());
        self.root.set_visible(false);
    }
}

/// The font of the text as the card says it.
fn font_text(look: &Look) -> String {
    match &look.font {
        Shared::One(Font::Family(family)) => font_label(*family).to_string(),
        Shared::One(Font::Other(name)) if name.is_empty() => tr(UNKNOWN),
        Shared::One(Font::Other(name)) => name.clone(),
        Shared::Mixed => tr(MIXED),
    }
}

/// The text the card is about: the open editor's, which an insertion has
/// none of yet, or the selection's.
pub(super) fn target(session: &DocumentSession) -> Option<Selection> {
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

/// Wires the fields and the buttons.
pub(crate) fn connect(viewer: &Viewer) {
    let rows = &viewer.edit_panel.text_look;
    rows.font.connect_selected_notify({
        let viewer = viewer.clone();
        move |_| pick_font(&viewer)
    });
    on_commit(viewer, &rows.size, |viewer| {
        commit_size(viewer);
    });
    on_commit(viewer, &rows.letters, |viewer| {
        commit_letters(viewer);
    });
    on_leave(viewer, &rows.spacing, |viewer| {
        commit_spacing(viewer, false);
    });
    rows.spacing.connect_activate({
        let viewer = viewer.clone();
        move |_| {
            commit_spacing(&viewer, true);
        }
    });
    for (button, align) in rows.alignment.iter().zip(ALIGNMENTS) {
        button.connect_clicked({
            let viewer = viewer.clone();
            move |_| press_alignment(&viewer, align)
        });
    }
    rows.color.connect_clicked({
        let viewer = viewer.clone();
        move |_| pick_color(&viewer)
    });
}

/// Commits what is still being typed in the fields, for a press that acts on
/// the text as it reads there and leaves the focus where it is. Returns
/// whether none of it was refused.
pub(super) fn commit_fields(viewer: &Viewer) -> bool {
    commit_size(viewer) && commit_letters(viewer) && commit_spacing(viewer, false)
}

/// Records the size that was typed, or puts the field back. Returns false for
/// what was refused, as the other two do.
fn commit_size(viewer: &Viewer) -> bool {
    let rows = &viewer.edit_panel.text_look;
    let typed = rows.size.text();
    if typed == rows.written.size.borrow().as_str() || !rows.size.is_sensitive() {
        return true;
    }
    let Some((runs, look)) = still_selected(viewer) else {
        rows.revert_size();
        return true;
    };
    let Some(size) = read::parse_size(&typed) else {
        viewer.refuse(&tr("edit-text-look-size-invalid"));
        rows.revert_size();
        return false;
    };
    let done = look.size == Shared::One(size) || {
        let size = Some(size);
        change(
            viewer,
            &runs,
            Change {
                size,
                ..Change::default()
            },
        )
    };
    // Whatever came of it, the field reads the text again.
    rows.revert_size();
    done
}

/// Records the letter spacing that was typed, or puts the field back.
fn commit_letters(viewer: &Viewer) -> bool {
    let rows = &viewer.edit_panel.text_look;
    let typed = rows.letters.text();
    if typed == rows.written.letters.borrow().as_str() || !rows.letters.is_sensitive() {
        return true;
    }
    let Some((runs, look)) = still_selected(viewer) else {
        rows.revert_letters();
        return true;
    };
    let Some(letters) = read::parse_letters(&typed) else {
        viewer.refuse(&tr("edit-text-look-letters-invalid"));
        rows.revert_letters();
        return false;
    };
    let done = look.letters == Shared::One(letters) || {
        let letters = Some(letters);
        change(
            viewer,
            &runs,
            Change {
                letters,
                ..Change::default()
            },
        )
    };
    rows.revert_letters();
    done
}

/// Records the line spacing that was typed, or puts the field back. The one it
/// shows is that of the lines on average, and where they are uneven it is a
/// change when it is `entered`, and none when the field is only left.
fn commit_spacing(viewer: &Viewer, entered: bool) -> bool {
    let rows = &viewer.edit_panel.text_look;
    let typed = rows.spacing.text();
    let untouched = typed == rows.written.spacing.borrow().as_str();
    if untouched && !entered || !rows.spacing.is_sensitive() {
        return true;
    }
    let Some((runs, look)) = still_selected(viewer) else {
        rows.revert_spacing();
        return true;
    };
    let Some(spacing) = read::parse_spacing(&typed) else {
        viewer.refuse(&tr("edit-text-look-spacing-invalid"));
        rows.revert_spacing();
        return false;
    };
    let even = (look.paragraph.as_ref()).is_none_or(|lines| lines.is_evenly_spaced());
    let done = (look.spacing() == Some(spacing) && even) || {
        let leading = Some(spacing);
        change(
            viewer,
            &runs,
            Change::arrange(Arrange {
                align: None,
                leading,
            }),
        )
    };
    rows.revert_spacing();
    done
}

/// Puts the lines of the paragraph to an edge or to both, unless they are
/// there, once what was being typed in the fields is committed.
fn press_alignment(viewer: &Viewer, align: LineAlign) {
    let rows = &viewer.edit_panel.text_look;
    // What was refused is put back, and the edge is given all the same.
    commit_size(viewer);
    commit_letters(viewer);
    commit_spacing(viewer, false);
    if let Some((runs, look)) = still_selected(viewer) {
        let lines = look.paragraph.filter(|lines| lines.refusal.is_none());
        if lines.is_some_and(|lines| !lines.is_at(align)) {
            let align = Some(align);
            change(
                viewer,
                &runs,
                Change::arrange(Arrange {
                    align,
                    leading: None,
                }),
            );
        }
    }
    rows.show_alignment();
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

/// Gives the text the font chosen in the list, unless the card put it there.
fn pick_font(viewer: &Viewer) {
    let rows = &viewer.edit_panel.text_look;
    if rows.written.is_listing.get() {
        return;
    }
    if let Some((family, (runs, look))) = rows.chosen_font().zip(still_selected(viewer)) {
        if look.font != Shared::One(Font::Family(family)) {
            let family = Some(family);
            change(
                viewer,
                &runs,
                Change {
                    family,
                    ..Change::default()
                },
            );
        }
    }
    // Whatever came of it, the list reads the text again.
    rows.show_font();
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
    let fill = Some(color);
    if now != fill
        && change(
            viewer,
            runs,
            Change {
                fill,
                ..Change::default()
            },
        )
    {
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

/// What is asked of the text; what is `None` stays.
#[derive(Clone, Copy, Default)]
struct Change {
    family: Option<FontFamily>,
    size: Option<f64>,
    letters: Option<f64>,
    fill: Option<Color>,
    arrange: Option<Arrange>,
}

impl Change {
    fn arrange(arrange: Arrange) -> Self {
        Self {
            arrange: Some(arrange),
            ..Self::default()
        }
    }
}

/// Changes `runs` as one undo step, and keeps what is selected selected.
/// Returns whether it was done; a refusal is said.
fn change(viewer: &Viewer, runs: &[TextRun], change: Change) -> bool {
    let command = Command::SetTextStyle {
        texts: runs.iter().cloned().map(StyledText::single).collect(),
        family: change.family,
        size: change.size,
        fill: change.fill.map(read::rgb_of),
        letter_spacing: change.letters,
        arrange: change.arrange,
        boxes: Vec::new(),
        word_spacings: Vec::new(),
        lines: Vec::new(),
    };
    record_keeping(viewer, runs, "edit-text-look-done", |session| {
        command::record_text_style(session, command).map_err(|failure| match failure {
            Ok(refusal) => tr(read::refusal_key(refusal)),
            Err(message) => message,
        })
    })
}

/// Records an edit of `runs` with `record`, says `done` and keeps what is
/// selected selected. Returns whether it was done; a refusal is said.
pub(super) fn record_keeping(
    viewer: &Viewer,
    runs: &[TextRun],
    done: &str,
    record: impl FnOnce(&mut DocumentSession) -> Result<(), String>,
) -> bool {
    if let Some(refusal) = viewer.content_edit_refusal() {
        viewer.refuse(&refusal);
        return false;
    }
    let result = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return false;
        };
        queue(session, runs, record)
    };
    let recorded = result.is_ok();
    match result {
        Ok(()) => {
            if let Some(session) = viewer.state.borrow().session.as_ref() {
                style_toggles::keep_block(viewer, session);
            }
            refresh_preview(viewer, tr(done));
        }
        Err(reason) => viewer.refuse(&reason),
    }
    update_content_edit_controls(viewer);
    selection::redraw(viewer);
    recorded
}

/// Records the edit, and has what was selected selected as it is after it:
/// the same runs, however they read together with the rest by now.
fn queue(
    session: &mut DocumentSession,
    runs: &[TextRun],
    record: impl FnOnce(&mut DocumentSession) -> Result<(), String>,
) -> Result<(), String> {
    // A lock on anything selected holds the rest, as for every other edit.
    if let Some(locked) = locks::selected_refusal(session) {
        return Err(locked);
    }
    let block = session.selected_text_block.as_ref();
    let block = block.map(|selected| selected.page_index);
    let held = Selection {
        runs: runs.to_vec(),
        ..Selection::default()
    };
    let several = session.content_selection.as_ref();
    let several = several.map(|held| (held.page_index, held.members.clone()));
    let before = (session.content_checkpoints.generation(), entries(session));
    record(session)?;
    let same_base = session.content_checkpoints.generation() == before.0;
    // A look folds into the restyle the runs have in the queue already, and
    // then the last entry is about other text. They kept their names.
    let folded = same_base && entries(session) == before.1;
    if let Some((page_index, members)) = several {
        session.content_selection =
            shown_now(session, &members, same_base, folded).map(|members| ContentSelection {
                page_index,
                members,
            });
    }
    if let Some(page_index) = block {
        let now = shown_now(session, &held, same_base, folded).map(|now| model::as_block(now.runs));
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

fn entries(session: &DocumentSession) -> usize {
    let document = session.document_model.as_ref();
    document.map_or(0, |document| document.pending_edits.entries().len())
}

/// The texts of the edit just recorded and the lines it takes along.
type Queued<'a> = (
    &'a [StyledText],
    &'a [(pdf_document::PathItem, pdf_document::Rect)],
);

/// The edit just recorded, as the queue has it: measured, and by the names of
/// the base it is on. `None` for one of looks alone, which moves nothing and
/// names only the runs whose look it changed.
fn queued(session: &DocumentSession) -> Option<Queued<'_>> {
    let entries = session.document_model.as_ref()?.pending_edits.entries();
    let last = match entries.last()? {
        Command::Batch(parts) => parts.last()?,
        single => single,
    };
    match last {
        Command::SetTextStyle { texts, lines, .. } => Some((texts, lines)),
        _ => None,
    }
}

/// `held` as the page shows it after the edit just recorded. Text that may
/// have moved is read off the queue, which knows what became of each run,
/// unless the edit `folded` into an older entry; the rest goes by its id, or
/// by where it is once a checkpoint gave it another. `None` when one of them
/// cannot be told.
fn shown_now(
    session: &DocumentSession,
    held: &Selection,
    same_base: bool,
    folded: bool,
) -> Option<Selection> {
    let queued = queued(session).filter(|_| !folded);
    let page = match queued {
        Some((texts, _)) => texts.first()?.runs().next()?.page,
        None => held.runs.first()?.page,
    };
    let content = image::pending_content(session, page)?;
    let runs: Option<Vec<_>> = match queued {
        Some((texts, _)) => (texts.iter().flat_map(|text| text.runs()))
            .map(|run| content.text_run(run.id).cloned())
            .collect(),
        // By its id where that still names it: a checkpoint gives others.
        None => (held.runs.iter())
            .map(|run| {
                let kept = content.text_run(run.id).filter(|now| is_same(now, run));
                let same = || only(content.text_runs.iter().filter(|now| is_same(now, run)));
                kept.cloned().or_else(same)
            })
            .collect(),
    };
    let lines = queued.map_or(&[][..], |(_, lines)| lines);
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
        runs: runs?,
        images: images.collect::<Option<_>>()?,
        paths: paths.collect::<Option<_>>()?,
    })
}

/// Whether `now` is `run` under another id: what it says, where it was.
fn is_same(now: &TextRun, run: &TextRun) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    now.text == run.text && near(now.bbox.x, run.bbox.x) && near(now.bbox.y, run.bbox.y)
}

fn only<'a, T: Clone + 'a>(mut items: impl Iterator<Item = &'a T>) -> Option<T> {
    let first = items.next()?;
    items.next().is_none().then(|| first.clone())
}

/// The messages this module picks by what the text is; those it names
/// outright are not among them.
#[cfg(test)]
pub(crate) fn message_keys() -> Vec<&'static str> {
    use pdf_edit::TextStyleRefusal;
    let refusals = [
        TextStyleRefusal::Invisible,
        TextStyleRefusal::Clips,
        TextStyleRefusal::OutlineOnly,
        TextStyleRefusal::DrawnGlyphs,
        TextStyleRefusal::DrawnAgain,
        TextStyleRefusal::NoSize,
        TextStyleRefusal::BorrowedColour,
        TextStyleRefusal::SizeOutOfRange,
        TextStyleRefusal::NotOneParagraph,
        TextStyleRefusal::SharedLine,
        TextStyleRefusal::PaintedTwice,
        TextStyleRefusal::InTheWay,
        TextStyleRefusal::TextBeside,
        TextStyleRefusal::NotLevel,
        TextStyleRefusal::InForm,
        TextStyleRefusal::Clipped,
        TextStyleRefusal::SpacingOutOfRange,
        TextStyleRefusal::LetterSpacingOutOfRange,
        TextStyleRefusal::NoSpaces,
        TextStyleRefusal::GapsTooWide,
        TextStyleRefusal::WordsPutApart,
        TextStyleRefusal::LettersMissing,
    ];
    let rows = [
        FONT, SIZE, LETTERS, COLOR, ALIGNMENT, SPACING, MIXED, UNKNOWN,
    ];
    (rows.into_iter())
        .chain(refusals.map(read::refusal_key))
        .chain(ALIGNMENTS.map(read::alignment_key))
        .chain(ALIGNMENTS.map(read::align_key))
        .collect()
}

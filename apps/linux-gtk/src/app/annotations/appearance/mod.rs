//! The Appearance card (#954): what the selected annotation looks like, as
//! fields that change it.
//!
//! It is on the Annotate page while one annotation of ours is selected, and
//! shows only what that annotation has: a colour always, then opacity, stroke
//! width and line style, or a text box's font and size. Notes, stamps and
//! comments the file carried have none of it and get no card.
//!
//! The card is the one place that changes a selection's look. The toolbar's
//! width, opacity and line style menus are about the next ink or shape, and
//! step aside while the card is up and no such tool is armed (`toolbar`).
//!
//! The fields commit as the Edit page's position fields do: on Enter or when
//! the focus leaves, one undo step per change, none for the value already
//! there, and what is no value puts the field back and says why. When the
//! annotation cannot change, its values stay readable, greyed, under a note
//! with the reason.

mod look;
#[cfg(test)]
mod tests;
mod text_box;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{
    Box as GtkBox, Button, DrawingArea, DropDown, Entry, Grid, InputPurpose, Label, MenuButton,
    Orientation, StringList,
};
use pdf_document::annotation::DashPattern;
use pdf_document::{AnnotationId, Color, FontFamily};

use crate::app::content_edit::inspector::on_commit;
use crate::app::i18n::{tr, tr_args};
use crate::app::shortcuts::tooltip_with;
use crate::app::state::Viewer;

use super::edit::COMMENT_LOCKED_CHANGE;
use super::recent_colors::color_hex;
use super::style::{
    annotation_opacity, annotation_opacity_mut, change_selected, dash_label, paint_color_chip,
    stroke_dash, stroke_dash_mut, stroke_width, stroke_width_mut,
};
use look::{Field, Look, Typed};

/// Which annotation the card is about. The session id moves on with every
/// tab switch, so the same number in another document is another one.
type Subject = (u64, AnnotationId);

/// A caption and what it names, shown and hidden together.
#[derive(Clone)]
struct Row(Vec<gtk::Widget>);

impl Row {
    fn show(&self, shown: bool) {
        for cell in &self.0 {
            if !shown {
                release_focus(cell);
            }
            cell.set_visible(shown);
        }
    }
}

/// What the card was last written with, so a refresh can tell a field being
/// typed in from one that is stale, and a choice made from one set.
#[derive(Default)]
struct Written {
    of: Cell<Option<(Subject, Look)>>,
    texts: RefCell<[String; 3]>,
}

#[derive(Clone)]
pub(crate) struct AppearanceCard {
    pub(crate) root: GtkBox,
    /// Why every control below is greyed, shown while they are.
    refusal: Label,
    color_caption: Label,
    pub(super) color: Button,
    color_text: Label,
    chip: DrawingArea,
    chip_color: Rc<Cell<Color>>,
    pub(super) recent_colors: MenuButton,
    entries: [Entry; 3],
    entry_rows: [Row; 3],
    pub(super) dash: DropDown,
    dash_row: Row,
    pub(super) font: DropDown,
    font_row: Row,
    written: Rc<Written>,
}

pub(crate) fn font_label(font: FontFamily) -> &'static str {
    match font {
        FontFamily::Helvetica => "Helvetica",
        FontFamily::TimesRoman => "Times Roman",
        FontFamily::Courier => "Courier",
    }
}

impl AppearanceCard {
    pub(super) fn build() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 4);
        root.add_css_class("edit-notice");
        root.set_visible(false);
        let title = Label::new(Some(&tr("annotate-appearance-title")));
        title.add_css_class("edit-card-title");
        let refusal = Label::new(None);
        refusal.add_css_class("edit-hint");
        refusal.set_visible(false);
        for label in [&title, &refusal] {
            label.set_xalign(0.0);
            label.set_wrap(true);
            root.append(label);
        }

        let grid = Grid::new();
        grid.set_column_spacing(4);
        grid.set_row_spacing(4);
        root.append(&grid);
        let caption = |text: &str, names: &gtk::Widget, row: i32| {
            let caption = Label::new(Some(text));
            caption.set_xalign(0.0);
            // A long caption wraps rather than widen the panel.
            caption.set_wrap(true);
            caption.set_max_width_chars(12);
            caption.set_mnemonic_widget(Some(names));
            grid.attach(&caption, 0, row, 1, 1);
            caption
        };

        let chip_color = Rc::new(Cell::new(Color { r: 0, g: 0, b: 0 }));
        let chip = DrawingArea::new();
        chip.set_content_width(20);
        chip.set_content_height(20);
        chip.set_draw_func({
            let color = chip_color.clone();
            move |_, cairo, width, height| paint_color_chip(cairo, width, height, color.get())
        });
        let color_text = Label::new(None);
        color_text.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let content = GtkBox::new(Orientation::Horizontal, 6);
        content.append(&chip);
        content.append(&color_text);
        let color = Button::builder().child(&content).hexpand(true).build();
        let color_caption = caption("", color.upcast_ref(), 0);
        grid.attach(&color, 1, 0, 2, 1);
        let recent_name = tr("annotate-recent-colors");
        let recent_label = Label::new(Some(&recent_name));
        recent_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let recent_colors = MenuButton::builder()
            .child(&recent_label)
            .always_show_arrow(true)
            // Filled with swatches by `style::show_recent_colors`.
            .popover(&gtk::Popover::new())
            .sensitive(false)
            .build();
        recent_colors.update_property(&[gtk::accessible::Property::Label(&recent_name)]);
        grid.attach(&recent_colors, 0, 1, 3, 1);

        let entries = Field::ALL.map(|_| {
            let entry = Entry::new();
            // Narrow, so the grid fits the narrowest tools panel.
            entry.set_width_chars(4);
            entry.set_max_width_chars(8);
            entry.set_hexpand(true);
            entry.set_input_purpose(InputPurpose::Number);
            entry
        });
        let entry_row = |field: Field, row: i32| {
            let entry = &entries[field.index()];
            let caption = caption(&tr(field.caption_key()), entry.upcast_ref(), row);
            grid.attach(entry, 1, row, 1, 1);
            let unit = Label::new(Some(field.unit()));
            unit.add_css_class("edit-hint");
            grid.attach(&unit, 2, row, 1, 1);
            Row(vec![
                caption.upcast(),
                entry.clone().upcast(),
                unit.upcast(),
            ])
        };
        let list_row = |key: &str, items: &[&str], row: i32| {
            let list = narrow_list(&StringList::new(items));
            let caption = caption(&tr(key), list.upcast_ref(), row);
            grid.attach(&list, 1, row, 2, 1);
            (list.clone(), Row(vec![caption.upcast(), list.upcast()]))
        };
        let dashes = DashPattern::ALL.map(dash_label);
        let opacity = entry_row(Field::Opacity, 2);
        let width = entry_row(Field::Width, 3);
        let (dash, dash_row) = list_row("annotate-dash", &dashes.each_ref().map(String::as_str), 4);
        let (font, font_row) = list_row(
            "annotate-appearance-font",
            &FontFamily::ALL.map(font_label),
            5,
        );
        let size = entry_row(Field::Size, 6);

        Self {
            root,
            refusal,
            color_caption,
            color,
            color_text,
            chip,
            chip_color,
            recent_colors,
            entries,
            entry_rows: [opacity, width, size],
            dash,
            dash_row,
            font,
            font_row,
            written: Rc::default(),
        }
    }

    pub(super) fn entry(&self, field: Field) -> &Entry {
        &self.entries[field.index()]
    }

    fn revert(&self, field: Field) {
        let text = self.written.texts.borrow()[field.index()].clone();
        self.entry(field).set_text(&text);
    }

    fn show(&self, subject: Subject, look: Look, refusal: Option<&str>, any_recent: bool) {
        let open = refusal.is_none();
        self.refusal.set_text(refusal.unwrap_or_default());
        self.refusal.set_visible(!open);

        // The same annotation with the same look: a text that differs from
        // what was written is being typed. Anything else is a new reading,
        // and wins over a half-typed value.
        let same = self.written.of.get() == Some((subject, look));
        // Before the lists below, whose handlers compare with it.
        self.written.of.set(Some((subject, look)));

        let caption = tr(match look.font {
            Some(_) => "annotate-appearance-text-color",
            None => "annotate-appearance-color",
        });
        let hex = color_hex(look.color);
        self.chip_color.set(look.color);
        self.chip.queue_draw();
        self.color_caption.set_text(&caption);
        self.color_text.set_text(&hex);
        let name = tr_args(
            "annotate-appearance-color-name",
            &[("caption", caption.into()), ("color", hex.into())],
        );
        name_control(self.color.upcast_ref(), name, refusal);
        self.recent_colors.set_tooltip_text(Some(&tooltip_with(
            tr("annotate-recent-colors-tooltip"),
            refusal,
        )));
        // Nothing to offer until a colour has been applied once.
        set_open(self.recent_colors.upcast_ref(), open && any_recent);

        for field in Field::ALL {
            let value = field.of(look);
            self.entry_rows[field.index()].show(value.is_some());
            let Some(value) = value else {
                continue;
            };
            let entry = self.entry(field);
            let text = value.text();
            let was = std::mem::replace(
                &mut self.written.texts.borrow_mut()[field.index()],
                text.clone(),
            );
            if !(same && open && entry.text() != was) {
                entry.set_text(&text);
            }
            name_control(entry.upcast_ref(), tr(field.name_key()), refusal);
        }
        show_choice(
            (&self.dash, &self.dash_row),
            &DashPattern::ALL,
            look.dash,
            tr("annotate-dash"),
            refusal,
        );
        show_choice(
            (&self.font, &self.font_row),
            &FontFamily::ALL,
            look.font,
            tr("annotate-appearance-font"),
            refusal,
        );
        self.root.set_visible(true);
    }

    fn hide(&self) {
        self.written.of.set(None);
        release_focus(self.root.upcast_ref());
        self.root.set_visible(false);
        // Nothing to recolour, so off as well as out of sight.
        self.color.set_sensitive(false);
        self.recent_colors.set_sensitive(false);
    }
}

/// A list of `items`, read whole while it is open; the button gives up their
/// ends before it widens the panel.
pub(crate) fn narrow_list(items: &StringList) -> DropDown {
    let list = DropDown::new(Some(items.clone()), None::<gtk::Expression>);
    list.set_list_factory(list.factory().as_ref());
    list.set_factory(Some(&ellipsized()));
    list.set_hexpand(true);
    list
}

/// Draws a list's chosen item in whatever room the button has.
fn ellipsized() -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let label = Label::new(None);
        label.set_xalign(0.0);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
            item.set_child(Some(&label));
        }
    });
    factory.connect_bind(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let text = item.item().and_downcast::<gtk::StringObject>();
        if let (Some(text), Some(label)) = (text, item.child().and_downcast::<Label>()) {
            label.set_text(&text.string());
        }
    });
    factory
}

fn show_choice<T: PartialEq>(
    (list, row): (&DropDown, &Row),
    all: &[T],
    chosen: Option<T>,
    name: String,
    refusal: Option<&str>,
) {
    let index = chosen.and_then(|chosen| all.iter().position(|item| *item == chosen));
    row.show(index.is_some());
    if let Some(index) = index {
        list.set_selected(index as u32);
        name_control(list.upcast_ref(), name, refusal);
    }
}

/// Names `control` and lights it, or greys it with the reason.
pub(crate) fn name_control(control: &gtk::Widget, name: String, refusal: Option<&str>) {
    control.update_property(&[gtk::accessible::Property::Label(&name)]);
    control.set_tooltip_text(Some(&tooltip_with(name, refusal)));
    set_open(control, refusal.is_none());
}

fn set_open(control: &gtk::Widget, open: bool) {
    if !open {
        release_focus(control);
    }
    control.set_sensitive(open);
}

/// Takes the cursor out of `widget` before it hides or greys. Left to itself
/// GTK would hand the focus to whatever comes next, and the canvas scrolls to
/// what is focused in it.
pub(crate) fn release_focus(widget: &gtk::Widget) {
    let Some(root) = widget.root() else {
        return;
    };
    let inside = gtk::prelude::RootExt::focus(&root)
        .is_some_and(|focused| focused == *widget || focused.is_ancestor(widget));
    if inside {
        gtk::prelude::RootExt::set_focus(&root, None::<&gtk::Widget>);
    }
}

/// What is selected now: which, its look, and whether it is locked.
fn selected(viewer: &Viewer) -> Option<(Subject, Look, bool)> {
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let id = session.selected_annotation?;
    let annotation = session.document_model.as_ref()?.annotations.get(id)?;
    let locked = annotation
        .kind
        .comment_meta()
        .is_some_and(|meta| meta.locked);
    Some(((state.session_id, id), Look::of(annotation)?, locked))
}

/// Shows the selection's look, or nothing. Run by every update of the
/// annotation controls, so it only reads.
pub(super) fn refresh(viewer: &Viewer) {
    let card = &viewer.annotation_buttons.appearance;
    let Some((subject, look, locked)) = selected(viewer) else {
        card.hide();
        return;
    };
    // The document's own refusal outranks a lock, as in the context menu.
    let refusal = viewer
        .annotation_editing_refusal()
        .or_else(|| locked.then(|| tr(COMMENT_LOCKED_CHANGE)));
    let any_recent = !viewer.state.borrow().recent_colors.is_empty();
    card.show(subject, look, refusal.as_deref(), any_recent);
}

/// Wires the fields and the lists. The colour button and the recent colours
/// are wired with the rest of `style`.
pub(super) fn connect(viewer: &Viewer) {
    let card = &viewer.annotation_buttons.appearance;
    for field in Field::ALL {
        on_commit(viewer, card.entry(field), move |viewer| {
            commit(viewer, field)
        });
    }
    card.dash.connect_selected_notify({
        let viewer = viewer.clone();
        move |list| {
            let chosen = DashPattern::ALL.get(list.selected() as usize).copied();
            choose(
                &viewer,
                chosen,
                |look| look.dash,
                |viewer, dash| {
                    change_selected(viewer, dash, stroke_dash, stroke_dash_mut);
                },
            );
        }
    });
    card.font.connect_selected_notify({
        let viewer = viewer.clone();
        move |list| {
            let chosen = FontFamily::ALL.get(list.selected() as usize).copied();
            choose(
                &viewer,
                chosen,
                |look| look.font,
                |viewer, font| {
                    text_box::restyle(viewer, |style| style.font = font);
                },
            );
        }
    });
}

/// Applies what was picked in a list, unless the card itself put it there.
fn choose<T: PartialEq>(
    viewer: &Viewer,
    chosen: Option<T>,
    shown: fn(Look) -> Option<T>,
    apply: impl FnOnce(&Viewer, T),
) {
    let written = viewer.annotation_buttons.appearance.written.of.get();
    let (Some(chosen), Some((subject, look))) = (chosen, written) else {
        return;
    };
    if shown(look).as_ref() == Some(&chosen) {
        return;
    }
    if still_shown(viewer, subject, look) {
        apply(viewer, chosen);
    }
    // Whatever became of it, the list reads the annotation again.
    refresh(viewer);
}

/// Whether the selection is still what the card shows: what was typed or
/// picked for it must not land on what replaced it.
fn still_shown(viewer: &Viewer, subject: Subject, look: Look) -> bool {
    selected(viewer).is_some_and(|(now, seen, _)| (now, seen) == (subject, look))
}

/// Records what was typed into `field`, or puts the field back.
fn commit(viewer: &Viewer, field: Field) {
    let card = &viewer.annotation_buttons.appearance;
    let entry = card.entry(field);
    let typed = entry.text();
    let shown = card.written.texts.borrow()[field.index()].clone();
    if typed == shown || !entry.is_sensitive() {
        return;
    }
    let Some((subject, look)) = card.written.of.get() else {
        return card.revert(field);
    };
    if !still_shown(viewer, subject, look) {
        return card.revert(field);
    }
    let Some(value) = field.parse(&typed) else {
        viewer.refuse(&tr(field.invalid_key()));
        return card.revert(field);
    };
    // Retyped as it reads.
    if field.of(look) == Some(value) {
        return card.revert(field);
    }
    // Before the edit, which refreshes the card: what was typed is spent.
    card.written.of.set(None);
    match value {
        Typed::Opacity(opacity) => {
            change_selected(viewer, opacity, annotation_opacity, annotation_opacity_mut)
        }
        Typed::Width(width) => change_selected(viewer, width, stroke_width, stroke_width_mut),
        Typed::Size(size) => text_box::restyle(viewer, |style| style.size_pt = size),
    }
    refresh(viewer);
}

//! Reading actions follow a finished text drag, even if the page's characters
//! arrive later. The same canvas overlay and placement rules serve Edit PDF.
//!
//! The colour button (issue #865) picks `ViewerState::markup_color` from
//! presets and the recent colours without touching the selection, so the
//! next markup click paints in it.
//!
//! The Note button (issue #867) opens the page menu's "Add note…" dialog,
//! anchored after the selected text.
//!
//! The More button (issue #869) ends the toolbar with a popover of the less
//! frequent actions: "Find in document" searches for the selected text, its
//! whitespace collapsed (`search::selection_query`), and "Edit text" is the
//! page menu's, under the same rule (`page_menu::can_edit_selected_text`).
//! Opening the popover leaves the toolbar up; choosing an entry dismisses it.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{Align, Box as GtkBox, Button, DrawingArea, MenuButton, Orientation, Popover};
use pdf_document::Color;
use pdf_render::{DocumentHandle, TextRect};

use super::annotations::recent_colors::color_hex;
use super::content_edit::quick_actions;
use super::i18n::{tr, tr_args};
use super::state::{Selection, Tool, Viewer};
use super::{annotations, arming, content_edit, escape, forms, page_menu, search, selection};

pub(crate) struct Toolbar {
    pub(crate) root: GtkBox,
    pub(crate) dragging: Cell<Option<usize>>,
    pub(crate) pending: Cell<Option<(DocumentHandle, Selection)>>,
    pub(crate) copy: Button,
    pub(crate) markup: Vec<(Tool, Button)>,
    /// Opens the note dialog for the selection.
    pub(crate) note: Button,
    /// Shows the current markup colour; its popover picks another.
    pub(crate) color: MenuButton,
    /// The last button: a popover of the entries below.
    pub(crate) more: MenuButton,
    /// "Find in document", in `more`'s popover.
    pub(crate) find: Button,
    /// "Edit text", in `more`'s popover.
    pub(crate) edit_text: Button,
    chip: DrawingArea,
}

impl Toolbar {
    pub(crate) fn build() -> Rc<Self> {
        let root = GtkBox::new(Orientation::Horizontal, 2);
        root.add_css_class("content-quick-actions");
        root.set_halign(Align::Start);
        root.set_valign(Align::Start);
        root.set_visible(false);
        root.update_property(&[gtk::accessible::Property::Label(&tr("edit-quick-actions"))]);
        let add = |label: &str| {
            let button = Button::with_label(label);
            button.add_css_class("edit-tile");
            button.set_focus_on_click(false);
            root.append(&button);
            button
        };
        let copy = add(&tr("shortcuts-copy"));
        copy.set_tooltip_text(Some(&crate::app::shortcuts::tooltip_for(
            "shortcuts-copy",
            crate::app::shortcuts::COPY,
        )));
        let markup = Tool::ALL
            .into_iter()
            .filter(|tool| tool.marks_up_text())
            .map(|tool| (tool, add(&tool.label())))
            .collect();
        let note = add(&Tool::TextNote.label());
        let chip = DrawingArea::new();
        chip.set_content_width(16);
        chip.set_content_height(16);
        let color = MenuButton::new();
        color.add_css_class("edit-tile");
        // The canvas keeps the focus, as with the other buttons.
        color.set_focus_on_click(false);
        color.set_child(Some(&chip));
        // Filled each time it opens, by `fill_color_popover`.
        color.set_popover(Some(&Popover::new()));
        root.append(&color);
        let entry = |label: &str| {
            let button = Button::with_label(label);
            button.add_css_class("flat");
            if let Some(label) = button.child().and_downcast::<gtk::Label>() {
                label.set_xalign(0.0);
            }
            button
        };
        let find = entry(&tr("selection-find-in-document"));
        let edit_text = entry(&tr("page-menu-edit-text"));
        let entries = GtkBox::new(Orientation::Vertical, 0);
        entries.append(&find);
        entries.append(&edit_text);
        let more_popover = Popover::new();
        more_popover.set_child(Some(&entries));
        let more = MenuButton::new();
        more.add_css_class("edit-tile");
        more.set_focus_on_click(false);
        more.set_label("\u{22ef}");
        more.set_tooltip_text(Some(&tr("selection-more")));
        more.update_property(&[gtk::accessible::Property::Label(&tr("selection-more"))]);
        more.set_popover(Some(&more_popover));
        root.append(&more);
        Rc::new(Self {
            root,
            copy,
            markup,
            note,
            color,
            more,
            find,
            edit_text,
            chip,
            dragging: Cell::new(None),
            pending: Cell::new(None),
        })
    }
}

pub(crate) fn connect(viewer: &Viewer) {
    let bar = &viewer.selection_toolbar;
    viewer.scroll.connect_unmap({
        let viewer = viewer.clone();
        move |_| dismiss(&viewer)
    });
    bar.copy.connect_clicked({
        let viewer = viewer.clone();
        move |_| {
            if current(&viewer) {
                selection::copy_selection(&viewer);
            }
            dismiss(&viewer);
        }
    });
    bar.chip.set_draw_func({
        let state = Rc::downgrade(&viewer.state);
        move |_, cairo, width, height| {
            let color = state
                .upgrade()
                .and_then(|state| state.try_borrow().ok().map(|state| state.markup_color));
            if let Some(color) = color {
                annotations::paint_color_chip(cairo, width, height, color);
            }
        }
    });
    if let Some(popover) = bar.color.popover() {
        let viewer = viewer.clone();
        popover.connect_show(move |_| fill_color_popover(&viewer));
    }
    show_markup_color(viewer);
    if let Some(popover) = bar.more.popover() {
        let viewer = viewer.clone();
        popover.connect_show(move |_| sync_more_entries(&viewer));
    }
    bar.find.connect_clicked({
        let viewer = viewer.clone();
        move |_| {
            viewer.selection_toolbar.more.popdown();
            let text = current(&viewer)
                .then(|| selection::selected_text(&viewer))
                .flatten();
            dismiss(&viewer);
            if let Some(text) = text {
                search::find_text(&viewer, &text);
            }
        }
    });
    bar.edit_text.connect_clicked({
        let viewer = viewer.clone();
        move |_| {
            let bar = &viewer.selection_toolbar;
            bar.more.popdown();
            let page = current(&viewer)
                .then(|| bar.pending.get().map(|(_, selected)| selected.page_index))
                .flatten()
                .filter(|page| page_menu::can_edit_selected_text(&viewer, *page));
            // Dismissing only hides this toolbar; the selection the retype
            // box opens on stays.
            dismiss(&viewer);
            if let Some(page) = page {
                page_menu::edit_selected_text(&viewer, page);
            }
        }
    });
    for (tool, button) in &bar.markup {
        let viewer = viewer.clone();
        let tool = *tool;
        button.connect_clicked(move |_| {
            if current(&viewer) && viewer.annotation_editing_refusal().is_none() {
                annotations::markup_text_selection(&viewer, tool);
            }
            dismiss(&viewer);
        });
    }
    bar.note.connect_clicked({
        let viewer = viewer.clone();
        move |_| {
            // The dialog reads the selection, so it opens before the dismiss;
            // dismissing only hides this toolbar and keeps the selection.
            if current(&viewer) && viewer.annotation_editing_refusal().is_none() {
                annotations::prompt_for_note_on_selection(&viewer);
            }
            dismiss(&viewer);
        }
    });
}

/// The colour popover: the presets, then the recent colours when there are
/// any. Rebuilt on every opening so a colour Restyle just remembered shows.
fn fill_color_popover(viewer: &Viewer) {
    let Some(popover) = viewer.selection_toolbar.color.popover() else {
        return;
    };
    let row = |colors: &[Color]| {
        let row = GtkBox::new(Orientation::Horizontal, 4);
        for &color in colors {
            let viewer = viewer.clone();
            row.append(&annotations::color_swatch(&popover, color, move |color| {
                choose_markup_color(&viewer, color);
            }));
        }
        row
    };
    let content = GtkBox::new(Orientation::Vertical, 6);
    content.append(&row(&annotations::MARKUP_PRESETS));
    let recent = viewer.state.borrow().recent_colors.colors().to_vec();
    if !recent.is_empty() {
        let label = gtk::Label::new(Some(&tr("annotate-recent-colors")));
        label.set_halign(Align::Start);
        content.append(&label);
        content.append(&row(&recent));
    }
    popover.set_child(Some(&content));
}

/// Greys out the More entries that cannot act on the selection now; run
/// each time the popover opens, as the page menu decides when it opens.
fn sync_more_entries(viewer: &Viewer) {
    let bar = &viewer.selection_toolbar;
    bar.find
        .set_sensitive(viewer.text_extraction_refusal().is_none());
    let page = bar.pending.get().map(|(_, selected)| selected.page_index);
    let locked = page.and_then(|page| page_menu::selected_text_lock(viewer, page));
    bar.edit_text.set_tooltip_text(locked.as_deref());
    bar.edit_text.set_sensitive(
        locked.is_none()
            && page.is_some_and(|page| page_menu::can_edit_selected_text(viewer, page)),
    );
}

/// A swatch was picked: new marks use `color`, and it becomes the newest
/// recent colour. The selection and this toolbar stay, for the markup click.
fn choose_markup_color(viewer: &Viewer, color: Color) {
    viewer.state.borrow_mut().markup_color = color;
    annotations::remember_recent_color(viewer, color);
    show_markup_color(viewer);
}

/// Names the colour button after the current markup colour and repaints it.
fn show_markup_color(viewer: &Viewer) {
    let bar = &viewer.selection_toolbar;
    let color = viewer.state.borrow().markup_color;
    let label = tr_args(
        "selection-markup-color",
        &[("color", color_hex(color).into())],
    );
    bar.color.set_tooltip_text(Some(&label));
    bar.color
        .update_property(&[gtk::accessible::Property::Label(&label)]);
    bar.chip.queue_draw();
}

pub(crate) fn dismiss(viewer: &Viewer) {
    let bar = &viewer.selection_toolbar;
    bar.dragging.set(None);
    if bar.pending.take().is_some() {
        bar.root.set_visible(false);
        escape::update(viewer);
    }
}

fn snapshot(viewer: &Viewer) -> Option<(DocumentHandle, Selection)> {
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    Some((session.document, session.selection?))
}

pub(crate) fn finish(viewer: &Viewer, page: usize) {
    let bar = &viewer.selection_toolbar;
    if bar.dragging.take() != Some(page) {
        return;
    }
    let Some((document, selected)) = snapshot(viewer) else {
        return;
    };
    if selected.page_index == page && selected.anchor != selected.focus {
        bar.pending.set(Some((document, selected)));
        escape::update(viewer);
        quick_actions::sync(viewer);
    }
}

fn current(viewer: &Viewer) -> bool {
    let pending = viewer.selection_toolbar.pending.get();
    pending.is_some()
        && pending == snapshot(viewer)
        && viewer.scroll.is_mapped()
        && !content_edit::mode_is_active(viewer)
        && !forms::mode_is_active(viewer)
        && arming::armed(&viewer.state.borrow()).is_none()
        && viewer.text_extraction_refusal().is_none()
}

pub(crate) fn refresh(viewer: &Viewer) {
    let bar = &viewer.selection_toolbar;
    if bar.pending.get().is_none() {
        return;
    }
    if !current(viewer) {
        dismiss(viewer);
        return;
    }
    let Some((page, lines)) = selection::selected_line_rects(viewer) else {
        bar.root.set_visible(false);
        // A late text load schedules another refresh through selection::redraw.
        let waiting = viewer
            .state
            .borrow()
            .session
            .as_ref()
            .is_some_and(|session| {
                session
                    .selection
                    .and_then(|s| session.pages.get(s.page_index))
                    .is_some_and(|page| page.characters.is_none() && page.characters_requested)
            });
        if !waiting {
            dismiss(viewer);
        }
        return;
    };
    let Some(bounds) = lines.into_iter().reduce(union) else {
        return;
    };
    let allowed = viewer.annotation_editing_refusal().is_none();
    for (_, button) in &bar.markup {
        button.set_sensitive(allowed);
    }
    bar.note.set_sensitive(allowed);
    bar.color.set_sensitive(allowed);
    let root = &bar.root;
    root.set_margin_start(0);
    root.set_margin_top(0);
    root.set_visible(true);
    root.set_orientation(Orientation::Horizontal);
    if root.measure(Orientation::Horizontal, -1).1 > viewer.scroll.width() {
        root.set_orientation(Orientation::Vertical);
    }
    let width = root.measure(Orientation::Horizontal, -1).1;
    if width > viewer.scroll.width()
        || root.measure(Orientation::Vertical, width).1 > viewer.scroll.height()
    {
        root.set_visible(false);
        return;
    }
    if let Some((x, y)) = quick_actions::origin(viewer, root, page, bounds, (0.0, 0.0)) {
        root.set_margin_start(x.round() as i32);
        root.set_margin_top(y.round() as i32);
    } else {
        root.set_visible(false);
    }
}

fn union(a: TextRect, b: TextRect) -> TextRect {
    let x_pt = a.x_pt.min(b.x_pt);
    let y_pt = a.y_pt.min(b.y_pt);
    TextRect {
        x_pt,
        y_pt,
        width_pt: (a.x_pt + a.width_pt).max(b.x_pt + b.width_pt) - x_pt,
        height_pt: (a.y_pt + a.height_pt).max(b.y_pt + b.height_pt) - y_pt,
    }
}

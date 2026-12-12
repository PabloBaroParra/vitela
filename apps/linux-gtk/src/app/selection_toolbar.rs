//! Reading actions follow a finished text drag, even if the page's characters
//! arrive later. The same canvas overlay and placement rules serve Edit PDF.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{Align, Box as GtkBox, Button, Orientation};
use pdf_render::{DocumentHandle, TextRect};

use super::content_edit::quick_actions;
use super::i18n::tr;
use super::state::{Selection, Tool, Viewer};
use super::{annotations, arming, content_edit, escape, forms, selection};

pub(crate) struct Toolbar {
    pub(crate) root: GtkBox,
    pub(crate) dragging: Cell<Option<usize>>,
    pub(crate) pending: Cell<Option<(DocumentHandle, Selection)>>,
    pub(crate) copy: Button,
    pub(crate) markup: Vec<(Tool, Button)>,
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
        let markup = Tool::ALL
            .into_iter()
            .filter(|tool| tool.marks_up_text())
            .map(|tool| (tool, add(&tool.label())))
            .collect();
        Rc::new(Self {
            root,
            copy,
            markup,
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
    if let Some((x, y)) = quick_actions::origin(viewer, root, page, bounds) {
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

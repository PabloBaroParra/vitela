//! The inspector's Order row (#935): Bring forward, Send backward, Bring to
//! front and Send to back for the selection, each greyed with the reason
//! the core gives for the page (`content_edit::restack`).
//!
//! Text buttons, two by two, so the narrowest tools panel still fits them
//! and no new icon is needed. The reasons are asked of the page once per
//! selection and edit (`Cached`), not on every refresh the panel makes.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gtk::prelude::*;
use gtk::{Box as GtkBox, Button, Grid, Label, Orientation};
use pdf_document::Restack;
use pdf_edit::Selection;

use crate::app::content_edit::{clipboard, locks, restack};
use crate::app::i18n::tr;
use crate::app::state::{DocumentSession, Viewer};
use crate::app::z_order;

/// What the reasons were last asked for: the open file (by the address of
/// its bytes, so a tab switch asks again), the edit, the checkpoint, the
/// history step and the selection.
type Key = (usize, u64, u64, usize, Selection);

/// Why each of `Restack::ALL` is greyed, if it is.
type Reasons = [Option<String>; 4];

#[derive(Clone)]
pub(crate) struct OrderRow {
    pub(crate) root: GtkBox,
    buttons: [Button; 4],
    cached: Rc<RefCell<Option<(Key, Reasons)>>>,
}

impl OrderRow {
    pub(crate) fn build() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 2);
        root.set_visible(false);
        let caption = Label::new(Some(&tr("restack-order")));
        caption.set_xalign(0.0);
        caption.add_css_class("edit-hint");
        root.append(&caption);
        let grid = Grid::new();
        grid.set_column_homogeneous(true);
        grid.set_column_spacing(2);
        grid.set_row_spacing(2);
        grid.update_property(&[gtk::accessible::Property::Label(&tr("restack-order"))]);
        let buttons = Restack::ALL.map(|to| {
            let button = Button::with_label(&tr(z_order::label_key(to)));
            if let Some(label) = button.child().and_downcast::<Label>() {
                label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            }
            button.set_tooltip_text(Some(&z_order::tooltip(to, None)));
            let (column, row) = match to {
                Restack::Forward => (0, 0),
                Restack::Backward => (1, 0),
                Restack::ToFront => (0, 1),
                Restack::ToBack => (1, 1),
            };
            grid.attach(&button, column, row, 1, 1);
            button
        });
        root.append(&grid);
        Self {
            root,
            buttons,
            cached: Rc::default(),
        }
    }

    pub(crate) fn button(&self, to: Restack) -> &Button {
        &self.buttons[index(to)]
    }

    /// `None` hides the row; otherwise it shows, each button greyed with its
    /// reason when it has one.
    pub(super) fn show(&self, refusals: Option<[Option<String>; 4]>) {
        self.root.set_visible(refusals.is_some());
        let refusals = refusals.unwrap_or_default();
        for ((button, refused), to) in self.buttons.iter().zip(refusals).zip(Restack::ALL) {
            button.set_sensitive(refused.is_none());
            button.set_tooltip_text(Some(&z_order::tooltip(to, refused.as_deref())));
        }
    }

    /// The reasons for `session`'s selection, asked of the page only when
    /// the selection or the document changed since they were last asked.
    pub(super) fn refusals(&self, session: &DocumentSession) -> Option<[Option<String>; 4]> {
        if session.content_editor.is_some() {
            return None;
        }
        let (_, members) = clipboard::current_selection(session)?;
        // Before the cached answer, which knows nothing of locks.
        if let Some(locked) = locks::refusal(session, &members) {
            return Some([(); 4].map(|_| Some(locked.clone())));
        }
        let key = (
            session
                .save_backing
                .as_ref()
                .map_or(0, |backing| Arc::as_ptr(&backing.original_bytes) as usize),
            session.edit_revision,
            session.content_checkpoints.generation(),
            session
                .document_model
                .as_ref()
                .map_or(0, |document| document.pending_edits.undo_depth()),
            members,
        );
        if let Some((cached, reasons)) = self.cached.borrow().as_ref() {
            if *cached == key {
                return Some(reasons.clone());
            }
        }
        let reasons = restack::offer(session, &key.4).unwrap_or_default();
        *self.cached.borrow_mut() = Some((key, reasons.clone()));
        Some(reasons)
    }
}

fn index(to: Restack) -> usize {
    Restack::ALL
        .iter()
        .position(|candidate| *candidate == to)
        .unwrap_or_default()
}

pub(super) fn connect(viewer: &Viewer) {
    for to in Restack::ALL {
        viewer
            .edit_panel
            .inspector
            .order
            .button(to)
            .connect_clicked({
                let viewer = viewer.clone();
                move |_| {
                    restack::restack(&viewer, to);
                    super::refresh(&viewer);
                }
            });
    }
}

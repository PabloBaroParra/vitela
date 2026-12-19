//! The "Add note" dialog: a sticky note's text is asked for before the note is
//! recorded, so a note is never created empty or with placeholder text.
//!
//! Mirrors the Windows shell's `PlaceTextNoteAsync`: a modal with a multiline
//! field, an Add button that stays disabled while the text is blank, a Cancel
//! that abandons the placement, and — because the dialog waits on the user — a
//! re-check after it closes that the document is still the one the rect was
//! drawn on, and that annotating is still allowed.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{
    glib, Box as GtkBox, Button, Label, Orientation, ScrolledWindow, TextView, Window, WrapMode,
};
use pdf_document::{AnnotationId, Command, Rect};

use crate::app::dialog::{action_row, close_on_escape, Primary};
use crate::app::i18n::{tr, tr_args};
use crate::app::state::{page_no_longer_present, DrawingStyle, Placement, Tool, Viewer};

use super::builder::{is_blank_note, note_annotation, text_comment_annotation};
use super::command::{apply_command, command, model};
use super::geometry::{committed_rect, enclosing};
use super::gesture::grid_placement;
use super::toolbar::text_rect_to_pdf;

const CANCELED: &str = "annotate-note-canceled";

/// What the comment the dialog asks for is anchored to.
#[derive(Clone, Copy)]
enum Anchor {
    /// A point on the page: a sticky-note icon over this rect.
    Point(Rect),
    /// Selected text: a highlight over this rect carrying the comment
    /// (comments panel spec §3.2, decision 2).
    Text(Rect),
}

/// Opens the dialog for a note whose rect the user has just traced on
/// `page_index`. Nothing is recorded until they press Add.
pub(super) fn prompt_for_note(viewer: &Viewer, page_index: usize, rect: Rect) {
    prompt(viewer, page_index, Anchor::Point(rect));
}

fn prompt(viewer: &Viewer, page_index: usize, anchor: Anchor) {
    if let Some(refusal) = viewer.annotation_editing_refusal() {
        viewer.refuse(&refusal);
        return;
    }
    let Some(session_id) = current_session_id(viewer) else {
        return;
    };
    let Some(window) = viewer.window() else {
        viewer.fail(&tr("annotate-note-no-dialog"));
        return;
    };

    let content = GtkBox::new(Orientation::Vertical, 8);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.set_margin_start(12);
    content.set_margin_end(12);
    let dialog = Window::builder()
        .transient_for(&window)
        .modal(true)
        .title(tr_args(
            "annotate-note-title",
            &[("page", (page_index + 1).into())],
        ))
        .child(&content)
        .build();

    let label = Label::new(Some(&tr("annotate-note-text")));
    label.set_xalign(0.0);
    let text = TextView::builder()
        .wrap_mode(WrapMode::WordChar)
        .accepts_tab(false)
        .build();
    let scroller = ScrolledWindow::builder()
        .child(&text)
        .min_content_width(320)
        .min_content_height(120)
        .max_content_height(300)
        .build();
    let cancel = Button::with_label(&tr("annotate-dialog-cancel"));
    let add = Button::with_label(&tr("annotate-dialog-add"));
    add.set_sensitive(false);
    let buttons = action_row(&dialog, &[], &cancel, &add, Primary::Suggested);
    content.append(&label);
    content.append(&scroller);
    content.append(&buttons);

    let buffer = text.buffer();
    buffer.connect_changed({
        let add = add.clone();
        move |buffer| {
            let (start, end) = buffer.bounds();
            add.set_sensitive(!is_blank_note(buffer.text(&start, &end, false).as_str()));
        }
    });

    // Set once Add has run, so closing the window afterwards is not mistaken
    // for a cancel.
    let committed = Rc::new(Cell::new(false));
    add.connect_clicked({
        let viewer = viewer.clone();
        let dialog = dialog.clone();
        let buffer = buffer.clone();
        let committed = committed.clone();
        move |_| {
            let (start, end) = buffer.bounds();
            let note = buffer.text(&start, &end, false).to_string();
            if is_blank_note(&note) {
                return;
            }
            committed.set(true);
            dialog.close();
            commit_note(&viewer, session_id, page_index, anchor, note);
        }
    });
    cancel.connect_clicked({
        let dialog = dialog.clone();
        move |_| dialog.close()
    });
    // Cancel, Escape and the window's own close button all land here.
    dialog.connect_close_request({
        let viewer = viewer.clone();
        move |_| {
            if !committed.get() && current_session_id(&viewer) == Some(session_id) {
                viewer.info(&tr(CANCELED));
            }
            glib::Propagation::Proceed
        }
    });
    close_on_escape(&dialog);

    dialog.present();
    text.grab_focus();
}

/// Opens the same dialog for a comment on the selected text — the page
/// menu's and the selection toolbar's "Add note". The comment is recorded as
/// a highlight over the selected lines carrying the text (`/Highlight` +
/// `/Contents`, comments panel spec §3.2), so its card's anchor is the text
/// it is about. Whether there was a selection to anchor it to.
pub(crate) fn prompt_for_note_on_selection(viewer: &Viewer) -> bool {
    let Some((page_index, rect)) =
        crate::app::selection::selected_line_rects(viewer).and_then(|(page_index, lines)| {
            Some((
                page_index,
                enclosing(lines.into_iter().map(text_rect_to_pdf))?,
            ))
        })
    else {
        return false;
    };
    prompt(viewer, page_index, Anchor::Text(rect));
    true
}

/// Opens the dialog for a sticky note at `point` (PDF page space) on
/// `page_index` — the page menu's "Add note…" — placed exactly where a click
/// of the Note tool there would put it, snapped to the page grid when
/// snapping is on.
pub(crate) fn prompt_for_note_at(viewer: &Viewer, page_index: usize, point: (f64, f64)) {
    let rect = {
        let state = viewer.state.borrow();
        let click = Placement {
            tool: Tool::TextNote,
            style: DrawingStyle::default(),
            markup_color: state.markup_color,
            page_index,
            origin: point,
            current: point,
            points: Vec::new(),
            lock_aspect: false,
        };
        let snapped = state
            .session
            .as_ref()
            .and_then(|session| session.pages.get(page_index))
            .and_then(|page| grid_placement(viewer, page, &click));
        committed_rect(snapped.as_ref().unwrap_or(&click))
    };
    prompt_for_note(viewer, page_index, rect);
}

/// Records the note, unless the dialog outlived the document it was opened on.
///
/// The prompt awaits the user, so by now the document may have been replaced:
/// attaching the old page rect to a different document would put a note
/// somewhere meaningless. `command` repeats the permission check, so a
/// document that stopped allowing annotation while the dialog was open refuses
/// here too.
fn commit_note(viewer: &Viewer, session_id: u64, page_index: usize, anchor: Anchor, text: String) {
    if current_session_id(viewer) != Some(session_id) {
        return;
    }
    // Every text markup is made in the current markup colour (issue #865).
    let color = viewer.state.borrow().markup_color;
    command(viewer, move |session| {
        let id = AnnotationId(session.next_annotation_id);
        let page = session
            .backend_page_id(page_index)
            .ok_or_else(page_no_longer_present)?;
        let annotation = match anchor {
            Anchor::Point(rect) => note_annotation(id, page, rect, &text)?,
            Anchor::Text(rect) => text_comment_annotation(id, page, rect, color, &text)?,
        };
        {
            let document = model(session)?;
            apply_command(document, Command::AddAnnotation(annotation));
        }
        session.next_annotation_id += 1;
        session.selected_annotation = Some(id);
        if let Anchor::Text(_) = anchor {
            // The selection has become the highlight, as a markup's does.
            session.selection = None;
        }
        Ok(tr("annotate-note-added"))
    });
}

/// Which document session is open, or `None` with nothing open.
pub(super) fn current_session_id(viewer: &Viewer) -> Option<u64> {
    let state = viewer.state.borrow();
    state.session.as_ref().map(|_| state.session_id)
}

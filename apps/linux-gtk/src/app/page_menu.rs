//! The canvas's right-click menu: the annotation under the pointer's, or the
//! page's own.
//!
//! A secondary press on an annotation selects it first — the selection the
//! toolbar's buttons act on — and opens [`annotations::menu`]; anywhere else
//! on a page it opens the page's: Copy, text markup, Add note and Edit text,
//! the two quarter-turns, Export images and Organize. In content-edit and forms-edit mode the page
//! belongs to the mode, so annotations are not picked there and the page's
//! menu opens instead; the mode itself is left as it was.
//!
//! Only the secondary button is listened for. The page's own gestures — an
//! armed tool's placement, a selection drag, a drag of an annotation — answer
//! the primary one, so a right-click never fires a tool or moves anything.

use gtk::prelude::*;

use crate::app::context_menu::{self, Entry, Sections};
use crate::app::i18n::tr;
use crate::app::mode_bar::Mode;
use crate::app::selection::{pointer_to_pdf, selected_line_rects, selection_start};
use crate::app::shortcuts;
use crate::app::state::{Tool, Viewer};
use crate::app::{annotations, content_edit, forms};

/// A quarter-turn, in the sign `organize::rotate_shown_page` reads.
const QUARTER_TURN_DEGREES: i32 = 90;

/// Wires the menu on page `page_index`'s highlight layer.
pub(crate) fn connect_layer(layer: &gtk::DrawingArea, viewer: &Viewer, page_index: usize) {
    context_menu::on_secondary_click(layer, {
        let viewer = viewer.clone();
        move |layer, x, y| {
            open_at(&viewer, layer, page_index, x, y);
        }
    });
}

/// Wires the Menu key and Shift+F10 on the canvas: the selected annotation's
/// menu when there is one, otherwise the menu of the first page on screen,
/// pointing at the middle of the canvas.
pub(crate) fn connect_canvas_key(viewer: &Viewer) {
    context_menu::on_menu_key(&viewer.scroll, {
        let viewer = viewer.clone();
        move |canvas| {
            let (selected, first_page) = {
                let state = viewer.state.borrow();
                let Some(session) = state.session.as_ref() else {
                    return false;
                };
                if session.pages.is_empty() {
                    return false;
                }
                (
                    session.selected_annotation.is_some(),
                    session.last_visible.map_or(0, |(first, _)| first),
                )
            };
            let sections = if selected && annotations_are_picked(&viewer) {
                annotations::menu::entries(&viewer)
            } else {
                page_entries(&viewer, first_page, selected_page(&viewer))
            };
            context_menu::popup(canvas, context_menu::middle_of(canvas), sections).is_some()
        }
    });
}

/// Opens the menu for a secondary press at `(x, y)` on page `page_index`'s
/// layer. Whether one opened.
pub(crate) fn open_at(
    viewer: &Viewer,
    layer: &gtk::Widget,
    page_index: usize,
    x: f64,
    y: f64,
) -> bool {
    let on_annotation = annotations_are_picked(viewer)
        && pointer_to_pdf(viewer, page_index, x, y)
            .is_some_and(|point| annotations::select_at(viewer, page_index, point));
    let sections = if on_annotation {
        annotations::menu::entries(viewer)
    } else {
        page_entries(
            viewer,
            page_index,
            selected_page(viewer).filter(|page| *page == page_index),
        )
    };
    context_menu::popup(layer, (x, y), sections).is_some()
}

/// Whether a press picks annotations: not while content-edit or forms-edit
/// mode owns the page.
fn annotations_are_picked(viewer: &Viewer) -> bool {
    !content_edit::mode_is_active(viewer) && !forms::mode_is_active(viewer)
}

/// The menu of page `page_index`, as things stand when it opens.
fn page_entries(viewer: &Viewer, page_index: usize, text_page: Option<usize>) -> Sections {
    let copy = Entry::new(tr("shortcuts-copy"), {
        let viewer = viewer.clone();
        move || {
            if let Some(window) = viewer.window() {
                ActionGroupExt::activate_action(&window, shortcuts::COPY.action, None);
            }
        }
    })
    .shortcut(shortcuts::COPY)
    .enabled(text_page.is_some() || can_copy_content(viewer));

    let turns = crate::app::organize::page_turn_refusal(viewer).is_none();
    let turn = |label: &str, delta_degrees: i32| {
        Entry::new(tr(label), {
            let viewer = viewer.clone();
            move || {
                crate::app::organize::rotate_shown_page(&viewer, page_index, delta_degrees);
            }
        })
        .enabled(turns)
    };

    let export = Entry::new(tr("page-menu-export-images"), {
        let viewer = viewer.clone();
        move || crate::app::export::begin_export(&viewer)
    })
    .enabled(viewer.text_extraction_refusal().is_none());
    let organize = Entry::new(tr("page-menu-organize"), {
        let viewer = viewer.clone();
        move || {
            if let Some(window) = viewer.window() {
                Mode::Organize.open(&window, &viewer);
            }
        }
    })
    .enabled(crate::app::organize::open_refusal(viewer).is_none());

    let mut sections = vec![vec![copy]];
    if let Some(page) = text_page.filter(|_| annotations_are_picked(viewer)) {
        let mut text = markup_entries(viewer, page);
        text.push(edit_text_entry(viewer, page));
        sections.push(text);
    }
    sections.push(vec![
        turn("organize-page-rotate-left", -QUARTER_TURN_DEGREES),
        turn("organize-page-rotate-right", QUARTER_TURN_DEGREES),
    ]);
    sections.push(vec![export, organize]);
    sections
}

fn selected_page(viewer: &Viewer) -> Option<usize> {
    if viewer.text_extraction_refusal().is_some() {
        return None;
    }
    selected_line_rects(viewer).map(|(page, _)| page)
}

fn can_copy_content(viewer: &Viewer) -> bool {
    viewer.text_extraction_refusal().is_none()
        && content_edit::mode_is_active(viewer)
        && content_edit::clipboard::has_selection(viewer)
}

fn markup_entries(viewer: &Viewer, page_index: usize) -> Vec<Entry> {
    let allowed = viewer.annotation_editing_refusal().is_none();
    Tool::ALL
        .into_iter()
        .filter(|tool| tool.marks_up_text())
        .map(|tool| {
            let viewer = viewer.clone();
            Entry::new(tool.label(), move || {
                if selected_page(&viewer) == Some(page_index)
                    && annotations_are_picked(&viewer)
                    && viewer.annotation_editing_refusal().is_none()
                    && annotations::markup_text_selection(&viewer, tool)
                {
                    annotations::disarm(&viewer);
                }
            })
            .enabled(allowed)
        })
        .chain([Entry::new(tr("page-menu-add-note"), {
            let viewer = viewer.clone();
            move || {
                if selected_page(&viewer) == Some(page_index)
                    && annotations_are_picked(&viewer)
                    && viewer.annotation_editing_refusal().is_none()
                {
                    annotations::prompt_for_note_on_selection(&viewer);
                }
            }
        })
        .enabled(allowed)])
        .collect()
}

/// Retypes the text under the selection's start in Edit PDF mode — enabled
/// where that mode may edit content and has text there to open on.
fn edit_text_entry(viewer: &Viewer, page_index: usize) -> Entry {
    Entry::new(tr("page-menu-edit-text"), {
        let viewer = viewer.clone();
        move || edit_selected_text(&viewer, page_index)
    })
    .enabled(can_edit_selected_text(viewer, page_index))
}

/// Where the selection on page `page_index` starts, in PDF page space.
fn edit_text_start(viewer: &Viewer, page_index: usize) -> Option<(f64, f64)> {
    selection_start(viewer)
        .filter(|(page, _)| *page == page_index)
        .map(|(_, point)| point)
}

/// Whether "Edit text" is offered for the selection on page `page_index`:
/// content editing is allowed and there is retypeable text at its start.
/// The page menu and the selection toolbar's More menu share this rule.
pub(crate) fn can_edit_selected_text(viewer: &Viewer, page_index: usize) -> bool {
    viewer.content_edit_refusal().is_none()
        && edit_text_start(viewer, page_index)
            .is_some_and(|point| content_edit::block::has_text_at(viewer, page_index, point))
}

/// "Edit text": opens Edit PDF's retype box on the text under the
/// selection's start on page `page_index`, unless a mode owns the page.
pub(crate) fn edit_selected_text(viewer: &Viewer, page_index: usize) {
    if let Some(point) =
        edit_text_start(viewer, page_index).filter(|_| annotations_are_picked(viewer))
    {
        content_edit::block::edit_text_at(viewer, page_index, point);
    }
}

#[cfg(test)]
mod tests;

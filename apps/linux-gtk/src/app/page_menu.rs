//! The canvas's right-click menu: the annotation under the pointer's, or the
//! page's own.
//!
//! A secondary press on an annotation selects it first — the selection the
//! toolbar's buttons act on — and opens [`annotations::menu`]; anywhere else
//! on a page it opens the page's: Copy; Paste, Insert text, Insert image and
//! Add note at the point that was pressed (issue #920); the selection's text
//! markup, Add note and Edit text; the two quarter-turns, Export images and
//! Organize. In content-edit and forms-edit mode the page
//! belongs to the mode, so annotations are not picked there and the page's
//! menu opens instead; the mode itself is left as it was. In content-edit
//! mode a press inside the selection opens the selection's own menu
//! ([`content_edit::menu`], issue #922) and keeps the selection.
//!
//! Only the secondary button is listened for. The page's own gestures — an
//! armed tool's placement, a selection drag, a drag of an annotation — answer
//! the primary one, so a right-click never fires a tool or moves anything.

use gtk::prelude::*;

use crate::app::context_menu::{self, Entry, Sections};
use crate::app::i18n::tr;
use crate::app::mode_bar::Mode;
use crate::app::selection::{handle_reach, pointer_to_pdf, selected_line_rects, selection_start};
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

/// Wires the Menu key and Shift+F10 on the canvas: the Edit PDF selection's
/// menu when content-edit mode has one, the selected annotation's menu when
/// there is one, otherwise the menu of the first page on screen,
/// pointing at the middle of the canvas. With no pointer to go by, the
/// page's Paste and Insert entries act at that page's centre.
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
            let sections = if content_edit::menu::is_offered(&viewer) {
                content_edit::menu::entries(&viewer)
            } else if selected && annotations_are_picked(&viewer) {
                annotations::menu::entries(&viewer)
            } else {
                let point = page_centre(&viewer, first_page);
                page_entries(&viewer, first_page, point, selected_page(&viewer))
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
    // In the page's displayed frame, so a turned page lands what the menu
    // places where it was pressed.
    let point = pointer_to_pdf(viewer, page_index, x, y);
    let reach = handle_reach(viewer, page_index);
    if point.is_some_and(|point| content_edit::menu::hits(viewer, page_index, point, reach)) {
        return context_menu::popup(layer, (x, y), content_edit::menu::entries(viewer)).is_some();
    }
    let on_annotation = annotations_are_picked(viewer)
        && point.is_some_and(|point| annotations::select_at(viewer, page_index, point));
    let sections = if on_annotation {
        annotations::menu::entries(viewer)
    } else {
        page_entries(
            viewer,
            page_index,
            point,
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

/// The centre of page `page_index` as drawn, in PDF page space.
fn page_centre(viewer: &Viewer, page_index: usize) -> Option<(f64, f64)> {
    let page = viewer
        .state
        .borrow()
        .session
        .as_ref()?
        .pages
        .get(page_index)?
        .placement();
    pointer_to_pdf(
        viewer,
        page_index,
        f64::from(page.width_pt) * page.scale / 2.0,
        f64::from(page.height_pt) * page.scale / 2.0,
    )
}

/// The menu of page `page_index`, as things stand when it opens. `point`,
/// in PDF page space, is where its Paste and Insert entries act.
fn page_entries(
    viewer: &Viewer,
    page_index: usize,
    point: Option<(f64, f64)>,
    text_page: Option<usize>,
) -> Sections {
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

    let text_page = text_page.filter(|_| annotations_are_picked(viewer));
    let mut sections = vec![vec![copy]];
    if let Some(point) = point {
        // The selection's own Add note is in its section below: one entry
        // of that name per menu.
        let (paste, inserts) = place_entries(viewer, page_index, point, text_page.is_none());
        sections[0].push(paste);
        sections.push(inserts);
    }
    if let Some(page) = text_page {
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

/// Paste, and Insert text, Insert image and, with `with_note`, Add note, each
/// acting at `point` (PDF page space) on page `page_index` exactly as its
/// own door does there: Ctrl+V, an armed Insert text or Insert image click,
/// a Note tool click.
fn place_entries(
    viewer: &Viewer,
    page_index: usize,
    point: (f64, f64),
    with_note: bool,
) -> (Entry, Vec<Entry>) {
    let paste = Entry::new(tr("shortcuts-paste"), {
        let viewer = viewer.clone();
        move || crate::app::input::paste_at(&viewer, page_index, point)
    })
    .shortcut(shortcuts::PASTE)
    .refused(paste_refusal(viewer));
    let insert_text = Entry::new(tr("page-menu-insert-text"), {
        let viewer = viewer.clone();
        move || content_edit::insert_text_at(&viewer, page_index, point)
    })
    .refused(viewer.content_edit_refusal());
    let insert_image = Entry::new(tr("page-menu-insert-image"), {
        let viewer = viewer.clone();
        move || content_edit::insert_image_at(&viewer, page_index, point)
    })
    .refused(viewer.content_edit_refusal());
    let mut inserts = vec![insert_text, insert_image];
    if with_note {
        inserts.push(
            Entry::new(tr("page-menu-add-note"), {
                let viewer = viewer.clone();
                move || annotations::prompt_for_note_at(&viewer, page_index, point)
            })
            .refused(viewer.annotation_editing_refusal()),
        );
    }
    (paste, inserts)
}

/// Why Paste is greyed, judged as Ctrl+V would paste: the content clip in
/// content-edit mode, else the clipboard's picture as a stamp.
fn paste_refusal(viewer: &Viewer) -> Option<String> {
    let has_clip = viewer.state.borrow().content_clip.is_some();
    if has_clip && content_edit::mode_is_active(viewer) {
        return viewer.content_edit_refusal();
    }
    viewer.annotation_editing_refusal().or_else(|| {
        (!crate::app::input::clipboard_has_picture(viewer)).then(|| tr("page-menu-paste-empty"))
    })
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

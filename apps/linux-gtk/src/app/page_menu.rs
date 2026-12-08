//! The canvas's right-click menu: the annotation under the pointer's, or the
//! page's own.
//!
//! A secondary press on an annotation selects it first — the selection the
//! toolbar's buttons act on — and opens [`annotations::menu`]; anywhere else
//! on a page it opens the page's: Copy, the two quarter-turns of that page,
//! Export images and Organize. In content-edit and forms-edit mode the page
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
use crate::app::selection::{pointer_to_pdf, selected_line_rects};
use crate::app::shortcuts;
use crate::app::state::Viewer;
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
                page_entries(&viewer, first_page)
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
        page_entries(viewer, page_index)
    };
    context_menu::popup(layer, (x, y), sections).is_some()
}

/// Whether a press picks annotations: not while content-edit or forms-edit
/// mode owns the page.
fn annotations_are_picked(viewer: &Viewer) -> bool {
    !content_edit::mode_is_active(viewer) && !forms::mode_is_active(viewer)
}

/// The menu of page `page_index`, as things stand when it opens.
pub(crate) fn page_entries(viewer: &Viewer, page_index: usize) -> Sections {
    let copy = Entry::new(tr("shortcuts-copy"), {
        let viewer = viewer.clone();
        move || {
            if let Some(window) = viewer.window() {
                ActionGroupExt::activate_action(&window, shortcuts::COPY.action, None);
            }
        }
    })
    .shortcut(shortcuts::COPY)
    .enabled(can_copy(viewer));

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

    vec![
        vec![copy],
        vec![
            turn("organize-page-rotate-left", -QUARTER_TURN_DEGREES),
            turn("organize-page-rotate-right", QUARTER_TURN_DEGREES),
        ],
        vec![export, organize],
    ]
}

/// Whether Ctrl+C would copy something now: the content selection in
/// content-edit mode, otherwise selected page text — and the document lets
/// its text be extracted. What `win.copy` does, asked ahead of time.
fn can_copy(viewer: &Viewer) -> bool {
    if viewer.text_extraction_refusal().is_some() {
        return false;
    }
    (content_edit::mode_is_active(viewer) && content_edit::clipboard::has_selection(viewer))
        || selected_line_rects(viewer).is_some()
}

#[cfg(test)]
mod tests;

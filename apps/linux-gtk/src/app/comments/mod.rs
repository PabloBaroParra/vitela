//! The comments column (comments panel spec §3, §6): one card per comment
//! thread beside the page, aligned with what it comments on.
//!
//! The cards show who wrote what and when, how many replies a thread has
//! and whether it is resolved or locked; ‹ › and Ctrl+Alt+↓/↑ step
//! through them; a click on a card focuses it, scrolls the canvas to its
//! anchor and selects the anchor when the canvas draws it. A search field
//! over the cards filters them by text, replies and author (issue #905),
//! and the steps skip what it hides. A card resolves,
//! replies, edits, copies, locks and deletes its thread ([`actions`]).
//!
//! - [`anchor`]: how the canvas shows a card's anchor (pure).
//! - [`layout`]: where cards go (pure).
//! - [`navigation`]: which card a step lands on (pure).
//! - [`date`]: how a card words its date (pure).
//! - [`filter`]: which cards the comments search leaves on screen (pure).
//! - [`model`]: what a card shows, read off a core thread.
//! - [`actions`]: what a card's buttons do to the document.
//! - [`card`], [`avatar`], [`column`]: the widgets.
//! - [`refresh`]: keeping the column in step with the document.

mod actions;
mod anchor;
mod avatar;
mod card;
mod column;
mod date;
mod filter;
mod layout;
mod model;
mod navigation;
mod refresh;

#[cfg(test)]
mod tests;

use gtk::prelude::*;
use gtk::{gio, glib};

pub(crate) use anchor::AnchorLook;
pub(crate) use card::COMPOSER;
pub(crate) use column::{Column, COMMENTS_CSS, SEARCH};
pub(crate) use navigation::Direction;
pub(crate) use refresh::{reposition, schedule_refresh};

use crate::app::search::reveal;
use crate::app::shortcuts;
use crate::app::state::{DocumentSession, Viewer};
use model::CardKey;

/// Wires the column: its toggle, its ‹ ›, the two shortcuts, and the canvas
/// scroll the cards follow.
pub(crate) fn connect(
    application: &gtk::Application,
    window: &gtk::ApplicationWindow,
    viewer: &Viewer,
) {
    let column = &viewer.comments;
    column.toggle.connect_toggled({
        let viewer = viewer.clone();
        move |_| {
            viewer.comments.toggled(refresh::active_tab(&viewer));
            if !viewer.comments.root.is_visible() {
                // A hidden column hovers nothing; shown again, it starts clean.
                viewer.comments.set_hovered(None);
            }
            update_navigation_actions(&viewer);
            reposition(&viewer);
            // Anchors are tinted only while the column is on screen.
            crate::app::selection::redraw(&viewer);
        }
    });
    column.previous.connect_clicked({
        let viewer = viewer.clone();
        move |_| step(&viewer, Direction::Previous)
    });
    column.next.connect_clicked({
        let viewer = viewer.clone();
        move |_| step(&viewer, Direction::Next)
    });
    // `changed`, not the delayed `search-changed`: every keystroke filters
    // at once — matching is a substring test per card, cheap next to the
    // relayout it causes either way.
    column.search.connect_changed({
        let viewer = viewer.clone();
        move |entry| search_changed(&viewer, &entry.text())
    });
    // Escape: a query is cleared, and an empty field gives the focus back
    // to the canvas. The field keeps the key either way (`escape`).
    column.search.connect_stop_search({
        let viewer = viewer.clone();
        move |entry| {
            if entry.text().is_empty() {
                focus_canvas(&viewer);
            } else {
                entry.set_text("");
            }
        }
    });
    for (shortcut, direction) in [
        (shortcuts::NEXT_COMMENT, Direction::Next),
        (shortcuts::PREVIOUS_COMMENT, Direction::Previous),
    ] {
        let action = gio::SimpleAction::new(shortcut.action, None);
        action.set_enabled(false);
        action.connect_activate({
            let viewer = viewer.clone();
            move |_, _| step(&viewer, direction)
        });
        window.add_action(&action);
        shortcut.install(application);
    }
    let adjustment = viewer.scroll.vadjustment();
    adjustment.connect_value_changed({
        let viewer = viewer.clone();
        move |_| reposition(&viewer)
    });
    adjustment.connect_page_size_notify({
        let viewer = viewer.clone();
        move |_| reposition(&viewer)
    });
    // Shown, or its header settled, the area's size changes and the canvas
    // top moves in its coordinates. Placed after the allocation that told
    // us, not during it.
    column.sensor.connect_resize({
        let viewer = viewer.clone();
        move |_, _, _| {
            let viewer = viewer.clone();
            glib::idle_add_local_once(move || reposition(&viewer));
        }
    });
}

/// How the canvas shows the anchors of `column`'s cards on `session`'s
/// pages: the focused and hovered cards' anchors tinted while the column is
/// on screen, resolved threads' anchors faded (spec §3.2).
///
/// Read from a draw function, which may run while a handler holds the
/// column: a busy column tints nothing this frame rather than panicking.
pub(crate) fn anchor_look(column: &Column, session: &DocumentSession) -> AnchorLook {
    let Ok(state) = column.state.try_borrow() else {
        return AnchorLook::default();
    };
    let emphasised = if column.root.is_visible() {
        state.emphasised()
    } else {
        [None, None]
    };
    let pages = session.document_model.as_ref().map(|model| &model.pages);
    AnchorLook::of(
        state.cards.iter().map(|card| &card.model),
        &emphasised,
        |index| Some(pages?.get(index)?.id),
    )
}

/// Marks the card for `key` hovered (or none) and repaints the canvas when
/// that moves the tint.
pub(crate) fn hover_card(viewer: &Viewer, key: Option<CardKey>) {
    if viewer.comments.set_hovered(key) {
        crate::app::selection::redraw(viewer);
    }
}

/// The pointer moved to `point` (PDF page space) on the page pdfium knows
/// as `page_index`, or left the page (`None`): the card whose anchor lies
/// under it is raised as hovered, and its anchor tinted (spec §3.2).
pub(crate) fn hover_anchor_at(viewer: &Viewer, page_index: usize, point: Option<(f64, f64)>) {
    // A hidden anchor (`annotation_visibility`) is not there to point at.
    if !viewer.comments.root.is_visible() || !crate::app::annotation_visibility::shown(viewer) {
        return;
    }
    let key = point.and_then(|point| card_at(viewer, page_index, point));
    hover_card(viewer, key);
}

/// The card whose anchor contains `(x, y)` on the page pdfium knows as
/// `page_index`.
fn card_at(viewer: &Viewer, page_index: usize, (x, y): (f64, f64)) -> Option<CardKey> {
    let state = viewer.state.try_borrow().ok()?;
    let session = state.session.as_ref()?;
    let page = session.backend_page_id(page_index)?;
    let pages = &session.document_model.as_ref()?.pages;
    let column = viewer.comments.state.try_borrow().ok()?;
    // A card the comments search hides is not there to raise.
    column
        .cards
        .iter()
        .filter(|card| card.shown)
        .map(|card| &card.model)
        .filter(|card| pages.get(card.page).map(|on| on.id) == Some(page))
        .find(|card| {
            let r = card.rect;
            (r.x..=r.x + r.width).contains(&x) && (r.y..=r.y + r.height).contains(&y)
        })
        .map(|card| card.key)
}

/// Ctrl+Alt+↓/↑ answer only while there are cards on screen to step
/// through.
pub(crate) fn update_navigation_actions(viewer: &Viewer) {
    let Some(window) = viewer.window() else {
        return;
    };
    let enabled = viewer.comments.root.is_visible();
    for shortcut in [shortcuts::NEXT_COMMENT, shortcuts::PREVIOUS_COMMENT] {
        if let Some(action) = window
            .lookup_action(shortcut.action)
            .and_then(|action| action.downcast::<gio::SimpleAction>().ok())
        {
            action.set_enabled(enabled);
        }
    }
}

/// ‹ or ›: focuses the next or previous thread in column order and scrolls
/// the canvas to it (spec §3.4a). Cards the comments search hides are
/// skipped (issue #905).
pub(crate) fn step(viewer: &Viewer, direction: Direction) {
    let anchors = refresh::anchors(viewer);
    let key = {
        let state = viewer.comments.state.borrow();
        let shown = state.shown_indices();
        let anchors: Vec<f64> = shown
            .iter()
            .filter_map(|&index| anchors.get(index).copied())
            .collect();
        if anchors.len() != shown.len() {
            return;
        }
        let viewport_top = viewer.scroll.vadjustment().value();
        let focused = state.focused_shown_index(&shown);
        navigation::step(&anchors, focused, viewport_top, direction)
            .and_then(|at| state.cards.get(shown[at]))
            .map(|card| card.model.key)
    };
    if let Some(key) = key {
        focus_card(viewer, key);
    }
}

/// Focuses the card for `key`: it moves to its anchor, the canvas scrolls
/// the anchor into view, and an anchor the canvas draws is selected there.
/// Hidden annotations are shown again first (`annotation_visibility`): the
/// card leads to an anchor, which must be there to find.
pub(crate) fn focus_card(viewer: &Viewer, key: CardKey) {
    let column = &viewer.comments;
    let Some(model) = column
        .state
        .borrow()
        .cards
        .iter()
        .find(|card| card.model.key == key)
        .map(|card| card.model.clone())
    else {
        return;
    };
    crate::app::annotation_visibility::show(viewer);
    column.set_focus(Some(key));
    column.update_header();
    reveal_anchor(viewer, &model);
    if let Some(id) = model.annotation {
        select_anchor(viewer, id);
    }
    // The anchor the focus tints (spec §3.2).
    crate::app::selection::redraw(viewer);
    reposition(viewer);
}

/// Unfocuses the card for `key`, when it is the focused one: it shrinks
/// back to its summary and hides its replies and reply field.
///
/// The keyboard focus, if it was in the card, goes to the canvas first —
/// a widget hidden while it holds the focus leaves GTK to find another,
/// which can scroll the canvas. The canvas selection the card made goes
/// too: left behind, selecting the same note again would change nothing
/// the column follows, and its card would stay closed.
pub(crate) fn collapse_card(viewer: &Viewer, key: CardKey) {
    let column = &viewer.comments;
    let Some(root) = ({
        let state = column.state.borrow();
        if state.focused != Some(key) {
            return;
        }
        state
            .cards
            .iter()
            .find(|card| card.model.key == key)
            .map(|card| card.root.clone())
    }) else {
        return;
    };
    let focus = root.root().and_then(|window| window.focus());
    if focus.is_some_and(|focus| focus.is_ancestor(&root)) {
        focus_canvas(viewer);
    }
    column.set_focus(None);
    column.update_header();
    if let CardKey::Annotation(id) = key {
        deselect_anchor(viewer, id);
    }
    crate::app::selection::redraw(viewer);
    reposition(viewer);
}

/// Gives the keyboard focus to the canvas — the scroller itself, not a
/// child of it: allocated and on screen, so taking the focus scrolls
/// nothing. Pinned all the same.
fn focus_canvas(viewer: &Viewer) {
    let (horizontal, vertical) = (viewer.scroll.hadjustment(), viewer.scroll.vadjustment());
    let (left, top) = (horizontal.value(), vertical.value());
    viewer.scroll.grab_focus();
    horizontal.set_value(left);
    vertical.set_value(top);
}

/// The comments search now reads `query`: the cards it does not match are
/// hidden and the rest laid out again. View-only (issue #905).
fn search_changed(viewer: &Viewer, query: &str) {
    let column = &viewer.comments;
    column.set_query(query);
    // A hidden card is not under the pointer to hover.
    let hovered = column.state.borrow().hovered;
    let hidden = |key| {
        let state = column.state.borrow();
        state
            .cards
            .iter()
            .any(|card| card.model.key == key && !card.shown)
    };
    if hovered.is_some_and(hidden) {
        hover_card(viewer, None);
    }
    column.update_header();
    reposition(viewer);
}

/// Ctrl+F with the keyboard focus inside the comments column, on screen:
/// the comments search takes the focus and selects its query, and the
/// caller does not open the document Find. Anywhere else the key is the
/// document Find, so the two never compete for it (issue #905).
pub(crate) fn focus_search_from_column(viewer: &Viewer) -> bool {
    let column = &viewer.comments;
    if !column.root.is_visible() {
        return false;
    }
    let focus = viewer
        .window()
        .and_then(|window| gtk::prelude::GtkWindowExt::focus(&window));
    if !focus.is_some_and(|focus| focus.is_ancestor(&column.root)) {
        return false;
    }
    column.search.grab_focus();
    column.search.select_region(0, -1);
    true
}

/// Whether `widget` is, or is inside, the comments search: it clears its
/// query on Escape itself (`escape`).
pub(crate) fn search_contains(viewer: &Viewer, widget: &gtk::Widget) -> bool {
    let search = viewer.comments.search.upcast_ref::<gtk::Widget>();
    widget == search || widget.is_ancestor(search)
}

/// Clears the canvas selection when it is `id`.
fn deselect_anchor(viewer: &Viewer, id: pdf_document::AnnotationId) {
    {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        if session.selected_annotation != Some(id) {
            return;
        }
        session.selected_annotation = None;
    }
    viewer.comments.state.borrow_mut().last_selection = None;
    crate::app::annotations::update_annotation_controls(viewer);
    crate::app::selection::redraw(viewer);
}

/// Scrolls the canvas so the anchor is on screen — sideways too, when the
/// page is zoomed wider than the view; an anchor already on screen leaves
/// it where it is (spec §3.4a, as search reveals a match).
fn reveal_anchor(viewer: &Viewer, model: &model::CardModel) {
    let (horizontal, vertical) = (viewer.scroll.hadjustment(), viewer.scroll.vadjustment());
    let axis = |adjustment: &gtk::Adjustment| reveal::Axis {
        value: adjustment.value(),
        page_size: adjustment.page_size(),
        upper: adjustment.upper(),
    };
    let (across, down) = (axis(&horizontal), axis(&vertical));
    let anchor = {
        let state = viewer.state.borrow();
        state
            .session
            .as_ref()
            .and_then(|session| refresh::anchor_box(session, model, across.upper))
    };
    let Some((columns, rows)) = anchor else {
        return;
    };
    // Released before this: `set_value` runs the scroll handlers at once.
    if let Some(left) = reveal::reveal(columns, across) {
        horizontal.set_value(left);
    }
    if let Some(top) = reveal::reveal(rows, down) {
        vertical.set_value(top);
    }
}

/// Selects `id` on the canvas when it sits somewhere on its page: a session
/// note or markup the overlay paints, a highlight carrying a comment on
/// selected text, or a note icon the file carried — pdfium draws that one,
/// and the overlay outlines it once selected. Any other comment the file
/// carried has no bounds (`annotations::bounds`), so its card only reveals
/// it (spec §5.5).
fn select_anchor(viewer: &Viewer, id: pdf_document::AnnotationId) {
    // Where annotations cannot be edited the canvas selects none either
    // (`annotations::select_at`).
    if viewer.annotation_editing_refusal().is_some() {
        return;
    }
    {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        let drawn = session
            .document_model
            .as_ref()
            .and_then(|document| document.annotations.get(id))
            .and_then(crate::app::annotations::bounds)
            .is_some();
        if !drawn || session.selected_annotation == Some(id) {
            return;
        }
        session.selected_annotation = Some(id);
    }
    viewer.comments.state.borrow_mut().last_selection = Some(id);
    crate::app::annotations::update_annotation_controls(viewer);
    crate::app::selection::redraw(viewer);
}

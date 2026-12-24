//! The comments column (comments panel spec §3, §6): one card per comment
//! thread beside the page, aligned with what it comments on.
//!
//! The cards show who wrote what and when, how many replies a thread has
//! and whether it is resolved or locked; ‹ › and Ctrl+Alt+↓/↑ step
//! through them; a click on a card focuses it, scrolls the canvas to its
//! anchor and selects the anchor when the canvas draws it. A search field
//! over the cards filters them by text, replies and author (issue #905),
//! and the steps skip what it hides. A filter beside it keeps only the
//! threads of the picked authors, pages, colours and types (issue #907),
//! through the same hiding. A card resolves,
//! replies, edits, copies, locks and deletes its thread ([`actions`]); the
//! header deletes every thread shown at once, as one undo step ([`bulk`],
//! issue #909), and exports a review summary of them as Markdown or CSV
//! ([`export`], issue #911); the same menu writes a copy with the
//! annotations flattened into the pages (`write::begin_flatten`, issue
//! #916). Each page's shown cards sit under a heading
//! that scrolls the canvas to the page (issue #914). The canvas's
//! annotation menu reaches a comment's card from outside the column
//! ([`open_card_for`], [`set_locked`], issue #918).
//!
//! - [`anchor`]: how the canvas shows a card's anchor (pure).
//! - [`layout`]: where cards go (pure).
//! - [`navigation`]: which card a step lands on (pure).
//! - [`date`]: how a card words its date (pure).
//! - [`filter`]: which cards the comments search and filter leave on
//!   screen (pure).
//! - [`model`]: what a card shows, read off a core thread.
//! - [`actions`]: what a card's buttons do to the document.
//! - [`bulk`]: deleting every shown thread at once.
//! - [`summary`]: a review summary as Markdown or CSV text (pure).
//! - [`export`]: writing that summary to a file.
//! - [`card`], [`avatar`], [`column`]: the widgets.
//! - [`refresh`]: keeping the column in step with the document.

mod actions;
mod anchor;
mod avatar;
mod bulk;
mod card;
mod column;
mod date;
mod export;
mod filter;
mod layout;
mod model;
mod navigation;
mod refresh;
mod summary;

#[cfg(test)]
mod tests;

use gtk::prelude::*;
use gtk::{gio, glib};
use std::cell::Cell;
use std::rc::Rc;

pub(crate) use anchor::AnchorLook;
pub(crate) use card::COMPOSER;
pub(crate) use column::{Column, COMMENTS_CSS, SEARCH};
pub(crate) use export::{export_summary, refusal as export_refusal, Format as SummaryFormat};
pub(crate) use navigation::Direction;
pub(crate) use refresh::{reposition, same_document_again, saved, schedule_refresh};

use crate::app::search::reveal;
use crate::app::shortcuts;
use crate::app::state::{DocumentSession, Viewer};
use filter::{Facet, Facets};
use model::CardKey;
use pdf_document::AnnotationId;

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
    column.delete_shown.connect_clicked({
        let viewer = viewer.clone();
        move |_| bulk::delete_shown_clicked(&viewer)
    });
    for (button, format) in [
        (&column.export_markdown, SummaryFormat::Markdown),
        (&column.export_csv, SummaryFormat::Csv),
    ] {
        button.connect_clicked({
            let viewer = viewer.clone();
            move |_| {
                viewer.comments.export.popdown();
                export_summary(&viewer, format);
            }
        });
    }
    column.flatten.connect_clicked({
        let viewer = viewer.clone();
        move |_| {
            viewer.comments.export.popdown();
            if let Some(window) = viewer.window() {
                crate::app::write::begin_flatten(&window, &viewer);
            }
        }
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
    // The filter's options are read off the cards each time it opens.
    column.filter_popover.connect_show({
        let viewer = viewer.clone();
        move |_| fill_filter_popover(&viewer)
    });
    column.filter_popover_clear.connect_clicked({
        let viewer = viewer.clone();
        move |_| {
            if viewer.comments.clear_filters() {
                fill_filter_popover(&viewer);
                narrowing_changed(&viewer);
            }
        }
    });
    column.clear_filters.connect_clicked({
        let viewer = viewer.clone();
        move |_| {
            // The button hides as the filter clears: the keyboard focus
            // goes to the filter button first, not wherever GTK falls back
            // to (which can scroll the canvas).
            viewer.comments.filter.grab_focus();
            if viewer.comments.clear_filters() {
                narrowing_changed(&viewer);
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

/// A page heading was pressed: the canvas scrolls to `page` (a document
/// page index), far enough up that the heading itself stays on screen.
/// No card is focused and nothing selected (issue #914).
pub(crate) fn go_to_page(viewer: &Viewer, page: usize) {
    let Some(page_top) = viewer
        .state
        .try_borrow()
        .ok()
        .and_then(|state| refresh::page_top(state.session.as_ref()?, page))
    else {
        return;
    };
    let heading_top = viewer
        .comments
        .headings
        .try_borrow()
        .ok()
        .and_then(|headings| {
            headings
                .iter()
                .find(|heading| heading.page == page)
                .map(|heading| heading.top.get())
        });
    let target = heading_top
        .map_or(page_top, |top| top.min(page_top))
        .max(0.0);
    // Released before this: `set_value` runs the scroll handlers at once.
    viewer.scroll.vadjustment().set_value(target);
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
    viewer.comments.set_query(query);
    narrowing_changed(viewer);
}

/// The filter's `facet` was picked (`on`) or unpicked: the cards it no
/// longer keeps are hidden and the rest laid out again. View-only (issue
/// #907).
pub(crate) fn set_facet(viewer: &Viewer, facet: Facet, on: bool) {
    if viewer.comments.set_facet(facet, on) {
        narrowing_changed(viewer);
    }
}

/// The search or the filter hid or showed cards: unhover a hidden one,
/// recount and lay the column out again.
fn narrowing_changed(viewer: &Viewer) {
    let column = &viewer.comments;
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

/// Fills the filter popover with an option for every value the cards hold
/// now — authors, pages, colours, types — each checked when it is picked.
/// A facet with no value (no colour on any thread) gets no section.
pub(crate) fn fill_filter_popover(viewer: &Viewer) {
    use crate::app::i18n::{tr, tr_args};
    let column = &viewer.comments;
    let list = &column.filter_list;
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    let (facets, filters) = {
        let state = column.state.borrow();
        let facets = Facets::of(state.cards.iter().map(|card| &card.model));
        (facets, state.filters.clone())
    };
    let heading = |key: &str| {
        let label = gtk::Label::new(Some(&tr(key)));
        label.set_xalign(0.0);
        label.add_css_class("comments-filter-heading");
        list.append(&label);
    };
    let option = |label: String, facet: Facet| {
        list.append(&filter_option(
            viewer,
            &label,
            filters.contains(&facet),
            facet,
        ));
    };
    if !facets.authors.is_empty() {
        heading("comments-filter-author");
        for author in facets.authors {
            let label = author
                .clone()
                .unwrap_or_else(|| tr("comments-filter-no-author"));
            option(label, Facet::Author(author));
        }
    }
    if !facets.pages.is_empty() {
        heading("comments-filter-page");
        for page in facets.pages {
            let label = tr_args(
                "comments-filter-page-number",
                &[("page", ((page + 1) as i64).into())],
            );
            option(label, Facet::Page(page));
        }
    }
    if !facets.colors.is_empty() {
        heading("comments-filter-color");
        for row_colors in facets.colors.chunks(SWATCHES_PER_ROW) {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            for &color in row_colors {
                let facet = Facet::Color(color);
                row.append(&filter_swatch(viewer, color, filters.contains(&facet)));
            }
            list.append(&row);
        }
    }
    if !facets.kinds.is_empty() {
        heading("comments-filter-type");
        for kind in facets.kinds {
            option(tr(kind.label_key()), Facet::Kind(kind));
        }
    }
}

/// How many colour swatches one row of the filter holds.
const SWATCHES_PER_ROW: usize = 6;

/// One filter option: a check button named `label` (ellipsized when long,
/// whole in its tooltip and accessible name).
fn filter_option(viewer: &Viewer, label: &str, on: bool, facet: Facet) -> gtk::CheckButton {
    let text = gtk::Label::new(Some(label));
    text.set_xalign(0.0);
    text.set_ellipsize(gtk::pango::EllipsizeMode::End);
    text.set_max_width_chars(column::FILTER_LABEL_CHARS);
    let check = gtk::CheckButton::new();
    check.set_child(Some(&text));
    check.set_tooltip_text(Some(label));
    check.update_property(&[gtk::accessible::Property::Label(label)]);
    // Set before it is connected: opening the popover picks nothing.
    check.set_active(on);
    check.connect_toggled({
        let viewer = viewer.clone();
        move |check| set_facet(&viewer, facet.clone(), check.is_active())
    });
    check
}

/// A colour option: a toggle showing the colour, named by its hex value.
fn filter_swatch(viewer: &Viewer, color: filter::Rgb, on: bool) -> gtk::ToggleButton {
    let (r, g, b) = color;
    let color_value = pdf_document::Color { r, g, b };
    let name = crate::app::i18n::tr_args(
        "comments-filter-color-swatch",
        &[(
            "color",
            crate::app::annotations::recent_colors::color_hex(color_value).into(),
        )],
    );
    let chip = gtk::DrawingArea::new();
    chip.set_content_width(20);
    chip.set_content_height(20);
    chip.set_draw_func(move |_, cairo, width, height| {
        crate::app::annotations::paint_color_chip(cairo, width, height, color_value);
    });
    let swatch = gtk::ToggleButton::new();
    swatch.set_child(Some(&chip));
    swatch.add_css_class("comments-swatch");
    swatch.set_tooltip_text(Some(&name));
    swatch.update_property(&[gtk::accessible::Property::Label(&name)]);
    swatch.set_active(on);
    swatch.connect_toggled({
        let viewer = viewer.clone();
        move |swatch| set_facet(&viewer, Facet::Color(color), swatch.is_active())
    });
    swatch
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

/// What the canvas's annotation menu asks of a comment's card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CardRequest {
    /// Its text, swapped for the editor ("Edit").
    Edit,
    /// Its reply field ("Reply").
    Reply,
}

/// Opens the card of the comment thread `root` roots for `request`, from
/// the canvas's annotation menu: the column is shown if it was hidden, the
/// card focused, and its editor or reply field takes the keyboard focus.
/// Whether there was a card that takes it — one whose thread is not locked.
pub(crate) fn open_card_for(viewer: &Viewer, root: AnnotationId, request: CardRequest) -> bool {
    refresh::refresh(viewer);
    let key = CardKey::Annotation(root);
    let takes_it = {
        let state = viewer.comments.state.borrow();
        state.cards.iter().any(|card| {
            card.model.key == key
                && card.model.changeable()
                && (request == CardRequest::Reply || card.model.text_editable)
        })
    };
    if !takes_it {
        return false;
    }
    if viewer.comments.toggle.is_active() {
        take_card(viewer, key, request);
        return true;
    }
    // Its handler shows the column, and forgets this tab hid it.
    viewer.comments.toggle.set_active(true);
    // Shown, the column takes its width from the canvas, whose pages re-fit
    // to it on the next layout — narrower, and shorter, at fit to width. An
    // anchor revealed before then is revealed on the pages as they were:
    // once they shrink it sits above the view, the column hides its card as
    // off screen, and GTK moves the keyboard focus out of the hidden field.
    after_next_frame(viewer, move |viewer| take_card(viewer, key, request));
    true
}

/// Focuses the card for `key` and opens its editor or reply field.
fn take_card(viewer: &Viewer, key: CardKey, request: CardRequest) {
    focus_card(viewer, key);
    let state = viewer.comments.state.borrow();
    let Some(card) = state.cards.iter().find(|card| card.model.key == key) else {
        return;
    };
    match request {
        CardRequest::Edit => card.start_editing(),
        CardRequest::Reply => {
            card.reply.view.grab_focus();
        }
    }
}

/// Runs `run` once the canvas's next frame is painted, by when every
/// layout pass of it — and the re-fit any of them caused — is done. At
/// once when the canvas has no frame clock, being off screen.
fn after_next_frame(viewer: &Viewer, run: impl FnOnce(&Viewer) + 'static) {
    let Some(clock) = viewer.scroll.frame_clock() else {
        run(viewer);
        return;
    };
    let handler = Rc::new(Cell::new(None::<glib::SignalHandlerId>));
    let pending = Cell::new(Some(run));
    let id = clock.connect_after_paint({
        let viewer = viewer.clone();
        let handler = handler.clone();
        move |clock| {
            if let Some(id) = handler.take() {
                clock.disconnect(id);
            }
            if let Some(run) = pending.take() {
                run(&viewer);
            }
        }
    });
    handler.set(Some(id));
    clock.request_phase(gtk::gdk::FrameClockPhase::AFTER_PAINT);
}

/// Locks (`true`) or unlocks the comment thread `root` roots, from the
/// canvas's annotation menu: the card's own lock, one undo step.
pub(crate) fn set_locked(viewer: &Viewer, root: AnnotationId, locked: bool) -> bool {
    let done = if locked {
        "comments-did-lock"
    } else {
        "comments-did-unlock"
    };
    actions::run(viewer, done, |document, _| {
        actions::set_locked(document, root, locked)
    })
}

/// How the card of the thread `root` roots stands, for a test outside the
/// column: whether it is focused, whether its editor is open, and whether
/// its reply field holds the window's focus. `None` without such a card.
#[cfg(test)]
pub(crate) fn card_probe(viewer: &Viewer, root: AnnotationId) -> Option<(bool, bool, bool)> {
    let state = viewer.comments.state.borrow();
    let card = state
        .cards
        .iter()
        .find(|card| card.model.key == CardKey::Annotation(root))?;
    let reply: &gtk::Widget = card.reply.view.upcast_ref();
    let focused = card
        .reply
        .view
        .root()
        .and_then(|window| window.focus())
        .is_some_and(|focus| focus == *reply || focus.is_ancestor(reply));
    Some((card.is_focused(), card.is_editing(), focused))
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

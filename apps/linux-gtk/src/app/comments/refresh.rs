//! Keeping the column in step with the document and the canvas.
//!
//! Nothing announces a change to the comments, so the column asks again
//! wherever the shell already refreshes its views: every command, undo,
//! redo, reopen and session install reaches
//! `annotations::update_annotation_controls`, which queues one
//! [`refresh`] here however many times it is asked. A refresh rebuilds the
//! cards only when the document may have changed ([`Fingerprint`]), and
//! keeps the widget of every card whose content did not.
//!
//! Scrolling and zooming rebuild nothing: [`reposition`] only moves cards.

use std::collections::HashMap;
use std::sync::Arc;

use gtk::glib;
use gtk::graphene;
use gtk::prelude::*;
use pdf_document::PageId;
use pdf_render::{place_rect, TextRect};

use super::card::Card;
use super::column::{Column, Heading};
use super::layout;
use super::model::{self, CardKey, CardModel};
use crate::app::search::reveal;
use crate::app::state::{DocumentSession, Viewer};

/// Space between two cards that would otherwise touch.
const GAP: f64 = 8.0;

/// What the cards were last built from. A refresh whose fingerprint matches
/// keeps the cards it has: a click that only moved the selection costs no
/// walk over the file's comments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fingerprint {
    generation: u64,
    session_id: u64,
    edit_revision: u64,
    /// The base a reopen replaced, by address.
    base: usize,
    annotations: usize,
    pages: usize,
    imported: usize,
    /// The local day the cards' dates were worded on: "Today" goes stale.
    today: Option<(i32, u8, u8)>,
}

impl Fingerprint {
    fn of(generation: u64, session_id: u64, session: &DocumentSession) -> Self {
        Self {
            generation,
            session_id,
            edit_revision: session.edit_revision,
            base: session
                .save_backing
                .as_ref()
                .map_or(0, |backing| Arc::as_ptr(&backing.base) as usize),
            annotations: session
                .document_model
                .as_ref()
                .map_or(0, |model| model.annotations.iter().count()),
            pages: session
                .document_model
                .as_ref()
                .map_or(0, |model| model.pages.len()),
            imported: session.imported_sources.len(),
            today: super::date::now().map(|now| (now.year, now.month, now.day)),
        }
    }
}

/// Queues one [`refresh`] on the main loop, however many times it is asked
/// for before it runs. Deferred because the asker often still holds the
/// window state.
pub(crate) fn schedule_refresh(viewer: &Viewer) {
    {
        let Ok(mut state) = viewer.comments.state.try_borrow_mut() else {
            return;
        };
        if state.scheduled {
            return;
        }
        state.scheduled = true;
    }
    glib::idle_add_local_once({
        let viewer = viewer.clone();
        move || {
            viewer.comments.state.borrow_mut().scheduled = false;
            refresh(&viewer);
        }
    });
}

/// Brings the column in line with the open document and the canvas
/// selection now.
pub(crate) fn refresh(viewer: &Viewer) {
    let column = &viewer.comments;
    let (emphasised, shown) = (column.state.borrow().emphasised(), column.root.is_visible());
    drop_cards_of_another_tab(viewer, column);
    let rebuilt = read_cards(viewer, column);
    let changed = rebuilt.is_some();
    if let Some(models) = rebuilt {
        rebuild(viewer, models);
        // A changed thread is searched and filtered by what it is now, and
        // a filter value no thread holds any more drops out.
        column.apply_filter();
        if column.filter_popover.is_visible() {
            super::fill_filter_popover(viewer);
        }
    }
    follow_selection(viewer, column);
    column.update_header();
    column.apply_visibility(active_tab(viewer));
    super::update_navigation_actions(viewer);
    reposition(viewer);
    // The canvas paints the anchors from the cards (`super::anchor_look`):
    // a resolved thread fades, a moved focus moves the tint.
    if changed
        || column.state.borrow().emphasised() != emphasised
        || column.root.is_visible() != shown
    {
        crate::app::selection::redraw(viewer);
    }
}

/// The cards the document has now, or `None` when they cannot have
/// changed since the last build.
fn read_cards(viewer: &Viewer, column: &Column) -> Option<Vec<CardModel>> {
    let state = viewer.state.borrow();
    let Some(session) = state.session.as_ref() else {
        column.state.borrow_mut().fingerprint = None;
        return Some(Vec::new());
    };
    let fingerprint = Fingerprint::of(state.generation, state.session_id, session);
    if column.state.borrow().fingerprint == Some(fingerprint) {
        return None;
    }
    {
        let mut column = column.state.borrow_mut();
        // Another tab or another document: its cards are not this one's.
        let same = |old: Fingerprint| {
            (old.session_id, old.generation) == (fingerprint.session_id, fingerprint.generation)
        };
        if !column.fingerprint.is_some_and(same) {
            column.focused = None;
            column.hovered = None;
            column.last_selection = None;
        }
        column.fingerprint = Some(fingerprint);
    }
    let Some(document) = session.document_model.as_ref() else {
        return Some(Vec::new());
    };
    let sources: Vec<_> = session
        .imported_sources
        .iter()
        .map(|source| (source.id, &source.document))
        .collect();
    let empty;
    let base = match session.save_backing.as_ref() {
        Some(backing) => &*backing.base,
        // A session with no file behind it — a test's bare model — has
        // only the comments its model holds.
        None => {
            empty = pdf_manip::LopdfDocument::from_lopdf(lopdf::Document::new());
            &empty
        }
    };
    let threads =
        pdf_save::comment_threads_in(document, base, pdf_save::ImportedSources::new(&sources));
    let slots = page_slots(session);
    let mut cards = model::cards(&threads, |page| {
        let slot = *slots.get(&document.pages.get(page)?.id)?;
        session.pages.get(slot).map(|page| page.placement())
    });
    // The core's own rule: no retyping a free-text box the file carried.
    for card in &mut cards {
        card.text_editable &= card.annotation.is_some_and(|id| {
            !matches!(
                pdf_annotate::edit_comment_text(document, id, "", None),
                Err(pdf_annotate::AnnotateError::UnsupportedOperation(_))
            )
        });
    }
    Some(cards)
}

/// The document on screen was just opened again in its own place, by a save or
/// a change of pages. Its cards are still its own: the open one stays open
/// while they are read again. Closed, even to be opened again at once, it could
/// lose the cursor from the reply being typed there.
pub(crate) fn same_document_again(viewer: &Viewer) {
    let (generation, session_id) = {
        let state = viewer.state.borrow();
        (state.generation, state.session_id)
    };
    if let Some(shown) = &mut viewer.comments.state.borrow_mut().fingerprint {
        shown.generation = generation;
        shown.session_id = session_id;
    }
}

/// A save just opened the file it wrote in place of the document on screen
/// ([`same_document_again`]), which numbers its comments from 0 again: a card's
/// key may name another comment now.
///
/// The cards are read again here, not from the idle a refresh usually waits
/// for: a key or a click handled before it would act on that other comment.
/// Nothing may hold the window's state, and the view must be back where it
/// was, or a card in use would be hidden as off screen.
pub(crate) fn saved(viewer: &Viewer) {
    same_document_again(viewer);
    viewer.comments.state.borrow_mut().renumbered = true;
    refresh(viewer);
}

/// Gives each card in use the number its comment has among `models`, told by
/// what the comment is, and takes off the ones whose comment is not there or
/// could be one of several: what is typed must not land on another. The key of
/// the open card, if it is still there.
fn carry_over(column: &Column, cards: &mut Vec<Card>, models: &[CardModel]) -> Option<CardKey> {
    let found = |card: &Card| {
        let mut same = models.iter().filter(|m| m.is_same_comment(&card.model));
        let only = same.next().filter(|_| same.next().is_none())?;
        card.model.shows(only).then(|| only.clone())
    };
    let (used, mut kept): (Vec<_>, Vec<_>) = cards.drain(..).partition(Card::is_in_use);
    let numbers: Vec<_> = used.iter().map(found).collect();
    // The number may be the one an idle card has: that one is built again.
    kept.retain(|card| {
        let taken = numbers.iter().flatten().any(|m| m.key == card.model.key);
        if taken {
            column.area.remove(&card.root);
        }
        !taken
    });
    let mut open = None;
    for (mut card, model) in used.into_iter().zip(numbers) {
        let Some(model) = model else {
            column.area.remove(&card.root);
            continue;
        };
        card.renumber(model);
        if card.is_focused() {
            open = Some(card.model.key);
        }
        kept.push(card);
    }
    *cards = kept;
    open
}

/// Takes the cards off when another tab has come to the front. A file's copy
/// there has cards equal to these, and [`rebuild`] would keep them, with the
/// reply or the edit being typed in them for a comment of the other document.
///
/// The tab, not the session: a save or a change of pages opens the same
/// document again, and what is being typed is still for it.
///
/// Before the window's state is borrowed: a card taken off with the cursor in
/// it moves the focus, and whoever hears of that may need the state.
fn drop_cards_of_another_tab(viewer: &Viewer, column: &Column) {
    let Some(tab) = active_tab(viewer) else {
        return;
    };
    let cards = {
        let mut state = column.state.borrow_mut();
        let shown = state.tab.replace(tab);
        if shown.is_none_or(|shown| shown == tab) {
            return;
        }
        std::mem::take(&mut state.cards)
    };
    for card in cards {
        column.area.remove(&card.root);
    }
}

/// Replaces the cards with `models`, keeping the widget of every card whose
/// content is unchanged.
fn rebuild(viewer: &Viewer, models: Vec<CardModel>) {
    let column = &viewer.comments;
    let now = super::date::now();
    let mut state = column.state.borrow_mut();
    let today = now.map(|now| (now.year, now.month, now.day));
    if std::mem::take(&mut state.renumbered) {
        let mut cards = std::mem::take(&mut state.cards);
        state.focused = carry_over(column, &mut cards, &models);
        state.hovered = None;
        state.cards = cards;
    }
    // Keyed by thread: a rebuild of thousands of cards stays linear.
    let mut old: HashMap<CardKey, Card> = std::mem::take(&mut state.cards)
        .into_iter()
        .map(|card| (card.model.key, card))
        .collect();
    let mut cards = Vec::with_capacity(models.len());
    for model in models {
        let kept = match old.remove(&model.key) {
            Some(card) if card.model == model && card.worded_on == today => Some(card),
            Some(stale) => {
                column.area.remove(&stale.root);
                None
            }
            None => None,
        };
        let card = kept.unwrap_or_else(|| {
            let card = Card::build(model, now);
            connect_card(viewer, &card);
            column
                .area
                .put(&card.root, f64::from(super::column::MARGIN), 0.0);
            card
        });
        cards.push(card);
    }
    for card in old.into_values() {
        column.area.remove(&card.root);
    }
    let focused = state
        .focused
        .filter(|key| cards.iter().any(|card| card.model.key == *key));
    let hovered = state
        .hovered
        .filter(|key| cards.iter().any(|card| card.model.key == *key));
    state.cards = cards;
    // Restyled below: a new card for the hovered thread is built unhovered.
    state.hovered = None;
    drop(state);
    column.set_focus(focused);
    column.set_hovered(hovered);
}

fn connect_card(viewer: &Viewer, card: &Card) {
    let click = gtk::GestureClick::new();
    click.connect_released({
        let viewer = viewer.clone();
        let key = card.key.clone();
        move |gesture, _, _, _| {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            super::focus_card(&viewer, key.get());
        }
    });
    card.root.add_controller(click);
    // Hovering a card tints its anchor on the canvas (spec §3.2).
    let motion = gtk::EventControllerMotion::new();
    motion.connect_enter({
        let viewer = viewer.clone();
        let key = card.key.clone();
        move |_, _, _| super::hover_card(&viewer, Some(key.get()))
    });
    motion.connect_leave({
        let viewer = viewer.clone();
        let key = card.key.clone();
        move |_| {
            // Reached from inside a rebuild that removes this card while
            // the pointer rests on it: a busy column is left alone.
            let hovered = viewer.comments.state.try_borrow().map(|s| s.hovered);
            if hovered.is_ok_and(|hovered| hovered == Some(key.get())) {
                super::hover_card(&viewer, None);
            }
        }
    });
    card.root.add_controller(motion);
    super::actions::connect(viewer, card);
}

/// A canvas click on an annotation that roots a thread focuses its card.
fn follow_selection(viewer: &Viewer, column: &Column) {
    let selected = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.selected_annotation);
    let changed = {
        let mut state = column.state.borrow_mut();
        let changed = state.last_selection != selected;
        state.last_selection = selected;
        changed
    };
    let Some(id) = selected.filter(|_| changed) else {
        return;
    };
    let key = CardKey::Annotation(id);
    let has_card = column
        .state
        .borrow()
        .cards
        .iter()
        .any(|card| card.model.key == key);
    if has_card {
        column.set_focus(Some(key));
    }
}

/// The active tab, which the toggle's choice belongs to.
pub(crate) fn active_tab(viewer: &Viewer) -> Option<crate::app::tabs::TabId> {
    viewer
        .tabs
        .try_borrow()
        .ok()
        .and_then(|tabs| tabs.active_tab())
}

/// Where each card's anchor is on the canvas, in content pixels (what the
/// canvas scrolls), in column order. A card whose page is not on the canvas
/// takes the anchor of the card before it.
pub(crate) fn anchors(viewer: &Viewer) -> Vec<f64> {
    let column = viewer.comments.state.borrow();
    let Ok(state) = viewer.state.try_borrow() else {
        return Vec::new();
    };
    let Some(session) = state.session.as_ref() else {
        return Vec::new();
    };
    let slots = page_slots(session);
    let mut last = 0.0;
    column
        .cards
        .iter()
        .map(|card| {
            if let Some((top, _)) = anchor_in(session, &slots, &card.model) {
                last = top;
            }
            last
        })
        .collect()
}

/// Where `model`'s anchor is on a canvas `content_width` wide, across and
/// down, in content pixels: what the canvas scrolls to bring it into view.
pub(crate) fn anchor_box(
    session: &DocumentSession,
    model: &CardModel,
    content_width: f64,
) -> Option<(reveal::Span, reveal::Span)> {
    let slots = page_slots(session);
    let (top, bottom) = anchor_in(session, &slots, model)?;
    let page_id = session.document_model.as_ref()?.pages.get(model.page)?.id;
    let placement = session.pages.get(*slots.get(&page_id)?)?.placement();
    // Pages are centred on the canvas, as search finds them (`reveal`).
    let page_width = (f64::from(placement.width_pt) * placement.scale).round();
    let page_left = reveal::page_left(content_width, page_width);
    let placed = place_rect(text_rect(model), placement);
    Some((
        reveal::Span {
            start: page_left + placed.left,
            end: page_left + placed.left + placed.width,
        },
        reveal::Span {
            start: top,
            end: bottom,
        },
    ))
}

fn text_rect(model: &CardModel) -> TextRect {
    TextRect {
        x_pt: model.rect.x as f32,
        y_pt: model.rect.y as f32,
        width_pt: model.rect.width as f32,
        height_pt: model.rect.height as f32,
    }
}

/// Each page's slot on the canvas, by id: one walk over the pages rather
/// than one per card on every scroll tick.
fn page_slots(session: &DocumentSession) -> HashMap<PageId, usize> {
    (session.backend_pages.iter().enumerate())
        .map(|(slot, id)| (*id, slot))
        .collect()
}

fn anchor_in(
    session: &DocumentSession,
    slots: &HashMap<PageId, usize>,
    model: &CardModel,
) -> Option<(f64, f64)> {
    let page_id = session.document_model.as_ref()?.pages.get(model.page)?.id;
    let slot = *slots.get(&page_id)?;
    let page = session.pages.get(slot)?;
    let placed = place_rect(text_rect(model), page.placement());
    let top = session.page_stack.top(slot) + placed.top;
    Some((top, top + placed.height))
}

/// Where `page` (a document page index) starts on the canvas, in content
/// pixels; `None` when the canvas does not show it.
pub(crate) fn page_top(session: &DocumentSession, page: usize) -> Option<f64> {
    let page_id = session.document_model.as_ref()?.pages.get(page)?.id;
    let slot = *page_slots(session).get(&page_id)?;
    (slot < session.page_stack.len()).then(|| session.page_stack.top(slot))
}

/// Moves every card beside its anchor for the canvas as it is scrolled and
/// zoomed now, each page's cards under their heading. Moves widgets only;
/// never rebuilds a card. A heading is made or dropped as the shown cards
/// gain or lose a page.
pub(crate) fn reposition(viewer: &Viewer) {
    let column = &viewer.comments;
    if !column.root.is_visible() {
        return;
    }
    let anchors = anchors(viewer);
    let Ok(state) = column.state.try_borrow() else {
        return;
    };
    if anchors.len() != state.cards.len() {
        return;
    }
    // Only the cards the search leaves are laid out: a hidden card leaves
    // no gap for the ones below it to clear (issue #905), and a page with
    // none shown has no heading (issue #914).
    let shown = state.shown_indices();
    let anchors: Vec<f64> = shown.iter().map(|&index| anchors[index]).collect();
    let cards: Vec<&Card> = shown.iter().map(|&index| &state.cards[index]).collect();
    let heights: Vec<f64> = cards.iter().map(|card| card.height()).collect();
    let pages: Vec<usize> = cards.iter().map(|card| card.model.page).collect();
    let items = layout::items(&pages);
    let Ok(mut headings) = column.headings.try_borrow_mut() else {
        return;
    };
    sync_headings(viewer, &mut headings, &items, &cards);
    let heading_height = headings.first().map_or(0.0, |heading| heading.height());
    let tops = layout::place_items(
        &items,
        &anchors,
        &heights,
        heading_height,
        state.focused_shown_index(&shown),
        GAP,
    );
    // The canvas's first visible content pixel, in the area's coordinates:
    // whatever sits above the scroller (a ruler) or the area (the header)
    // is taken into account by asking GTK where one is from the other.
    let origin = viewer
        .scroll
        .compute_point(&column.area, &graphene::Point::new(0.0, 0.0))
        .map_or(0.0, |point| f64::from(point.y()));
    let scrolled = viewer.scroll.vadjustment().value();
    // Before its first allocation the stage has no height: show every card
    // rather than none, and let the next pass hide what is off screen. The
    // area itself is as tall as its lowest card, not as the stage.
    let visible_height = match column.sensor.height() {
        0 => f64::INFINITY,
        height => f64::from(height),
    };
    let mut next_heading = headings.iter();
    for (item, &top) in items.iter().zip(&tops) {
        let (widget, height) = match *item {
            layout::Item::Card(at) => (cards[at].root.upcast_ref::<gtk::Widget>(), heights[at]),
            layout::Item::Heading { .. } => {
                let Some(heading) = next_heading.next() else {
                    continue;
                };
                heading.top.set(top);
                (heading.button.upcast_ref(), heading_height)
            }
        };
        let y = top - scrolled + origin;
        let on_screen = y + height >= 0.0 && y <= visible_height;
        widget.set_child_visible(on_screen);
        column
            .area
            .move_(widget, f64::from(super::column::MARGIN), y);
    }
}

/// Makes `headings` the headings `items` lists, in order: a page that
/// keeps a heading keeps its widget, recounted; a new one is built and a
/// gone one removed. Each heading is put just before its page's first card
/// among the area's children, so the accessibility tree reads it before
/// that card (Tab goes by where things are, and it is above it there).
fn sync_headings(
    viewer: &Viewer,
    headings: &mut Vec<Heading>,
    items: &[layout::Item],
    cards: &[&Card],
) {
    let column = &viewer.comments;
    let mut old: HashMap<usize, Heading> = std::mem::take(headings)
        .into_iter()
        .map(|heading| (heading.page, heading))
        .collect();
    for (at, item) in items.iter().enumerate() {
        let layout::Item::Heading { page, count } = *item else {
            continue;
        };
        let heading = match old.remove(&page) {
            Some(mut heading) => {
                heading.set_count(count);
                heading
            }
            None => {
                let heading = Heading::build(page, count);
                heading.button.connect_clicked({
                    let viewer = viewer.clone();
                    move |_| super::go_to_page(&viewer, page)
                });
                column
                    .area
                    .put(&heading.button, f64::from(super::column::MARGIN), 0.0);
                heading
            }
        };
        if let Some(layout::Item::Card(first)) = items.get(at + 1) {
            let first = &cards[*first].root;
            if heading.button.next_sibling().as_ref() != Some(first.upcast_ref()) {
                heading.button.insert_before(&column.area, Some(first));
            }
        }
        headings.push(heading);
    }
    for heading in old.into_values() {
        // A widget removed while it holds the keyboard focus leaves GTK to
        // find another, which can scroll the canvas.
        let focus = heading.button.root().and_then(|window| window.focus());
        if focus.is_some_and(|focus| focus.is_ancestor(&heading.button) || focus == heading.button)
        {
            super::focus_canvas(viewer);
        }
        column.area.remove(&heading.button);
    }
}

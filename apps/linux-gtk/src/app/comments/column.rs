//! The comments column beside the canvas (comments panel spec §3.1): a
//! header with the count and ‹ ›, and the cards, each beside its anchor.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{
    Box as GtkBox, Button, DrawingArea, Fixed, Label, MenuButton, Orientation, Overlay, Popover,
    ScrolledWindow, SearchEntry, ToggleButton,
};

use super::card::Card;
use super::filter::{Facet, Filters};
use super::model::CardKey;
use crate::app::i18n::{tr, tr_args};
use crate::app::icons::{build_icon, Icon, NEUTRAL_TINT};
use crate::app::tabs::TabId;

/// The comments search field's style class: it keeps the text-editing keys
/// (`shortcuts::connect_search_field_handoff`) and Escape (`escape`).
pub(crate) const SEARCH: &str = "comments-search";

/// How wide the column is, in logical pixels.
pub(crate) const WIDTH: i32 = 300;
/// The space between the column's edges and its cards.
pub(crate) const MARGIN: i32 = 12;

/// The column's widgets and what it shows. Cheap to clone: every clone
/// shares the same widgets and state.
#[derive(Clone)]
pub(crate) struct Column {
    pub(crate) root: GtkBox,
    pub(crate) title: Label,
    pub(crate) position: Label,
    pub(crate) previous: Button,
    pub(crate) next: Button,
    /// Deletes every thread the column shows (issue #909): all of them, or
    /// what the search and the filter leave. Named for which it is.
    pub(crate) delete_shown: Button,
    /// "Export summary" (issue #911): opens a menu of the two formats.
    pub(crate) export: MenuButton,
    pub(crate) export_markdown: Button,
    pub(crate) export_csv: Button,
    /// The menu's third entry (issue #916): a copy of the document with its
    /// annotations drawn into the pages (`write::begin_flatten`).
    pub(crate) flatten: Button,
    /// The comments search (issue #905): filters the cards as it is typed.
    pub(crate) search: SearchEntry,
    /// The comments filter (issue #907): opens [`Self::filter_popover`].
    /// Reads "Filter (N)" and is highlighted while N values are picked.
    pub(crate) filter: MenuButton,
    pub(crate) filter_popover: Popover,
    /// The popover's options, rebuilt from the cards each time it opens
    /// (`super::fill_filter_popover`).
    pub(crate) filter_list: GtkBox,
    /// The popover's own "Clear filters".
    pub(crate) filter_popover_clear: Button,
    /// "Clear filters" in the header, while a filter is active.
    pub(crate) clear_filters: Button,
    /// "N of M" while a query or a filter hides cards.
    pub(crate) matches: Label,
    /// Said in place of the cards when the query and the filter leave none
    /// of them.
    pub(crate) empty: Label,
    /// Where the cards are placed, each at its own y.
    pub(crate) area: Fixed,
    /// The room the column has for its cards, under the header. It sizes
    /// the stage, and says when that size changes: the header above it
    /// settling its height moves where the canvas's top is in the area's
    /// coordinates, and every card with it. A `GtkFixed` has no signal of
    /// its own for that.
    pub(crate) sensor: DrawingArea,
    /// The toolbar's show/hide toggle.
    pub(crate) toggle: ToggleButton,
    pub(crate) state: Rc<RefCell<ColumnState>>,
    /// The page headings over the shown cards (issue #914), in column
    /// order. Kept apart from [`ColumnState`]: they follow the cards the
    /// layout places (`refresh::reposition`), which reads that state.
    pub(crate) headings: Rc<RefCell<Vec<Heading>>>,
}

/// The heading over one page's shown cards: "Page 3 · 2 comments". A
/// button: pressing it scrolls the canvas to the page (issue #914).
pub(crate) struct Heading {
    pub(crate) page: usize,
    pub(crate) count: usize,
    pub(crate) button: Button,
    /// Where the layout last put it, in canvas content pixels: a press
    /// scrolls far enough up to keep it on screen.
    pub(crate) top: Cell<f64>,
}

impl Heading {
    /// A heading for `count` shown cards of `page` (an index).
    pub(crate) fn build(page: usize, count: usize) -> Self {
        let label = Label::new(None);
        label.set_xalign(0.0);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let button = Button::new();
        button.set_child(Some(&label));
        button.add_css_class("flat");
        button.add_css_class("comments-page-heading");
        button.set_width_request(super::card::WIDTH);
        let heading = Self {
            page,
            count,
            button,
            top: Cell::new(0.0),
        };
        heading.word();
        heading
    }

    /// Shows `count` as the number of shown cards it heads.
    pub(crate) fn set_count(&mut self, count: usize) {
        if self.count != count {
            self.count = count;
            self.word();
        }
    }

    fn word(&self) {
        let args = [
            ("page", ((self.page + 1) as i64).into()),
            ("count", (self.count as i64).into()),
        ];
        if let Some(label) = self.button.child().and_downcast::<Label>() {
            label.set_text(&tr_args("comments-page-heading", &args));
        }
        self.button
            .set_tooltip_text(Some(&tr_args("comments-page-heading-tooltip", &args[..1])));
        self.button
            .update_property(&[gtk::accessible::Property::Label(&tr_args(
                "comments-page-heading-label",
                &args,
            ))]);
    }

    /// Its height at a card's width, as the column lays it out.
    pub(crate) fn height(&self) -> f64 {
        f64::from(
            self.button
                .measure(Orientation::Vertical, super::card::WIDTH)
                .1,
        )
    }
}

/// What the column holds between refreshes.
#[derive(Default)]
pub(crate) struct ColumnState {
    /// In column order: page order, then each page top-down as drawn.
    pub(crate) cards: Vec<Card>,
    pub(crate) focused: Option<CardKey>,
    /// The card under the pointer, or the card of the anchor under it.
    pub(crate) hovered: Option<CardKey>,
    /// The tabs whose column the user hid with the toggle. `None` stands
    /// for a window with no tab list (a test's bare session).
    pub(crate) hidden: HashSet<Option<TabId>>,
    /// The tab the cards are of.
    pub(crate) tab: Option<TabId>,
    /// A save numbered the comments again since the cards were built — see
    /// `refresh::saved`.
    pub(crate) renumbered: bool,
    /// What the cards were last built from — see `refresh::Fingerprint`.
    pub(crate) fingerprint: Option<super::refresh::Fingerprint>,
    /// The canvas selection the column last followed.
    pub(crate) last_selection: Option<pdf_document::AnnotationId>,
    /// A refresh is queued for the next idle callback.
    pub(crate) scheduled: bool,
    /// The toggle is being set to match the column, not by the user.
    pub(crate) syncing_toggle: bool,
    /// The comments search's words, folded (`filter::terms`); empty while
    /// nothing is typed, and every card shows.
    pub(crate) terms: Vec<String>,
    /// The comments filter's picked values (issue #907). View-only, and
    /// kept for the window only: never saved, never per document. A value
    /// no card holds any more is dropped on the next rebuild.
    pub(crate) filters: Filters,
}

impl ColumnState {
    pub(crate) fn focused_index(&self) -> Option<usize> {
        let focused = self.focused?;
        self.cards.iter().position(|card| card.model.key == focused)
    }

    /// The indices of the cards the search leaves on screen, in column
    /// order: what the layout places and a step goes through.
    pub(crate) fn shown_indices(&self) -> Vec<usize> {
        super::filter::shown_indices(self.cards.iter().map(|card| card.shown))
    }

    /// The focused card's position among the shown ones; `None` when
    /// nothing is focused or the search hides the focused card.
    pub(crate) fn focused_shown_index(&self, shown: &[usize]) -> Option<usize> {
        let focused = self.focused_index()?;
        shown.iter().position(|&index| index == focused)
    }

    /// Marks each card shown or hidden by the search's terms and the
    /// filter: a card shows only when both keep it.
    fn filter_cards(&mut self) {
        for card in &mut self.cards {
            card.shown = super::filter::matches(&card.searchable, &self.terms)
                && self.filters.keeps(&card.model);
            card.root.set_visible(card.shown);
        }
    }

    /// Whether the search or the filter may hide cards now.
    pub(crate) fn narrowed(&self) -> bool {
        !self.terms.is_empty() || self.filters.is_active()
    }

    /// The cards whose anchors the canvas tints (spec §3.2).
    pub(crate) fn emphasised(&self) -> [Option<CardKey>; 2] {
        [self.focused, self.hovered]
    }
}

impl Column {
    /// Builds the column, hidden until a document with comments opens.
    /// `toggle` is the toolbar button that shows and hides it.
    pub(crate) fn build(toggle: ToggleButton) -> Self {
        let root = GtkBox::new(Orientation::Vertical, 0);
        root.add_css_class("comments-column");
        root.set_width_request(WIDTH);
        root.set_hexpand(false);
        root.set_vexpand(true);
        root.set_visible(false);
        root.update_property(&[gtk::accessible::Property::Label(&tr("comments-column"))]);

        let header = GtkBox::new(Orientation::Vertical, 4);
        header.add_css_class("comments-header");
        let title = Label::new(None);
        title.set_xalign(0.0);
        title.add_css_class("panel-heading");
        header.append(&title);
        let search = SearchEntry::new();
        search.set_placeholder_text(Some(&tr("comments-search")));
        // Ctrl+F reaches it while the focus is in the column (`super::
        // focus_search_from_column`); elsewhere the key is the document Find.
        search.set_tooltip_text(Some(&crate::app::shortcuts::tooltip_for(
            "comments-search",
            crate::app::shortcuts::FIND,
        )));
        search.update_property(&[gtk::accessible::Property::Label(&tr("comments-search"))]);
        search.set_hexpand(true);
        // Narrow enough for the column whatever the placeholder's length,
        // and asking for little more: beside the filter button, a natural
        // width as long as the placeholder would widen the column past
        // `WIDTH` wherever the window has room to give.
        search.set_width_chars(1);
        search.set_max_width_chars(8);
        search.add_css_class(SEARCH);
        let (filter, filter_popover, filter_list, filter_popover_clear) = filter_button();
        let search_row = GtkBox::new(Orientation::Horizontal, 4);
        search_row.append(&search);
        search_row.append(&filter);
        header.append(&search_row);
        let matches = Label::new(None);
        matches.set_xalign(0.0);
        matches.set_hexpand(true);
        matches.add_css_class("comments-position");
        matches.set_visible(false);
        let clear_filters = Button::with_label(&tr("comments-filter-clear"));
        clear_filters.add_css_class("flat");
        clear_filters.add_css_class("comments-filter-clear");
        clear_filters.set_tooltip_text(Some(&tr("comments-filter-clear")));
        clear_filters.set_visible(false);
        let status = GtkBox::new(Orientation::Horizontal, 4);
        status.append(&matches);
        status.append(&clear_filters);
        header.append(&status);
        let navigation = GtkBox::new(Orientation::Horizontal, 4);
        let previous = nav_button(Icon::Previous, "comments-previous");
        previous.set_tooltip_text(Some(&crate::app::shortcuts::tooltip_for(
            "comments-previous",
            crate::app::shortcuts::PREVIOUS_COMMENT,
        )));
        let next = nav_button(Icon::Next, "comments-next");
        next.set_tooltip_text(Some(&crate::app::shortcuts::tooltip_for(
            "comments-next",
            crate::app::shortcuts::NEXT_COMMENT,
        )));
        let delete_shown = nav_button(Icon::Delete, "comments-bulk-delete-all");
        let (export, export_markdown, export_csv, flatten) = export_button();
        let position = Label::new(None);
        position.set_hexpand(true);
        position.set_xalign(0.0);
        position.add_css_class("comments-position");
        // ‹ › keep to the end whether or not "Comment X of N" shows: a
        // second click where the first landed must find them there.
        let buttons = GtkBox::new(Orientation::Horizontal, 4);
        buttons.set_hexpand(true);
        buttons.set_halign(gtk::Align::End);
        buttons.append(&export);
        buttons.append(&delete_shown);
        buttons.append(&previous);
        buttons.append(&next);
        navigation.append(&position);
        navigation.append(&buttons);
        header.append(&navigation);
        root.append(&header);

        let area = Fixed::new();
        let sensor = DrawingArea::new();
        sensor.set_can_target(false);
        sensor.set_vexpand(true);
        sensor.set_hexpand(true);
        // The sensor, which asks for no room, sizes the stage; the area
        // lies over it. A `GtkFixed` asks for room down to its lowest
        // child, and the cards of a long document sit thousands of pixels
        // down it: as the stage's child it would stretch the column — and
        // the canvas beside it — to the document's length, leaving the
        // canvas nothing to scroll.
        let stage = Overlay::new();
        stage.set_child(Some(&sensor));
        stage.add_overlay(&area);
        stage.set_vexpand(true);
        // Cards above and below the view are moved off it, not removed; the
        // column must not draw them over its header or the status bar.
        stage.set_overflow(gtk::Overflow::Hidden);
        let empty = Label::new(Some(&tr("comments-search-empty")));
        empty.set_wrap(true);
        empty.set_max_width_chars(1);
        empty.set_xalign(0.0);
        empty.set_valign(gtk::Align::Start);
        empty.set_margin_top(MARGIN);
        empty.set_margin_start(MARGIN);
        empty.set_margin_end(MARGIN);
        empty.add_css_class("comments-empty");
        empty.set_visible(false);
        stage.add_overlay(&empty);
        root.append(&stage);

        Self {
            root,
            title,
            position,
            previous,
            next,
            delete_shown,
            export,
            export_markdown,
            export_csv,
            flatten,
            search,
            filter,
            filter_popover,
            filter_list,
            filter_popover_clear,
            clear_filters,
            matches,
            empty,
            area,
            sensor,
            toggle,
            state: Default::default(),
            headings: Default::default(),
        }
    }

    /// Filters the cards by the search's `query`: the cards it matches
    /// stay, the others are hidden. View-only — the document never hears
    /// of it. The caller lays the column out again (`refresh::reposition`).
    pub(crate) fn set_query(&self, query: &str) {
        let mut state = self.state.borrow_mut();
        state.terms = super::filter::terms(query);
        state.filter_cards();
    }

    /// Picks `facet` in the filter when `on`, unpicks it otherwise, and
    /// hides the cards that no longer match. View-only. Whether anything
    /// changed; the caller lays the column out again.
    pub(crate) fn set_facet(&self, facet: Facet, on: bool) -> bool {
        let mut state = self.state.borrow_mut();
        let changed = state.filters.set(facet, on);
        if changed {
            state.filter_cards();
        }
        changed
    }

    /// Unpicks every filter value. Whether any was picked.
    pub(crate) fn clear_filters(&self) -> bool {
        let mut state = self.state.borrow_mut();
        if !state.filters.is_active() {
            return false;
        }
        state.filters = Filters::default();
        state.filter_cards();
        true
    }

    /// Drops the filter values no card holds any more, then hides the
    /// cards the search's terms and the filter do not match: a rebuild
    /// builds every card shown.
    pub(crate) fn apply_filter(&self) {
        let mut state = self.state.borrow_mut();
        let present = super::filter::Facets::of(state.cards.iter().map(|card| &card.model));
        state.filters.prune(&present);
        state.filter_cards();
    }

    /// The header's count and "Comment X of N"; with a query typed, how
    /// many cards it matches, and the empty state when that is none.
    pub(crate) fn update_header(&self) {
        let state = self.state.borrow();
        let total = state.cards.len();
        self.title.set_text(&tr_args(
            "comments-title",
            &[("count", (total as i64).into())],
        ));
        let shown = state.shown_indices();
        let count = shown.len();
        let narrowed = state.narrowed();
        if narrowed {
            self.matches.set_text(&tr_args(
                "comments-search-count",
                &[
                    ("shown", (count as i64).into()),
                    ("count", (total as i64).into()),
                ],
            ));
        }
        self.matches.set_visible(narrowed);
        let filtering = state.filters.is_active();
        self.empty.set_text(&tr(if filtering {
            "comments-filter-empty"
        } else {
            "comments-search-empty"
        }));
        self.empty.set_visible(narrowed && count == 0);
        self.show_filter_state(state.filters.count());
        let position = super::navigation::position(state.focused_shown_index(&shown), count);
        match position {
            Some((at, of)) => {
                self.position.set_text(&tr_args(
                    "comments-position",
                    &[("index", (at as i64).into()), ("count", (of as i64).into())],
                ));
                self.position.set_visible(true);
            }
            None => self.position.set_visible(false),
        }
        self.previous.set_sensitive(count > 0);
        self.next.set_sensitive(count > 0);
        // Greyed out while no shown thread can go; a certified file comment
        // is only found out on pressing it (`bulk::plan`).
        let deletable = shown
            .iter()
            .any(|&index| state.cards[index].model.changeable());
        self.delete_shown.set_sensitive(deletable);
        self.export.set_sensitive(total > 0);
        let name = tr(if narrowed {
            "comments-bulk-delete-shown"
        } else {
            "comments-bulk-delete-all"
        });
        self.delete_shown.set_tooltip_text(Some(&name));
        self.delete_shown
            .update_property(&[gtk::accessible::Property::Label(&name)]);
    }

    /// The filter button's text, look and name, and the two "Clear
    /// filters", for `picked` values picked.
    fn show_filter_state(&self, picked: usize) {
        let active = picked > 0;
        let (text, name) = if active {
            let count = [("count", (picked as i64).into())];
            (
                tr_args("comments-filter-active", &count),
                tr_args("comments-filter-active-label", &count),
            )
        } else {
            (tr("comments-filter"), tr("comments-filter-tooltip"))
        };
        self.filter.set_label(&text);
        self.filter
            .update_property(&[gtk::accessible::Property::Label(&name)]);
        if active {
            self.filter.add_css_class("comments-filter-active");
        } else {
            self.filter.remove_css_class("comments-filter-active");
        }
        self.clear_filters.set_visible(active);
        self.filter_popover_clear.set_sensitive(active);
    }

    /// Shows the column when there is something in it and the user has not
    /// hidden it for `tab`, and keeps the toggle saying so.
    pub(crate) fn apply_visibility(&self, tab: Option<TabId>) {
        let (has_cards, hidden) = {
            let state = self.state.borrow();
            (!state.cards.is_empty(), state.hidden.contains(&tab))
        };
        let shown = has_cards && !hidden;
        self.root.set_visible(shown);
        self.toggle.set_sensitive(has_cards);
        if self.toggle.is_active() != shown {
            self.state.borrow_mut().syncing_toggle = true;
            self.toggle.set_active(shown);
            self.state.borrow_mut().syncing_toggle = false;
        }
    }

    /// The user pressed the toggle: remember it for `tab`.
    pub(crate) fn toggled(&self, tab: Option<TabId>) {
        {
            let mut state = self.state.borrow_mut();
            if state.syncing_toggle {
                return;
            }
            if self.toggle.is_active() {
                state.hidden.remove(&tab);
            } else {
                state.hidden.insert(tab);
            }
        }
        self.apply_visibility(tab);
    }

    /// Moves focus to `key` (or clears it), restyling the two cards that
    /// change.
    pub(crate) fn set_focus(&self, key: Option<CardKey>) {
        let mut state = self.state.borrow_mut();
        state.focused = key;
        for card in &state.cards {
            let focused = Some(card.model.key) == key;
            if card.is_focused() != focused {
                card.set_focused(focused);
            }
        }
    }

    /// Marks the card for `key` as the hovered one (or none), restyling
    /// the cards that change. Whether anything changed: the canvas then
    /// has an anchor to tint or untint.
    ///
    /// Crossing events can arrive while a rebuild holds the column (GTK
    /// sends a leave to a card it unparents from under the pointer): a busy
    /// column changes nothing, and the rebuild keeps only live keys.
    pub(crate) fn set_hovered(&self, key: Option<CardKey>) -> bool {
        let Ok(mut state) = self.state.try_borrow_mut() else {
            return false;
        };
        if state.hovered == key {
            return false;
        }
        state.hovered = key;
        for card in &state.cards {
            card.set_hovered(Some(card.model.key) == key);
        }
        true
    }
}

/// The filter button and its popover: a scrolled list of options (filled
/// on opening) above a "Clear filters".
fn filter_button() -> (MenuButton, Popover, GtkBox, Button) {
    let list = GtkBox::new(Orientation::Vertical, 2);
    list.add_css_class("comments-filter-list");
    let scroller = ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_propagate_natural_height(true);
    scroller.set_propagate_natural_width(true);
    scroller.set_max_content_height(FILTER_LIST_HEIGHT);
    scroller.set_child(Some(&list));
    let clear = Button::with_label(&tr("comments-filter-clear"));
    clear.set_sensitive(false);
    let content = GtkBox::new(Orientation::Vertical, 6);
    content.append(&scroller);
    content.append(&gtk::Separator::new(Orientation::Horizontal));
    content.append(&clear);
    let popover = Popover::new();
    popover.set_child(Some(&content));
    let button = MenuButton::new();
    button.set_label(&tr("comments-filter"));
    button.set_tooltip_text(Some(&tr("comments-filter-tooltip")));
    button.update_property(&[gtk::accessible::Property::Label(&tr(
        "comments-filter-tooltip",
    ))]);
    button.set_popover(Some(&popover));
    button.add_css_class("comments-filter");
    (button, popover, list, clear)
}

/// How tall the filter's option list grows before it scrolls.
const FILTER_LIST_HEIGHT: i32 = 420;
/// How wide the filter's option labels are, in characters, before they
/// ellipsize.
pub(crate) const FILTER_LABEL_CHARS: i32 = 26;

/// The "Export summary" button and its menu's entries: the two summary
/// formats, then the flattened copy. A popover of plain buttons, so Tab and
/// the arrow keys walk them and Enter/Space presses one.
fn export_button() -> (MenuButton, Button, Button, Button) {
    let entry = |key: &str| {
        let button = Button::with_label(&tr(key));
        button.add_css_class("flat");
        if let Some(label) = button.child().and_downcast::<Label>() {
            label.set_xalign(0.0);
        }
        button
    };
    let markdown = entry("comments-export-markdown");
    let csv = entry("comments-export-csv");
    let flatten = entry("comments-flatten");
    let content = GtkBox::new(Orientation::Vertical, 2);
    content.append(&markdown);
    content.append(&csv);
    content.append(&gtk::Separator::new(Orientation::Horizontal));
    content.append(&flatten);
    let popover = Popover::new();
    popover.set_child(Some(&content));
    let button = MenuButton::new();
    button.set_child(Some(&build_icon(Icon::Save, 16, NEUTRAL_TINT)));
    button.add_css_class("flat");
    button.set_tooltip_text(Some(&tr("comments-export")));
    button.update_property(&[gtk::accessible::Property::Label(&tr("comments-export"))]);
    button.set_popover(Some(&popover));
    button.set_sensitive(false);
    (button, markdown, csv, flatten)
}

fn nav_button(icon: Icon, label_key: &str) -> Button {
    let button = Button::new();
    button.set_child(Some(&build_icon(icon, 16, NEUTRAL_TINT)));
    button.add_css_class("flat");
    button.set_tooltip_text(Some(&tr(label_key)));
    button.update_property(&[gtk::accessible::Property::Label(&tr(label_key))]);
    button.set_sensitive(false);
    button
}

/// The column's look. Colours come from the shared palette (`theme`).
pub(crate) const COMMENTS_CSS: &str = r#"
.comments-column {
  background: @vitela_recessed;
  border-left: 1px solid @vitela_border;
}

.comments-header {
  background: @vitela_surface;
  border-bottom: 1px solid @vitela_border;
  padding: 10px 12px 6px 12px;
}

.comments-position {
  color: @vitela_text_secondary;
  font-size: 0.9em;
}

.comments-empty {
  color: @vitela_text_muted;
}

.comments-page-heading {
  color: @vitela_text_secondary;
  font-weight: 700;
  font-size: 0.9em;
  min-height: 24px;
  padding: 2px 4px;
}

.comments-filter-active > button {
  color: @vitela_accent;
  font-weight: 700;
}

.comments-filter-clear {
  padding: 0 6px;
  min-height: 20px;
  font-size: 0.9em;
}

.comments-filter-heading {
  color: @vitela_text_secondary;
  font-weight: 700;
  margin-top: 6px;
}

.comments-swatch {
  padding: 3px;
  min-width: 0;
  min-height: 0;
}

.comments-swatch:checked {
  box-shadow: inset 0 0 0 2px @vitela_accent;
}

.comment-card {
  background: @vitela_surface;
  border: 1px solid @vitela_border;
  border-radius: 8px;
  padding: 10px 12px;
}

.comment-card:hover,
.comment-card-hovered {
  border-color: @vitela_border_strong;
}

.comment-card-focused,
.comment-card-focused:hover {
  border-color: @vitela_accent;
  box-shadow: 0 1px 4px alpha(@vitela_text, 0.18);
}

.comment-card-resolved {
  opacity: 0.6;
}

.comment-author {
  color: @vitela_text;
  font-weight: 700;
}

.comment-date,
.comment-replies {
  color: @vitela_text_muted;
  font-size: 0.85em;
}

.comment-body {
  color: @vitela_text;
}

.comment-resolve {
  color: @vitela_text_muted;
  font-weight: 700;
  min-width: 24px;
  min-height: 24px;
  padding: 0 4px;
}

.comment-resolve-on {
  color: @vitela_success;
}

.comment-reply {
  border-left: 2px solid @vitela_border;
  padding-left: 8px;
}

.comment-field {
  border: 1px solid @vitela_border_strong;
  border-radius: 6px;
  min-height: 48px;
}

.comment-avatar-initials {
  color: @vitela_on_accent;
  font-weight: 700;
  font-size: 0.8em;
}
"#;

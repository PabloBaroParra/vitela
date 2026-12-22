//! The page widgets of one document, kept together so they can outlive the
//! moment they are shown.
//!
//! Every page costs a picture, an overlay, a highlight layer and a row in
//! the page rail — about half a millisecond on the main thread, so hundreds
//! of milliseconds for a long document. A [`PageColumn`] holds a
//! session's page widgets in two boxes of their own, which the window's
//! `viewer.pages` and `viewer.page_navigation` carry one at a time. That
//! makes the expensive moments cheap:
//!
//! - A tab switch takes the whole column off the window and puts the other
//!   tab's back: one remove and one append, whatever the page count.
//! - A rebuild of the document on screen (the reopen after a save, a preview
//!   refresh that changed the layout, a reload) reuses the page widgets it
//!   already has, position by position, and only creates or removes the
//!   pages the new document has more or fewer of ([`lay_out_pages`]).
//! - A first open builds every page's slot at once — the canvas needs their
//!   sizes to scroll — but only the first [`EAGER_ROWS`] rows of the page
//!   rail. Those rows were most of the build's cost (~375 ms of the ~440 ms
//!   an instrumented release build took at 1600 pages, when they were plain
//!   numbered buttons); the rest are added a few at a time at idle priority,
//!   so a redraw or a landing render always goes first. A row is built with
//!   its thumbnail box already page-shaped but empty: the thumbnails are the
//!   rail's to render, near its viewport only (`super::rail`).
//!
//! Page widgets are positional: the highlight layer and the rail row of page
//! `n` are wired to index `n`, never to a page identity, so the widget at
//! position `n` can show whatever page is `n` now.
//!
//! The same goes for what a screen reader is told: each page is a group
//! named "Page n of m", renamed only when a layout changes the count, and
//! at most one page — the current one — can take the focus (a roving Tab
//! stop, moved two widgets at a time by [`PageColumn::mark_current`]), so
//! none of it costs a walk of every page on a scroll.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use gtk::{Box as GtkBox, ContentFit, Orientation, Picture};

use super::rail::{thumbnail_size, Rail, RailRow};
use super::{page_overlay, PageShape};
use crate::app::layout::set_placeholder_size;
use crate::app::page_stack::PageStack;
use crate::app::state::{FitRequest, PageSlot, PageState, Viewer};

/// How many rail rows a layout builds before it returns: several screens of
/// the rail, which shows a handful of page-sized rows at a time.
const EAGER_ROWS: usize = 40;

/// How many more each idle turn adds after that.
const ROWS_PER_IDLE: usize = 40;

/// The CSS class of the current page's rail row (`shell` frames its
/// thumbnail).
const CURRENT_PAGE_CLASS: &str = "current-page";

/// The two boxes one session's page widgets live in: the pages themselves
/// and their rows in the page rail.
///
/// Clones share the boxes and the row bookkeeping.
#[derive(Clone)]
pub(crate) struct PageColumn {
    pub(crate) pages: GtkBox,
    pub(crate) navigation: GtkBox,
    /// The rows `navigation` holds, and the thumbnails out for them — page
    /// `n`'s row is its `n`th child, and the `n`th here, so marking one is an
    /// index and not a walk of a column that can run to thousands.
    pub(crate) rail: Rail,
    /// Every page's thumbnail size, its row built or not: what a row built
    /// on idle is given.
    sizes: Rc<RefCell<Vec<(i32, i32)>>>,
    /// The page [`PageColumn::mark_current`] last marked. Kept while its
    /// row is still to be built, for [`append_rows`] to mark it then.
    current: Rc<Cell<Option<usize>>>,
    /// The one page that can take the focus — a roving Tab stop, so Tab
    /// enters the document at the page being read and leaves it with the
    /// next press instead of walking every page. `None` before the first
    /// [`PageColumn::mark_current`].
    tab_stop: Rc<Cell<Option<usize>>>,
    /// The rows it should hold: one per page.
    wanted: Rc<Cell<usize>>,
    /// Whether an idle job is adding the missing ones.
    filling: Rc<Cell<bool>>,
}

impl PageColumn {
    pub(crate) fn new() -> Self {
        Self {
            pages: GtkBox::new(Orientation::Vertical, crate::app::PAGE_GAP),
            navigation: GtkBox::new(Orientation::Vertical, 4),
            rail: Rail::default(),
            sizes: Rc::default(),
            current: Rc::default(),
            tab_stop: Rc::default(),
            wanted: Rc::default(),
            filling: Rc::default(),
        }
    }

    /// Puts the column on the window. The window must carry no other.
    pub(crate) fn attach(&self, viewer: &Viewer) {
        if self.pages.parent().is_none() {
            viewer.pages.append(&self.pages);
        }
        if self.navigation.parent().is_none() {
            viewer.page_navigation.append(&self.navigation);
        }
    }

    /// Marks page `page_index`'s row as the current page and unmarks the
    /// one marked before: two rows touched, whatever the page count. A row
    /// still to be built is marked when it is.
    ///
    /// The page becomes the Tab stop among `slots` too — unless the focus is
    /// on the page that is the Tab stop now: scrolling away from a focused
    /// page leaves the focus where it is, and Tab and Shift+Tab have to come
    /// back to it.
    pub(crate) fn mark_current(&self, page_index: usize, slots: &[PageSlot]) {
        if self.focused_page(slots).is_none() {
            self.move_tab_stop(page_index, slots);
        }
        let previous = self.current.replace(Some(page_index));
        if previous == Some(page_index) {
            return;
        }
        let rows = self.rail.rows();
        if let Some(row) = previous.and_then(|index| rows.get(index)) {
            row.button.remove_css_class(CURRENT_PAGE_CLASS);
        }
        if let Some(row) = rows.get(page_index) {
            row.button.add_css_class(CURRENT_PAGE_CLASS);
        }
    }

    /// The page that has the focus, or has something on it that does.
    pub(crate) fn focused_page(&self, slots: &[PageSlot]) -> Option<usize> {
        self.tab_stop.get().filter(|index| {
            slots
                .get(*index)
                .is_some_and(|slot| holds_focus(slot.overlay.upcast_ref()))
        })
    }

    /// The page [`PageColumn::mark_current`] last marked: the first page on
    /// screen when the range on screen was last computed.
    pub(crate) fn current_page(&self) -> Option<usize> {
        self.current.get()
    }

    /// Puts the Tab stop back on the current page unless a page holds the
    /// focus: a page the focus has left may be far off screen by now, and
    /// Tab or Shift+Tab into the document would jump to it.
    pub(crate) fn rehome_tab_stop(&self, slots: &[PageSlot]) {
        if self.focused_page(slots).is_none() {
            if let Some(current) = self.current.get() {
                self.move_tab_stop(current, slots);
            }
        }
    }

    /// Makes page `page_index` of `slots` the one page that takes the focus,
    /// and the one before it a picture again: two pages touched, whatever
    /// the page count.
    pub(crate) fn move_tab_stop(&self, page_index: usize, slots: &[PageSlot]) {
        let Some(slot) = slots.get(page_index) else {
            return;
        };
        let previous = self.tab_stop.replace(Some(page_index));
        if previous == Some(page_index) {
            return;
        }
        if let Some(old) = previous.and_then(|index| slots.get(index)) {
            old.overlay.set_focusable(false);
        }
        slot.overlay.set_focusable(true);
    }
}

/// Whether the window's focus is on `widget` or inside it.
fn holds_focus(widget: &gtk::Widget) -> bool {
    widget
        .root()
        .and_then(|root| root.focus())
        .is_some_and(|focused| &focused == widget || focused.is_ancestor(widget))
}

/// Names page `page_index` of `total` for assistive technology: "Page 3
/// of 12".
fn name_page(overlay: &gtk::Overlay, page_index: usize, total: usize) {
    let name = crate::app::i18n::tr_args(
        "canvas-page-name",
        &[("page", (page_index + 1).into()), ("total", total.into())],
    );
    overlay.update_property(&[gtk::accessible::Property::Label(&name)]);
}

impl std::fmt::Debug for PageColumn {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PageColumn")
            .field("pages", &self.pages)
            .field("navigation", &self.navigation)
            .field("rows", &self.rail.rows().len())
            .finish_non_exhaustive()
    }
}

/// The page widgets [`lay_out_pages`] settled on, and the measurement they
/// were fitted to.
pub(crate) struct BuiltPages {
    pub(crate) column: PageColumn,
    pub(crate) slots: Vec<PageSlot>,
    pub(crate) page_stack: PageStack,
    pub(crate) fit: FitRequest,
}

/// Lays `shapes` out in `column` at fit-width — the zoom a freshly installed
/// session starts at — reusing `previous`, the slots already in it, position
/// by position.
///
/// A reused slot comes out as a freshly built one would (both go through
/// `fresh_slot`): no bitmap, no tiles, nothing read from the handle it was
/// showing, and no overlay child a feature put on it (a retype box, say).
/// The one deliberate difference is its tile generation, which moves on
/// rather than back to 0. Pages past the new count are removed; pages past
/// the old one are built.
///
/// Reports `pages.build` with how many slots were `reused` and `built`.
pub(crate) fn lay_out_pages(
    viewer: &Viewer,
    column: PageColumn,
    mut previous: Vec<PageSlot>,
    shapes: &[PageShape],
) -> BuiltPages {
    let started = crate::app::perf::now();
    let fit = FitRequest::measure(viewer);
    let reused = previous.len().min(shapes.len());
    // A kept page keeps its name unless the count in it changed: a relayout
    // of the same pages (the reopen after a save) relabels nothing.
    let recount = previous.len() != shapes.len();
    for surplus in previous.drain(reused..) {
        column.pages.remove(&surplus.overlay);
    }

    let mut slots = Vec::with_capacity(shapes.len());
    let mut page_stack = PageStack::default();
    for (page_index, (slot, shape)) in previous.into_iter().zip(shapes).enumerate() {
        let (slot, height) = refit_slot(slot, *shape, fit);
        if recount {
            name_page(&slot.overlay, page_index, shapes.len());
        }
        slots.push(slot);
        page_stack.push(height);
    }
    for (page_index, shape) in shapes.iter().enumerate().skip(reused) {
        let (slot, height) = build_slot(viewer, &column, page_index, *shape, fit);
        name_page(&slot.overlay, page_index, shapes.len());
        slots.push(slot);
        page_stack.push(height);
    }
    // The Tab stop was on a page that has just been removed.
    if column.tab_stop.get().is_some_and(|index| index >= reused) {
        column.tab_stop.set(None);
    }
    fill_navigation(viewer, &column, shapes);
    column.attach(viewer);
    trace_build(started, shapes.len(), reused);
    BuiltPages {
        column,
        slots,
        page_stack,
        fit,
    }
}

/// Reports a `pages.build` that reused `reused` of `pages` page widgets and
/// built the rest. Nothing when the traces are off.
pub(crate) fn trace_build(started: Option<std::time::Instant>, pages: usize, reused: usize) {
    crate::app::perf::finish(
        "pages.build",
        started,
        &[
            ("pages", pages.into()),
            ("reused", reused.into()),
            ("built", (pages - reused).into()),
        ],
    );
}

/// Gives `column` one rail row per page of `shapes`: the ones past the
/// count go now, the ones kept take their page's shape now (a page turned,
/// or another page in their place), and of the missing ones the first
/// [`EAGER_ROWS`] are built now and the rest when the window is idle.
///
/// The idle job holds the navigation box weakly: once nothing else does —
/// the tab was closed — it stops rather than fill a column no one will see.
fn fill_navigation(viewer: &Viewer, column: &PageColumn, shapes: &[PageShape]) {
    let count = shapes.len();
    column.wanted.set(count);
    *column.sizes.borrow_mut() = shapes.iter().map(|shape| thumbnail_size(*shape)).collect();
    for row in column.rail.truncate(count) {
        column.navigation.remove(&row.button);
    }
    {
        let sizes = column.sizes.borrow();
        for (row, size) in column.rail.rows_mut().iter_mut().zip(sizes.iter()) {
            row.resize(*size);
        }
    }
    let built = column.rail.rows().len();
    let eager = count.min(built.max(EAGER_ROWS));
    append_rows(
        viewer,
        &column.navigation,
        &column.rail,
        &column.sizes,
        &column.current,
        eager,
    );
    if column.rail.rows().len() < count && !column.filling.replace(true) {
        let viewer = viewer.clone();
        let navigation = column.navigation.downgrade();
        let (rail, sizes, current, wanted, filling) = (
            column.rail.clone(),
            column.sizes.clone(),
            column.current.clone(),
            column.wanted.clone(),
            column.filling.clone(),
        );
        // Below the redraw and the render results, which run first whenever
        // they are ready.
        glib::idle_add_local_full(glib::Priority::DEFAULT_IDLE, move || {
            let Some(navigation) = navigation.upgrade() else {
                filling.set(false);
                return glib::ControlFlow::Break;
            };
            let target = wanted.get().min(rail.rows().len() + ROWS_PER_IDLE);
            append_rows(&viewer, &navigation, &rail, &sizes, &current, target);
            if rail.rows().len() < wanted.get() {
                glib::ControlFlow::Continue
            } else {
                filling.set(false);
                glib::ControlFlow::Break
            }
        });
    }
}

/// Appends rail rows to `navigation`, which holds `rail`'s, until it holds
/// `target`, each one's thumbnail box shaped by `sizes`. The `current`
/// page's is marked as it is built.
fn append_rows(
    viewer: &Viewer,
    navigation: &GtkBox,
    rail: &Rail,
    sizes: &RefCell<Vec<(i32, i32)>>,
    current: &Cell<Option<usize>>,
    target: usize,
) {
    let sizes = sizes.borrow();
    let mut rows = rail.rows_mut();
    let target = target.min(sizes.len());
    while rows.len() < target {
        let page_index = rows.len();
        let row = RailRow::build(viewer, page_index, sizes[page_index]);
        if current.get() == Some(page_index) {
            row.button.add_css_class(CURRENT_PAGE_CLASS);
        }
        navigation.append(&row.button);
        rows.push(row);
    }
}

/// Builds page `page_index`'s widgets into `column`. Returns the slot and
/// its fit-width height. Its rail row is [`fill_navigation`]'s.
fn build_slot(
    viewer: &Viewer,
    column: &PageColumn,
    page_index: usize,
    shape: PageShape,
    fit: FitRequest,
) -> (PageSlot, i32) {
    let picture = Picture::new();
    picture.set_can_shrink(true);
    picture.set_content_fit(ContentFit::Contain);
    let overlay = page_overlay(&picture);
    // Added after the child, so it sits above the rendered page. The tile
    // pipeline slips its tiles in under it (`render::put_tile`).
    let highlights = crate::app::selection::build_highlight_layer(viewer, page_index);
    overlay.add_overlay(&highlights);
    watch_focus(viewer, &overlay);
    column.pages.append(&overlay);
    fresh_slot(overlay, picture, highlights, shape, fit, 0)
}

/// What a page does as the focus comes and goes.
///
/// Coming in — Tab or Shift+Tab onto the Tab stop, which is on screen — it
/// keeps the view where it is: the canvas's `GtkViewport` would otherwise
/// scroll the page into view, which for a page taller or wider than a
/// zoomed view means its top-left corner. The viewport scrolls on the
/// window's `focus-widget` notification, which comes after the focus
/// controllers have been told, so turning its scroll-to-focus off here, for
/// this one change, stops that scroll before it starts.
///
/// Going out, it hands the Tab stop back to the page on screen
/// ([`PageColumn::rehome_tab_stop`]) once the focus has settled.
fn watch_focus(viewer: &Viewer, overlay: &gtk::Overlay) {
    let focus = gtk::EventControllerFocus::new();
    focus.connect_enter({
        let scroll = viewer.scroll.clone();
        move |focus| {
            let Some(page) = focus.widget() else {
                return;
            };
            if !focus.is_focus() || !partly_on_screen(&page, &scroll) {
                return;
            }
            let Some(viewport) = scroll.child().and_downcast::<gtk::Viewport>() else {
                return;
            };
            viewport.set_scroll_to_focus(false);
            glib::idle_add_local_once(move || viewport.set_scroll_to_focus(true));
        }
    });
    focus.connect_leave({
        let viewer = viewer.clone();
        move |_| {
            let viewer = viewer.clone();
            glib::idle_add_local_once(move || {
                let Ok(state) = viewer.state.try_borrow() else {
                    return;
                };
                if let Some(session) = state.session.as_ref() {
                    if let Some(column) = &session.page_column {
                        column.rehome_tab_stop(&session.pages);
                    }
                }
            });
        }
    });
    overlay.add_controller(focus);
}

/// Whether any of `page` shows in `scroll`'s window.
fn partly_on_screen(page: &gtk::Widget, scroll: &gtk::ScrolledWindow) -> bool {
    page.compute_bounds(scroll).is_some_and(|bounds| {
        bounds.x() < scroll.width() as f32
            && bounds.x() + bounds.width() > 0.0
            && bounds.y() < scroll.height() as f32
            && bounds.y() + bounds.height() > 0.0
    })
}

/// Turns a slot that was showing another page (or the same page from
/// another handle) into a fresh one for `shape`: the same widgets, wiped,
/// and every other field as [`fresh_slot`] sets it. Returns the slot and its
/// fit-width height.
fn refit_slot(slot: PageSlot, shape: PageShape, fit: FitRequest) -> (PageSlot, i32) {
    // Only the widgets and the tile generation outlive the reuse; whatever
    // else the slot held is dropped with it (its tile pictures leave the
    // overlay in `strip_overlay`).
    let PageSlot {
        overlay,
        picture,
        highlights,
        tile_generation,
        ..
    } = slot;
    picture.set_paintable(gtk::gdk::Paintable::NONE);
    strip_overlay(&overlay, &picture, &highlights);
    // What an armed tool put on the page; `install_session` re-arms the
    // tool for the new session as it would over fresh widgets.
    highlights.set_cursor(None);
    highlights.queue_draw();
    // Moved on, never back to 0: a tile batch still in flight for the old
    // handle must not find its generation again.
    fresh_slot(
        overlay,
        picture,
        highlights,
        shape,
        fit,
        tile_generation + 1,
    )
}

/// The one definition of a slot that has shown nothing yet: `shape` at
/// fit-width over the given widgets. Returns it with its logical height.
fn fresh_slot(
    overlay: gtk::Overlay,
    picture: Picture,
    highlights: gtk::DrawingArea,
    shape: PageShape,
    fit: FitRequest,
    tile_generation: u64,
) -> (PageSlot, i32) {
    let height = set_placeholder_size(&picture, shape.width_pt, shape.height_pt, fit);
    let box_ = crate::app::layout::resolve_page_box(
        crate::app::layout::Zoom::FitWidth,
        shape.width_pt,
        shape.height_pt,
        fit.viewport(),
    );
    let slot = PageSlot {
        overlay,
        picture,
        highlights,
        characters: None,
        characters_requested: false,
        content: None,
        width_pt: shape.width_pt,
        height_pt: shape.height_pt,
        turn: Cell::new(shape.turn),
        state: PageState::Idle,
        target_dpi: box_.base_dpi,
        budget: box_.budget(),
        tiles: HashMap::new(),
        tile_dpi: 0,
        tile_generation,
        tile_failed_dpi: 0,
    };
    (slot, height)
}

/// Removes every overlay child but the page and its highlight layer: tiles,
/// and whatever a feature hung on the page.
fn strip_overlay(overlay: &gtk::Overlay, picture: &Picture, highlights: &gtk::DrawingArea) {
    let picture = picture.upcast_ref::<gtk::Widget>();
    let highlights = highlights.upcast_ref::<gtk::Widget>();
    let mut child = overlay.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if &widget != picture && &widget != highlights {
            overlay.remove_overlay(&widget);
        }
    }
}

/// What a page of a parked tab lets go of: its bitmap and its deep-zoom
/// tiles, which only the tab on screen needs. The widgets, size and text
/// stay; the page is rendered again when the tab comes back.
pub(crate) fn release_pixels(slot: &mut PageSlot) {
    // Only where there is one: clearing a picture queues a resize even when
    // it was already empty, and the 1600 resizes that left queued on a
    // long document were paid back on its return (`tab.switch` 25 ms, not
    // 11).
    if slot.picture.paintable().is_some() {
        slot.picture.set_paintable(gtk::gdk::Paintable::NONE);
    }
    for tile in std::mem::take(&mut slot.tiles).into_values() {
        slot.overlay.remove_overlay(&tile);
    }
    slot.state = PageState::Idle;
    slot.tile_dpi = 0;
    slot.tile_failed_dpi = 0;
    slot.tile_generation += 1;
}

/// A fresh column over `shapes`, at fit-width — what a document shown for
/// the first time is laid out in.
pub(crate) fn build_pages(viewer: &Viewer, shapes: &[PageShape]) -> BuiltPages {
    lay_out_pages(viewer, PageColumn::new(), Vec::new(), shapes)
}

#[cfg(test)]
mod tests {
    use super::{build_pages, lay_out_pages, PageColumn};
    use crate::app::document::{clear_page_widgets, PageShape};
    use crate::app::state::{PageState, PageTurn};
    use crate::app::test_support::{accessible_label_mismatch, wait_until};
    use crate::app::ui_tests::built_ui;
    use gtk::prelude::*;
    use gtk::{gdk_pixbuf, Picture};
    use pdf_render::PageRotation;

    fn portrait() -> PageShape {
        PageShape {
            width_pt: 612.0,
            height_pt: 792.0,
            turn: PageTurn::at_zero(PageRotation::None),
        }
    }

    fn turned() -> PageShape {
        PageShape {
            width_pt: 792.0,
            height_pt: 612.0,
            turn: PageTurn::at_zero(PageRotation::Clockwise90),
        }
    }

    fn children(widget: &impl IsA<gtk::Widget>) -> usize {
        widget.as_ref().observe_children().n_items() as usize
    }

    /// A preview refresh that turned a page and removed another lays the
    /// new document out over the widgets it had: same widgets where a page
    /// still is, the new shape on them, and nothing left of what they showed.
    #[gtk::test]
    fn gtk_ui_a_relayout_reuses_each_position_and_forgets_what_it_showed() {
        let built = built_ui();
        let viewer = &built.viewer;
        let first = build_pages(viewer, &[portrait(), portrait(), portrait()]);
        let kept = (
            first.slots[0].overlay.clone(),
            first.slots[1].highlights.clone(),
        );
        let mut previous = first.slots;
        let pixbuf = gdk_pixbuf::Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, true, 8, 1, 1)
            .expect("a 1x1 pixbuf");
        previous[1].picture.set_pixbuf(Some(&pixbuf));
        previous[1].state = PageState::Rendered;
        previous[1].characters_requested = true;
        let stray = Picture::new();
        previous[1].overlay.add_overlay(&stray);

        let laid_out = lay_out_pages(viewer, first.column, previous, &[portrait(), turned()]);

        assert_eq!(laid_out.slots.len(), 2);
        assert!(laid_out.slots[0].overlay == kept.0);
        assert!(laid_out.slots[1].highlights == kept.1);
        let turned_slot = &laid_out.slots[1];
        assert!(turned_slot.rotation() == PageRotation::Clockwise90);
        assert_eq!(turned_slot.width_pt, 792.0);
        assert!(turned_slot.state == PageState::Idle);
        assert!(turned_slot.picture.paintable().is_none(), "no old bitmap");
        assert!(!turned_slot.characters_requested);
        assert!(
            stray.parent().is_none(),
            "what a feature hung on it is gone"
        );
        assert_eq!(
            children(&turned_slot.overlay),
            2,
            "the page and its highlights"
        );
        assert!(
            laid_out.page_stack.height(1) < laid_out.page_stack.height(0),
            "the turned page is laid out landscape"
        );
        assert_eq!(children(&laid_out.column.pages), 2, "the surplus page left");
        assert_eq!(children(&laid_out.column.navigation), 2);
        clear_page_widgets(viewer);
        built.window.close();
    }

    /// More pages than before: the existing positions are reused and only
    /// the new ones built, buttons included.
    #[gtk::test]
    fn gtk_ui_a_relayout_builds_only_the_pages_it_did_not_have() {
        let built = built_ui();
        let viewer = &built.viewer;
        let first = build_pages(viewer, &[portrait()]);
        let kept = first.slots[0].overlay.clone();

        let laid_out = lay_out_pages(viewer, first.column, first.slots, &[portrait(); 3]);

        assert!(laid_out.slots[0].overlay == kept);
        assert_eq!(children(&laid_out.column.pages), 3);
        assert_eq!(children(&laid_out.column.navigation), 3);
        assert!(laid_out.column.pages.parent().as_ref() == Some(viewer.pages.upcast_ref()));
        clear_page_widgets(viewer);
        built.window.close();
    }

    /// Every navigation button under `root`, depth first.
    fn navigation_buttons(root: &gtk::Widget) -> usize {
        let mut count = usize::from(root.is::<gtk::Button>());
        let mut child = root.first_child();
        while let Some(widget) = child {
            count += navigation_buttons(&widget);
            child = widget.next_sibling();
        }
        count
    }

    /// The navigation buttons were nearly all of what laying out a long
    /// document cost (~375 of ~440 ms at 1600 pages). The first ones come at
    /// once; the rest are added once the window is idle, so the first page
    /// does not wait for the last button.
    #[gtk::test]
    fn gtk_ui_a_long_document_gets_its_later_navigation_buttons_when_idle() {
        let built = built_ui();
        let viewer = &built.viewer;

        let laid_out = build_pages(viewer, &[portrait(); 160]);

        assert_eq!(laid_out.slots.len(), 160, "every page has its slot at once");
        let at_once = navigation_buttons(viewer.page_navigation.upcast_ref());
        assert!(
            at_once > 0 && at_once < 160,
            "not every button at once: {at_once}"
        );
        assert!(
            wait_until(|| { navigation_buttons(viewer.page_navigation.upcast_ref()) == 160 }),
            "every button lands once the window is idle"
        );
        clear_page_widgets(viewer);
        built.window.close();
    }

    /// A column nobody holds any more — its tab closed — is not filled on:
    /// the idle job stops instead of building buttons for nothing.
    #[gtk::test]
    fn gtk_ui_buttons_stop_being_added_once_the_column_is_gone() {
        let built = built_ui();
        let viewer = &built.viewer;
        let laid_out = build_pages(viewer, &[portrait(); 300]);
        let (rail, filling) = (
            laid_out.column.rail.clone(),
            laid_out.column.filling.clone(),
        );
        clear_page_widgets(viewer);
        drop(laid_out);

        assert!(wait_until(|| !filling.get()), "the idle job ends");
        let count = rail.rows().len();
        assert!(count < 300, "and builds no more: {count}");
        built.window.close();
    }

    /// The indices of `column`'s buttons marked as the current page.
    fn marked(column: &PageColumn) -> Vec<usize> {
        std::iter::successors(column.navigation.first_child(), |child| {
            child.next_sibling()
        })
        .enumerate()
        .filter(|(_, button)| button.has_css_class(super::CURRENT_PAGE_CLASS))
        .map(|(index, _)| index)
        .collect()
    }

    /// One button is the current page's: marking another moves the mark.
    #[gtk::test]
    fn gtk_ui_marking_a_page_moves_the_mark_from_the_last_one() {
        let built = built_ui();
        let viewer = &built.viewer;
        let laid_out = build_pages(viewer, &[portrait(); 5]);
        let column = &laid_out.column;
        assert_eq!(marked(column), Vec::<usize>::new());

        column.mark_current(1, &laid_out.slots);
        assert_eq!(marked(column), [1]);
        column.mark_current(3, &laid_out.slots);
        assert_eq!(marked(column), [3]);
        column.mark_current(3, &laid_out.slots);
        assert_eq!(marked(column), [3]);
        clear_page_widgets(viewer);
        built.window.close();
    }

    /// A long document's later buttons are built when the window is idle,
    /// so the current page can be one whose button does not exist yet. It is
    /// marked as it is built.
    #[gtk::test]
    fn gtk_ui_a_button_built_after_its_page_became_current_comes_marked() {
        let built = built_ui();
        let viewer = &built.viewer;
        let laid_out = build_pages(viewer, &[portrait(); 160]);
        let column = laid_out.column.clone();
        let late = 150;
        assert!(children(&column.navigation) <= late, "not built yet");

        column.mark_current(2, &laid_out.slots);
        column.mark_current(late, &laid_out.slots);
        assert!(wait_until(|| children(&column.navigation) == 160));

        assert_eq!(marked(&column), [late]);
        clear_page_widgets(viewer);
        built.window.close();
    }

    /// The buttons still being added when the document shrinks stop at the
    /// new page count.
    #[gtk::test]
    fn gtk_ui_buttons_added_when_idle_stop_at_the_current_page_count() {
        let built = built_ui();
        let viewer = &built.viewer;
        let long = build_pages(viewer, &[portrait(); 300]);
        let column: PageColumn = long.column.clone();

        let shorter = lay_out_pages(viewer, long.column, long.slots, &[portrait(); 150]);
        assert!(wait_until(|| !shorter.column.filling.get()));

        assert_eq!(children(&column.navigation), 150);
        clear_page_widgets(viewer);
        built.window.close();
    }

    /// Asserts each of `slots` is a group a screen reader reads as "Page n
    /// of `slots.len()`".
    fn assert_labelled(slots: &[crate::app::state::PageSlot]) {
        let total = slots.len();
        for (index, slot) in slots.iter().enumerate() {
            assert_eq!(
                slot.overlay.accessible_role(),
                gtk::AccessibleRole::Group,
                "page {index}"
            );
            let expected = format!("Page {} of {total}", index + 1);
            let mismatch = accessible_label_mismatch(&slot.overlay, &expected);
            assert!(mismatch.is_none(), "{expected}: {mismatch:?}");
        }
    }

    /// Every page is a named group, and the names follow the page count
    /// through a relayout that removes pages and one that adds them.
    #[gtk::test]
    fn gtk_ui_every_page_reads_as_page_n_of_the_page_count() {
        let built = built_ui();
        let viewer = &built.viewer;
        let first = build_pages(viewer, &[portrait(); 3]);
        assert_labelled(&first.slots);

        let fewer = lay_out_pages(viewer, first.column, first.slots, &[portrait(), turned()]);
        assert_labelled(&fewer.slots);

        let more = lay_out_pages(viewer, fewer.column, fewer.slots, &[portrait(); 4]);
        assert_labelled(&more.slots);
        clear_page_widgets(viewer);
        built.window.close();
    }

    /// The pages that can take the focus, by index.
    fn focusable(slots: &[crate::app::state::PageSlot]) -> Vec<usize> {
        slots
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.overlay.is_focusable())
            .map(|(index, _)| index)
            .collect()
    }

    /// One page at a time is a Tab stop — the current one — so Tab enters
    /// the document where the user is reading and leaves it with one more
    /// press, whatever the page count.
    #[gtk::test]
    fn gtk_ui_only_the_current_page_is_a_tab_stop() {
        let built = built_ui();
        let viewer = &built.viewer;
        let laid_out = build_pages(viewer, &[portrait(); 5]);
        assert_eq!(focusable(&laid_out.slots), Vec::<usize>::new());

        laid_out.column.mark_current(1, &laid_out.slots);
        assert_eq!(focusable(&laid_out.slots), [1]);
        laid_out.column.mark_current(3, &laid_out.slots);
        assert_eq!(focusable(&laid_out.slots), [3]);

        let relaid = lay_out_pages(viewer, laid_out.column, laid_out.slots, &[portrait(); 5]);
        assert_eq!(focusable(&relaid.slots), [3], "a relayout keeps it");
        let shorter = lay_out_pages(viewer, relaid.column, relaid.slots, &[portrait(); 2]);
        assert_eq!(focusable(&shorter.slots), Vec::<usize>::new());
        shorter.column.mark_current(0, &shorter.slots);
        assert_eq!(focusable(&shorter.slots), [0]);
        clear_page_widgets(viewer);
        built.window.close();
    }

    /// Scrolling while a page holds the focus does not take the focus's
    /// Tab stop away from it: the rail moves on, the focused page stays
    /// the one Tab and Shift+Tab come back to.
    #[gtk::test]
    fn gtk_ui_a_focused_page_stays_a_tab_stop_while_the_view_scrolls() {
        let built = built_ui();
        built.window.present();
        let viewer = &built.viewer;
        let laid_out = build_pages(viewer, &[portrait(); 5]);
        laid_out.column.mark_current(1, &laid_out.slots);
        crate::app::test_support::pump();
        assert!(
            laid_out.slots[1].overlay.grab_focus(),
            "the page takes focus"
        );

        laid_out.column.mark_current(2, &laid_out.slots);

        assert_eq!(focusable(&laid_out.slots), [1]);
        assert_eq!(marked(&laid_out.column), [2]);
        clear_page_widgets(viewer);
        built.window.close();
    }
}

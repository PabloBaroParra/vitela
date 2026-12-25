use pdf_render::PageRotation;

use super::*;
use crate::app::content_edit::tracked::testing::save_and_wait;
use crate::app::document::{build_pages, clear_page_widgets, PageShape};
use crate::app::home::{show_editor, show_home};
use crate::app::measure_unit::MeasureUnit;
use crate::app::state::{PageTurn, Tool};
use crate::app::test_fixtures::model_session;
use crate::app::test_support::{pump, wait_until, FileDocument};
use crate::app::ui_tests::built_ui;
use crate::app::BuiltUi;

const PAGES: usize = 6;
const LETTER: PageShape = PageShape {
    width_pt: 612.0,
    height_pt: 792.0,
    turn: PageTurn::at_zero(PageRotation::None),
};

#[test]
fn a_page_number_names_its_index() {
    assert_eq!(parse_page("1", PAGES), Some(0));
    assert_eq!(parse_page("4", PAGES), Some(3));
    assert_eq!(parse_page(" 6 ", PAGES), Some(5));
}

#[test]
fn anything_but_a_page_of_the_document_names_none() {
    for text in [
        "",
        " ",
        "0",
        "7",
        "-1",
        "+",
        "2.5",
        "abc",
        "3a",
        "99999999999999999999999",
    ] {
        assert_eq!(parse_page(text, PAGES), None, "{text:?}");
    }
    assert_eq!(parse_page("1", 0), None, "no page in an empty document");
}

/// A window on the editor over [`PAGES`] letter pages laid out the way a
/// document's are, rail buttons included, and no pdfium behind them.
/// Closes the window when the test ends, panicking or not, with the session
/// cleared first so the close raises no unsaved-changes prompt.
struct Shown(BuiltUi);

impl Drop for Shown {
    fn drop(&mut self) {
        clear_page_widgets(&self.0.viewer);
        self.0.viewer.state.borrow_mut().session = None;
        self.0.window.close();
        pump();
    }
}

impl std::ops::Deref for Shown {
    type Target = BuiltUi;

    fn deref(&self) -> &BuiltUi {
        &self.0
    }
}

fn shown() -> Shown {
    shown_with_pages(&[LETTER; PAGES])
}

fn shown_with_pages(shapes: &[PageShape; PAGES]) -> Shown {
    let built = Shown(built_ui());
    let viewer = &built.viewer;
    let laid_out = build_pages(viewer, shapes);
    let mut session = model_session(pdf_document::Document::blank());
    session.pages = laid_out.slots;
    session.page_stack = laid_out.page_stack;
    session.page_column = Some(laid_out.column);
    viewer.state.borrow_mut().session = Some(session);
    show_editor(viewer);
    built.window.present();
    // A fixed zoom, so the page heights do not wait on a fit measurement.
    crate::app::layout::set_zoom(viewer, crate::app::layout::Zoom::Custom(1.0));
    assert!(
        wait_until(|| {
            viewer.scroll.is_mapped()
                && viewer.scroll.vadjustment().upper() > top(viewer, PAGES - 1)
        }),
        "the pages are allocated: mapped {}, upper {}, last top {}",
        viewer.scroll.is_mapped(),
        viewer.scroll.vadjustment().upper(),
        top(viewer, PAGES - 1)
    );
    crate::app::render::update_viewport(viewer);
    built
}

fn top(viewer: &Viewer, page_index: usize) -> f64 {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .expect("a session")
        .page_stack
        .top(page_index)
}

/// Where the view can actually be scrolled to for `page_index`'s top: the
/// last pages cannot reach the top of the view.
fn reachable_top(viewer: &Viewer, page_index: usize) -> f64 {
    let adjustment = viewer.scroll.vadjustment();
    top(viewer, page_index).min(adjustment.upper() - adjustment.page_size())
}

fn scroll_to(viewer: &Viewer, page_index: usize) {
    viewer
        .scroll
        .vadjustment()
        .set_value(top(viewer, page_index));
}

fn first_visible(viewer: &Viewer) -> usize {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .and_then(|session| session.last_visible)
        .expect("a page on screen")
        .0
}

fn focused(built: &BuiltUi) -> Option<gtk::Widget> {
    gtk::prelude::GtkWindowExt::focus(&built.window)
}

fn typing(built: &BuiltUi) -> bool {
    focused(built).is_some_and(|widget| contains(&built.viewer, &widget))
}

fn type_in(built: &BuiltUi, text: &str) {
    assert!(
        built.viewer.page_entry.grab_focus(),
        "the field takes focus"
    );
    assert!(typing(built), "the cursor is in the field");
    built.viewer.page_entry.set_text(text);
}

/// The rail buttons marked as the current page, by index.
fn marked(viewer: &Viewer) -> Vec<usize> {
    let state = viewer.state.borrow();
    let column = state
        .session
        .as_ref()
        .and_then(|session| session.page_column.as_ref())
        .expect("a page column");
    std::iter::successors(column.navigation.first_child(), |child| {
        child.next_sibling()
    })
    .enumerate()
    .filter(|(_, button)| button.has_css_class("current-page"))
    .map(|(index, _)| index)
    .collect()
}

#[gtk::test]
fn gtk_ui_grid_spacing_follows_page_navigation_and_repaints_on_toggle() {
    let built = shown();
    let viewer = &built.viewer;
    let grid = &viewer.page_grid;
    assert!(grid.menu.is_mapped());
    assert!(!grid.show.is_active());
    grid.spacing.set_value(5.0);
    let before = crate::app::selection::highlight_draws(0);
    grid.show.set_active(true);
    assert!(wait_until(
        || crate::app::selection::highlight_draws(0) > before
    ));
    assert_eq!(grid.menu.label().as_deref(), Some("Grid · 5 mm"));
    scroll_to(viewer, 2);
    assert_eq!(first_visible(viewer), 2);
    assert!(grid.show.is_active());
    assert_eq!(grid.spacing.value_as_int(), 5);
    show_home(viewer);
    assert!(!grid.menu.get_visible());
    show_editor(viewer);
    grid.show.set_active(false);
    assert_eq!(grid.menu.label().as_deref(), Some("Grid"));
}

#[gtk::test]
fn gtk_ui_rulers_leave_the_canvas_clear_and_follow_the_document_view() {
    let built = shown();
    let viewer = &built.viewer;
    let rulers = &viewer.rulers;
    assert!(rulers.toggle.is_mapped());
    assert!(!rulers.horizontal.is_mapped());
    assert!(!rulers.vertical.is_mapped());

    rulers.toggle.set_active(true);
    assert!(wait_until(
        || rulers.horizontal.height() > 0 && rulers.vertical.width() > 0
    ));
    // The scroller's content origin is inset by .canvas-frame padding.
    let canvas = viewer.scroll.parent().expect("canvas overlay");
    let horizontal = rulers.horizontal.compute_bounds(&canvas).unwrap();
    let vertical = rulers.vertical.compute_bounds(&canvas).unwrap();
    assert!((horizontal.y() + horizontal.height()).abs() < 1.0);
    assert!((vertical.x() + vertical.width()).abs() < 1.0);
    scroll_to(viewer, 2);
    assert_eq!(first_visible(viewer), 2);
    show_home(viewer);
    assert!(!rulers.toggle.get_visible());
    show_editor(viewer);
    assert!(rulers.toggle.is_active());
    assert!(rulers.vertical.get_visible());
    rulers.toggle.set_active(false);
    assert!(!rulers.horizontal.get_visible());
    assert!(!rulers.vertical.get_visible());
}

#[gtk::test]
fn gtk_ui_page_dimensions_follow_the_viewport_and_survive_status_messages() {
    let mut shapes = [LETTER; PAGES];
    shapes[2].width_pt = 842.0;
    shapes[2].height_pt = 595.0;
    let built = shown_with_pages(&shapes);
    let viewer = &built.viewer;
    let label = &viewer.page_dimensions;
    assert_eq!(label.text(), "216 × 279 mm");
    scroll_to(viewer, 2);
    viewer.info("Saved");
    assert_eq!(label.text(), "297 × 210 mm");
    show_home(viewer);
    assert!(!label.is_visible());
    show_editor(viewer);
    assert!(label.is_visible());
    clear_page_widgets(viewer);
    assert!(!label.is_visible());
}

/// Issue #853: a unit relabels the footer, shows the grid fields converted,
/// and stores what is typed in it in millimetres.
#[gtk::test]
fn gtk_ui_a_measurement_unit_relabels_the_footer_and_converts_the_grid_fields() {
    let built = shown();
    let viewer = &built.viewer;
    let grid = &viewer.page_grid;
    assert_eq!(grid.unit(), MeasureUnit::Mm);
    assert_eq!(viewer.page_dimensions.text(), "216 × 279 mm");
    assert_eq!(grid.spacing_label.text(), "Spacing (mm)");
    assert_eq!(grid.spacing.value(), 10.0);

    grid.set_unit(MeasureUnit::In);
    assert_eq!(viewer.page_dimensions.text(), "8.50 × 11.00 in");
    assert_eq!(grid.spacing_label.text(), "Spacing (in)");
    assert_eq!(grid.margins.label().as_deref(), Some("Show margins (in)"));
    assert_eq!(
        grid.calibrate.label().as_deref(),
        Some("Drag reference (in)")
    );
    assert!((grid.spacing.value() - 10.0 / 25.4).abs() < 1e-9);
    assert_eq!(grid.spacing.mm(), 10.0);

    grid.spacing.set_value(0.25);
    assert!((grid.spacing.mm() - 6.35).abs() < 1e-9);
    grid.inset.set_value(1.0);
    assert!((grid.inset.mm() - 25.4).abs() < 1e-9);
    grid.show.set_active(true);
    grid.snap.set_active(true);
    assert!((grid.snap_interval().unwrap() - 18.0).abs() < 1e-9);
    assert_eq!(grid.menu.label().as_deref(), Some("Grid · 0.25 in"));

    grid.set_unit(MeasureUnit::Pt);
    assert_eq!(viewer.page_dimensions.text(), "612 × 792 pt");
    assert_eq!(grid.menu.label().as_deref(), Some("Grid · 18 pt"));

    grid.set_unit(MeasureUnit::Mm);
    assert!(
        (grid.spacing.mm() - 6.35).abs() < 1e-9,
        "switching never rounds"
    );
    assert_eq!(viewer.page_dimensions.text(), "216 × 279 mm");
    assert_eq!(grid.menu.label().as_deref(), Some("Grid · 6 mm"));
}

#[gtk::test]
fn gtk_ui_footer_mirrors_effective_zoom_without_taking_over_status() {
    let built = shown();
    let viewer = &built.viewer;
    let label = &viewer.footer_zoom;
    assert_eq!(label.text(), "100%");
    assert!(label.is_visible());
    let footer = label.parent().expect("zoom belongs to the footer");
    let (minimum_width, _, _, _) = footer.measure(gtk::Orientation::Horizontal, -1);
    assert!(
        minimum_width <= 700,
        "footer minimum width: {minimum_width}"
    );
    crate::app::layout::set_zoom(viewer, crate::app::layout::Zoom::Custom(1.5));
    assert_eq!(label.text(), viewer.zoom_label.text());
    assert_eq!(label.text(), "150%");
    viewer.info("Saved");
    assert_eq!(label.text(), "150%");
    show_home(viewer);
    assert!(!label.is_visible());
    show_editor(viewer);
    assert!(label.is_visible());
    clear_page_widgets(viewer);
    assert!(!label.is_visible());
}

#[gtk::test]
fn gtk_ui_footer_page_follows_the_first_page_and_survives_status_messages() {
    let built = shown();
    let viewer = &built.viewer;
    let label = &viewer.footer_page;
    assert_eq!(label.text(), format!("Page 1 of {PAGES}"));
    assert!(label.is_visible());
    assert_eq!(
        label.parent().as_ref(),
        viewer.page_dimensions.parent().as_ref(),
        "the page readout sits in the footer"
    );
    scroll_to(viewer, 2);
    assert_eq!(label.text(), format!("Page 3 of {PAGES}"));
    viewer.info("Saved");
    assert_eq!(viewer.status.text(), "Saved");
    assert_eq!(label.text(), format!("Page 3 of {PAGES}"));
    viewer.success("Exported");
    assert_eq!(label.text(), format!("Page 3 of {PAGES}"));
    show_home(viewer);
    assert!(!label.is_visible());
    show_editor(viewer);
    assert!(label.is_visible());
    clear_page_widgets(viewer);
    assert!(!label.is_visible());
    assert!(label.text().is_empty());
}

/// The footer shows where the view is, not the number being typed: it moves
/// with a scroll while the field keeps the half-typed number, and with the
/// view once Enter goes there.
#[gtk::test]
fn gtk_ui_footer_page_ignores_typing_in_the_field() {
    let built = shown();
    let viewer = &built.viewer;
    let label = &viewer.footer_page;

    type_in(&built, "5");
    assert_eq!(label.text(), format!("Page 1 of {PAGES}"));

    scroll_to(viewer, 1);
    assert_eq!(viewer.page_entry.text(), "5");
    assert_eq!(label.text(), format!("Page 2 of {PAGES}"));

    type_in(&built, "4");
    viewer.page_entry.emit_activate();
    assert_eq!(
        label.text(),
        format!("Page {} of {PAGES}", first_visible(viewer) + 1)
    );
    assert_ne!(first_visible(viewer), 1);
}

#[gtk::test]
fn gtk_ui_the_field_follows_the_first_page_on_screen() {
    let built = shown();
    let viewer = &built.viewer;

    assert_eq!(viewer.page_entry.text(), "1");
    assert_eq!(viewer.page_total.text(), format!("/ {PAGES}"));

    scroll_to(viewer, 2);

    assert_eq!(first_visible(viewer), 2);
    assert_eq!(viewer.page_entry.text(), "3");
}

#[gtk::test]
fn gtk_ui_enter_on_a_page_number_goes_there_and_gives_the_canvas_the_cursor() {
    let built = shown();
    let viewer = &built.viewer;
    let left = viewer.scroll.hadjustment().value();

    type_in(&built, "4");
    viewer.page_entry.emit_activate();

    assert_eq!(
        viewer.scroll.vadjustment().value(),
        reachable_top(viewer, 3)
    );
    assert_eq!(viewer.scroll.hadjustment().value(), left);
    assert!(!typing(&built), "the cursor left the field");
    assert_eq!(
        focused(&built).as_ref(),
        Some(viewer.scroll.upcast_ref::<gtk::Widget>())
    );
    assert_eq!(
        viewer.page_entry.text(),
        (first_visible(viewer) + 1).to_string()
    );
}

/// Nothing to go to: the view stays, the field shows where it is, and the
/// cursor stays in it with the number selected for another try.
#[gtk::test]
fn gtk_ui_enter_on_anything_else_goes_nowhere_and_puts_the_page_back() {
    let built = shown();
    let viewer = &built.viewer;
    scroll_to(viewer, 2);
    let before = viewer.scroll.vadjustment().value();

    for text in ["0", "7", "abc", ""] {
        type_in(&built, text);
        viewer.page_entry.emit_activate();

        assert_eq!(viewer.scroll.vadjustment().value(), before, "{text:?}");
        assert_eq!(viewer.page_entry.text(), "3", "{text:?}");
        assert!(typing(&built), "{text:?} keeps the cursor in the field");
        assert_eq!(
            viewer.page_entry.selection_bounds(),
            Some((0, 1)),
            "{text:?}"
        );
    }
}

/// A scroll while the user types must not overwrite their number.
#[gtk::test]
fn gtk_ui_a_scroll_while_typing_leaves_the_typed_number() {
    let built = shown();
    let viewer = &built.viewer;

    type_in(&built, "5");
    scroll_to(viewer, 1);

    assert_eq!(first_visible(viewer), 1);
    assert_eq!(viewer.page_entry.text(), "5");
}

#[gtk::test]
fn gtk_ui_escape_puts_the_page_back_and_gives_the_canvas_the_cursor() {
    let built = shown();
    let viewer = &built.viewer;
    scroll_to(viewer, 1);
    let before = viewer.scroll.vadjustment().value();

    type_in(&built, "5");
    cancel(viewer);

    assert_eq!(viewer.page_entry.text(), "2");
    assert_eq!(viewer.scroll.vadjustment().value(), before);
    assert_eq!(
        focused(&built).as_ref(),
        Some(viewer.scroll.upcast_ref::<gtk::Widget>())
    );
}

/// Escape is the field's while it has the cursor: the window's own Escape
/// would let go of an armed tool instead.
#[gtk::test]
fn gtk_ui_the_window_s_escape_stands_down_while_typing_a_page() {
    let built = shown();
    let viewer = &built.viewer;
    viewer.state.borrow_mut().active_tool = Some(Tool::Ink);
    let escape = built
        .window
        .lookup_action(crate::app::escape::ACTION)
        .expect("win.escape");

    assert!(viewer.scroll.grab_focus());
    crate::app::escape::update(viewer);
    assert!(escape.is_enabled(), "an armed tool takes Escape");

    type_in(&built, "2");
    crate::app::escape::update(viewer);
    assert!(!escape.is_enabled(), "the page field keeps Escape");

    viewer.state.borrow_mut().active_tool = None;
}

#[gtk::test]
fn gtk_ui_go_to_page_puts_the_cursor_in_the_field_with_its_number_selected() {
    let built = shown();
    let viewer = &built.viewer;
    scroll_to(viewer, 3);
    assert!(viewer.scroll.grab_focus());

    gtk::prelude::ActionGroupExt::activate_action(
        &built.window,
        shortcuts::GO_TO_PAGE.action,
        None,
    );

    assert!(typing(&built));
    assert_eq!(viewer.page_entry.text(), "4");
    assert_eq!(viewer.page_entry.selection_bounds(), Some((0, 1)));
}

/// Off the editor the field is not on screen, so the key leaves the focus
/// where it is.
#[gtk::test]
fn gtk_ui_go_to_page_does_nothing_off_the_editor() {
    let built = shown();
    show_home(&built.viewer);
    pump();

    gtk::prelude::ActionGroupExt::activate_action(
        &built.window,
        shortcuts::GO_TO_PAGE.action,
        None,
    );

    assert!(!typing(&built));
}

/// The rail marks the page the field shows, and only that one.
#[gtk::test]
fn gtk_ui_the_rail_marks_the_first_page_on_screen() {
    let built = shown();
    let viewer = &built.viewer;
    assert_eq!(marked(viewer), [0]);

    scroll_to(viewer, 2);
    assert_eq!(marked(viewer), [2]);

    type_in(&built, "5");
    viewer.page_entry.emit_activate();
    assert_eq!(marked(viewer), [first_visible(viewer)]);
}

fn page_bounds(viewer: &Viewer, canvas: &gtk::Widget, page_index: usize) -> gtk::graphene::Rect {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .expect("a session")
        .pages[page_index]
        .highlights
        .compute_bounds(canvas)
        .expect("the page is laid out")
}

fn guides_on(viewer: &Viewer, page_index: usize) -> Vec<crate::app::guides::Guide> {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .expect("a session")
        .guides
        .on_page(page_index)
        .collect()
}

/// Issue #857: a guide pulled from a ruler lands on the page under the
/// pointer, in that page's points, keeps its paper spot when zooming, moves,
/// goes back when dropped between pages, leaves on its ruler, and "Clear
/// guides" removes the rest.
#[gtk::test]
fn gtk_ui_ruler_guides_are_placed_moved_removed_and_cleared() {
    use crate::app::guides::{self, Axis, Guide, Target};
    let mut shapes = [LETTER; PAGES];
    shapes[1].width_pt = 842.0;
    shapes[1].height_pt = 595.0;
    let built = shown_with_pages(&shapes);
    let viewer = &built.viewer;
    let rulers = &viewer.rulers;
    let canvas = viewer.scroll.parent().expect("canvas overlay");
    let at = |page_index, axis, offset| Guide {
        page_index,
        axis,
        offset,
    };
    assert!(!rulers.clear.get_visible());
    assert!(
        !guides::start_new(viewer, Axis::Horizontal),
        "no guides while the rulers are off"
    );
    rulers.toggle.set_active(true);
    assert!(wait_until(|| rulers.horizontal.height() > 0));
    assert!(rulers.clear.is_mapped());
    assert!(!rulers.clear.is_sensitive());

    let first = page_bounds(viewer, &canvas, 0);
    let (left, top) = (f64::from(first.x()), f64::from(first.y()));
    assert!(guides::start_new(viewer, Axis::Horizontal));
    guides::drag_to(viewer, &canvas, (left + 50.0, top + 100.0));
    let dragged = rulers.guide_drag.borrow().as_ref().map(|drag| drag.target);
    assert_eq!(dragged, Some(Target::Place(at(0, Axis::Horizontal, 100.0))));
    guides::finish(viewer);
    assert_eq!(guides_on(viewer, 0), [at(0, Axis::Horizontal, 100.0)]);
    assert!(rulers.clear.is_sensitive());

    // The landscape page counts from its own top-left corner.
    assert!(wait_until(|| {
        scroll_to(viewer, 1);
        (0.0..100.0).contains(&page_bounds(viewer, &canvas, 1).y())
    }));
    crate::app::render::update_viewport(viewer);
    let second = page_bounds(viewer, &canvas, 1);
    assert!(guides::start_new(viewer, Axis::Vertical));
    guides::drag_to(
        viewer,
        &canvas,
        (f64::from(second.x()) + 30.0, f64::from(second.y()) + 10.0),
    );
    guides::finish(viewer);
    assert_eq!(guides_on(viewer, 1), [at(1, Axis::Vertical, 30.0)]);

    // Back onto its ruler: gone.
    let row = f64::from(second.y()) + 200.0;
    assert!(guides::start_move(
        viewer,
        &canvas,
        (f64::from(second.x()) + 31.0, row)
    ));
    assert!(
        guides_on(viewer, 1).is_empty(),
        "out of the list while moved"
    );
    guides::drag_to(viewer, &canvas, (-4.0, row));
    guides::finish(viewer);
    assert!(guides_on(viewer, 1).is_empty());

    // Twice the zoom: the same paper spot is twice as far down the page.
    crate::app::layout::set_zoom(viewer, crate::app::layout::Zoom::Custom(2.0));
    assert!(wait_until(|| {
        (page_bounds(viewer, &canvas, 0).width() - 1224.0).abs() < 1.0
    }));
    // The zoom keeps the reading position, a page down; back to the top.
    assert!(wait_until(|| {
        scroll_to(viewer, 0);
        page_bounds(viewer, &canvas, 0).y() >= 0.0
    }));
    crate::app::render::update_viewport(viewer);
    let first = page_bounds(viewer, &canvas, 0);
    let (left, top) = (f64::from(first.x()), f64::from(first.y()));
    assert!(
        !guides::start_move(viewer, &canvas, (left + 10.0, top + 100.0)),
        "nothing at the old pixel"
    );
    assert!(guides::start_move(
        viewer,
        &canvas,
        (left + 10.0, top + 200.0)
    ));
    guides::drag_to(viewer, &canvas, (left + 10.0, top + 220.0));
    let dragged = rulers.guide_drag.borrow().as_ref().map(|drag| drag.target);
    assert_eq!(
        dragged,
        Some(Target::Place(at(0, Axis::Horizontal, 110.0))),
        "page at {left},{top}"
    );
    guides::finish(viewer);
    assert_eq!(guides_on(viewer, 0), [at(0, Axis::Horizontal, 110.0)]);

    // Between two pages: the moved guide goes back.
    let bottom = top + f64::from(first.height());
    let next = f64::from(page_bounds(viewer, &canvas, 1).y());
    assert!(next > bottom + 2.0, "pages are spaced: {bottom} .. {next}");
    assert!(guides::start_move(
        viewer,
        &canvas,
        (left + 10.0, top + 220.0)
    ));
    guides::drag_to(viewer, &canvas, (left + 10.0, (bottom + next) / 2.0));
    guides::finish(viewer);
    assert_eq!(guides_on(viewer, 0), [at(0, Axis::Horizontal, 110.0)]);

    rulers.clear.emit_clicked();
    assert!(guides_on(viewer, 0).is_empty());
    assert!(!rulers.clear.is_sensitive());
    rulers.toggle.set_active(false);
    assert!(!rulers.clear.get_visible());
}

/// A press on a bar floating over the canvas belongs to the bar, even right
/// on a guide.
#[gtk::test]
fn gtk_ui_a_guide_under_a_floating_bar_leaves_the_press_to_the_bar() {
    use crate::app::guides::{self, Axis, Guide};
    let built = shown();
    let viewer = &built.viewer;
    viewer.rulers.toggle.set_active(true);
    let canvas = viewer.scroll.parent().expect("canvas overlay");
    let bar = gtk::Button::with_label("bar");
    bar.set_halign(gtk::Align::Start);
    bar.set_valign(gtk::Align::Start);
    bar.set_margin_start(300);
    bar.set_margin_top(100);
    let overlay = canvas.downcast_ref::<gtk::Overlay>().expect("an overlay");
    overlay.add_overlay(&bar);
    assert!(wait_until(|| bar.is_mapped() && bar.height() > 0));
    let page = page_bounds(viewer, &canvas, 0);
    let (x, y) = (310.0, 105.0);
    let guide = Guide {
        page_index: 0,
        axis: Axis::Horizontal,
        offset: y - f64::from(page.y()),
    };
    let session_guides = |push: bool| {
        let mut state = viewer.state.borrow_mut();
        let guides = &mut state.session.as_mut().expect("a session").guides;
        if push {
            guides.push(guide);
        }
        guides.on_page(0).count()
    };
    session_guides(true);
    assert!(!guides::start_move(viewer, &canvas, (x, y)));
    assert_eq!(session_guides(false), 1, "the guide stays put");
    overlay.remove_overlay(&bar);
    pump();
    assert!(
        guides::start_move(viewer, &canvas, (x, y)),
        "on the page itself"
    );
    guides::cancel(viewer);
}

/// A number typed for one document goes nowhere in another tab's: the field
/// reads the page that document is on, wherever its tab was left.
#[gtk::test]
fn gtk_ui_a_number_typed_in_one_tab_does_not_move_another() {
    let mut document = gen_fixtures::build_multi_page_document(PAGES as u32, "Page");
    let files = FileDocument::with_a_copy("page-field-tabs", &mut document);
    let viewer = &files.built.viewer;
    let current = || {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().expect("a session");
        session.last_visible.map(|(first, _)| first)
    };
    crate::app::tabs::switch_to(viewer, 0);
    crate::app::navigate_to_page(viewer, 2);
    assert!(wait_until(|| current() == Some(2)), "{:?}", current());
    crate::app::tabs::switch_to(viewer, 1);
    assert!(wait_until(|| current() == Some(0)), "{:?}", current());
    focus_field(viewer);
    viewer.page_entry.set_text("5");

    crate::app::tabs::switch_to(viewer, 0);
    assert!(
        wait_until(|| current() == Some(2) && viewer.page_entry.text() == "3"),
        "{:?} {}",
        current(),
        viewer.page_entry.text()
    );
    viewer.page_entry.emit_activate();
    pump();
    assert_eq!(current(), Some(2));
}

/// A save opens the file it wrote in place of the document on screen: the
/// number being typed is still for it, and the keys still go to the field.
#[gtk::test]
fn gtk_ui_a_number_being_typed_survives_a_save() {
    let mut document = gen_fixtures::build_multi_page_document(PAGES as u32, "Page");
    let files = FileDocument::with_a_copy("page-field-save", &mut document);
    let viewer = &files.built.viewer;
    focus_field(viewer);
    viewer.page_entry.set_text("5");
    let before = viewer.state.borrow().session_id;
    save_and_wait(&files);
    assert_ne!(viewer.state.borrow().session_id, before);
    assert_eq!(viewer.page_entry.text(), "5");
    assert!(is_typing(viewer));
}

/// Closing a tab brings the one beside it on screen, as a switch does.
#[gtk::test]
fn gtk_ui_a_number_typed_in_a_tab_goes_when_the_tab_is_closed() {
    let mut document = gen_fixtures::build_multi_page_document(PAGES as u32, "Page");
    let files = FileDocument::with_a_copy("page-field-close", &mut document);
    let viewer = &files.built.viewer;
    focus_field(viewer);
    viewer.page_entry.set_text("5");
    crate::app::tabs::close::close_active(&files.built.window, viewer);
    assert!(viewer.state.borrow().session.is_some(), "the other tab's");
    assert!(
        wait_until(|| viewer.page_entry.text() == "1"),
        "{}",
        viewer.page_entry.text()
    );
    assert!(!is_typing(viewer));
}

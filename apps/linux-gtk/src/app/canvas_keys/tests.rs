//! The keys over a real window: which controller reads them, who keeps
//! them, and how far the canvas moves.

use super::rule::PAGE_SHARE;
use super::*;
use crate::app::layout::{set_zoom, Zoom};
use crate::app::test_support::{pump, wait_until, FileDocument};

const NONE: gdk::ModifierType = gdk::ModifierType::empty();

/// A document tall enough to scroll, in a window that is on screen.
fn scrollable(name: &str) -> FileDocument {
    let document = FileDocument::new(name);
    document.open_file();
    set_zoom(&document.built.viewer, Zoom::Custom(2.0));
    let vertical = document.built.viewer.scroll.vadjustment();
    assert!(
        wait_until(|| {
            vertical.page_size() > 1.0
                && vertical.upper() - vertical.page_size() > vertical.page_size()
        }),
        "the zoomed document must be more than two windows tall"
    );
    document
}

fn press(document: &FileDocument, key: gdk::Key) -> glib::Propagation {
    handle_key(&document.built.viewer, key, NONE)
}

/// Where the canvas stands before the keys, to measure them from.
///
/// The canvas's `GtkViewport` scrolls to reveal a newly focused child, on
/// a later frame: for a control appended below the last page that scroll
/// may land before the keys or not, and part-way or at the bottom, as the
/// frame clock happens to tick. It is GTK following the focus, not a key,
/// so the keys are measured from wherever it has left the view.
/// `handle_key` turns no main loop, so nothing else can move the view
/// between this read and the assertion after the presses.
fn settled_scroll(viewer: &Viewer) -> f64 {
    viewer.scroll.vadjustment().value()
}

/// The observed defect: with the focus on a control, as after a click
/// on the toolbar, the canvas's scroller is not on the key's path and
/// its own bindings never saw it.
#[gtk::test]
fn gtk_ui_page_down_and_end_scroll_the_canvas_with_the_focus_elsewhere() {
    let document = scrollable("keys-paging");
    let viewer = &document.built.viewer;
    let vertical = viewer.scroll.vadjustment();
    let canvas: &gtk::Widget = viewer.scroll.upcast_ref();
    assert!(viewer.print_button.grab_focus(), "the button takes focus");
    pump();
    let focused = focused(viewer);
    assert!(
        !focused
            .as_ref()
            .is_some_and(|focused| focused == canvas || focused.is_ancestor(canvas)),
        "the canvas does not hold the focus, which is why its bindings never ran"
    );
    assert_ne!(
        focus(viewer, focused.as_ref()),
        Focus::Keyed,
        "after an open the focus rests on {:?}, which must not keep the paging keys",
        focused.map(|focused| focused.type_().name().to_owned())
    );
    assert_eq!(vertical.value(), 0.0);

    assert_eq!(
        press(&document, gdk::Key::Page_Down),
        glib::Propagation::Stop
    );
    let paged = vertical.value();
    assert!(
        (paged - vertical.page_size() * PAGE_SHARE).abs() < 1.0,
        "one page down, not {paged}"
    );

    assert_eq!(press(&document, gdk::Key::Page_Up), glib::Propagation::Stop);
    assert_eq!(vertical.value(), 0.0);

    let last_page_top = {
        let state = viewer.state.borrow();
        let stack = &state.session.as_ref().expect("a session").page_stack;
        stack.top(stack.len() - 1)
    };
    let bottom = vertical.upper() - vertical.page_size();
    let expected = end_target(0.0, last_page_top, bottom);
    assert_eq!(press(&document, gdk::Key::End), glib::Propagation::Stop);
    assert_eq!(vertical.value(), expected);
    assert!(vertical.value() > paged, "End goes past one page");
    assert_eq!(press(&document, gdk::Key::End), glib::Propagation::Stop);
    assert_eq!(vertical.value(), bottom, "and then to the very end");

    assert_eq!(press(&document, gdk::Key::Home), glib::Propagation::Stop);
    assert_eq!(vertical.value(), 0.0);
}

/// A key the canvas takes is stopped at the end of the document too:
/// it must not go on to move the focus.
#[gtk::test]
fn gtk_ui_a_paging_key_is_taken_even_at_the_top_of_the_document() {
    let document = scrollable("keys-top");

    assert_eq!(press(&document, gdk::Key::Page_Up), glib::Propagation::Stop);
    assert_eq!(document.built.viewer.scroll.vadjustment().value(), 0.0);
}

/// A document that has just been opened scrolls with the arrows: the
/// canvas has the focus without a click on the page first.
#[gtk::test]
fn gtk_ui_a_document_just_opened_scrolls_with_the_arrows() {
    let document = scrollable("keys-arrival");
    let viewer = &document.built.viewer;

    assert_eq!(
        focused(viewer).as_ref(),
        Some(viewer.scroll.upcast_ref::<gtk::Widget>()),
        "the open gave the canvas the focus"
    );
    assert_eq!(press(&document, gdk::Key::Down), glib::Propagation::Stop);
    assert!(viewer.scroll.vadjustment().value() > 0.0);
}

#[gtk::test]
fn gtk_ui_the_arrows_scroll_once_the_canvas_has_the_focus() {
    let document = scrollable("keys-arrows");
    let viewer = &document.built.viewer;
    let vertical = viewer.scroll.vadjustment();
    assert!(viewer.print_button.grab_focus(), "the button takes focus");
    pump();
    assert_eq!(press(&document, gdk::Key::Down), glib::Propagation::Proceed);

    focus_canvas(viewer);
    pump();
    assert_eq!(
        focused(viewer).as_ref(),
        Some(viewer.scroll.upcast_ref::<gtk::Widget>()),
        "a click on the page gives the canvas the focus"
    );

    assert_eq!(press(&document, gdk::Key::Down), glib::Propagation::Stop);
    let line = step(Nav::LineDown, vertical.page_size()).expect("a step");
    assert!((vertical.value() - line).abs() < 1.0);
    assert_eq!(press(&document, gdk::Key::Up), glib::Propagation::Stop);
    assert_eq!(vertical.value(), 0.0);
}

/// With the focus on a button the arrows are the button's — they move
/// the focus — while Page Down still scrolls the document.
#[gtk::test]
fn gtk_ui_a_focused_button_keeps_the_arrows_but_not_page_down() {
    let document = scrollable("keys-button");
    let viewer = &document.built.viewer;
    assert!(viewer.print_button.grab_focus(), "the button takes focus");
    pump();

    assert_eq!(press(&document, gdk::Key::Down), glib::Propagation::Proceed);
    assert_eq!(viewer.scroll.vadjustment().value(), 0.0);
    assert_eq!(
        press(&document, gdk::Key::Page_Down),
        glib::Propagation::Stop
    );
    assert!(viewer.scroll.vadjustment().value() > 0.0);
}

/// A slider moves its own value with these keys, and a list its cursor.
#[gtk::test]
fn gtk_ui_a_slider_and_a_list_keep_every_key() {
    let document = scrollable("keys-slider");
    let viewer = &document.built.viewer;
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 10.0, 1.0);
    let list = gtk::ListBox::new();
    list.append(&gtk::Label::new(Some("row")));
    viewer.pages.append(&scale);
    viewer.pages.append(&list);
    pump();

    for widget in [scale.upcast_ref::<gtk::Widget>(), list.upcast_ref()] {
        assert!(widget.grab_focus(), "{} takes focus", widget.type_().name());
        pump();
        let settled = settled_scroll(viewer);
        for key in [gdk::Key::Page_Down, gdk::Key::End, gdk::Key::Down] {
            assert_eq!(press(&document, key), glib::Propagation::Proceed, "{key:?}");
        }
        assert_eq!(
            viewer.scroll.vadjustment().value(),
            settled,
            "the keys left the canvas where the focus put it"
        );
    }
}

/// A text field keeps Home, End and the arrows for its own cursor, and
/// a click on the page does not take the cursor out of it.
#[gtk::test]
fn gtk_ui_a_text_field_keeps_every_key_and_its_cursor() {
    let document = scrollable("keys-field");
    let viewer = &document.built.viewer;
    let spin = gtk::SpinButton::with_range(4.0, 400.0, 1.0);
    viewer.pages.append(&spin);
    pump();
    assert!(spin.grab_focus(), "the field takes focus");
    pump();
    let before = focused(viewer);
    let settled = settled_scroll(viewer);

    for key in [
        gdk::Key::Page_Down,
        gdk::Key::End,
        gdk::Key::Home,
        gdk::Key::Down,
        gdk::Key::Left,
    ] {
        assert_eq!(press(&document, key), glib::Propagation::Proceed, "{key:?}");
    }
    assert_eq!(
        viewer.scroll.vadjustment().value(),
        settled,
        "the keys left the canvas where the focus put it"
    );

    focus_canvas(viewer);
    pump();
    assert_eq!(focused(viewer), before, "the cursor stays in the field");
}

#[gtk::test]
fn gtk_ui_the_keys_are_left_alone_while_the_palette_is_open_or_on_home() {
    let document = scrollable("keys-elsewhere");
    let viewer = &document.built.viewer;

    document.built.palette.open();
    pump();
    assert_eq!(
        press(&document, gdk::Key::Page_Down),
        glib::Propagation::Proceed
    );
    document.built.palette.close();
    pump();

    crate::app::home::show_home(viewer);
    assert_eq!(
        press(&document, gdk::Key::Page_Down),
        glib::Propagation::Proceed
    );
    assert_eq!(viewer.scroll.vadjustment().value(), 0.0);
}

/// The window's key controllers that run in the capture phase.
fn capture_key_controllers(window: &gtk::ApplicationWindow) -> Vec<EventControllerKey> {
    let controllers = window.observe_controllers();
    (0..controllers.n_items())
        .filter_map(|index| {
            controllers
                .item(index)?
                .downcast::<EventControllerKey>()
                .ok()
        })
        .filter(|keys| keys.propagation_phase() == PropagationPhase::Capture)
        .collect()
}

/// The keys reach `handle_key` only through a controller on the window
/// that runs in the capture phase — ahead of whatever has the focus.
/// Found on the built window and fired as GTK fires it, by its
/// `key-pressed` signal: a controller that is missing, attached
/// elsewhere or in another phase leaves Page Down unscrolled. (GTK 4
/// offers no public way to synthesize a key event, so the signal is as
/// close to a real press as the suite can get.)
#[gtk::test]
fn gtk_ui_the_window_reads_the_paging_keys_in_the_capture_phase() {
    let document = scrollable("keys-controller");
    let viewer = &document.built.viewer;
    assert!(viewer.print_button.grab_focus(), "the button takes focus");
    pump();
    let vertical = viewer.scroll.vadjustment();
    assert_eq!(vertical.value(), 0.0);

    let taken: Vec<bool> = capture_key_controllers(&document.built.window)
        .iter()
        .map(|keys| {
            use gtk::glib::translate::IntoGlib;
            keys.emit_by_name::<bool>(
                "key-pressed",
                &[&gdk::Key::Page_Down.into_glib(), &0u32, &NONE],
            )
        })
        .collect();

    assert_eq!(
        taken.iter().filter(|taken| **taken).count(),
        1,
        "one capture-phase controller on the window takes Page Down: {taken:?}"
    );
    assert!(vertical.value() > 0.0, "and the canvas scrolled");
}

/// A press on the page hands the canvas the focus through a click
/// gesture on the document area: any button, in the capture phase, so
/// the page's own gestures still get the press.
#[gtk::test]
fn gtk_ui_a_press_on_the_page_gives_the_canvas_the_focus() {
    let document = scrollable("keys-click");
    let viewer = &document.built.viewer;
    let page_area = viewer.scroll.parent().expect("the document area");
    let controllers = page_area.observe_controllers();
    let click = (0..controllers.n_items())
        .find_map(|index| controllers.item(index)?.downcast::<GestureClick>().ok())
        .expect("the document area must have the focus click");
    assert_eq!(click.propagation_phase(), PropagationPhase::Capture);
    assert_eq!(click.button(), 0);
    assert!(viewer.print_button.grab_focus(), "the button takes focus");
    pump();

    click.emit_by_name::<()>("pressed", &[&1i32, &10.0f64, &10.0f64]);
    pump();

    assert_eq!(
        focused(viewer).as_ref(),
        Some(viewer.scroll.upcast_ref::<gtk::Widget>()),
        "the press gave the canvas the focus"
    );
}

#[gtk::test]
fn gtk_ui_a_window_with_no_document_takes_no_key() {
    let built = crate::app::ui_tests::built_ui();

    assert_eq!(
        handle_key(&built.viewer, gdk::Key::Page_Down, NONE),
        glib::Propagation::Proceed
    );
    built.window.close();
}

const ALT: gdk::ModifierType = gdk::ModifierType::ALT_MASK;

fn settle() {
    crate::app::test_support::pump_for(std::time::Duration::from_millis(500));
}

fn turn(document: &FileDocument, key: gdk::Key) -> glib::Propagation {
    handle_key(&document.built.viewer, key, ALT)
}

/// Page `index`'s slot, and the top it scrolls to.
fn page(viewer: &Viewer, index: usize) -> (gtk::Widget, f64) {
    let state = viewer.state.borrow();
    let session = state.session.as_ref().expect("a session");
    assert!(index < session.pages.len(), "the sample has page {index}");
    (
        session.pages[index].overlay.clone().upcast(),
        session.page_stack.top(index),
    )
}

/// Alt+Page Down puts the next page at the top of the view and gives it
/// the focus, so a screen reader says which page it is; Alt+Page Up goes
/// back. Taking the focus must not drag the zoomed canvas sideways to the
/// page's left edge, which is where GTK scrolls a newly focused child.
#[gtk::test]
fn gtk_ui_alt_page_down_and_up_move_the_focus_page_by_page() {
    let document = scrollable("keys-turn");
    let viewer = &document.built.viewer;
    let (vertical, horizontal) = (viewer.scroll.vadjustment(), viewer.scroll.hadjustment());
    assert!(
        wait_until(|| horizontal.upper() - horizontal.page_size() > 40.0),
        "the zoomed page must be wider than the window"
    );
    horizontal.set_value((horizontal.upper() - horizontal.page_size()) / 2.0);
    let left = horizontal.value();
    let bottom = || vertical.upper() - vertical.page_size();
    let (first, _) = page(viewer, 0);
    let (second, second_top) = page(viewer, 1);

    assert_eq!(
        turn(&document, gdk::Key::Page_Down),
        glib::Propagation::Stop
    );
    // Long enough for a scroll GTK animates on the frame clock to land.
    settle();
    assert_eq!(
        focused(viewer).as_ref(),
        Some(&second),
        "page 2 has the focus"
    );
    assert_eq!(vertical.value(), second_top.min(bottom()));
    assert_eq!(horizontal.value(), left, "the canvas stayed where it was");

    assert_eq!(turn(&document, gdk::Key::Page_Up), glib::Propagation::Stop);
    settle();
    assert_eq!(focused(viewer).as_ref(), Some(&first));
    assert_eq!(vertical.value(), 0.0);
    assert_eq!(horizontal.value(), left);

    assert_eq!(
        turn(&document, gdk::Key::Page_Up),
        glib::Propagation::Stop,
        "taken at the first page too"
    );
    assert_eq!(focused(viewer).as_ref(), Some(&first));
}

/// With the focus on a button, turning the page takes the focus to the
/// page — the key's whole point is to say where the user now is.
#[gtk::test]
fn gtk_ui_turning_the_page_from_a_button_focuses_the_page() {
    let document = scrollable("keys-turn-button");
    let viewer = &document.built.viewer;
    assert!(viewer.print_button.grab_focus(), "the button takes focus");
    pump();

    assert_eq!(
        turn(&document, gdk::Key::Page_Down),
        glib::Propagation::Stop
    );

    assert_eq!(focused(viewer).as_ref(), Some(&page(viewer, 1).0));
}

/// Scrolling moves the one Tab stop among the pages to the page on screen,
/// so Tab into the document lands where the user is reading.
#[gtk::test]
fn gtk_ui_the_page_on_screen_is_the_one_tab_stop() {
    let document = scrollable("keys-tab-stop");
    let viewer = &document.built.viewer;
    let second = page(viewer, 1).0;
    let tab_stops = || {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().expect("a session");
        session
            .pages
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.overlay.is_focusable())
            .map(|(index, _)| index)
            .collect::<Vec<_>>()
    };
    assert!(wait_until(|| tab_stops() == [0]), "{:?}", tab_stops());

    // The zoom may still be laying the pages out, which moves the second
    // page's top: scroll to where it is now, every time, until it holds.
    let vertical = viewer.scroll.vadjustment();
    assert!(
        wait_until(|| {
            let target = page(viewer, 1).1 + 1.0;
            if (vertical.value() - target).abs() > 0.5 {
                vertical.set_value(target);
            }
            tab_stops() == [1]
        }),
        "{:?}",
        tab_stops()
    );
    assert!(second.is_focusable());
}

/// The pages that can take the focus, by index.
fn tab_stops(viewer: &Viewer) -> Vec<usize> {
    let state = viewer.state.borrow();
    let session = state.session.as_ref().expect("a session");
    session
        .pages
        .iter()
        .enumerate()
        .filter(|(_, slot)| slot.overlay.is_focusable())
        .map(|(index, _)| index)
        .collect()
}

/// The first page of the range on screen, once one has been computed.
fn first_on_screen(viewer: &Viewer) -> Option<usize> {
    let state = viewer.state.borrow();
    let session = state.session.as_ref().expect("a session");
    session.last_visible.map(|(first, _)| first)
}

/// Tab into the canvas lands on the page on screen without moving the
/// view: GTK scrolls a newly focused child into view, which for a page
/// taller and wider than a zoomed view means its top-left corner, and the
/// user would lose their place mid-page.
#[gtk::test]
fn gtk_ui_tabbing_onto_the_page_on_screen_keeps_the_scroll() {
    let document = scrollable("keys-tab-in");
    let viewer = &document.built.viewer;
    let (vertical, horizontal) = (viewer.scroll.vadjustment(), viewer.scroll.hadjustment());
    assert!(
        wait_until(|| horizontal.upper() - horizontal.page_size() > 40.0),
        "the zoomed page must be wider than the window"
    );
    assert!(
        wait_until(|| tab_stops(viewer) == [0]),
        "{:?}",
        tab_stops(viewer)
    );
    horizontal.set_value((horizontal.upper() - horizontal.page_size()) / 2.0);
    vertical.set_value(100.0);
    settle();
    assert_eq!(tab_stops(viewer), [0], "page 1 is still the one on screen");
    let (left, top) = (horizontal.value(), vertical.value());
    assert!(viewer.print_button.grab_focus(), "the button takes focus");
    pump();

    // What Tab does once it has picked the page: grab the focus for it.
    let first = page(viewer, 0).0;
    assert!(first.grab_focus(), "the page takes focus");
    settle();

    assert_eq!(focused(viewer).as_ref(), Some(&first));
    assert_eq!(horizontal.value(), left, "no jump to the page's left edge");
    assert_eq!(vertical.value(), top, "no jump to the page's top");
}

/// Once the focus leaves a page that has been scrolled out of view, the
/// Tab stop goes back to the page on screen: Shift+Tab into the document
/// must not jump to where the focus used to be.
#[gtk::test]
fn gtk_ui_the_tab_stop_comes_back_on_screen_when_the_focus_leaves() {
    let document = scrollable("keys-tab-rehome");
    let viewer = &document.built.viewer;
    assert!(
        wait_until(|| tab_stops(viewer) == [0]),
        "{:?}",
        tab_stops(viewer)
    );
    assert!(page(viewer, 0).0.grab_focus(), "the page takes focus");
    pump();

    let vertical = viewer.scroll.vadjustment();
    assert!(
        wait_until(|| {
            let target = page(viewer, 1).1 + 1.0;
            if (vertical.value() - target).abs() > 0.5 {
                vertical.set_value(target);
            }
            first_on_screen(viewer) == Some(1)
        }),
        "{:?}",
        first_on_screen(viewer)
    );
    assert_eq!(tab_stops(viewer), [0], "the focused page keeps the stop");

    assert!(viewer.print_button.grab_focus(), "the button takes focus");
    assert!(
        wait_until(|| tab_stops(viewer) == [1]),
        "{:?}",
        tab_stops(viewer)
    );
}

/// With no range on screen computed yet — right after a zoom, a tab
/// switch or a preview swap — Alt+Page Down turns from the current page,
/// not from the first page of the document.
#[gtk::test]
fn gtk_ui_turning_the_page_before_a_range_is_known_starts_at_the_current_page() {
    let document = scrollable("keys-turn-unknown-range");
    let viewer = &document.built.viewer;
    assert!(
        wait_until(|| tab_stops(viewer) == [0]),
        "{:?}",
        tab_stops(viewer)
    );
    assert!(viewer.print_button.grab_focus(), "the button takes focus");
    pump();
    let third = page(viewer, 2).0;
    {
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut().expect("a session");
        let column = session.page_column.as_ref().expect("a page column");
        column.mark_current(1, &session.pages);
        session.last_visible = None;
    }

    assert_eq!(
        turn(&document, gdk::Key::Page_Down),
        glib::Propagation::Stop
    );

    assert_eq!(
        focused(viewer).as_ref(),
        Some(&third),
        "page 3, after page 2"
    );
}

/// #898: puts a shape annotation on the first page of `document` and selects
/// it, out of any edit mode, with the canvas holding the focus.
fn select_a_shape(document: &FileDocument) -> pdf_document::Rect {
    let viewer = &document.built.viewer;
    let rect = pdf_document::Rect {
        x: 100.0,
        y: 400.0,
        width: 80.0,
        height: 40.0,
    };
    {
        let mut state = viewer.state.borrow_mut();
        state.content_edit_mode = false;
        let session = state.session.as_mut().expect("a session");
        let page = session.backend_page_id(0).expect("a first page");
        let red = pdf_document::Color { r: 255, g: 0, b: 0 };
        session
            .document_model
            .as_mut()
            .expect("a model")
            .annotations
            .insert(pdf_annotate::shape(
                pdf_document::AnnotationId(1),
                page,
                rect,
                red,
            ));
        session.next_annotation_id = 2;
        session.selected_annotation = Some(pdf_document::AnnotationId(1));
    }
    focus_canvas(viewer);
    pump();
    rect
}

fn shape_rect(document: &FileDocument) -> pdf_document::Rect {
    let state = document.built.viewer.state.borrow();
    let annotation = state
        .session
        .as_ref()
        .and_then(|session| session.document_model.as_ref())
        .and_then(|model| model.annotations.get(pdf_document::AnnotationId(1)))
        .cloned()
        .expect("the shape");
    crate::app::annotations::bounds(&annotation).expect("a box")
}

fn undo_depth(document: &FileDocument) -> usize {
    let state = document.built.viewer.state.borrow();
    state
        .session
        .as_ref()
        .and_then(|session| session.document_model.as_ref())
        .map_or(0, |model| model.pending_edits.undo_depth())
}

/// With an annotation selected and the canvas focused, an arrow moves it one
/// point and Shift+arrow ten, one undo step a press, and the view stays put.
#[gtk::test]
fn gtk_ui_the_arrows_move_a_selected_annotation_instead_of_scrolling() {
    let document = scrollable("keys-nudge");
    let viewer = &document.built.viewer;
    let from = select_a_shape(&document);
    let vertical = viewer.scroll.vadjustment();
    let depth = undo_depth(&document);

    assert_eq!(press(&document, gdk::Key::Down), glib::Propagation::Stop);
    assert_eq!(
        handle_key(viewer, gdk::Key::Right, gdk::ModifierType::SHIFT_MASK),
        glib::Propagation::Stop
    );

    let to = shape_rect(&document);
    assert!((to.x - (from.x + 10.0)).abs() < 1e-6, "{to:?}");
    assert!(
        (to.y - (from.y - 1.0)).abs() < 1e-6,
        "down on screen: {to:?}"
    );
    assert_eq!((to.width, to.height), (from.width, from.height));
    assert_eq!(vertical.value(), 0.0, "the view did not scroll");
    assert_eq!(undo_depth(&document), depth + 2, "one undo step a press");
}

/// The same arrows with the focus on a control stay the control's, and with
/// nothing selected they scroll as before.
#[gtk::test]
fn gtk_ui_a_focused_control_or_no_selection_leaves_the_arrows_alone() {
    let document = scrollable("keys-nudge-control");
    let viewer = &document.built.viewer;
    let from = select_a_shape(&document);
    assert!(viewer.print_button.grab_focus(), "the button takes focus");
    pump();

    assert_eq!(press(&document, gdk::Key::Down), glib::Propagation::Proceed);
    assert_eq!(
        handle_key(viewer, gdk::Key::Down, gdk::ModifierType::SHIFT_MASK),
        glib::Propagation::Proceed
    );
    assert_eq!(shape_rect(&document), from);

    viewer
        .state
        .borrow_mut()
        .session
        .as_mut()
        .expect("a session")
        .selected_annotation = None;
    focus_canvas(viewer);
    pump();
    assert_eq!(press(&document, gdk::Key::Down), glib::Propagation::Stop);
    assert!(viewer.scroll.vadjustment().value() > 0.0, "it scrolls");
    assert_eq!(shape_rect(&document), from);
}

/// A document whose permissions withhold annotating refuses the move, says
/// so, and still spends the key rather than scrolling under it.
#[gtk::test]
fn gtk_ui_a_refused_nudge_says_why_and_moves_nothing() {
    let document = scrollable("keys-nudge-refused");
    let viewer = &document.built.viewer;
    let from = select_a_shape(&document);
    viewer
        .state
        .borrow_mut()
        .session
        .as_mut()
        .expect("a session")
        .annotation_access = crate::app::state::AnnotationAccess::Forbidden;
    let refusal = viewer.annotation_editing_refusal().expect("a refusal");

    assert_eq!(press(&document, gdk::Key::Left), glib::Propagation::Stop);

    assert_eq!(shape_rect(&document), from);
    assert_eq!(viewer.last_said(), refusal);
    assert_eq!(viewer.scroll.vadjustment().value(), 0.0);
}

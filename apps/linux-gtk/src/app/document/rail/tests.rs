//! The page rail in a built window, with its renders captured where they
//! would leave for pdfium (`send::send`).
//!
//! Every assertion is about which rows asked for a render and what each row
//! shows, not about pixels: a test session has no pdfium document, and the
//! questions that matter on a 1600-page document — how many renders, for
//! which rows, and whether a stale one paints — are answered at that
//! boundary.

use std::cell::RefCell;

use gtk::prelude::*;
use gtk::ScrolledWindow;
use pdf_document::{Document, Orientation as PageOrientation, Page, PageId, PageSize};

use super::send::Ask;
use super::{dispatch, land, window, Rail};
use crate::app::document::{build_pages, clear_page_widgets};
use crate::app::home::EDITOR_PAGE;
use crate::app::state::{RenderedPage, Viewer};
use crate::app::test_fixtures::model_session;
use crate::app::test_support::{pump, wait_until};
use crate::app::thumbnails::ThumbnailKey;
use crate::app::ui_tests::built_ui;
use crate::app::write::PreviewChange;
use crate::app::BuiltUi;

/// A render held back from landing, for a test to land when it chooses.
struct Held {
    viewer: Viewer,
    rail: Rail,
    ask: Ask,
    request: u64,
    blank: RenderedPage,
}

#[derive(Default)]
struct Capture {
    asked: Vec<(usize, ThumbnailKey)>,
    hold: bool,
    held: Vec<Held>,
}

thread_local! {
    static CAPTURE: RefCell<Option<Capture>> = const { RefCell::new(None) };
}

/// Records `ask`. `None` when no test armed the capture — the render is then
/// dropped, as nothing behind a test session could draw it — and otherwise
/// whether the test holds renders back.
pub(super) fn capture(ask: &Ask) -> Option<bool> {
    CAPTURE.with_borrow_mut(|capture| {
        let capture = capture.as_mut()?;
        capture.asked.push((ask.row, ask.key));
        Some(capture.hold)
    })
}

/// Keeps a render a holding test asked for, unlanded.
pub(super) fn hold(viewer: &Viewer, rail: &Rail, ask: Ask, request: u64, blank: RenderedPage) {
    CAPTURE.with_borrow_mut(|capture| {
        if let Some(capture) = capture.as_mut() {
            capture.held.push(Held {
                viewer: viewer.clone(),
                rail: rail.clone(),
                ask,
                request,
                blank,
            });
        }
    });
}

/// Lands every held render, as the actor finishing them would — newest
/// first, the order in which a stale render could paint over a fresh one.
fn land_held() {
    let held =
        CAPTURE.with_borrow_mut(|capture| std::mem::take(&mut capture.as_mut().unwrap().held));
    for held in held.into_iter().rev() {
        land(
            &held.viewer,
            &held.rail,
            &held.ask,
            held.request,
            Ok(held.blank),
        );
    }
}

fn set_holding(hold: bool) {
    CAPTURE.with_borrow_mut(|capture| capture.as_mut().unwrap().hold = hold);
}

/// The rows asked for since the last call, in the order they were asked.
fn asked() -> Vec<usize> {
    CAPTURE.with_borrow_mut(|capture| {
        std::mem::take(&mut capture.as_mut().unwrap().asked)
            .into_iter()
            .map(|(row, _)| row)
            .collect()
    })
}

fn document_of(pages: u32) -> Document {
    Document::with_pages(
        (0..pages)
            .map(|id| {
                Page::base(
                    PageId(id),
                    id,
                    PageSize::Letter,
                    PageOrientation::Portrait,
                    pdf_document::Rotation::None,
                )
            })
            .collect(),
    )
}

/// A window on the editor showing a `pages`-page document, its rail open and
/// every row built and laid out, with the renders captured.
fn with_rail(pages: u32, test: impl FnOnce(&BuiltUi)) {
    let built = built_ui();
    let viewer = &built.viewer;
    let shape = crate::app::document::PageShape {
        width_pt: 612.0,
        height_pt: 792.0,
        turn: crate::app::state::PageTurn::at_zero(pdf_render::PageRotation::None),
    };
    let laid_out = build_pages(viewer, &vec![shape; pages as usize]);
    let mut session = model_session(document_of(pages));
    session.page_column = Some(laid_out.column);
    session.pages = laid_out.slots;
    session.page_stack = laid_out.page_stack;
    viewer.state.borrow_mut().session = Some(session);
    // Teardown runs on the unwind path too: `#[gtk::test]` cases share one
    // thread, so an armed capture left behind would swallow the next test's
    // renders.
    let _teardown = Teardown(&built);
    viewer.view_stack.set_visible_child_name(EDITOR_PAGE);
    built.window.present();
    assert!(
        wait_until(|| {
            let rows = rail(viewer).rows().len();
            rows == pages as usize && is_laid_out(viewer, rows - 1)
        }),
        "every row is built and laid out"
    );
    pump();
    // Armed only now: the passes the setup scheduled asked for renders a
    // disarmed capture dropped, so each test starts from a rail with nothing
    // painted and nothing out.
    CAPTURE.set(Some(Capture::default()));
    test(&built);
}

struct Teardown<'a>(&'a BuiltUi);

impl Drop for Teardown<'_> {
    fn drop(&mut self) {
        CAPTURE.set(None);
        self.0.viewer.state.borrow_mut().session = None;
        clear_page_widgets(&self.0.viewer);
        self.0.window.close();
    }
}

fn rail(viewer: &Viewer) -> Rail {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .unwrap()
        .page_column
        .as_ref()
        .unwrap()
        .rail
        .clone()
}

fn is_laid_out(viewer: &Viewer, row: usize) -> bool {
    rail(viewer)
        .rows()
        .get(row)
        .is_some_and(|row| row.button.height() > 0)
}

/// The rows whose picture shows a thumbnail.
fn painted(viewer: &Viewer) -> Vec<usize> {
    rail(viewer)
        .rows()
        .iter()
        .enumerate()
        .filter(|(_, row)| row.picture.paintable().is_some())
        .map(|(index, _)| index)
        .collect()
}

fn rail_scroll(viewer: &Viewer) -> ScrolledWindow {
    viewer
        .page_navigation
        .ancestor(ScrolledWindow::static_type())
        .and_downcast()
        .expect("the rail scrolls")
}

/// Scrolls the rail so `row` is at its top, and lets the layout and the
/// pass it schedules run.
fn scroll_to(viewer: &Viewer, row: usize) {
    let top = {
        let rail = rail(viewer);
        let rows = rail.rows();
        let point = rows[row]
            .button
            .compute_point(
                &viewer.page_navigation,
                &gtk::graphene::Point::new(0.0, 0.0),
            )
            .expect("the row is in the rail");
        f64::from(point.y())
    };
    rail_scroll(viewer).vadjustment().set_value(top);
    pump();
    dispatch(viewer);
}

/// Opening a document renders the rows on screen and a few beyond them,
/// never the rest of a long rail.
#[gtk::test]
fn gtk_ui_a_long_rail_renders_only_the_rows_near_its_viewport() {
    with_rail(300, |built| {
        let viewer = &built.viewer;
        dispatch(viewer);
        let first = asked();

        assert!(!first.is_empty(), "the top of the rail is rendered");
        assert!(
            first.len() <= 2 * window::MARGIN_ROWS + 8,
            "a screen and a margin, not the rail: {first:?}"
        );
        assert!(first.iter().all(|&row| row < 20), "{first:?}");
        assert_eq!(painted(viewer), {
            let mut rows = first.clone();
            rows.sort_unstable();
            rows
        });

        scroll_to(viewer, 200);
        let middle = asked();
        assert!(
            middle.iter().all(|&row| (190..215).contains(&row)),
            "{middle:?}"
        );
        assert_eq!(middle[0], 200, "the rows on screen first");
    });
}

/// Rows far from the viewport go back to their placeholder: scrolling a
/// long rail does not keep every page's thumbnail on screen.
#[gtk::test]
fn gtk_ui_rows_far_from_the_viewport_are_emptied() {
    with_rail(300, |built| {
        let viewer = &built.viewer;
        dispatch(viewer);
        assert!(painted(viewer).contains(&0));

        scroll_to(viewer, 200);

        let painted = painted(viewer);
        assert!(!painted.contains(&0), "the top rows let go: {painted:?}");
        assert!(painted.iter().all(|&row| row >= 200 - window::KEPT_ROWS));
    });
}

/// A rail that is folded away renders nothing, and renders the rows on
/// screen once it is opened again.
#[gtk::test]
fn gtk_ui_a_folded_rail_renders_nothing_until_it_opens() {
    with_rail(40, |built| {
        let viewer = &built.viewer;
        built.chrome.show_pages.set_active(false);
        assert!(wait_until(|| !viewer.page_navigation.is_mapped()));
        pump();
        dispatch(viewer);

        assert_eq!(asked(), Vec::<usize>::new(), "nothing while folded");
        assert_eq!(painted(viewer), Vec::<usize>::new());

        built.chrome.show_pages.set_active(true);
        assert!(
            wait_until(|| !painted(viewer).is_empty()),
            "opening it renders"
        );
        assert!(asked().contains(&0));
    });
}

/// A render still queued when the rail folds is taken back.
#[gtk::test]
fn gtk_ui_folding_the_rail_takes_back_its_queued_renders() {
    with_rail(40, |built| {
        let viewer = &built.viewer;
        set_holding(true);
        dispatch(viewer);
        assert!(!rail(viewer).queued_rows().is_empty());

        built.chrome.show_pages.set_active(false);
        assert!(wait_until(|| rail(viewer).queued_rows().is_empty()));
    });
}

/// A second pass over an unchanged rail asks for nothing: every row near
/// the viewport already shows its page's thumbnail.
#[gtk::test]
fn gtk_ui_an_unchanged_rail_renders_nothing_again() {
    with_rail(40, |built| {
        let viewer = &built.viewer;
        dispatch(viewer);
        assert!(!asked().is_empty());

        dispatch(viewer);
        dispatch(viewer);

        assert_eq!(asked(), Vec::<usize>::new());
    });
}

/// A content edit can change how any page looks: the reopen that shows it
/// renders the rows on screen again.
#[gtk::test]
fn gtk_ui_a_content_edit_renders_the_rail_again() {
    with_rail(40, |built| {
        let viewer = &built.viewer;
        dispatch(viewer);
        let first = asked();

        crate::app::organize::refresh_after_reopen(
            viewer,
            PreviewChange::Content,
            crate::app::organize::turn_mark(viewer),
        );
        dispatch(viewer);

        let mut again = asked();
        again.sort_unstable();
        let mut first = first;
        first.sort_unstable();
        assert_eq!(again, first);
    });
}

/// A turned page's thumbnail is rendered again; its neighbours' are not.
#[gtk::test]
fn gtk_ui_a_turned_page_renders_again_alone() {
    with_rail(40, |built| {
        let viewer = &built.viewer;
        dispatch(viewer);
        asked();

        crate::app::organize::invalidate_turned_pages(viewer, &[PageId(1)]);
        crate::app::organize::refresh_after_reopen(
            viewer,
            PreviewChange::PagesOnly,
            crate::app::organize::turn_mark(viewer),
        );
        dispatch(viewer);

        assert_eq!(asked(), vec![1]);
    });
}

/// A page moved to another row brings its thumbnail with it from the cache:
/// the rows show the pages they hold now without asking pdfium again.
#[gtk::test]
fn gtk_ui_a_moved_page_keeps_its_thumbnail_without_rendering() {
    with_rail(40, |built| {
        let viewer = &built.viewer;
        dispatch(viewer);
        asked();
        let shown = |row: usize| rail(viewer).rows()[row].shown.clone().unwrap();
        let (zero, one) = (shown(0), shown(1));

        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .unwrap()
            .backend_pages
            .swap(0, 1);
        dispatch(viewer);

        assert_eq!(asked(), Vec::<usize>::new());
        assert_eq!(shown(0).0.page, PageId(1));
        assert!(shown(0).1 == one.1, "row 0 shows page 1's pixels");
        assert!(shown(1).1 == zero.1);
    });
}

/// Another document on screen — a tab switch, a reload — empties the cache
/// its `PageId`s would collide in, and the rail renders its rows again.
#[gtk::test]
fn gtk_ui_another_document_renders_the_rail_again() {
    with_rail(40, |built| {
        let viewer = &built.viewer;
        dispatch(viewer);
        assert!(!asked().is_empty());

        crate::app::organize::document_changed(viewer);
        dispatch(viewer);

        assert!(asked().contains(&0));
    });
}

/// A render asked before a content edit and landing after it shows pixels
/// that are gone: it is neither cached nor painted, and the row is asked
/// again.
#[gtk::test]
fn gtk_ui_a_render_landing_after_an_edit_is_dropped() {
    with_rail(40, |built| {
        let viewer = &built.viewer;
        set_holding(true);
        dispatch(viewer);
        let stale = asked();
        assert!(!stale.is_empty());

        crate::app::organize::refresh_after_reopen(
            viewer,
            PreviewChange::Content,
            crate::app::organize::turn_mark(viewer),
        );
        set_holding(false);
        land_held();

        assert_eq!(
            painted(viewer),
            Vec::<usize>::new(),
            "nothing stale painted"
        );
        assert_eq!(viewer.thumbnails.len(), 0, "nothing stale cached");
        pump();
        assert!(asked().contains(&0), "the rows are asked again");
        assert!(painted(viewer).contains(&0));
    });
}

/// A render taken over by a later one for the same row does not paint.
#[gtk::test]
fn gtk_ui_a_superseded_render_does_not_paint_its_row() {
    with_rail(40, |built| {
        let viewer = &built.viewer;
        set_holding(true);
        dispatch(viewer);
        asked();
        // The page in row 0 changes while its render is out.
        viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .unwrap()
            .backend_pages
            .swap(0, 39);
        dispatch(viewer);
        assert_eq!(asked(), vec![0], "row 0 asks for the page it holds now");

        set_holding(false);
        land_held();

        let rail = rail(viewer);
        let rows = rail.rows();
        assert_eq!(rows[0].shown.as_ref().unwrap().0.page, PageId(39));
    });
}

/// A parked tab's rail lets go of its pictures and its renders.
#[gtk::test]
fn gtk_ui_a_released_rail_holds_no_pictures() {
    with_rail(40, |built| {
        let viewer = &built.viewer;
        dispatch(viewer);
        assert!(!painted(viewer).is_empty());

        rail(viewer).release();

        assert_eq!(painted(viewer), Vec::<usize>::new());
    });
}

/// Each row's thumbnail box is page-shaped before anything is rendered, and
/// takes the new shape of a page turned under it.
#[gtk::test]
fn gtk_ui_rows_are_page_shaped_before_anything_renders() {
    let built = built_ui();
    let viewer = &built.viewer;
    let portrait = crate::app::document::PageShape {
        width_pt: 612.0,
        height_pt: 792.0,
        turn: crate::app::state::PageTurn::at_zero(pdf_render::PageRotation::None),
    };
    let landscape = crate::app::document::PageShape {
        width_pt: 792.0,
        height_pt: 612.0,
        turn: crate::app::state::PageTurn::at_zero(pdf_render::PageRotation::Clockwise90),
    };
    let first = build_pages(viewer, &[portrait, portrait]);
    let size = |rail: &Rail, row: usize| rail.rows()[row].picture.size_request();
    assert_eq!(size(&first.column.rail, 1), (96, 124));

    let laid_out = crate::app::document::page_column::lay_out_pages(
        viewer,
        first.column,
        first.slots,
        &[portrait, landscape],
    );

    assert_eq!(size(&laid_out.column.rail, 1), (96, 74));
    clear_page_widgets(viewer);
    built.window.close();
}

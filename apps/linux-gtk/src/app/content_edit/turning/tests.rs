//! The rotation handle through the page's own press, drag and release.

use gtk::gdk::ModifierType;
use gtk::prelude::*;
use pdf_document::{Affine, AnnotationId, Command, PageId};
use pdf_render::{point_to_pdf, PageRotation};

use super::*;
use crate::app::content_edit::duplicate::duplicate_by;
use crate::app::content_edit::groups::{self, act::Act};
use crate::app::content_edit::locks::act::toggle as toggle_lock;
use crate::app::content_edit::test_support::Fixture;
use crate::app::content_edit::tracked::testing::{press, *};
use crate::app::content_edit::{offers, quick_actions, watermark};
use crate::app::i18n::tr;
use crate::app::layout::{set_zoom, Zoom};
use crate::app::selection::{drag_to, draw_highlights, handle_reach, press as press_page, release};
use crate::app::state::ContentInsertKind;
use crate::app::test_support::wait_until;
use crate::app::update_content_edit_controls;

/// A line of text, a picture 100 wide at (300, 100), and three squares: two
/// of them one over the other, 10 apart, and one at the page's top edge.
const PAGE: &[u8] = b"BT /F1 24 Tf 100 700 Td (Alpha) Tj ET\n\
q 100 0 0 50 300 100 cm BI /W 1 /H 1 /CS /G /BPC 8 ID \x80 EI Q\n\
0 0 1 rg 200 400 60 40 re f\n0 1 0 rg 200 450 60 40 re f\n\
1 0 0 rg 300 790 60 40 re f";
const PICTURE: (f64, f64) = (350.0, 125.0);
const LOWER: (f64, f64) = (230.0, 420.0);
const UPPER: (f64, f64) = (230.0, 470.0);
const HIGHEST: (f64, f64) = (330.0, 810.0);
const TEXT: (f64, f64) = (120.0, 708.0);

const NONE: ModifierType = ModifierType::empty();
const SHIFT: ModifierType = ModifierType::SHIFT_MASK;
const CTRL: ModifierType = ModifierType::CONTROL_MASK;

const ROTATIONS: [PageRotation; 4] = [
    PageRotation::None,
    PageRotation::Clockwise90,
    PageRotation::Clockwise180,
    PageRotation::Clockwise270,
];

fn turned_page(rotation: PageRotation) -> Fixture {
    let fixture = Fixture::opened_page(PAGE, rotation);
    fixture
        .viewer()
        .state
        .borrow_mut()
        .preview_refresh_in_flight = true;
    fixture
}

fn handle_on(viewer: &Viewer) -> Option<TurnHandle> {
    handle(viewer, &viewer.state.borrow(), 0)
}

fn seen(viewer: &Viewer) -> TurnHandle {
    handle_on(viewer).expect("a handle")
}

fn layer(viewer: &Viewer) -> gtk::Widget {
    with_session(viewer, |session| session.pages[0].highlights.clone()).upcast()
}

/// The middle of what is selected, in PDF page space and on the page's layer.
fn middles(viewer: &Viewer) -> ((f64, f64), (f64, f64)) {
    with_session(viewer, |session| {
        let (_, members) = clipboard::current_selection(session).expect("a selection");
        let bbox = multi::union(&members).expect("a box");
        let middle = (bbox.x + bbox.width / 2.0, bbox.y + bbox.height / 2.0);
        (middle, place_point(middle, session.pages[0].placement()))
    })
}

/// A drag of the handle in the making. Where it began and what it goes round
/// are kept in PDF page space: the page may be laid out at another zoom
/// before it ends, and GTK says where the pointer is on the page as it is by
/// then.
struct Turn<'a> {
    viewer: &'a Viewer,
    start: (f64, f64),
    middle: (f64, f64),
    /// How far round the pointer is, clockwise on screen.
    degrees: f64,
}

impl<'a> Turn<'a> {
    fn begin(viewer: &'a Viewer, held: ModifierType) -> Self {
        let at = seen(viewer).at;
        press_page(viewer, 0, at, held);
        let (middle, _) = middles(viewer);
        let start = with_session(viewer, |session| {
            let (x, y) = point_to_pdf(at.0, at.1, session.pages[0].placement());
            (f64::from(x), f64::from(y))
        });
        Self {
            viewer,
            start,
            middle,
            degrees: 0.0,
        }
    }

    /// Where the drag began and where the pointer is, on the page's layer as
    /// it is laid out now.
    fn on_layer(&self) -> ((f64, f64), (f64, f64)) {
        let page = with_session(self.viewer, |session| session.pages[0].placement());
        let start = place_point(self.start, page);
        let middle = place_point(self.middle, page);
        (start, geometry::turned_about(middle, start, self.degrees))
    }

    /// The pointer goes round to `degrees` from where it was pressed,
    /// clockwise on screen.
    fn to(&mut self, degrees: f64, held: ModifierType) {
        self.degrees = degrees;
        let (_, at) = self.on_layer();
        let area = layer(self.viewer);
        drag_to(self.viewer, 0, Some(&area), at, held);
    }

    /// Lets go, before the refresh the edit asks for.
    fn end(self, held: ModifierType) {
        let viewer = self.viewer;
        let (start, at) = self.on_layer();
        let offset = (at.0 - start.0, at.1 - start.1);
        release(viewer, 0, Some(&layer(viewer)), Some(start), offset, held);
        assert!(with_session(viewer, |session| session
            .rotation_drag
            .is_none()));
    }
}

fn turn_by(viewer: &Viewer, degrees: f64, held: ModifierType) {
    let mut turn = Turn::begin(viewer, NONE);
    turn.to(degrees / 2.0, held);
    turn.to(degrees, held);
    turn.end(held);
}

/// The turn of the last edit, in degrees clockwise as seen, and about what.
fn last_turn(viewer: &Viewer) -> Affine {
    match entries(viewer).last() {
        Some(Command::TransformContent { by, .. }) => *by,
        other => panic!("not a turn: {other:?}"),
    }
}

fn assert_turned(viewer: &Viewer, degrees: f64, about: (f64, f64)) {
    let (is, wanted) = (last_turn(viewer), Affine::rotation(-degrees, about));
    let far = [
        is.a - wanted.a,
        is.b - wanted.b,
        is.c - wanted.c,
        is.d - wanted.d,
        (is.e - wanted.e) / 1000.0,
        (is.f - wanted.f) / 1000.0,
    ];
    assert!(
        far.iter().all(|off| off.abs() < 1e-4),
        "{is:?} is not {wanted:?}"
    );
}

fn field(viewer: &Viewer) -> String {
    update_content_edit_controls(viewer);
    viewer.edit_panel.inspector.angle.entry.text().to_string()
}

fn reading(viewer: &Viewer) -> String {
    with_session(viewer, |session| {
        shown_on(session, 0).expect("a turn is shown").reading()
    })
}

/// Clockwise on screen turns it clockwise, whichever way the page is turned,
/// in one undo step that leaves it selected.
#[gtk::test]
fn gtk_ui_the_handle_turns_a_shape_the_way_it_is_dragged_on_any_page() {
    for rotation in ROTATIONS {
        let fixture = turned_page(rotation);
        let viewer = fixture.viewer();
        assert_eq!(handle_on(viewer), None, "nothing is selected");
        click(&fixture, LOWER);
        let handle = seen(viewer);
        let (about, middle) = middles(viewer);
        assert!((handle.at.0 - middle.0).abs() < 1e-3, "{rotation:?}");
        assert!(handle.at.1 < handle.foot.1 && handle.foot.1 < middle.1);

        turn_by(viewer, 40.0, NONE);
        assert_eq!(entries(viewer).len(), 1, "{rotation:?}");
        assert_turned(viewer, 40.0, about);
        assert!(with_session(viewer, |session| session
            .selected_path
            .is_some()));
        undo(viewer);
        assert!(entries(viewer).is_empty());
    }
}

/// At the page's top edge as seen there is no room over it.
#[gtk::test]
fn gtk_ui_at_the_top_of_the_page_the_handle_is_under_the_box_and_turns_it() {
    let fixture = turned_page(PageRotation::None);
    let viewer = fixture.viewer();
    click(&fixture, HIGHEST);
    let (about, middle) = middles(viewer);
    assert!(seen(viewer).at.1 > middle.1);
    turn_by(viewer, -30.0, NONE);
    assert_turned(viewer, -30.0, about);
}

/// What lies under the handle is not what is pressed; without a handle it
/// is, as ever.
#[gtk::test]
fn gtk_ui_the_handle_is_pressed_before_what_lies_under_it() {
    let fixture = turned_page(PageRotation::None);
    let viewer = fixture.viewer();
    click(&fixture, LOWER);
    let at = seen(viewer).at;
    let under = with_session(viewer, |session| {
        let page = session.pages[0].placement();
        let (x, y) = pdf_render::point_to_pdf(at.0, at.1, page);
        (f64::from(x), f64::from(y))
    });
    assert!(
        (under.1 - UPPER.1).abs() < 20.0,
        "{under:?} is on the other"
    );
    let lower = with_session(viewer, |session| {
        session.selected_path.as_ref().map(|held| held.item.id)
    });
    // A click there does nothing, and neither does a second one.
    click(&fixture, under);
    let held = with_session(viewer, |session| {
        session.selected_path.as_ref().map(|held| held.item.id)
    });
    assert_eq!(held, lower);
    assert!(entries(viewer).is_empty());
    turn_by(viewer, 25.0, NONE);
    assert_turned(viewer, 25.0, LOWER);
    undo(viewer);

    deselect(&fixture);
    click(&fixture, under);
    let held = with_session(viewer, |session| {
        session.selected_path.as_ref().map(|held| held.item.bbox.y)
    });
    assert_eq!(held, Some(450.0));
}

/// Where the page is so small that the two meet, the corner is pulled.
#[gtk::test]
fn gtk_ui_a_corner_has_the_say_where_it_meets_the_handle() {
    let fixture = Fixture::opened_page(b"0 0 1 rg 290 0 20 842 re f", PageRotation::None);
    let viewer = fixture.viewer();
    click(&fixture, (300.0, 400.0));
    let is_there = |viewer: &Viewer| {
        let at = seen(viewer).at;
        let page = with_session(viewer, |session| session.pages[0].placement());
        let (x, y) = pdf_render::point_to_pdf(at.0, at.1, page);
        let reach = handle_reach(viewer, 0);
        is_at(viewer, 0, (f64::from(x), f64::from(y)), reach)
    };
    assert!(is_there(viewer));
    with_session(viewer, |session| session.pages[0].budget.factor = 0.035);
    assert!(!is_there(viewer));
}

/// The picture's own angle is what is read, what Shift keeps to steps of and
/// what clings to the quarters.
#[gtk::test]
fn gtk_ui_a_picture_is_turned_to_an_angle_and_a_shape_by_one() {
    for (rotation, first) in [
        (PageRotation::None, "30"),
        (PageRotation::Clockwise90, "120"),
    ] {
        let fixture = turned_page(rotation);
        let viewer = fixture.viewer();
        click(&fixture, PICTURE);
        let mut turn = Turn::begin(viewer, NONE);
        turn.to(33.0, SHIFT);
        assert_eq!(reading(viewer), format!("{first}°"));
        turn.end(SHIFT);
        assert_eq!(field(viewer), first);
    }
    let fixture = turned_page(PageRotation::None);
    let viewer = fixture.viewer();
    click(&fixture, PICTURE);
    turn_by(viewer, 20.0, NONE);
    let mut turn = Turn::begin(viewer, NONE);
    // At 20: a step is 45 and not 20 and 30; 68.7 on is near to a quarter.
    turn.to(29.0, SHIFT);
    assert_eq!(reading(viewer), "45°");
    turn.to(29.0, NONE);
    assert_eq!(reading(viewer), "49°");
    turn.to(68.7, NONE);
    assert_eq!(reading(viewer), "90°");
    turn.end(NONE);
    assert_eq!(field(viewer), "90");
    assert_eq!(entries(viewer).len(), 2);

    click(&fixture, LOWER);
    let mut turn = Turn::begin(viewer, SHIFT);
    turn.to(29.0, SHIFT);
    assert_eq!(reading(viewer), "30°", "Shift may be held from the start");
    turn.to(-91.5, NONE);
    assert_eq!(reading(viewer), "-90°");
    turn.end(NONE);
    assert_turned(viewer, -90.0, LOWER);
    assert_eq!(field(viewer), "0");
}

#[gtk::test]
fn gtk_ui_a_click_and_a_turn_back_to_where_it_was_record_nothing() {
    let fixture = turned_page(PageRotation::None);
    let viewer = fixture.viewer();
    click(&fixture, LOWER);
    let handle = seen(viewer);
    Turn::begin(viewer, NONE).end(NONE);
    let mut turn = Turn::begin(viewer, NONE);
    // Two pixels, which is a hand not held still.
    turn.to(2.5, NONE);
    assert!(!with_session(viewer, |session| is_turning(session, 0)));
    turn.end(NONE);
    let mut turn = Turn::begin(viewer, NONE);
    turn.to(50.0, NONE);
    turn.to(1.0, NONE);
    assert_eq!(reading(viewer), "0°");
    turn.end(NONE);
    assert!(entries(viewer).is_empty());
    assert_eq!(seen(viewer), handle, "selected still");
}

/// Escape, a grab lost to something else, a tab put away: nothing is
/// recorded, by the rest of the gesture neither, and nothing stays painted.
#[gtk::test]
fn gtk_ui_a_turn_given_up_records_nothing() {
    type GiveUp = fn(&Viewer);
    let ways: [GiveUp; 4] = [
        |viewer| {
            let action = viewer
                .window()
                .and_then(|window| window.lookup_action(crate::app::escape::ACTION));
            let action = action.expect("the Escape action");
            assert!(action.is_enabled());
            action.activate(None);
        },
        |viewer| crate::app::selection::grab_lost(viewer),
        |viewer| with_session(viewer, |session| session.forget_gestures()),
        |viewer| crate::app::content_edit::set_mode(viewer, false),
    ];
    for (way, give_up) in ways.into_iter().enumerate() {
        let fixture = turned_page(PageRotation::None);
        let viewer = fixture.viewer();
        click(&fixture, LOWER);
        let mut turn = Turn::begin(viewer, NONE);
        turn.to(50.0, NONE);
        assert!(with_session(viewer, |session| is_turning(session, 0)));
        give_up(viewer);
        assert!(!with_session(viewer, |session| is_turning(session, 0)));
        if way < 2 {
            turn.to(70.0, NONE);
            assert!(!with_session(viewer, |session| is_turning(session, 0)));
            turn.end(NONE);
            assert!(handle_on(viewer).is_some(), "selected still");
        }
        assert!(entries(viewer).is_empty(), "way {way}");
    }
}

/// An undo by its key while the handle is held: the turn was of what is no
/// longer there.
#[gtk::test]
fn gtk_ui_a_turn_ends_with_the_document_it_began_in() {
    let fixture = turned_page(PageRotation::None);
    let viewer = fixture.viewer();
    click(&fixture, LOWER);
    turn_by(viewer, 20.0, NONE);
    settle(viewer);
    let mut turn = Turn::begin(viewer, NONE);
    turn.to(50.0, NONE);
    undo(viewer);
    assert!(!with_session(viewer, |session| is_turning(session, 0)));
    turn.to(60.0, NONE);
    turn.end(NONE);
    assert!(entries(viewer).is_empty());

    // The same with a checkpoint, which gives the items new ids.
    let line = Selection {
        runs: vec![run(viewer, "Alpha")],
        ..Selection::default()
    };
    duplicate_by(viewer, 0, &line, (200.0, -100.0));
    settle(viewer);
    click(&fixture, LOWER);
    let mut turn = Turn::begin(viewer, NONE);
    turn.to(50.0, NONE);
    retype_the_copy(viewer);
    assert!(!with_session(viewer, |session| is_turning(session, 0)));
    turn.end(NONE);
    let turned = |command: &Command| matches!(command, Command::TransformContent { .. });
    assert!(!entries(viewer).iter().any(turned));
}

/// A click on the picture of an opened file's page.
fn pick_the_picture(viewer: &Viewer) {
    let at = with_session(viewer, |session| {
        place_point(PICTURE, session.pages[0].placement())
    });
    press_page(viewer, 0, at, NONE);
    release(viewer, 0, None, Some(at), (0.0, 0.0), NONE);
}

/// The refresh of one turn lands in the middle of the next, which goes on.
#[gtk::test]
fn gtk_ui_a_turn_goes_on_through_the_refresh_of_the_one_before() {
    let file = open("turning", &mut document_of(PAGE));
    let viewer = &file.built.viewer;
    let said = viewer.said_log();
    pick_the_picture(viewer);
    turn_by(viewer, 30.0, NONE);
    let mut turn = Turn::begin(viewer, NONE);
    turn.to(20.0, NONE);
    assert!(wait_until(|| said.borrow().contains(&tr("rotate-done"))));
    assert!(with_session(viewer, |session| is_turning(session, 0)));
    turn.to(25.0, NONE);
    assert_eq!(reading(viewer), "55°");
    turn.end(NONE);
    assert_eq!(entries(viewer).len(), 2);
    assert_eq!(field(viewer), "55");
}

/// The page is laid out at another zoom in the middle of a turn, as when a
/// file opened before the window had a size gets its first real layout: the
/// turn is still the one the pointer makes on the page.
#[gtk::test]
fn gtk_ui_a_turn_goes_on_through_a_change_of_zoom() {
    let file = open("turning-zoom", &mut document_of(PAGE));
    let viewer = &file.built.viewer;
    set_zoom(viewer, Zoom::Custom(0.1));
    pick_the_picture(viewer);
    turn_by(viewer, 30.0, NONE);
    let before = entries(viewer).len();
    let mut turn = Turn::begin(viewer, NONE);
    turn.to(20.0, NONE);
    // A page 612 wide fitted to a view of 450.
    set_zoom(viewer, Zoom::Custom(450.0 / 612.0));
    turn.to(25.0, NONE);
    assert_eq!(reading(viewer), "55°");
    turn.end(NONE);
    assert_eq!(entries(viewer).len(), before + 1);
    assert_eq!(field(viewer), "55");
}

/// Several items and a group turn about their common middle, in one step
/// each, and stay selected; a second turn right after the first starts from
/// where that left them, before any refresh of the page.
#[gtk::test]
fn gtk_ui_several_items_and_a_group_are_turned_together_again_and_again() {
    for grouped in [false, true] {
        let fixture = turned_page(PageRotation::None);
        let viewer = fixture.viewer();
        shift_click(&fixture, PICTURE);
        shift_click(&fixture, UPPER);
        if grouped {
            press(viewer, Act::Group);
        }
        let (about, _) = middles(viewer);
        turn_by(viewer, 30.0, NONE);
        assert_turned(viewer, 30.0, about);
        let (about, _) = middles(viewer);
        turn_by(viewer, 50.0, NONE);
        assert_turned(viewer, 50.0, about);
        assert_eq!(entries(viewer).len(), 2);
        let after = held(viewer);
        assert_eq!((after.images.len(), after.paths.len()), (1, 1));
        let groups = with_session(viewer, |session| groups::partition(session, &after).len());
        assert_eq!(groups, usize::from(grouped));
        settle(viewer);
        undo(viewer);
        undo(viewer);
        assert!(entries(viewer).is_empty());
    }
}

#[gtk::test]
fn gtk_ui_what_cannot_be_turned_has_no_handle() {
    let fixture = turned_page(PageRotation::None);
    let viewer = fixture.viewer();
    click(&fixture, TEXT);
    assert!(with_session(viewer, |session| session
        .selected_text_block
        .is_some()));
    assert_eq!(handle_on(viewer), None);
    shift_click(&fixture, LOWER);
    assert_eq!(held(viewer).paths.len(), 1);
    assert_eq!(handle_on(viewer), None, "with text among it");

    deselect(&fixture);
    click(&fixture, LOWER);
    assert!(handle_on(viewer).is_some());
    toggle_lock(viewer);
    assert_eq!(handle_on(viewer), None);
    toggle_lock(viewer);
    assert!(handle_on(viewer).is_some());
    with_session(viewer, |session| {
        session.content_edit_access = crate::app::state::ContentEditAccess::Forbidden;
    });
    assert_eq!(handle_on(viewer), None);

    let fixture = crate::app::content_edit::transform::mirror_tests::stamped();
    click(&fixture, (125.0, 325.0));
    assert!(has_shape(fixture.viewer()));
    assert_eq!(handle_on(fixture.viewer()), None, "drawn more than once");
}

fn has_shape(viewer: &Viewer) -> bool {
    with_session(viewer, |session| session.selected_path.is_some())
}

/// Ctrl copies what is moved, and the handle moves nothing; a tool that is
/// armed has the press.
#[gtk::test]
fn gtk_ui_ctrl_and_an_armed_insert_keep_their_meaning() {
    let fixture = turned_page(PageRotation::None);
    let viewer = fixture.viewer();
    click(&fixture, LOWER);
    let mut turn = Turn::begin(viewer, CTRL);
    turn.to(40.0, CTRL);
    assert!(!crate::app::drag_copy::copying(viewer));
    turn.end(CTRL);
    assert_eq!(entries(viewer).len(), 1);
    assert_turned(viewer, 40.0, LOWER);
    undo(viewer);

    viewer.state.borrow_mut().content_insert_mode = Some(ContentInsertKind::Text);
    assert_eq!(handle_on(viewer), None);
}

/// The cursor over the handle, over what lies beside it and off it all.
#[gtk::test]
fn gtk_ui_the_handle_has_its_own_cursor_and_hides_what_is_under_it() {
    let fixture = turned_page(PageRotation::None);
    let viewer = fixture.viewer();
    click(&fixture, LOWER);
    let layer = layer(viewer);
    let name = || {
        let cursor = layer.cursor().and_then(|cursor| cursor.name());
        cursor.map(|name| name.to_string())
    };
    let rest = |(x, y): (f64, f64)| hover::pointer_moved(viewer, &layer, 0, x, y);
    let hovers = || with_session(viewer, |session| session.content_hover.is_some());

    rest(fixture.on_screen((UPPER.0 + 20.0, UPPER.1)));
    assert!(hovers());
    rest(seen(viewer).at);
    assert_eq!(name().as_deref(), Some("grab"));
    assert!(!hovers());
    // Still, through a drag of it that comes to nothing.
    let mut turn = Turn::begin(viewer, NONE);
    rest((300.0, 300.0));
    turn.to(40.0, NONE);
    turn.to(0.0, NONE);
    assert_eq!(name().as_deref(), Some("grab"));
    turn.end(NONE);
    rest(fixture.on_screen((UPPER.0 + 20.0, UPPER.1)));
    assert!(hovers());
    assert_eq!(name(), None);
    rest(seen(viewer).at);
    hover::pointer_left(viewer, &layer, 0);
    assert_eq!(name(), None);
    // An edit leaves no cursor behind for a handle that is elsewhere.
    rest(seen(viewer).at);
    turn_by(viewer, 90.0, NONE);
    rest((300.0, 300.0));
    assert_eq!(name(), None);
}

/// A double click on the handle does not open the text under it.
#[gtk::test]
fn gtk_ui_a_double_click_on_the_handle_opens_no_text() {
    let content = b"BT /F1 24 Tf 100 700 Td (Alpha) Tj ET\n0 0 1 rg 100 640 40 40 re f";
    let fixture = Fixture::opened_page(content, PageRotation::None);
    let viewer = fixture.viewer();
    click(&fixture, (120.0, 660.0));
    let at = seen(viewer).at;
    let page = with_session(viewer, |session| session.pages[0].placement());
    let (x, y) = pdf_render::point_to_pdf(at.0, at.1, page);
    let point = (f64::from(x), f64::from(y));
    let on_text = shown(viewer)
        .text_runs
        .iter()
        .any(|run| geometry::contains(run.bbox, point));
    assert!(on_text, "{point:?}");
    crate::app::content_edit::block::open_editor_at(viewer, 0, point);
    assert!(with_session(viewer, |session| session
        .content_editor
        .is_none()));
}

/// The pixel at `(x, y)` of the page's overlay, painted on nothing.
fn painted(viewer: &Viewer, points: &[(f64, f64)]) -> Vec<[u8; 4]> {
    let mut surface =
        cairo::ImageSurface::create(cairo::Format::ARgb32, 600, 850).expect("a surface");
    draw_highlights(
        viewer,
        0,
        &cairo::Context::new(&surface).expect("a context"),
    );
    let stride = surface.stride() as usize;
    let data = surface.data().expect("the pixels");
    points
        .iter()
        .map(|(x, y)| {
            let at = *y as usize * stride + *x as usize * 4;
            [data[at + 2], data[at + 1], data[at], data[at + 3]]
        })
        .collect()
}

/// The handle is painted where it is pressed, and turned with the outline
/// while it is dragged; what is let go of leaves nothing.
#[gtk::test]
fn gtk_ui_the_handle_is_painted_where_it_is_pressed_and_turns_with_the_outline() {
    let fixture = turned_page(PageRotation::None);
    let viewer = fixture.viewer();
    click(&fixture, LOWER);
    let at = seen(viewer).at;
    let is_blue = |pixel: [u8; 4]| pixel[3] == 255 && pixel[2] > 200 && pixel[0] < 40;
    assert!(is_blue(painted(viewer, &[at])[0]));

    let mut turn = Turn::begin(viewer, NONE);
    turn.to(90.0, NONE);
    let (_, middle) = middles(viewer);
    let aside = (middle.0 + (middle.1 - at.1), middle.1);
    // 60 by 40 on its side: its right edge is 20 from the middle.
    let edge = (middle.0 + 20.0, middle.1 + 25.0);
    let now = painted(viewer, &[at, aside, edge]);
    assert!(!is_blue(now[0]) && is_blue(now[1]), "{now:?}");
    assert!(now[2][3] > 0, "the turned outline");
    crate::app::drag_copy::cancel(viewer);
    turn.end(NONE);
    let after = painted(viewer, &[at, aside]);
    assert!(is_blue(after[0]) && after[1] == [0; 4], "{after:?}");
}

/// The page is asked when the selection changes, and not by a repaint, the
/// pointer or a drag of the handle.
#[gtk::test]
fn gtk_ui_the_handle_asks_the_page_nothing() {
    let fixture = turned_page(PageRotation::None);
    let viewer = fixture.viewer();
    click(&fixture, LOWER);
    let at = seen(viewer).at;
    // With nothing to read the page from, whoever asks it now gets no answer
    // to keep.
    let known = with_session(viewer, |session| {
        let (_, members) = clipboard::current_selection(session).expect("a selection");
        session.edit_revision += 1;
        members
    });
    assert_eq!(handle_on(viewer), None, "not known, and not asked");
    painted(viewer, &[at]);
    hover::pointer_moved(viewer, &layer(viewer), 0, at.0, at.1);
    let order = &viewer.edit_panel.inspector.order;
    assert!(!with_session(viewer, |session| order.known_to_turn(session, &known)));
    update_content_edit_controls(viewer);
    assert_eq!(seen(viewer).at, at);
}

/// The bar of quick actions, over a box too wide for it to be beside, is
/// clear of the handle.
#[gtk::test]
fn gtk_ui_the_quick_actions_leave_the_handle_free() {
    let fixture = turned_page(PageRotation::None);
    let viewer = fixture.viewer();
    click(&fixture, LOWER);
    let clear = clearance(viewer, &viewer.state.borrow(), 0);
    let whole = geometry::TURN_HANDLE_GAP_PX + geometry::TURN_HANDLE_RADIUS_PX;
    assert_eq!(clear, (whole, 0.0));
    click(&fixture, HIGHEST);
    let clear = clearance(viewer, &viewer.state.borrow(), 0);
    assert_eq!(clear, (0.0, whole));
    deselect(&fixture);
    let clear = clearance(viewer, &viewer.state.borrow(), 0);
    assert_eq!(clear, (0.0, 0.0));
}

const NOTE: AnnotationId = AnnotationId(900);

fn add_note(viewer: &Viewer) {
    with_session(viewer, |session| {
        let at = pdf_document::Rect {
            x: 40.0,
            y: 40.0,
            width: 20.0,
            height: 20.0,
        };
        let note = pdf_annotate::text_note(NOTE, PageId(0), at, "a note");
        let document = session.document_model.as_mut().expect("a model");
        document.annotations.insert(note);
    });
}

/// Asking copies the document, which a key typed in the properties must not
/// do on a large one: what is on no page's content leaves the answers as
/// they are. What is, a page moved or turned and a step back over either
/// asks again.
#[gtk::test]
fn gtk_ui_only_what_touches_the_pages_asks_them_again() {
    for select in [LOWER, PICTURE] {
        let fixture = turned_page(PageRotation::None);
        let viewer = fixture.viewer();
        add_note(viewer);
        click(&fixture, select);
        // The picture is asked for its angle too.
        let each = if select == PICTURE { 2 } else { 1 };
        let title = |text: &str| viewer.metadata.title.set_text(text);
        assert_eq!(offers::queries_of(|| title("A")), 0);
        assert_eq!(offers::queries_of(|| title("Ab")), 0);
        let lock = |on| assert!(crate::app::comments::set_locked(viewer, NOTE, on));
        assert_eq!(offers::queries_of(|| lock(true)), 0);
        assert_eq!(offers::queries_of(|| turn_by(viewer, 30.0, NONE)), each);
        assert_eq!(offers::queries_of(|| title("Abc")), 0);
        assert_eq!(
            offers::queries_of(|| assert!(handle_on(viewer).is_some())),
            0
        );
        undo(viewer);
        assert!(
            offers::queries_of(|| undo(viewer)) >= each,
            "a content edit undone"
        );
        assert!(
            offers::queries_of(|| redo(viewer)) >= each,
            "and done again"
        );
        assert_eq!(offers::queries_of(|| lock(false)), 0);
        let turn_page = || assert!(crate::app::organize::rotate_shown_page(viewer, 0, 90));
        assert_eq!(offers::queries_of(turn_page), each);
    }
}

/// Whoever records it: an answer is not carried over a content edit, nor
/// over one folded into the edit before, with a comment's edit recorded last.
#[gtk::test]
fn gtk_ui_no_answer_is_carried_over_a_content_edit() {
    use crate::app::annotations::command::command_if;

    fn apply_command(document: &mut pdf_document::Document, command: Command) {
        let mut log = std::mem::take(&mut document.pending_edits);
        assert!(log.apply(document, command));
        document.pending_edits = log;
    }

    let fixture = turned_page(PageRotation::None);
    let viewer = fixture.viewer();
    click(&fixture, LOWER);
    let item = with_session(viewer, |session| {
        let held = session.selected_path.as_ref().expect("a shape");
        held.item.clone()
    });
    let moved = |x: f64| Command::MovePath {
        item: item.clone(),
        to: pdf_document::Rect { x, ..item.bbox },
    };
    let named = |title: &str| Command::SetDocumentInfo {
        before: Default::default(),
        after: pdf_document::DocumentInfo {
            title: Some(title.to_string()),
            ..Default::default()
        },
    };
    type Record<'a> = Box<dyn FnOnce(&mut pdf_document::Document) + 'a>;
    let edits: [Record; 3] = [
        Box::new(|document| apply_command(document, moved(210.0))),
        Box::new(|document| {
            apply_command(document, moved(220.0));
            apply_command(document, named("one"));
        }),
        Box::new(|document| {
            // One step more, and the last command is still the title's.
            assert!(document.pending_edits.amend_step(1, moved(230.0)));
        }),
    ];
    for (which, record) in edits.into_iter().enumerate() {
        let asked = offers::queries_of(|| {
            assert!(command_if(viewer, |session| {
                record(session.document_model.as_mut().expect("a model"));
                Ok(Some("done".to_string()))
            }));
        });
        assert_eq!(asked, 1, "edit {which}");
    }
}

/// An edit of something else keeps the selection, and with it the handle,
/// before any refresh of the page has landed.
#[gtk::test]
fn gtk_ui_edits_of_other_things_leave_the_handle() {
    type Edit = fn(&Viewer);
    let edits: [(&str, Edit); 6] = [
        ("a comment", |viewer| {
            assert!(crate::app::comments::set_locked(viewer, NOTE, true));
        }),
        ("its undo", undo),
        ("its redo", redo),
        ("a property", |viewer| {
            viewer.metadata.title.set_text("Another title");
        }),
        ("a page turn", |viewer| {
            assert!(crate::app::organize::rotate_shown_page(viewer, 0, 90));
        }),
        ("a watermark", |viewer| {
            let options = watermark::WatermarkOptions {
                pages: vec![0],
                mark: watermark::MarkOptions::Text {
                    text: "DRAFT".to_string(),
                    font_size: 24.0,
                },
                opacity: 0.5,
                rotation_degrees: 0.0,
                layer: pdf_document::WatermarkLayer::OverContent,
            };
            watermark::add(viewer, options).expect("a watermark");
        }),
    ];
    for select in [LOWER, PICTURE] {
        let fixture = turned_page(PageRotation::None);
        let viewer = fixture.viewer();
        add_note(viewer);
        let mut lost = Vec::new();
        for (what, edit) in edits {
            click(&fixture, select);
            assert!(handle_on(viewer).is_some());
            let was = with_session(viewer, |session| session.edit_revision);
            edit(viewer);
            let now = with_session(viewer, |session| session.edit_revision);
            assert!(now > was, "{what} was recorded");
            if handle_on(viewer).is_none() {
                lost.push(what);
            }
        }
        assert!(lost.is_empty(), "no handle after {lost:?}");
    }
}

/// The bar over a box as wide as the canvas goes over the handle too.
#[gtk::test]
fn gtk_ui_the_quick_actions_are_shown_clear_of_the_handle() {
    let fixture = Fixture::opened_page(b"0 0 1 rg -300 700 1200 60 re f", PageRotation::None);
    let viewer = fixture.viewer();
    click(&fixture, (250.0, 730.0));
    let canvas = viewer.content_quick_actions.root.parent();
    let canvas = canvas.expect("the bar is on the canvas");
    assert!(wait_until(|| canvas.width() > 0 && canvas.height() > 0));
    // The box alone is wider than what there is to show it on.
    with_session(viewer, |session| {
        session.pages[0].budget.factor = f64::from(canvas.width()) / 400.0;
    });
    quick_actions::refresh(viewer);
    let root = &viewer.content_quick_actions.root;
    assert!(root.get_visible());
    let top = root.margin_top();
    root.set_margin_top(0);
    root.set_margin_start(0);
    let (_, width, _, _) = root.measure(gtk::Orientation::Horizontal, -1);
    let (_, height, _, _) = root.measure(gtk::Orientation::Vertical, width);
    let (_, y) = layer(viewer)
        .translate_coordinates(&canvas, 0.0, seen(viewer).at.1)
        .expect("on the canvas");
    let handle_top = y - geometry::TURN_HANDLE_RADIUS_PX;
    assert!(top > 0, "there is room over it");
    assert!(
        f64::from(top + height) <= handle_top,
        "{top} + {height} is over {handle_top}"
    );
}

/// A gesture GTK cancels is given up through the page's own layer.
#[gtk::test]
fn gtk_ui_a_cancelled_gesture_gives_the_turn_up() {
    let fixture = turned_page(PageRotation::None);
    let viewer = fixture.viewer();
    click(&fixture, LOWER);
    let mut turn = Turn::begin(viewer, NONE);
    turn.to(50.0, NONE);
    let layer = crate::app::selection::build_highlight_layer(viewer, 0);
    let drag = layer
        .observe_controllers()
        .into_iter()
        .filter_map(|controller| controller.ok()?.downcast::<gtk::GestureDrag>().ok())
        .next()
        .expect("the page's drag");
    drag.emit_by_name::<()>("cancel", &[&None::<gtk::gdk::EventSequence>]);
    assert!(with_session(viewer, |session| session
        .rotation_drag
        .is_none()));
    turn.end(NONE);
    assert!(entries(viewer).is_empty());
    assert!(handle_on(viewer).is_some(), "selected still");
}

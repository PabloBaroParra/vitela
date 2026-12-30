//! New text typed next to other text looks like it (#974), through the doors
//! a reader opens the box by.

use gtk::prelude::*;
use gtk::{gdk, glib, pango, Entry};
use lopdf::{dictionary, Stream};
use pdf_document::{Command, PageId, Rotation, StyledText, TextRun, TextRunLook};
use pdf_edit::TextRunStyle;
use pdf_render::{place_point, point_to_pdf, PagePlacement, PageRotation};

use super::camouflage::{as_read, lower_corner, point_as_read, EditorLook, LineMetrics, COPIES};
use super::editor::{cancel, commit, dragged_from, finish_drag, open_editor, reposition};
use super::locks::act::toggle as toggle_lock;
use super::style_toggles::{toggle, Style};
use super::test_support::Fixture;
use super::tracked::testing::{click, drag, redo, run, settle, shown, undo, with_session};
use super::{insert_text_at, resolve_click};
use crate::app::state::{ContentInsertKind, EditorField, Viewer};
use crate::app::test_fixtures::{forbid_checkpoints, saved_bytes};
use crate::app::test_support::pump_for;

/// A red word at 24, its letters 2 apart, and nothing else for a long way.
const PAGE: &[u8] = b"BT 1 0 0 rg 2 Tc /F1 24 Tf 100 700 Td (Alpha) Tj ET";
/// A line under the word.
const BELOW: (f64, f64) = (120.0, 660.0);
const NOWHERE: (f64, f64) = (120.0, 200.0);
const RED: [f64; 3] = [1.0, 0.0, 0.0];
const BLUE: [f64; 3] = [0.0, 0.0, 1.0];

fn page_of(content: &[u8], rotation: PageRotation) -> Fixture {
    let fixture = Fixture::opened_page(content, rotation);
    let viewer = fixture.viewer();
    viewer.state.borrow_mut().preview_refresh_in_flight = true;
    fixture
}

fn page() -> Fixture {
    page_of(PAGE, PageRotation::None)
}

/// A click at `point` with Insert text armed.
fn armed_click(viewer: &Viewer, point: (f64, f64)) {
    viewer.state.borrow_mut().content_insert_mode = Some(ContentInsertKind::Text);
    resolve_click(viewer, 0, point);
    viewer.state.borrow_mut().content_insert_mode = None;
}

fn the_box(viewer: &Viewer) -> Entry {
    with_session(viewer, |session| {
        let editor = session.content_editor.as_ref().expect("a box is open");
        match &editor.field {
            EditorField::Line(entry) => entry.clone(),
            EditorField::Paragraph { .. } => panic!("new text is one line"),
        }
    })
}

fn look(viewer: &Viewer) -> Option<EditorLook> {
    with_session(viewer, |session| {
        let editor = session.content_editor.as_ref().expect("a box is open");
        editor.camouflage.as_ref().map(|worn| worn.look.clone())
    })
}

fn type_at(viewer: &Viewer, point: (f64, f64), text: &str) {
    armed_click(viewer, point);
    the_box(viewer).set_text(text);
    commit(viewer);
    settle(viewer);
}

fn steps(viewer: &Viewer) -> Vec<Command> {
    with_session(viewer, |session| {
        let document = session.document_model.as_ref().expect("a model");
        document.pending_edits.entries().to_vec()
    })
}

/// The saved file opened again: the text `text` and how it is written.
fn saved(viewer: &Viewer, text: &str) -> (TextRun, TextRunStyle) {
    let bytes = with_session(viewer, |session| saved_bytes(session));
    let (file, _) = pdf_manip::open_document_from_bytes(&bytes, None).expect("the save reopens");
    let content = pdf_edit::read_page_content(file.as_lopdf(), PageId(0)).expect("it reads");
    let run = content.text_runs.into_iter().find(|run| run.text == text);
    let run = run.unwrap_or_else(|| panic!("{text} is not in the file"));
    let page = pdf_edit::page_object_id(file.as_lopdf(), PageId(0)).expect("a page");
    let style = pdf_edit::text_run_style(file.as_lopdf(), page, &run).expect("a style");
    // Bold may be one that is stroked, which its font does not say.
    let look = pdf_edit::text_run_look(file.as_lopdf(), page, &run).expect("a look");
    let bold = look.look.bold;
    (run, TextRunStyle { bold, ..style })
}

fn assert_near(left: f64, right: f64, within: f64) {
    assert!((left - right).abs() <= within, "{left} is not {right}");
}

/// The new text as shown is where and as long as the file has it.
fn assert_saved_as_shown(viewer: &Viewer, text: &str) -> TextRunStyle {
    let shown = run(viewer, text).bbox;
    let (saved, style) = saved(viewer, text);
    for (shown, saved) in [
        (shown.x, saved.bbox.x),
        (shown.y, saved.bbox.y),
        (shown.width, saved.bbox.width),
        (shown.height, saved.bbox.height),
    ] {
        assert_near(shown, saved, 1e-6);
    }
    style
}

#[gtk::test]
fn gtk_ui_both_doors_open_a_box_that_looks_like_the_text_near_it() {
    type Door = fn(&Viewer, (f64, f64));
    let page_menu: Door = |viewer, point| insert_text_at(viewer, 0, point);
    let doors: [Door; 2] = [armed_click, page_menu];
    for door in doors {
        let fixture = page();
        let viewer = fixture.viewer();
        door(viewer, BELOW);

        let look = look(viewer).expect("a look");
        assert_eq!(look.colour, RED);
        assert_near(look.size_pt, 24.0, 1e-9);
        assert_near(look.letter_spacing_pt, 2.0, 1e-9);
        assert_eq!(look.font.families[0], "Helvetica");

        the_box(viewer).set_text("Newer");
        commit(viewer);
        settle(viewer);
        assert_eq!(steps(viewer).len(), 1);
        let written = run(viewer, "Newer").bbox;
        assert_near(written.x, BELOW.0, 1e-4);
        assert_near(written.y, BELOW.1, 1e-4);
        let style = assert_saved_as_shown(viewer, "Newer");
        assert_eq!(style.fill_rgb, RED);
        assert_near(style.font_size, 24.0, 1e-9);
        assert_near(style.char_spacing, 2.0, 1e-9);

        undo(viewer);
        settle(viewer);
        assert_eq!(shown(viewer).text_runs.len(), 1);
        redo(viewer);
        settle(viewer);
        assert_saved_as_shown(viewer, "Newer");
    }
}

const TURNS: [PageRotation; 4] = [
    PageRotation::None,
    PageRotation::Clockwise90,
    PageRotation::Clockwise180,
    PageRotation::Clockwise270,
];

/// A page of 595 by 842 turned by `rotation`, with a red word at 24 that the
/// reader sees level, its line starting at `at` as they see the page.
fn turned_page(rotation: PageRotation, at: (f64, f64)) -> Fixture {
    let (matrix, turn) = match rotation {
        PageRotation::None => ("1 0 0 1", Rotation::None),
        PageRotation::Clockwise90 => ("0 1 -1 0", Rotation::Clockwise90),
        PageRotation::Clockwise180 => ("-1 0 0 -1", Rotation::Clockwise180),
        PageRotation::Clockwise270 => ("0 -1 1 0", Rotation::Clockwise270),
    };
    let (x, y) = on_the_page(at, rotation);
    let content = format!("BT 1 0 0 rg /F1 24 Tf {matrix} {x} {y} Tm (Alpha) Tj ET");
    let fixture = page_of(content.as_bytes(), rotation);
    with_session(fixture.viewer(), |session| {
        let document = session.document_model.as_mut().expect("a model");
        document.pages[0].rotation = turn;
    });
    fixture
}

/// How wide and tall the reader sees that page.
fn as_seen(rotation: PageRotation) -> (f64, f64) {
    match rotation {
        PageRotation::None | PageRotation::Clockwise180 => (595.0, 842.0),
        PageRotation::Clockwise90 | PageRotation::Clockwise270 => (842.0, 595.0),
    }
}

/// `point` as the reader sees that page, in page space.
fn on_the_page(point: (f64, f64), rotation: PageRotation) -> (f64, f64) {
    let (width, height) = as_seen(rotation);
    let page = PagePlacement {
        width_pt: width as f32,
        height_pt: height as f32,
        rotation,
        scale: 1.0,
        origin_x_pt: 0.0,
        origin_y_pt: 0.0,
    };
    let (x, y) = point_to_pdf(point.0, height - point.1, page);
    (f64::from(x), f64::from(y))
}

/// Where the line of `text` starts, below, as the reader sees the page.
fn stands_at(viewer: &Viewer, text: &str) -> (f64, f64) {
    let bbox = run(viewer, text).bbox;
    let page = with_session(viewer, |session| session.pages[0].placement());
    point_as_read(lower_corner(bbox, page.rotation), page)
}

/// Whether the box is upright, on the line that starts at `at` as the reader
/// sees the page.
fn assert_box_stands_at(viewer: &Viewer, at: (f64, f64)) {
    let look = look(viewer).expect("a look");
    let entry = the_box(viewer);
    let (page, frame) = with_session(viewer, |session| {
        let editor = session.content_editor.as_ref().expect("a box");
        (session.pages[0].placement(), editor.frame.clone())
    });
    let (xx, yx, ..) = frame.child_transform(&entry).expect("placed").to_2d();
    assert_eq!((xx, yx), (1.0, 0.0), "{:?}: upright", page.rotation);
    let metrics = LineMetrics::of(&entry.pango_context(), &look, page.scale);
    let (left, top) = place_point(at, as_read(page));
    assert_near(f64::from(frame.margin_start()), left, 1.0);
    let line = f64::from(frame.margin_top()) + metrics.ascent_px;
    assert_near(line, top - 6.0 * page.scale, 1.0);
}

/// The line typed in the box is on the line the page will have, upright to
/// the reader, on a page turned any way too, and so it is typed again.
#[gtk::test]
fn gtk_ui_the_box_stands_on_the_line_it_writes_on_turned_pages_too() {
    let at = (120.0, 360.0);
    for rotation in TURNS {
        let fixture = turned_page(rotation, (100.0, 400.0));
        let viewer = fixture.viewer();
        armed_click(viewer, on_the_page(at, rotation));
        the_box(viewer).set_text("Newer");
        assert_box_stands_at(viewer, at);
        commit(viewer);
        settle(viewer);
        assert_saved_as_shown(viewer, "Newer");

        open_editor(viewer, 0, run(viewer, "Newer"), Vec::new());
        assert_box_stands_at(viewer, at);
        the_box(viewer).set_text("Newest");
        assert_box_stands_at(viewer, at);
        commit(viewer);
        settle(viewer);
        assert_saved_as_shown(viewer, "Newest");
    }
}

/// Text of the file on a turned page opens as it always did.
#[gtk::test]
fn gtk_ui_text_of_the_file_opens_turned_with_its_page() {
    let fixture = turned_page(PageRotation::Clockwise90, (100.0, 400.0));
    let viewer = fixture.viewer();
    open_editor(viewer, 0, run(viewer, "Alpha"), Vec::new());
    let entry = the_box(viewer);
    let frame = with_session(viewer, |session| {
        session
            .content_editor
            .as_ref()
            .expect("a box")
            .frame
            .clone()
    });
    let (xx, ..) = frame.child_transform(&entry).expect("placed").to_2d();
    assert!(xx.abs() < 1e-6);
    cancel(viewer);
}

/// Pressed at the right edge, the box goes with the pointer and does not jump
/// back on the page, and it stops at the top for what is drawn of it.
#[gtk::test]
fn gtk_ui_a_box_at_the_edge_is_dragged_without_a_jump() {
    for rotation in TURNS {
        let (width, height) = as_seen(rotation);
        let pressed = (width - 15.0, 360.0);
        let fixture = turned_page(rotation, (width - 60.0, 400.0));
        let viewer = fixture.viewer();
        armed_click(viewer, on_the_page(pressed, rotation));
        let scale = with_session(viewer, |session| session.pages[0].placement().scale);

        let dragged = dragged_from(viewer).expect("a box to drag");
        let far = dragged.by(900.0 * scale, -2000.0 * scale);
        let far = point_seen(far, rotation);
        assert_near(far.0, pressed.0, 1e-3);
        assert_near(far.1, height - 24.0, 1e-3);

        let to = dragged.by(-10.0 * scale, 20.0 * scale);
        reposition(viewer, to);
        let left_at = (pressed.0 - 10.0, pressed.1 - 20.0);
        assert_box_stands_at(viewer, left_at);
        finish_drag(viewer, to);
        the_box(viewer).set_text("Newer");
        assert_box_stands_at(viewer, left_at);
        commit(viewer);
        settle(viewer);
        let stands = stands_at(viewer, "Newer");
        assert_near(stands.0, left_at.0, 1e-3);
        assert_near(stands.1, left_at.1, 1e-3);
        assert_saved_as_shown(viewer, "Newer");
    }
}

/// The corner a drag left, as the reader sees the page.
fn point_seen(left: pdf_document::Rect, rotation: PageRotation) -> (f64, f64) {
    let (width, height) = as_seen(rotation);
    let page = PagePlacement {
        width_pt: width as f32,
        height_pt: height as f32,
        rotation,
        scale: 1.0,
        origin_x_pt: 0.0,
        origin_y_pt: 0.0,
    };
    point_as_read((left.x, left.y), page)
}

/// Shows the page as a picture, dark in the points `from..to` up from its foot.
fn paint_page(viewer: &Viewer, dark: std::ops::Range<usize>) {
    let row = |y: usize| [if dark.contains(&(841 - y)) { 30u8 } else { 255 }; 595 * 4];
    let pixels: Vec<u8> = (0..842).flat_map(row).collect();
    let picture = gdk::MemoryTexture::new(
        595,
        842,
        gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from_owned(pixels),
        595 * 4,
    );
    with_session(viewer, |session| {
        session.pages[0].picture.set_paintable(Some(&picture));
    });
}

/// A white heading on a dark bar is what new text on the bar looks like, and
/// not what is typed on the paper under it.
#[gtk::test]
fn gtk_ui_text_in_the_colour_of_the_paper_is_passed_over() {
    // Plain text is in the colour the page ends in, hence the `q`.
    let bar = "q 0.1 g 0 690 595 40 re f 1 g BT /F1 24 Tf 100 700 Td (Head) Tj ET Q";
    let blue = "0 0 1 rg BT /F1 12 Tf 100 620 Td (Body) Tj ET";
    for (content, on_paper) in [(format!("{bar} {blue}"), Some(BLUE)), (bar.into(), None)] {
        let fixture = page_of(content.as_bytes(), PageRotation::None);
        let viewer = fixture.viewer();
        paint_page(viewer, 690..730);

        armed_click(viewer, (120.0, 664.0));
        assert_eq!(look(viewer).map(|look| look.colour), on_paper);
        the_box(viewer).set_text("Newer");
        commit(viewer);
        settle(viewer);
        let ink = saved(viewer, "Newer").1.fill_rgb;
        assert_eq!(ink, on_paper.unwrap_or([0.0; 3]));

        armed_click(viewer, (180.0, 700.0));
        let look = look(viewer).expect("a look");
        assert_eq!(look.colour, [1.0; 3]);
        assert!(look.background[0] < 0.2);
        cancel(viewer);
    }
}

/// A colour that cannot be read is told as black, which it need not be.
#[gtk::test]
fn gtk_ui_a_text_in_a_colour_not_known_is_looked_like_on_a_dark_page() {
    let odd = b"q /Pattern cs /P1 scn BT /F1 24 Tf 100 700 Td (Odd) Tj ET Q";
    let fixture = page_of(odd, PageRotation::None);
    let viewer = fixture.viewer();
    paint_page(viewer, 0..842);
    armed_click(viewer, BELOW);
    assert_near(look(viewer).expect("a look").size_pt, 24.0, 1e-9);
    cancel(viewer);
}

/// However many texts are looked at before one that shows, as in a heading
/// with a run for each letter.
#[gtk::test]
fn gtk_ui_the_picture_of_the_page_is_copied_once_for_a_press() {
    let letters = "(H) Tj (e) Tj (a) Tj (d) Tj (i) Tj (n) Tj (g) Tj";
    let content = format!(
        "q 1 g BT /F1 24 Tf 100 700 Td {letters} ET Q \
         q 0 0 1 rg BT /F1 24 Tf 100 730 Td (Body) Tj ET Q"
    );
    let fixture = page_of(content.as_bytes(), PageRotation::None);
    let viewer = fixture.viewer();
    paint_page(viewer, 690..720);
    let before = COPIES.get();
    armed_click(viewer, (120.0, 670.0));
    assert_eq!(look(viewer).expect("a look").colour, BLUE);
    assert_eq!(COPIES.get() - before, 1);
    cancel(viewer);
}

/// The box is in the colour of the part of the page it is left on.
#[gtk::test]
fn gtk_ui_a_dragged_box_takes_the_colour_of_the_page_where_it_is_left() {
    let fixture = page();
    let viewer = fixture.viewer();
    paint_page(viewer, 500..600);
    armed_click(viewer, BELOW);
    assert_eq!(look(viewer).expect("a look").background, [1.0; 3]);
    let scale = with_session(viewer, |session| session.pages[0].placement().scale);
    let dragged = dragged_from(viewer).expect("a box to drag");
    finish_drag(viewer, dragged.by(0.0, 120.0 * scale));
    assert!(look(viewer).expect("a look").background[0] < 0.2);
    cancel(viewer);
}

/// The font the box is drawn in is the size the page shows it at, and what is
/// typed past the box makes it wider.
#[gtk::test]
fn gtk_ui_the_box_is_drawn_at_the_size_of_the_text_and_grows() {
    let fixture = page();
    let viewer = fixture.viewer();
    armed_click(viewer, BELOW);
    let entry = the_box(viewer);
    let settled = std::time::Duration::from_millis(200);
    pump_for(settled);
    // The window may have fitted the page since, which the next letter follows.
    entry.set_text("N");
    pump_for(settled);
    let scale = with_session(viewer, |session| session.pages[0].placement().scale);
    let drawn = entry.pango_context().font_description().expect("a font");
    let drawn = f64::from(drawn.size()) / f64::from(pango::SCALE);
    assert_near(drawn, 24.0 * scale, 1.0);

    let short = entry.size_request().0;
    entry.set_text("Much longer than it was");
    assert!(entry.size_request().0 > short);
    cancel(viewer);
}

#[gtk::test]
fn gtk_ui_with_nothing_typed_nothing_is_recorded() {
    let fixture = page();
    let viewer = fixture.viewer();
    armed_click(viewer, BELOW);
    commit(viewer);
    assert!(steps(viewer).is_empty());
    with_session(viewer, |session| assert!(session.content_editor.is_none()));
}

/// Away from all text the box and what it records are what they always were.
#[gtk::test]
fn gtk_ui_with_no_text_near_the_text_is_plain() {
    let fixture = page();
    let viewer = fixture.viewer();
    armed_click(viewer, NOWHERE);
    assert_eq!(look(viewer), None);
    the_box(viewer).set_text("Newer");
    commit(viewer);
    settle(viewer);
    let steps = steps(viewer);
    assert!(
        matches!(&steps[..], [Command::InsertTextRun(run)] if run.bbox.height == 14.0),
        "{steps:?}"
    );
}

/// What the font of the text near it has no letter for is written plainly
/// where that can be; what no font has is refused, and the box stays.
#[gtk::test]
fn gtk_ui_what_no_font_can_write_is_refused_as_ever() {
    let fixture = page();
    let viewer = fixture.viewer();
    armed_click(viewer, BELOW);
    the_box(viewer).set_text("Kőszeg");
    commit(viewer);
    assert!(steps(viewer).is_empty());
    assert_eq!(the_box(viewer).text(), "Kőszeg");
    assert!(viewer.last_said().contains("cannot represent"));
}

/// A look that cannot be written: its font is gone from the page.
#[gtk::test]
fn gtk_ui_what_cannot_be_written_in_the_look_is_plain() {
    let content = [b"q ", PAGE, b" Q"].concat();
    let fixture = page_of(&content, PageRotation::None);
    let viewer = fixture.viewer();
    armed_click(viewer, BELOW);
    with_session(viewer, |session| {
        let editor = session.content_editor.as_mut().expect("a box");
        let like = editor.like.as_mut().expect("a model");
        like.run.resource_font_name = "Gone".to_string();
    });
    the_box(viewer).set_text("Newer");
    commit(viewer);
    settle(viewer);
    assert!(matches!(&steps(viewer)[..], [Command::InsertTextRun(_)]));
    assert_eq!(saved(viewer, "Newer").1.fill_rgb, [0.0; 3]);
    with_session(viewer, |session| assert!(session.content_editor.is_none()));
}

/// New text only looks at a locked one, and changes nothing of it.
#[gtk::test]
fn gtk_ui_a_locked_text_is_looked_like_too() {
    let fixture = page();
    let viewer = fixture.viewer();
    click(&fixture, (110.0, 705.0));
    toggle_lock(viewer);
    let before = run(viewer, "Alpha");
    let is_locked = || {
        with_session(viewer, |session| {
            super::locks::text_refusal(session, std::slice::from_ref(&before)).is_some()
        })
    };
    assert!(is_locked());
    type_at(viewer, BELOW, "Newer");
    assert_eq!(assert_saved_as_shown(viewer, "Newer").fill_rgb, RED);
    assert!(is_locked());
    assert_eq!(run(viewer, "Alpha"), before);
    let (alpha, style) = saved(viewer, "Alpha");
    assert_eq!(alpha.bbox, before.bbox);
    assert_eq!(style.fill_rgb, RED);
}

/// Not saved yet, it is typed again, moved, formatted, locked and deleted like
/// any text, and other new text looks like it.
#[gtk::test]
fn gtk_ui_the_new_text_is_edited_before_it_is_saved() {
    for checkpoints in [true, false] {
        let fixture = page();
        let viewer = fixture.viewer();
        if !checkpoints {
            with_session(viewer, forbid_checkpoints);
        }
        type_at(viewer, BELOW, "Newer");

        open_editor(viewer, 0, run(viewer, "Newer"), Vec::new());
        assert_eq!(look(viewer).expect("a look").colour, RED);
        the_box(viewer).set_text("Newest");
        commit(viewer);
        settle(viewer);
        assert_eq!(steps(viewer).len(), 1, "{}", viewer.last_said());
        assert_eq!(assert_saved_as_shown(viewer, "Newest").fill_rgb, RED);

        let from = run(viewer, "Newest").bbox;
        let held = (from.x + 10.0, from.y + 10.0);
        drag(&fixture, held, (held.0 + 100.0, held.1 - 60.0));
        assert_near(run(viewer, "Newest").bbox.x, from.x + 100.0, 0.5);
        assert_saved_as_shown(viewer, "Newest");

        type_at(viewer, (230.0, 560.0), "Another");
        assert_eq!(assert_saved_as_shown(viewer, "Another").fill_rgb, RED);

        let at = run(viewer, "Newest").bbox;
        click(&fixture, (at.x + 10.0, at.y + 10.0));
        toggle(viewer, Style::Bold);
        settle(viewer);
        assert!(saved(viewer, "Newest").1.bold, "{}", viewer.last_said());
    }
}

#[gtk::test]
fn gtk_ui_the_new_text_takes_a_size_a_lock_and_a_delete_before_it_is_saved() {
    let fixture = page();
    let viewer = fixture.viewer();
    type_at(viewer, BELOW, "Newer");
    let command = Command::SetTextStyle {
        texts: vec![StyledText::single(run(viewer, "Newer"))],
        family: None,
        size: Some(12.0),
        fill: Some([0.0, 0.0, 1.0]),
        letter_spacing: None,
        arrange: None,
        boxes: Vec::new(),
        word_spacings: Vec::new(),
        lines: Vec::new(),
    };
    with_session(viewer, |session| super::command::record(session, command)).expect("styled");
    settle(viewer);
    let style = assert_saved_as_shown(viewer, "Newer");
    assert_near(style.font_size, 12.0, 1e-9);
    assert_eq!(style.fill_rgb, [0.0, 0.0, 1.0]);

    let at = run(viewer, "Newer").bbox;
    let middle = (at.x + 10.0, at.y + 5.0);
    click(&fixture, middle);
    toggle_lock(viewer);
    open_editor(viewer, 0, run(viewer, "Newer"), Vec::new());
    with_session(viewer, |session| assert!(session.content_editor.is_none()));
    toggle_lock(viewer);

    let command = Command::RemoveTextRun(run(viewer, "Newer"));
    with_session(viewer, |session| super::command::record(session, command)).expect("deleted");
    settle(viewer);
    assert_eq!(shown(viewer).text_runs.len(), 1);
}

/// The weight and slant of the text near it are in the box and in the file.
#[gtk::test]
fn gtk_ui_a_bold_text_not_saved_yet_is_looked_like() {
    let fixture = page();
    let viewer = fixture.viewer();
    let plain = TextRunLook {
        bold: false,
        italic: false,
        underline: false,
        strike: false,
    };
    let command = Command::RestyleTextRun {
        item: run(viewer, "Alpha"),
        from: plain,
        to: TextRunLook {
            bold: true,
            ..plain
        },
    };
    with_session(viewer, |session| super::command::record(session, command)).expect("bold");
    settle(viewer);
    armed_click(viewer, BELOW);
    assert!(look(viewer).expect("a look").font.bold);
    the_box(viewer).set_text("Newer");
    commit(viewer);
    settle(viewer);
    assert!(assert_saved_as_shown(viewer, "Newer").bold);
}

/// Text in a composite font, whose own program is a serif. The box is in the
/// font that is written, and not in that one (#976).
#[gtk::test]
fn gtk_ui_next_to_a_composite_font_the_box_shows_the_font_it_writes() {
    let mut base = gen_fixtures::build_multi_line_page_document(&["Hello world"]);
    let object = *base.get_pages().get(&1).expect("a page");
    // Upside down and scaled, bold faked with an outline, as browsers write it.
    let content = b"q 1 0 0 -1 0 792 cm 1 0 0 rg 1 0 0 RG 2 Tr \
        BT /F0 1 Tf 24 0 0 -24 100 92 Tm <00010002> Tj ET Q";
    base.change_page_content(object, content.to_vec())
        .expect("the page takes it");
    let program = base.add_object(Stream::new(dictionary! {}, b"not a font".to_vec()));
    let descriptor = dictionary! {
        "Type" => "FontDescriptor", "FontName" => "AAAAAA+Georgia-Italic", "Flags" => 70,
        "ItalicAngle" => -13, "FontFile2" => program,
    };
    let part = dictionary! {
        "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "AAAAAA+Georgia-Italic",
        "DW" => 500, "FontDescriptor" => descriptor,
    };
    let font = dictionary! {
        "Type" => "Font", "Subtype" => "Type0", "BaseFont" => "AAAAAA+Georgia-Italic",
        "Encoding" => "Identity-H", "DescendantFonts" => vec![part.into()],
    };
    let page = base.get_dictionary_mut(object).expect("a page");
    let resources = dictionary! { "Font" => dictionary! { "F0" => font } };
    page.set("Resources", resources);
    let fixture = Fixture::opened_document(base, PageRotation::None);
    let viewer = fixture.viewer();
    viewer.state.borrow_mut().preview_refresh_in_flight = true;

    armed_click(viewer, (105.0, 670.0));
    let look = look(viewer).expect("a look");
    assert_eq!(look.colour, RED);
    assert_near(look.size_pt, 24.0, 1e-9);
    assert!(look.font.bold && look.font.italic);
    assert_eq!(look.font.families[0], "Times");

    the_box(viewer).set_text("Newer");
    commit(viewer);
    settle(viewer);
    let style = assert_saved_as_shown(viewer, "Newer");
    assert_eq!(style.base_font, "Times-BoldItalic");
    assert_eq!((style.fill_rgb, style.render_mode), (RED, 0));
    assert_near(style.font_size, 24.0, 1e-9);
    assert!(style.bold && style.italic);

    undo(viewer);
    assert!(steps(viewer).is_empty());
}

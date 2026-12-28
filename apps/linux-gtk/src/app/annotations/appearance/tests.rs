//! The card through its widgets: which rows each kind of annotation shows and
//! with what, one undo step per change, and what greys it.

use gtk::prelude::*;
use pdf_document::annotation::{DashPattern, Opacity};
use pdf_document::{
    Annotation, AnnotationId, AnnotationKind, Color, CommentMeta, FontFamily, MarkupComment,
    PageId, Rect, TextStyle,
};
use pdf_render::PageRotation;

use super::look::{Field, Look};
use super::{release_focus, AppearanceCard};
use crate::app::annotations::update_annotation_controls;
use crate::app::content_edit::test_support::Fixture;
use crate::app::i18n::{has_message, speak, tr, Language};
use crate::app::state::{AnnotationAccess, PageFrame, Tool, Viewer};
use crate::app::test_fixtures::{a_file_comment, a_highlight, saved_bytes};
use crate::app::test_support::{accessible_label_mismatch, pump_for, wait_until, FileDocument};

const BLACK: Color = Color { r: 0, g: 0, b: 0 };
const AREA: Rect = Rect {
    x: 100.0,
    y: 500.0,
    width: 100.0,
    height: 40.0,
};
const TEXT: &str = "Canción de años y más palabras";
const ID: AnnotationId = AnnotationId(1);
const TURNS: [PageRotation; 4] = [
    PageRotation::None,
    PageRotation::Clockwise90,
    PageRotation::Clockwise180,
    PageRotation::Clockwise270,
];

/// An empty A4 page shown at `rotation`, with the Annotate page's tools.
fn page_at(rotation: PageRotation) -> Fixture {
    let fixture = Fixture::opened_page(b"", rotation);
    fixture.viewer().state.borrow_mut().content_edit_mode = false;
    fixture
}

fn page() -> Fixture {
    page_at(PageRotation::None)
}

/// [`page_at`], its lower edge at y = `bottom` in page space.
fn page_from(bottom: f32, rotation: PageRotation) -> Fixture {
    let fixture = page_at(rotation);
    fixture
        .viewer()
        .state
        .borrow()
        .session
        .as_ref()
        .expect("a session")
        .pages[0]
        .set_frame(PageFrame {
            rotation,
            origin_pt: (0.0, bottom),
        });
    fixture
}

fn card(viewer: &Viewer) -> &AppearanceCard {
    &viewer.annotation_buttons.appearance
}

/// Puts `annotation` into the model, with no undo step, and selects it.
fn select(viewer: &Viewer, annotation: Annotation) {
    {
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut().expect("a session");
        session.selected_annotation = Some(annotation.id);
        let document = session.document_model.as_mut().expect("a model");
        document.annotations.remove(annotation.id);
        document.annotations.insert(annotation);
    }
    update_annotation_controls(viewer);
}

fn select_id(viewer: &Viewer, id: Option<AnnotationId>) {
    viewer
        .state
        .borrow_mut()
        .session
        .as_mut()
        .expect("a session")
        .selected_annotation = id;
    update_annotation_controls(viewer);
}

fn ink() -> Annotation {
    pdf_annotate::ink(ID, PageId(0), vec![(10.0, 20.0), (40.0, 30.0)], BLACK)
}

fn text_box_in(rect: Rect) -> Annotation {
    pdf_annotate::free_text(ID, PageId(0), rect, TEXT).expect("valid")
}

fn text_box() -> Annotation {
    text_box_in(AREA)
}

fn held(viewer: &Viewer) -> Annotation {
    let state = viewer.state.borrow();
    let document = state.session.as_ref().unwrap().document_model.as_ref();
    document.unwrap().annotations.get(ID).cloned().unwrap()
}

fn look(viewer: &Viewer) -> Look {
    Look::of(&held(viewer)).expect("a look")
}

fn text_of(annotation: &Annotation) -> (Rect, String, TextStyle) {
    match &annotation.kind {
        AnnotationKind::FreeText {
            rect,
            contents,
            style,
        } => (*rect, contents.clone(), *style),
        other => panic!("not a text box: {other:?}"),
    }
}

/// The edits in the log: what Undo would walk back.
fn steps(viewer: &Viewer) -> usize {
    let state = viewer.state.borrow();
    let document = state.session.as_ref().unwrap().document_model.as_ref();
    document.unwrap().pending_edits.undo_depth()
}

/// Types `text` into `field` and presses Enter.
fn type_into(viewer: &Viewer, field: Field, text: &str) {
    let entry = card(viewer).entry(field);
    assert!(entry.is_sensitive(), "{field:?} takes input");
    entry.set_text(text);
    entry.emit_activate();
}

fn reads(viewer: &Viewer, field: Field) -> String {
    card(viewer).entry(field).text().into()
}

/// Which of the rows are shown: opacity, width, size, line style, font.
fn rows(viewer: &Viewer) -> [bool; 5] {
    let card = card(viewer);
    [
        card.entry(Field::Opacity).get_visible(),
        card.entry(Field::Width).get_visible(),
        card.entry(Field::Size).get_visible(),
        card.dash.get_visible(),
        card.font.get_visible(),
    ]
}

fn undo(viewer: &Viewer) {
    viewer.undo_action.activate(None);
}

fn redo(viewer: &Viewer) {
    viewer.redo_action.activate(None);
}

#[gtk::test]
fn gtk_ui_each_kind_shows_the_rows_it_has() {
    let fixture = page();
    let viewer = fixture.viewer();
    assert!(!card(viewer).root.get_visible(), "nothing selected");
    let mark = [true, false, false, false, false];
    let stroke = [true, true, false, true, false];
    let text = [false, false, true, false, true];
    for (annotation, expected) in [
        (a_highlight(1, PageId(0)), mark),
        (pdf_annotate::underline(ID, PageId(0), AREA, BLACK), mark),
        (pdf_annotate::strikeout(ID, PageId(0), AREA, BLACK), mark),
        (ink(), stroke),
        (pdf_annotate::shape(ID, PageId(0), AREA, BLACK), stroke),
        (text_box(), text),
    ] {
        let kind = format!("{:?}", annotation.kind);
        select(viewer, annotation);
        assert!(card(viewer).root.get_visible(), "{kind}");
        assert_eq!(rows(viewer), expected, "{kind}");
        assert!(card(viewer).color.is_sensitive(), "{kind}");
    }
}

/// No card with nothing to say: no selection, several page items selected on
/// the Edit page, a note, and a comment the file carried.
#[gtk::test]
fn gtk_ui_there_is_no_card_for_what_has_no_look() {
    let fixture = page();
    let viewer = fixture.viewer();
    select(viewer, ink());
    assert!(card(viewer).root.get_visible());
    select_id(viewer, None);
    assert!(!card(viewer).root.get_visible());
    assert!(!card(viewer).color.is_sensitive());

    for annotation in [
        pdf_annotate::text_note(ID, PageId(0), AREA, "n"),
        a_file_comment(1, PageId(0), AREA, "Typed elsewhere"),
    ] {
        select(viewer, annotation);
        assert!(!card(viewer).root.get_visible());
    }

    {
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut().unwrap();
        session.selected_annotation = None;
        session.content_selection = Some(crate::app::state::ContentSelection {
            page_index: 0,
            members: Default::default(),
        });
    }
    update_annotation_controls(viewer);
    assert!(!card(viewer).root.get_visible());
}

#[gtk::test]
fn gtk_ui_opacity_and_width_are_typed_as_one_undo_step_each() {
    let fixture = page();
    let viewer = fixture.viewer();
    select(viewer, ink());
    for (field, was, typed) in [(Field::Opacity, "100", "35"), (Field::Width, "1", "7")] {
        let before = steps(viewer);
        assert_eq!(reads(viewer, field), was);
        type_into(viewer, field, typed);
        assert_eq!(steps(viewer), before + 1);
        assert_eq!(reads(viewer, field), typed);
        type_into(viewer, field, typed);
        assert_eq!(steps(viewer), before + 1, "the value it has is no edit");
        undo(viewer);
        assert_eq!(reads(viewer, field), was);
        redo(viewer);
        assert_eq!(reads(viewer, field), typed);
    }
    assert_eq!(look(viewer).opacity, Opacity::from_percent(35));
    assert_eq!(look(viewer).width.map(|width| width.get()), Some(7));
}

#[gtk::test]
fn gtk_ui_a_markups_opacity_is_typed_as_one_undo_step() {
    let fixture = page();
    let viewer = fixture.viewer();
    for annotation in [
        a_highlight(1, PageId(0)),
        pdf_annotate::underline(ID, PageId(0), AREA, BLACK),
        pdf_annotate::strikeout(ID, PageId(0), AREA, BLACK),
    ] {
        select(viewer, annotation.clone());
        let before = steps(viewer);
        let was = reads(viewer, Field::Opacity);
        type_into(viewer, Field::Opacity, "25");
        assert_eq!(steps(viewer), before + 1);
        assert_eq!(look(viewer).opacity, Opacity::from_percent(25));
        undo(viewer);
        assert_eq!(held(viewer), annotation);
        assert_eq!(reads(viewer, Field::Opacity), was);
        redo(viewer);
        assert_eq!(reads(viewer, Field::Opacity), "25");
    }
}

#[gtk::test]
fn gtk_ui_what_is_no_value_puts_the_field_back_and_says_why() {
    let fixture = page();
    let viewer = fixture.viewer();
    select(viewer, ink());
    for (field, typed) in [
        (Field::Opacity, "101"),
        (Field::Opacity, "much"),
        (Field::Width, "0"),
        (Field::Width, "1.5"),
    ] {
        let was = reads(viewer, field);
        type_into(viewer, field, typed);
        assert_eq!(reads(viewer, field), was, "{typed}");
        assert_eq!(viewer.last_said(), tr(field.invalid_key()));
        assert_eq!(steps(viewer), 0);
    }
}

#[gtk::test]
fn gtk_ui_a_line_style_is_picked_as_one_undo_step() {
    let fixture = page();
    let viewer = fixture.viewer();
    for annotation in [ink(), pdf_annotate::shape(ID, PageId(0), AREA, BLACK)] {
        select(viewer, annotation);
        let before = steps(viewer);
        let list = &card(viewer).dash;
        assert_eq!(list.selected(), 0);
        list.set_selected(2);
        assert_eq!(steps(viewer), before + 1);
        assert_eq!(look(viewer).dash, Some(DashPattern::Dotted));
        undo(viewer);
        assert_eq!(list.selected(), 0);
        assert_eq!(steps(viewer), before, "showing it again is no edit");
        redo(viewer);
        assert_eq!(list.selected(), 2);
    }
}

#[gtk::test]
fn gtk_ui_the_colour_button_shows_the_colour_and_a_swatch_changes_it() {
    let fixture = page();
    let viewer = fixture.viewer();
    let teal = Color {
        r: 0,
        g: 128,
        b: 128,
    };
    for annotation in [ink(), text_box()] {
        select(viewer, annotation);
        let before = held(viewer);
        let depth = steps(viewer);
        assert_eq!(card(viewer).color_text.text(), "#000000");
        crate::app::annotations::style::pick_recent_color(viewer, teal);
        assert_eq!(steps(viewer), depth + 1);
        assert_eq!(look(viewer).color, teal);
        assert_eq!(card(viewer).color_text.text(), "#008080");
        assert_eq!(card(viewer).chip_color.get(), teal);
        assert!(card(viewer).recent_colors.is_sensitive());
        undo(viewer);
        assert_eq!(held(viewer), before, "nothing but the colour changed");
        assert_eq!(card(viewer).color_text.text(), "#000000");
    }
}

/// A text box's lines run along the page's x and stack towards smaller y,
/// however the page is turned, so that is the way it grows: the first line
/// stays where it was and lines the user broke still fit. Undo takes back the
/// size and the growth at once.
#[gtk::test]
fn gtk_ui_a_larger_text_grows_its_box_under_its_last_line_at_every_turn() {
    let lines = "a\nb\nc";
    let area = Rect {
        height: 44.0,
        ..AREA
    };
    let before = pdf_annotate::free_text(ID, PageId(0), area, lines).expect("valid");
    for rotation in TURNS {
        let fixture = page_at(rotation);
        let viewer = fixture.viewer();
        select(viewer, before.clone());
        assert_eq!(reads(viewer, Field::Size), "12");
        assert_eq!(card(viewer).font.selected(), 0);

        type_into(viewer, Field::Size, "20");

        let (rect, contents, style) = text_of(&held(viewer));
        assert_eq!((contents.as_str(), style.size_pt), (lines, 20.0));
        assert_eq!(reads(viewer, Field::Size), "20", "{rotation:?}");
        assert_eq!(steps(viewer), 1, "{rotation:?}");
        assert_eq!((rect.x, rect.width), (area.x, area.width), "{rotation:?}");
        let top = |rect: Rect| rect.y + rect.height;
        assert!((top(rect) - top(area)).abs() < 1e-9, "{rotation:?}");
        assert!(rect.height > area.height, "{rotation:?}");
        let laid_out =
            pdf_annotate::layout_free_text(lines, &style, rect.width, rect.height).unwrap();
        assert_eq!(laid_out.lines.len(), 3);
        assert!(!laid_out.overflow, "{rotation:?}");

        undo(viewer);
        assert_eq!(held(viewer), before);
        assert_eq!(reads(viewer, Field::Size), "12");
        redo(viewer);
        assert_eq!(text_of(&held(viewer)).0, rect);
    }
}

/// Typing and resizing may leave text running past its box. Making that text
/// smaller is no reason to refuse or to resize, near the page's edge or not.
#[gtk::test]
fn gtk_ui_an_overflowing_text_can_always_be_made_smaller() {
    let fixture = page();
    let viewer = fixture.viewer();
    for y in [1.0, 500.0] {
        let tight = Rect {
            y,
            height: 18.0,
            ..AREA
        };
        select(viewer, text_box_in(tight));
        let before = steps(viewer);
        type_into(viewer, Field::Size, "11");
        let (rect, _, style) = text_of(&held(viewer));
        assert_eq!((rect, style.size_pt), (tight, 11.0));
        assert_eq!(steps(viewer), before + 1);
    }
}

#[gtk::test]
fn gtk_ui_a_wider_family_is_picked_and_grows_the_box() {
    let fixture = page();
    let viewer = fixture.viewer();
    select(viewer, text_box());
    card(viewer).font.set_selected(2);
    let (rect, contents, style) = text_of(&held(viewer));
    assert_eq!((contents.as_str(), style.font), (TEXT, FontFamily::Courier));
    assert!(rect.height > AREA.height);
    assert_eq!(rect.y + rect.height, AREA.y + AREA.height);
    assert_eq!(steps(viewer), 1);
    undo(viewer);
    assert_eq!(card(viewer).font.selected(), 0);
    assert_eq!(held(viewer), text_box());
    redo(viewer);
    assert_eq!(card(viewer).font.selected(), 2);
}

/// At the page's lower edge there is nowhere to grow, however the page is
/// turned: the size and the family are refused, and everything reads as it
/// was.
#[gtk::test]
fn gtk_ui_a_text_with_no_room_to_grow_is_refused_whole() {
    let low = Rect { y: 1.0, ..AREA };
    for rotation in TURNS {
        let fixture = page_at(rotation);
        let viewer = fixture.viewer();
        select(viewer, text_box_in(low));

        type_into(viewer, Field::Size, "24");
        assert_eq!(viewer.last_said(), tr("annotate-appearance-text-no-room"));
        assert_eq!(reads(viewer, Field::Size), "12", "{rotation:?}");
        viewer.info("");
        card(viewer).font.set_selected(2);
        assert_eq!(viewer.last_said(), tr("annotate-appearance-text-no-room"));
        assert_eq!(card(viewer).font.selected(), 0, "{rotation:?}");

        assert_eq!(held(viewer), text_box_in(low));
        assert_eq!(steps(viewer), 0);

        type_into(viewer, Field::Size, "9,5");
        assert_eq!(text_of(&held(viewer)).2.size_pt, 9.5, "smaller fits");
        assert_eq!(text_of(&held(viewer)).0, low, "and keeps the box");
    }
}

/// A page need not start at y = 0: its `/CropBox` or `/MediaBox` may put the
/// lower edge above that, and a box must not grow past it out of sight.
#[gtk::test]
fn gtk_ui_a_text_box_does_not_grow_off_a_page_that_starts_above_zero() {
    let low = Rect { y: 201.0, ..AREA };
    for rotation in TURNS {
        let fixture = page_from(200.0, rotation);
        let viewer = fixture.viewer();
        select(viewer, text_box_in(low));
        type_into(viewer, Field::Size, "24");
        assert_eq!(held(viewer), text_box_in(low), "{rotation:?}");
        assert_eq!(viewer.last_said(), tr("annotate-appearance-text-no-room"));
        assert_eq!(steps(viewer), 0, "{rotation:?}");
    }
}

/// And a page that starts below 0 has room there, down to its own edge.
#[gtk::test]
fn gtk_ui_a_text_box_grows_below_zero_on_a_page_that_starts_there() {
    let at = |y: f64| text_box_in(Rect { y, ..AREA });
    for rotation in TURNS {
        let fixture = page_from(-300.0, rotation);
        let viewer = fixture.viewer();
        for y in [1.0, -150.0] {
            select(viewer, at(y));
            let before = steps(viewer);
            type_into(viewer, Field::Size, "24");
            let (rect, _, style) = text_of(&held(viewer));
            assert_eq!(style.size_pt, 24.0, "{rotation:?}, y {y}");
            assert!(rect.y < y && rect.y >= -300.0, "{rotation:?}, y {y}");
            assert_eq!(steps(viewer), before + 1, "{rotation:?}, y {y}");
        }

        let before = steps(viewer);
        select(viewer, at(-299.0));
        type_into(viewer, Field::Size, "24");
        assert_eq!(held(viewer), at(-299.0), "{rotation:?}");
        assert_eq!(viewer.last_said(), tr("annotate-appearance-text-no-room"));
        assert_eq!(steps(viewer), before, "{rotation:?}");
    }
}

/// A locked comment and a document that takes no comments: the values can be
/// read, nothing can be changed, and the card says why.
#[gtk::test]
fn gtk_ui_a_lock_and_a_forbidding_document_grey_the_card_with_the_reason() {
    let fixture = page();
    let viewer = fixture.viewer();
    let mut locked = a_highlight(1, PageId(0));
    if let AnnotationKind::Highlight { comment, .. } = &mut locked.kind {
        *comment = Some(MarkupComment {
            contents: "why?".to_owned(),
            meta: CommentMeta {
                locked: true,
                ..Default::default()
            },
        });
    }
    let greyed = |reason: &str| {
        let card = card(viewer);
        assert!(card.root.get_visible());
        assert!(card.refusal.get_visible());
        assert_eq!(card.refusal.text(), reason);
        let controls: [&gtk::Widget; 6] = [
            card.color.upcast_ref(),
            card.entry(Field::Opacity).upcast_ref(),
            card.entry(Field::Width).upcast_ref(),
            card.entry(Field::Size).upcast_ref(),
            card.dash.upcast_ref(),
            card.font.upcast_ref(),
        ];
        for control in controls.into_iter().filter(|control| control.get_visible()) {
            assert!(!control.is_sensitive());
            let tooltip = control.tooltip_text().unwrap_or_default();
            assert!(tooltip.ends_with(reason), "{tooltip}");
        }
    };
    select(viewer, locked);
    greyed(&tr("annotate-comment-locked-change"));
    assert_eq!(reads(viewer, Field::Opacity), "100");

    viewer
        .state
        .borrow_mut()
        .session
        .as_mut()
        .unwrap()
        .annotation_access = AnnotationAccess::Forbidden;
    let forbidden = AnnotationAccess::Forbidden.refusal().unwrap();
    for annotation in [ink(), text_box(), a_highlight(1, PageId(0))] {
        select(viewer, annotation);
        greyed(&forbidden);
    }
    select(viewer, text_box());
    assert_eq!(reads(viewer, Field::Size), "12");

    viewer
        .state
        .borrow_mut()
        .session
        .as_mut()
        .unwrap()
        .annotation_access = AnnotationAccess::Allowed;
    update_annotation_controls(viewer);
    assert!(!card(viewer).refusal.get_visible());
    assert!(card(viewer).entry(Field::Size).is_sensitive());
}

/// What is half typed survives a refresh about the same annotation, and is
/// dropped, never applied, once the selection moves on.
#[gtk::test]
fn gtk_ui_half_typed_text_never_lands_on_another_annotation() {
    let fixture = page();
    let viewer = fixture.viewer();
    select(viewer, ink());
    let entry = card(viewer).entry(Field::Width);
    entry.set_text("9");
    update_annotation_controls(viewer);
    assert_eq!(entry.text(), "9");

    let mut other = ink();
    other.id = AnnotationId(2);
    select(viewer, other);
    assert_eq!(entry.text(), "1");
    entry.emit_activate();
    assert_eq!(steps(viewer), 0);

    // The selection moves with no refresh in between.
    entry.set_text("9");
    viewer
        .state
        .borrow_mut()
        .session
        .as_mut()
        .unwrap()
        .selected_annotation = Some(ID);
    entry.emit_activate();
    assert_eq!(steps(viewer), 0);
    assert_eq!(entry.text(), "1");
}

/// Leaving the field commits it, once, and hiding the card does not hand the
/// focus on or move the canvas.
#[gtk::test]
fn gtk_ui_leaving_a_field_commits_and_the_card_takes_no_focus() {
    let fixture = page();
    let viewer = fixture.viewer();
    let window = &fixture.built.window;
    let focus = || gtk::prelude::GtkWindowExt::focus(window);
    let before = focus();
    select(viewer, ink());
    pump_for(std::time::Duration::from_millis(50));
    assert_eq!(focus(), before, "showing the card leaves the focus alone");

    let entry = card(viewer).entry(Field::Width);
    assert!(entry.grab_focus());
    entry.set_text("4");
    gtk::prelude::RootExt::set_focus(window, None::<&gtk::Widget>);
    assert!(
        wait_until(|| steps(viewer) == 1),
        "the focus leaving commits"
    );
    assert_eq!(look(viewer).width.map(|width| width.get()), Some(4));

    assert!(entry.grab_focus());
    let scrolled = || {
        (
            viewer.scroll.hadjustment().value(),
            viewer.scroll.vadjustment().value(),
        )
    };
    let at = scrolled();
    select_id(viewer, None);
    pump_for(std::time::Duration::from_millis(300));
    assert_eq!(focus(), None, "not handed to the next widget");
    assert_eq!(scrolled(), at);
    assert_eq!(steps(viewer), 1);
    release_focus(card(viewer).root.upcast_ref());
}

/// The drawing presets and the card never show the same thing twice: the
/// menus are away while the card is up, unless a tool is armed to draw with.
#[gtk::test]
fn gtk_ui_the_drawing_menus_step_aside_for_the_card() {
    let fixture = page();
    let viewer = fixture.viewer();
    let buttons = &viewer.annotation_buttons;
    let away = || {
        [&buttons.stroke_width, &buttons.opacity, &buttons.dash]
            .map(|menu| !menu.parent().expect("a place on the row").get_visible())
    };
    update_annotation_controls(viewer);
    assert_eq!(away(), [false; 3]);
    select(viewer, ink());
    assert_eq!(away(), [true; 3]);

    let (_, tool) = buttons
        .create
        .iter()
        .find(|(tool, _)| *tool == Tool::Shape)
        .unwrap();
    tool.set_active(true);
    assert_eq!(away(), [false; 3]);
    assert!(buttons.stroke_width.is_sensitive());
    assert_eq!(
        buttons.stroke_width.label().as_deref(),
        Some("Stroke width: 1 pt")
    );
    type_into(viewer, Field::Width, "6");
    assert_eq!(look(viewer).width.map(|width| width.get()), Some(6));
    assert_eq!(
        viewer.state.borrow().drawing_styles.shape.width_pt.get(),
        1,
        "the card never changes what is drawn next"
    );
    tool.set_active(false);
    assert_eq!(away(), [true; 3]);
    select_id(viewer, None);
    assert_eq!(away(), [false; 3]);
}

#[gtk::test]
fn gtk_ui_the_card_speaks_spanish_and_names_its_controls() {
    let _spanish = speak(Language::Spanish);
    let fixture = page();
    let viewer = fixture.viewer();
    select(viewer, text_box());
    type_into(viewer, Field::Size, "10,5");
    assert_eq!(reads(viewer, Field::Size), "10,5");
    let card = card(viewer);
    assert_eq!(card.color_caption.text(), "Color del texto");
    for (control, name) in [
        (
            card.color.upcast_ref::<gtk::Widget>(),
            "Color del texto: #000000",
        ),
        (
            card.entry(Field::Size).upcast_ref(),
            "Tamaño del texto, en puntos",
        ),
        (card.font.upcast_ref(), "Fuente"),
    ] {
        assert_eq!(accessible_label_mismatch(control, name), None);
    }
    type_into(viewer, Field::Size, "3");
    assert!(viewer.last_said().starts_with("El tamaño del texto"));
}

#[test]
fn every_message_of_the_card_exists_in_both_languages() {
    let keys = Field::ALL
        .into_iter()
        .flat_map(|field| [field.caption_key(), field.name_key(), field.invalid_key()])
        .chain([
            "annotate-appearance-title",
            "annotate-appearance-color",
            "annotate-appearance-text-color",
            "annotate-appearance-color-name",
            "annotate-appearance-font",
            "annotate-appearance-text-no-room",
            "annotate-drawing-style-tooltip",
        ]);
    for key in keys {
        for language in [Language::English, Language::Spanish] {
            assert!(has_message(language, key), "{key} in {language:?}");
        }
    }
}

/// The panel can be as narrow with the card as without it, in both languages.
#[gtk::test]
fn gtk_ui_the_card_does_not_widen_the_panel() {
    for language in [Language::English, Language::Spanish] {
        let _language = speak(language);
        let fixture = page();
        let viewer = fixture.viewer();
        let panel = card(viewer).root.parent().expect("on the Annotate page");
        let least = || panel.measure(gtk::Orientation::Horizontal, -1).0;
        select_id(viewer, None);
        let without = least();
        for annotation in [ink(), text_box()] {
            select(viewer, annotation);
            assert!(card(viewer).root.get_visible());
            assert!(least() <= without, "{language:?}: {} > {without}", least());
        }
    }
}

/// Each document's own selection is on the card, whatever tab is in front.
#[gtk::test]
fn gtk_ui_the_card_follows_the_tab_in_front() {
    let files = FileDocument::new("appearance-tabs");
    let viewer = &files.built.viewer;
    files.open_file();
    let mut thick = ink();
    if let AnnotationKind::Ink { width_pt, .. } = &mut thick.kind {
        *width_pt = std::num::NonZeroU8::new(5).unwrap();
    }
    select(viewer, thick);
    let second = files.folder.join("second.pdf");
    std::fs::write(&second, crate::app::document::SAMPLE_PDF).unwrap();
    files.open(crate::app::state::DocumentSource::File(second));
    assert!(!card(viewer).root.get_visible(), "nothing selected here");
    select(viewer, ink());
    card(viewer).entry(Field::Width).set_text("9");

    crate::app::tabs::switch_to(viewer, 0);
    assert_eq!(reads(viewer, Field::Width), "5");
    crate::app::tabs::switch_to(viewer, 1);
    assert_eq!(reads(viewer, Field::Width), "1", "half typed is dropped");
    assert_eq!(steps(viewer), 0);
}

/// What the card shows, what the canvas paints and what the saved file holds
/// are the same text: same family, size, colour, lines and box.
#[gtk::test]
fn gtk_ui_a_restyled_text_box_is_saved_as_it_is_shown() {
    let fixture = page();
    let viewer = fixture.viewer();
    select(viewer, text_box());
    card(viewer).font.set_selected(1);
    type_into(viewer, Field::Size, "20");
    let red = Color { r: 255, g: 0, b: 0 };
    crate::app::annotations::style::pick_recent_color(viewer, red);
    let annotation = held(viewer);
    let (rect, _, _) = text_of(&annotation);
    let drawn: Vec<String> = crate::app::freetext_overlay::drawn_text(&annotation, 1.0)
        .expect("the canvas paints it")
        .lines
        .into_iter()
        .map(|line| line.text)
        .collect();
    assert!(drawn.concat().contains("ó"), "{drawn:?}");

    let bytes = saved_bytes(viewer.state.borrow().session.as_ref().unwrap());
    let (reopened, _) = pdf_manip::open_document_from_bytes(&bytes, None).expect("reopens");
    let file = reopened.as_lopdf();
    let saved = file
        .objects
        .values()
        .filter_map(|object| object.as_dict().ok())
        .find(|dict| dict.get(b"Subtype").and_then(|name| name.as_name()).ok() == Some(b"FreeText"))
        .expect("the text box");
    assert_eq!(
        saved.get(b"DA").unwrap().as_str().unwrap(),
        b"1 0 0 rg /TiRo 20 Tf"
    );
    let corners: Vec<f64> = saved
        .get(b"Rect")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|number| f64::from(number.as_float().unwrap()))
        .collect();
    for (corner, expected) in
        corners
            .iter()
            .zip([rect.x, rect.y, rect.x + rect.width, rect.y + rect.height])
    {
        assert!((corner - expected).abs() < 1e-2, "{corners:?} {rect:?}");
    }
    let form = saved
        .get(b"AP")
        .unwrap()
        .as_dict()
        .unwrap()
        .get(b"N")
        .unwrap();
    let form = file
        .get_object(form.as_reference().unwrap())
        .unwrap()
        .as_stream()
        .unwrap();
    let content = form.get_plain_content().unwrap();
    let painted: Vec<String> = lopdf::content::Content::decode(&content)
        .unwrap()
        .operations
        .iter()
        .filter(|operation| operation.operator == "Tj")
        .map(|operation| {
            let bytes = operation.operands[0].as_str().unwrap();
            bytes.iter().map(|byte| char::from(*byte)).collect()
        })
        .collect();
    assert_eq!(painted, drawn, "the same lines, accents included");

    // Reopened, it is a comment the file carries, drawn by its own
    // appearance: selected again, it has no card.
    let document = pdf_save::document_from_lopdf(&reopened, None).expect("reads");
    assert!(document
        .annotations
        .iter()
        .all(|annotation| Look::of(annotation).is_none()));
}

/// Tab goes down the card, row by row.
#[gtk::test]
fn gtk_ui_tab_walks_the_card_from_top_to_bottom() {
    let fixture = page();
    let viewer = fixture.viewer();
    select(viewer, ink());
    let card = card(viewer);
    pump_for(std::time::Duration::from_millis(50));
    let window = &fixture.built.window;
    let stops: [&gtk::Widget; 4] = [
        card.color.upcast_ref(),
        card.entry(Field::Opacity).upcast_ref(),
        card.entry(Field::Width).upcast_ref(),
        card.dash.upcast_ref(),
    ];
    assert!(card.color.grab_focus());
    for (index, stop) in stops.into_iter().enumerate() {
        if index > 0 {
            assert!(card.root.child_focus(gtk::DirectionType::TabForward));
        }
        let focus = gtk::prelude::GtkWindowExt::focus(window).expect("a focus");
        assert!(
            focus == *stop || focus.is_ancestor(stop),
            "stop {index} is {focus:?}"
        );
    }
}

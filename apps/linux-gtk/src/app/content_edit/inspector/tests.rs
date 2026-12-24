//! The editable fields (#884), through the widgets: a typed value is the
//! same edit a drag records, one undo step, and anything the page cannot
//! take puts the field back.

use gtk::prelude::*;
use pdf_document::{Command, PageContent, PageId, Rect};
use pdf_render::PageRotation;

use super::frame::{self, Field};
use crate::app::content_edit::test_support::Fixture;
use crate::app::i18n::{coordinate, speak, Language};
use crate::app::measure_unit::MeasureUnit;
use crate::app::state::{
    ContentEditAccess, ContentSelection, DocumentSession, SelectedImage, SelectedPath, Viewer,
};
use crate::app::update_content_edit_controls;

/// The page as the canvas shows it, pending edits layered on.
fn shown(viewer: &Viewer) -> PageContent {
    let state = viewer.state.borrow();
    let session = state.session.as_ref().expect("a session");
    let backing = session.save_backing.as_ref().expect("a backing");
    pdf_save::read_pending_page_content_of(
        session.document_model.as_ref().expect("a model"),
        PageId(0),
        &backing.base,
        pdf_save::ImportedSources::none(),
    )
    .expect("the page reads")
}

fn entries(viewer: &Viewer) -> Vec<Command> {
    let state = viewer.state.borrow();
    state
        .session
        .as_ref()
        .expect("a session")
        .document_model
        .as_ref()
        .expect("a model")
        .pending_edits
        .entries()
        .to_vec()
}

/// The one queued edit.
fn only(viewer: &Viewer) -> Command {
    let queued = entries(viewer);
    assert_eq!(queued.len(), 1, "{queued:?} {:?}", viewer.last_said());
    queued.into_iter().next().unwrap()
}

fn with_session(viewer: &Viewer, edit: impl FnOnce(&mut DocumentSession)) {
    {
        let mut state = viewer.state.borrow_mut();
        edit(state.session.as_mut().expect("a session"));
    }
    update_content_edit_controls(viewer);
}

fn select_image(viewer: &Viewer) -> Rect {
    let image = shown(viewer).images.remove(0);
    let bbox = image.bbox;
    with_session(viewer, |session| {
        session.selected_image = Some(SelectedImage {
            page_index: 0,
            item: image,
        });
    });
    bbox
}

fn select_shape(viewer: &Viewer) -> Rect {
    let path = shown(viewer).paths.remove(0);
    let bbox = path.bbox;
    with_session(viewer, |session| {
        session.selected_path = Some(SelectedPath {
            page_index: 0,
            item: path,
        });
    });
    bbox
}

/// Types `text` into `field` and presses Enter.
fn type_into(viewer: &Viewer, field: Field, text: &str) {
    let entry = viewer.edit_panel.inspector.field(field);
    assert!(entry.is_sensitive(), "{field:?} takes input");
    entry.set_text(text);
    entry.emit_activate();
}

fn text_of(viewer: &Viewer, field: Field) -> String {
    viewer.edit_panel.inspector.field(field).text().into()
}

/// What `field` reads for the PDF-space `rect` on page 0, in `unit`.
fn reading(viewer: &Viewer, rect: Rect, field: Field, unit: MeasureUnit) -> String {
    let placement = viewer
        .state
        .borrow()
        .session
        .as_ref()
        .expect("a session")
        .pages[0]
        .placement();
    coordinate(unit, field.of(frame::shown(rect, placement)))
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 0.05, "{a} vs {b}");
}

/// What a preview refresh leaves behind: the pages parsed afresh and the
/// selected block dropped — then its tail, as `write::preview` runs it.
fn land_refresh(viewer: &Viewer) {
    {
        let mut state = viewer.state.borrow_mut();
        state.preview_refresh_in_flight = false;
        let session = state.session.as_mut().expect("a session");
        for page in &mut session.pages {
            page.content = None;
        }
        session.selected_text_block = None;
    }
    crate::app::content_edit::reload_after_refresh(viewer);
}

fn undo(viewer: &Viewer) {
    crate::app::annotations::update_annotation_controls(viewer);
    assert!(viewer.undo_action.is_enabled(), "there is a step to undo");
    viewer.undo_action.activate(None);
}

#[gtk::test]
fn gtk_ui_typed_x_and_y_move_the_image_as_one_undo_step_each() {
    let fixture = Fixture::opened_image_page();
    let viewer = fixture.viewer();
    let from = select_image(viewer);
    assert!(viewer.edit_panel.inspector.geometry.get_visible());
    for field in Field::ALL {
        assert_eq!(
            text_of(viewer, field),
            reading(viewer, from, field, MeasureUnit::Mm),
            "{field:?}"
        );
    }

    // Ten millimetres right of where it reads, from the top-left corner.
    let left = frame::parse_length(&text_of(viewer, Field::X)).unwrap() + 10.0;
    type_into(viewer, Field::X, &format!("{left}"));

    let Command::MoveImage { to, .. } = only(viewer) else {
        panic!("one move: {:?}", viewer.last_said());
    };
    let placement = viewer.state.borrow().session.as_ref().unwrap().pages[0].placement();
    close(
        frame::shown(to, placement).left,
        MeasureUnit::Mm.to_points(left),
    );
    assert_eq!(
        (to.y, to.width, to.height),
        (from.y, from.width, from.height)
    );
    assert_eq!(
        text_of(viewer, Field::X),
        coordinate(MeasureUnit::Mm, MeasureUnit::Mm.to_points(left))
    );

    undo(viewer);

    assert!(entries(viewer).is_empty(), "one step took the move back");
    assert_eq!(shown(viewer).images[0].bbox, from);
    assert_eq!(
        text_of(viewer, Field::X),
        reading(viewer, from, Field::X, MeasureUnit::Mm),
        "the fields follow the undo"
    );
}

/// A drag lands, and the fields read the box where it landed.
#[gtk::test]
fn gtk_ui_the_fields_follow_a_canvas_drag() {
    let fixture = Fixture::opened_image_page();
    let viewer = fixture.viewer();
    let from = select_image(viewer);
    let item = shown(viewer).images.remove(0);
    {
        let mut state = viewer.state.borrow_mut();
        state.session.as_mut().unwrap().image_drag = Some(crate::app::state::ImageDrag {
            page_index: 0,
            item,
            mode: crate::app::state::AnnotationDragMode::Move,
            origin: (from.x + 1.0, from.y + 1.0),
            current: (from.x + 31.0, from.y - 19.0),
            oblique: false,
        });
    }
    assert!(crate::app::content_edit::image::finish_image_drag(viewer));
    let moved = Rect {
        x: from.x + 30.0,
        y: from.y - 20.0,
        ..from
    };
    for field in Field::ALL {
        assert_eq!(
            text_of(viewer, field),
            reading(viewer, moved, field, MeasureUnit::Mm)
        );
    }
}

#[gtk::test]
fn gtk_ui_a_locked_image_keeps_its_proportions_and_its_top_left_corner() {
    let fixture = Fixture::opened_image_page();
    let viewer = fixture.viewer();
    let from = select_image(viewer);
    let lock = &viewer.edit_panel.inspector.lock;
    assert!(lock.is_sensitive());
    assert!(lock.is_active(), "an image starts locked");

    type_into(viewer, Field::Width, "100");

    let Command::ResizeImage { to, .. } = only(viewer) else {
        panic!("one resize: {:?}", viewer.last_said());
    };
    let wide = MeasureUnit::Mm.to_points(100.0);
    close(to.width, wide);
    close(to.height, from.height * wide / from.width);
    // Upright, the displayed top-left corner is the PDF top-left one.
    close(to.x, from.x);
    close(to.y + to.height, from.y + from.height);
}

#[gtk::test]
fn gtk_ui_an_unlocked_shape_reshapes_one_side_and_the_lock_links_them() {
    let fixture = Fixture::opened_shape_page(PageRotation::None);
    let viewer = fixture.viewer();
    let from = select_shape(viewer);
    let lock = &viewer.edit_panel.inspector.lock;
    assert!(!lock.is_active(), "a shape starts unlocked");

    type_into(viewer, Field::Width, "50");

    let Command::ResizePath { to, .. } = only(viewer) else {
        panic!("one reshape: {:?}", viewer.last_said());
    };
    close(to.width, MeasureUnit::Mm.to_points(50.0));
    assert_eq!(to.height, from.height);
    let after = to;

    lock.set_active(true);
    type_into(viewer, Field::Height, "30");

    let shape = shown(viewer).paths.remove(0).bbox;
    let tall = MeasureUnit::Mm.to_points(30.0);
    close(shape.height, tall);
    close(shape.width, after.width * tall / after.height);
}

#[gtk::test]
fn gtk_ui_input_the_page_cannot_take_puts_the_field_back() {
    let fixture = Fixture::opened_shape_page(PageRotation::None);
    let viewer = fixture.viewer();
    let from = select_shape(viewer);
    for (field, text) in [
        (Field::X, "abc"),
        (Field::X, ""),
        (Field::X, "5000"),
        (Field::Y, "-900"),
        (Field::Width, "0"),
        (Field::Width, "-12"),
        (Field::Height, "1,2.3"),
    ] {
        let before = text_of(viewer, field);
        type_into(viewer, field, text);
        assert_eq!(text_of(viewer, field), before, "{field:?} = {text:?}");
        assert!(entries(viewer).is_empty(), "{field:?} = {text:?} recorded");
    }
    // A value retyped as it reads moves nothing.
    let x = text_of(viewer, Field::X);
    type_into(viewer, Field::X, &format!(" {x} "));
    assert!(entries(viewer).is_empty());
    assert_eq!(shown(viewer).paths[0].bbox, from);
}

#[gtk::test]
fn gtk_ui_the_fields_read_and_take_the_chosen_unit_and_comma() {
    let _language = speak(Language::Spanish);
    let fixture = Fixture::opened_shape_page(PageRotation::None);
    let viewer = fixture.viewer();
    let from = select_shape(viewer);
    viewer.page_grid.set_unit(MeasureUnit::In);
    assert_eq!(
        text_of(viewer, Field::Width),
        reading(viewer, from, Field::Width, MeasureUnit::In)
    );
    assert!(text_of(viewer, Field::Width).contains(','));

    type_into(viewer, Field::X, "2,5");

    let Command::MovePath { to, .. } = only(viewer) else {
        panic!("one move: {:?}", viewer.last_said());
    };
    close(to.x, 180.0);
    assert_eq!(text_of(viewer, Field::X), "2,50");
    viewer.page_grid.set_unit(MeasureUnit::Mm);
}

/// On a page turned a quarter, X runs along the displayed top edge — the
/// PDF y axis — as the top ruler does.
#[gtk::test]
fn gtk_ui_a_turned_page_counts_from_its_displayed_corner() {
    let fixture = Fixture::opened_shape_page(PageRotation::Clockwise90);
    let viewer = fixture.viewer();
    let from = select_shape(viewer);
    // Clockwise 90: the displayed left edge is PDF y, its top edge PDF x.
    assert_eq!(
        text_of(viewer, Field::X),
        coordinate(MeasureUnit::Mm, from.y)
    );
    assert_eq!(
        text_of(viewer, Field::Width),
        coordinate(MeasureUnit::Mm, from.height)
    );

    type_into(viewer, Field::X, "20");

    let Command::MovePath { to, .. } = only(viewer) else {
        panic!("one move: {:?}", viewer.last_said());
    };
    close(to.y, MeasureUnit::Mm.to_points(20.0));
    assert_eq!(to.x, from.x);
}

#[gtk::test]
fn gtk_ui_text_moves_by_its_fields_and_keeps_its_size_read_only() {
    let fixture = Fixture::opened(PageRotation::None);
    let viewer = fixture.viewer();
    let run = fixture.runs[0].clone();
    crate::app::content_edit::resolve_click(viewer, 0, Fixture::middle(&run));
    let inspector = &viewer.edit_panel.inspector;
    assert!(inspector.geometry.get_visible());
    assert!(!inspector.field(Field::Width).is_sensitive());
    assert!(!inspector.field(Field::Height).is_sensitive());
    assert!(!inspector.lock.is_sensitive());

    // Held, so the refresh lands below instead of reopening through pdfium.
    viewer.state.borrow_mut().preview_refresh_in_flight = true;
    type_into(viewer, Field::Y, "20");

    assert_eq!(entries(viewer).len(), 1, "{:?}", viewer.last_said());
    land_refresh(viewer);
    assert!(
        inspector.geometry.get_visible(),
        "the moved block is selected again"
    );
    assert_eq!(text_of(viewer, Field::Y), "20.0");
    let moved = shown(viewer)
        .text_runs
        .into_iter()
        .find(|moved| moved.text == run.text)
        .expect("the line is still there");
    close(
        842.0 - (moved.bbox.y + moved.bbox.height),
        MeasureUnit::Mm.to_points(20.0),
    );
    assert_eq!(moved.bbox.x, run.bbox.x);

    undo(viewer);

    assert!(entries(viewer).is_empty(), "one step took the move back");
}

/// Several items read as their union and move together; they have no
/// common size to type.
#[gtk::test]
fn gtk_ui_a_selection_moves_as_one_box() {
    let fixture = Fixture::opened_shape_page(PageRotation::None);
    let viewer = fixture.viewer();
    let content = shown(viewer);
    let members = pdf_edit::Selection {
        runs: content.text_runs.clone(),
        images: Vec::new(),
        paths: content.paths.clone(),
    };
    let union = crate::app::content_edit::multi::union(&members).expect("a union");
    with_session(viewer, |session| {
        session.content_selection = Some(ContentSelection {
            page_index: 0,
            members,
        });
    });
    assert!(!viewer
        .edit_panel
        .inspector
        .field(Field::Width)
        .is_sensitive());
    assert_eq!(
        text_of(viewer, Field::X),
        reading(viewer, union, Field::X, MeasureUnit::Mm)
    );

    type_into(viewer, Field::X, "10");

    assert_eq!(entries(viewer).len(), 1, "{:?}", viewer.last_said());
    let path = shown(viewer).paths.remove(0).bbox;
    close(
        path.x - content.paths[0].bbox.x,
        MeasureUnit::Mm.to_points(10.0) - union.x,
    );
}

#[gtk::test]
fn gtk_ui_a_document_that_refuses_content_edits_keeps_the_fields_read_only() {
    let fixture = Fixture::opened_shape_page(PageRotation::None);
    let viewer = fixture.viewer();
    select_shape(viewer);
    with_session(viewer, |session| {
        session.content_edit_access = ContentEditAccess::Forbidden;
    });
    let inspector = &viewer.edit_panel.inspector;
    assert!(inspector.geometry.get_visible());
    for field in Field::ALL {
        assert!(!inspector.field(field).is_sensitive(), "{field:?}");
    }
    assert!(!inspector.lock.is_sensitive());
}

/// Nothing selected: the page size, read-only, and no fields.
#[gtk::test]
fn gtk_ui_the_page_fallback_has_no_fields_and_names_them_for_assistive_tech() {
    let fixture = Fixture::opened_shape_page(PageRotation::None);
    let viewer = fixture.viewer();
    update_content_edit_controls(viewer);
    let inspector = &viewer.edit_panel.inspector;
    assert!(inspector.root.get_visible());
    assert!(!inspector.geometry.get_visible());
    select_shape(viewer);
    assert!(inspector.geometry.get_visible());
    assert_eq!(
        inspector.lock.tooltip_text().as_deref(),
        Some(crate::app::i18n::tr("edit-inspector-lock").as_str())
    );
}

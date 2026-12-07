use super::*;
use crate::error::ErrorKind;
use crate::model::{pdfs, PageEdit};
use pdf_manip::OpenCredentials;

fn open(bytes: &[u8]) -> DocumentModel {
    DocumentModel::open(bytes, &OpenCredentials::NoPassword).expect("opens")
}

fn form() -> DocumentModel {
    open(pdfs::ACROFORM)
}

fn user_open_of_the_restricted_form() -> DocumentModel {
    DocumentModel::open(
        &pdfs::restricted_form(),
        &OpenCredentials::Password(pdfs::USER_PASSWORD.into()),
    )
    .expect("the user password opens it")
}

fn field<'a>(fields: &'a [FormFieldView], name: &str) -> &'a FormFieldView {
    fields
        .iter()
        .find(|field| field.name == name)
        .unwrap_or_else(|| panic!("no field {name} in {fields:?}"))
}

fn id_of(model: &DocumentModel, name: &str) -> u32 {
    field(&model.form_fields(), name).id
}

fn fill(model: &mut DocumentModel, name: &str, value: FieldValue) -> Result<(), EngineError> {
    let id = id_of(model, name);
    model.fill_form_field(FieldFill { id, value })
}

fn text(value: &str) -> FieldValue {
    FieldValue::Text(value.to_string())
}

fn choice(value: &str) -> FieldValue {
    FieldValue::Choice(Some(value.to_string()))
}

fn shape_of(model: &DocumentModel, name: &str) -> FieldShape {
    field(&model.form_fields(), name).shape.clone()
}

#[test]
fn the_files_own_fields_are_listed_at_open_with_their_values() {
    let model = form();
    let fields = model.form_fields();
    let mut names: Vec<_> = fields.iter().map(|field| field.name.as_str()).collect();
    names.sort_unstable();
    // The listbox is not a kind the core models: it stays in the file but is
    // not offered.
    assert_eq!(
        names,
        ["country", "full_name", "notes", "plan", "subscribe"]
    );
    assert!(fields.iter().all(|field| field.page == 0 && field.existing));

    let full_name = field(&fields, "full_name");
    assert_eq!(
        full_name.shape,
        FieldShape::Text {
            multiline: false,
            // reportlab writes its default `/MaxLen`.
            max_len: Some(100),
            value: "Ada Lovelace".to_string(),
        }
    );
    // reportlab's own box: x=72, y=680, 240 x 22.
    assert_eq!(
        (full_name.rect.x, full_name.rect.y),
        (72.0, 680.0),
        "{:?}",
        full_name.rect
    );
    assert_eq!((full_name.rect.width, full_name.rect.height), (240.0, 22.0));
    assert!(matches!(
        field(&fields, "notes").shape,
        FieldShape::Text {
            multiline: true,
            ..
        }
    ));
    assert_eq!(
        field(&fields, "subscribe").shape,
        FieldShape::Checkbox { checked: true }
    );
    let FieldShape::Radio { options, selected } = &field(&fields, "plan").shape else {
        panic!("plan is a radio group");
    };
    let exports: Vec<_> = options.iter().map(|(value, _)| value.as_str()).collect();
    assert_eq!(exports, ["basic", "pro"]);
    assert_eq!(selected.as_deref(), Some("pro"));
    assert_eq!(options[0].1.x, 72.0, "each button has its own box");
    assert_eq!(options[1].1.x, 132.0);
    assert_eq!(
        field(&fields, "country").shape,
        FieldShape::Dropdown {
            options: vec![
                "Argentina".to_string(),
                "Uruguay".to_string(),
                "Chile".to_string()
            ],
            editable: false,
            selected: Some("Uruguay".to_string()),
        }
    );
    let mut ids: Vec<_> = fields.iter().map(|field| field.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 5, "every field has its own id");
}

#[test]
fn a_fill_classifies_like_the_command_it_builds() {
    let model = form();
    let fill = FieldFill {
        id: id_of(&model, "full_name"),
        value: text("Grace"),
    };
    let command = model.fill_command(fill.clone()).expect("builds");
    assert_eq!(fill.class(), EditClass::of(&command));
}

#[test]
fn each_kind_is_filled_as_one_step_and_survives_a_save_and_reopen() {
    let mut model = form();
    // Accented text: the value goes out as UTF-16 and its appearance in
    // WinAnsi, and both have to come back.
    fill(&mut model, "full_name", text("José Peña")).unwrap();
    fill(&mut model, "notes", text("Línea uno\nLínea dos")).unwrap();
    fill(&mut model, "subscribe", FieldValue::Checked(false)).unwrap();
    fill(&mut model, "plan", choice("basic")).unwrap();
    fill(&mut model, "country", choice("Chile")).unwrap();
    assert!(model.can_undo());
    assert!(matches!(
        shape_of(&model, "full_name"),
        FieldShape::Text { value, .. } if value == "José Peña"
    ));

    let reopened = open(&model.save_to_bytes(false).unwrap());
    assert!(matches!(
        shape_of(&reopened, "full_name"),
        FieldShape::Text { value, .. } if value == "José Peña"
    ));
    assert!(matches!(
        shape_of(&reopened, "notes"),
        FieldShape::Text { value, .. } if value == "Línea uno\nLínea dos"
    ));
    assert_eq!(
        shape_of(&reopened, "subscribe"),
        FieldShape::Checkbox { checked: false }
    );
    assert!(matches!(
        shape_of(&reopened, "plan"),
        FieldShape::Radio { selected, .. } if selected.as_deref() == Some("basic")
    ));
    assert!(matches!(
        shape_of(&reopened, "country"),
        FieldShape::Dropdown { selected, .. } if selected.as_deref() == Some("Chile")
    ));
}

#[test]
fn undo_takes_a_fill_back_and_redo_brings_it_again() {
    let mut model = form();
    fill(&mut model, "country", choice("Argentina")).unwrap();
    fill(&mut model, "subscribe", FieldValue::Checked(false)).unwrap();

    assert!(model.undo());
    assert_eq!(
        shape_of(&model, "subscribe"),
        FieldShape::Checkbox { checked: true }
    );
    assert!(model.undo());
    assert!(matches!(
        shape_of(&model, "country"),
        FieldShape::Dropdown { selected, .. } if selected.as_deref() == Some("Uruguay")
    ));
    assert!(!model.can_undo());
    assert!(model.redo());
    assert!(matches!(
        shape_of(&model, "country"),
        FieldShape::Dropdown { selected, .. } if selected.as_deref() == Some("Argentina")
    ));
    // The undone fill is gone from the save too.
    let reopened = open(&model.save_to_bytes(false).unwrap());
    assert_eq!(
        shape_of(&reopened, "subscribe"),
        FieldShape::Checkbox { checked: true }
    );
}

#[test]
fn a_radio_group_and_a_dropdown_can_be_left_with_nothing_chosen() {
    let mut model = form();
    fill(&mut model, "plan", FieldValue::Choice(None)).unwrap();
    fill(&mut model, "country", FieldValue::Choice(None)).unwrap();
    assert!(matches!(
        shape_of(&model, "plan"),
        FieldShape::Radio { selected: None, .. }
    ));
    assert!(matches!(
        shape_of(&model, "country"),
        FieldShape::Dropdown { selected: None, .. }
    ));
}

#[test]
fn a_value_the_field_cannot_hold_is_unsupported_and_records_nothing() {
    let mut model = form();
    for (name, value) in [
        // A choice the field does not offer.
        ("country", choice("Atlantis")),
        ("plan", choice("enterprise")),
        // The wrong kind of value.
        ("subscribe", text("yes")),
        ("full_name", FieldValue::Checked(true)),
        ("plan", FieldValue::Checked(true)),
        ("country", text("Chile")),
        // Text past the field's `/MaxLen` (100).
        ("full_name", text(&"x".repeat(101))),
    ] {
        let err = fill(&mut model, name, value.clone()).unwrap_err();
        assert_eq!(
            err.kind,
            ErrorKind::UnsupportedOperation,
            "{name} {value:?}: {err}"
        );
    }
    assert!(!model.can_undo());
    assert!(!model.preview_stale());
}

#[test]
fn an_id_no_field_answers_to_is_form_field_not_found() {
    let mut model = form();
    let err = model
        .fill_form_field(FieldFill {
            id: 999,
            value: text("x"),
        })
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::FormFieldNotFound);
    assert_eq!(err.message, "no form field with id 999");
    assert!(!model.can_undo());
}

#[test]
fn without_the_fill_permission_every_fill_is_refused_first() {
    let mut model = user_open_of_the_restricted_form();
    assert!(!model.form_fill_allowed());
    // Reading needs no permission.
    let fields = model.form_fields();
    assert_eq!(fields.len(), 5);
    let id = field(&fields, "full_name").id;
    for fill in [
        FieldFill {
            id,
            value: text("Grace"),
        },
        // The permission is asked before the id and the value.
        FieldFill {
            id: 999,
            value: text("Grace"),
        },
        FieldFill {
            id,
            value: FieldValue::Checked(true),
        },
    ] {
        let err = model.fill_form_field(fill).unwrap_err();
        assert_eq!(err.kind, ErrorKind::EditNotPermitted);
    }
    assert!(!model.can_undo());

    let owner = DocumentModel::open(
        &pdfs::restricted_form(),
        &OpenCredentials::UserAndOwner {
            user: pdfs::USER_PASSWORD.into(),
            owner: pdfs::OWNER_PASSWORD.into(),
        },
    )
    .unwrap();
    assert!(owner.form_fill_allowed());
    assert!(form().form_fill_allowed());
}

#[test]
fn a_fill_stales_the_preview_and_so_do_its_undo_and_redo() {
    let mut model = form();
    fill(&mut model, "full_name", text("Grace Hopper")).unwrap();
    assert!(model.preview_stale(), "pdfium paints the field itself");
    model.mark_preview_fresh();
    assert!(model.undo());
    assert!(model.preview_stale());
    model.mark_preview_fresh();
    assert!(model.redo());
    assert!(model.preview_stale());
}

#[test]
fn a_document_without_a_form_lists_no_fields() {
    let mut model = open(&pdfs::text_document(&["one", "two"]));
    assert!(model.form_fields().is_empty());
    assert!(model.form_fill_allowed());
    // A page edit leaves an empty list empty.
    model
        .apply_edit(PageEdit::Rotate {
            from: 0,
            count: 1,
            delta_degrees: 90,
        })
        .unwrap();
    assert!(model.form_fields().is_empty());
}

// --- Authoring (T-270) -----------------------------------------------------

fn boxed(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn add(
    model: &mut DocumentModel,
    kind: NewFieldKind,
    rect: Rect,
    name: Option<&str>,
) -> Result<(), EngineError> {
    model.author_form_field(FieldAuthoring::Add {
        page: 0,
        rect,
        kind,
        name: name.map(str::to_string),
    })
}

fn new_field<'a>(fields: &'a [FormFieldView], name: &str) -> &'a FormFieldView {
    let found = field(fields, name);
    assert!(!found.existing, "{name} was placed this session");
    found
}

#[test]
fn each_kind_is_placed_as_one_step_and_survives_a_save_and_reopen_fillable() {
    let mut model = open(&pdfs::text_document(&["one"]));
    add(
        &mut model,
        NewFieldKind::Text,
        boxed(72.0, 600.0, 144.0, 36.0),
        Some("Full name"),
    )
    .unwrap();
    add(
        &mut model,
        NewFieldKind::Checkbox,
        boxed(72.0, 550.0, 18.0, 18.0),
        None,
    )
    .unwrap();
    add(
        &mut model,
        NewFieldKind::RadioGroup,
        boxed(72.0, 480.0, 144.0, 48.0),
        None,
    )
    .unwrap();
    add(
        &mut model,
        NewFieldKind::Dropdown,
        boxed(72.0, 420.0, 144.0, 36.0),
        None,
    )
    .unwrap();

    let fields = model.form_fields();
    assert_eq!(fields.len(), 4);
    let text_field = new_field(&fields, "Full name");
    assert_eq!(text_field.rect, boxed(72.0, 600.0, 144.0, 36.0));
    assert!(matches!(
        new_field(&fields, "Checkbox_1").shape,
        FieldShape::Checkbox { checked: false }
    ));
    assert!(matches!(
        &new_field(&fields, "RadioGroup_1").shape,
        FieldShape::Radio { options, selected: None } if options.len() == 2
    ));
    assert!(matches!(
        &new_field(&fields, "Dropdown_1").shape,
        FieldShape::Dropdown { options, editable: false, selected: None } if options.len() == 2
    ));
    assert!(model.preview_stale(), "pdfium paints the new fields");

    let mut reopened = open(&model.save_to_bytes(false).unwrap());
    let saved = reopened.form_fields();
    assert_eq!(saved.len(), 4);
    assert!(saved.iter().all(|field| field.existing));
    // Saved fields can be filled in like any the file had.
    fill(&mut reopened, "Full name", text("Ada")).unwrap();
    fill(&mut reopened, "Checkbox_1", FieldValue::Checked(true)).unwrap();
    fill(&mut reopened, "RadioGroup_1", choice("Option 2")).unwrap();
    fill(&mut reopened, "Dropdown_1", choice("Option 1")).unwrap();
    let refilled = open(&reopened.save_to_bytes(false).unwrap());
    assert!(matches!(
        shape_of(&refilled, "Full name"),
        FieldShape::Text { value, .. } if value == "Ada"
    ));
    assert!(matches!(
        shape_of(&refilled, "RadioGroup_1"),
        FieldShape::Radio { selected, .. } if selected.as_deref() == Some("Option 2")
    ));
}

#[test]
fn move_resize_rename_and_remove_are_each_one_undo_step() {
    let mut model = form();
    add(
        &mut model,
        NewFieldKind::Text,
        boxed(72.0, 300.0, 144.0, 36.0),
        None,
    )
    .unwrap();
    let id = id_of(&model, "Text_1");

    let moved = boxed(200.0, 100.0, 144.0, 36.0);
    model
        .author_form_field(FieldAuthoring::Move { id, rect: moved })
        .unwrap();
    assert_eq!(field(&model.form_fields(), "Text_1").rect, moved);
    let resized = boxed(200.0, 80.0, 200.0, 56.0);
    model
        .author_form_field(FieldAuthoring::Resize { id, rect: resized })
        .unwrap();
    assert_eq!(field(&model.form_fields(), "Text_1").rect, resized);
    model
        .author_form_field(FieldAuthoring::Rename {
            id,
            name: " Signatory ".into(),
        })
        .unwrap();
    assert_eq!(field(&model.form_fields(), "Signatory").id, id);
    model
        .author_form_field(FieldAuthoring::Remove { id })
        .unwrap();
    assert!(model.form_fields().iter().all(|field| field.id != id));

    assert!(model.undo());
    assert_eq!(field(&model.form_fields(), "Signatory").rect, resized);
    assert!(model.undo());
    assert_eq!(field(&model.form_fields(), "Text_1").rect, resized);
    assert!(model.undo());
    assert_eq!(field(&model.form_fields(), "Text_1").rect, moved);
    assert!(model.undo());
    assert_eq!(
        field(&model.form_fields(), "Text_1").rect,
        boxed(72.0, 300.0, 144.0, 36.0)
    );
    assert!(model.undo());
    assert!(model
        .form_fields()
        .iter()
        .all(|field| field.name != "Text_1"));
    // Only the session's steps were undone: the file's own fields stay.
    assert_eq!(model.form_fields().len(), 5);
}

#[test]
fn a_moved_radio_group_is_saved_with_its_buttons_where_it_was_moved_to() {
    let mut model = open(&pdfs::text_document(&["one"]));
    add(
        &mut model,
        NewFieldKind::RadioGroup,
        boxed(72.0, 480.0, 144.0, 48.0),
        None,
    )
    .unwrap();
    let id = id_of(&model, "RadioGroup_1");
    model
        .author_form_field(FieldAuthoring::Move {
            id,
            rect: boxed(300.0, 200.0, 144.0, 48.0),
        })
        .unwrap();

    let reopened = open(&model.save_to_bytes(false).unwrap());
    let saved = field(&reopened.form_fields(), "RadioGroup_1").clone();
    let FieldShape::Radio { options, .. } = saved.shape else {
        panic!("not a radio group: {saved:?}");
    };
    assert!(
        options
            .iter()
            .all(|(_, rect)| rect.x == 300.0 && rect.y >= 200.0),
        "{options:?}"
    );
}

#[test]
fn authoring_classifies_like_the_commands_it_builds() {
    let model = form();
    let id = id_of(&model, "full_name");
    for edit in [
        FieldAuthoring::Add {
            page: 0,
            rect: boxed(10.0, 10.0, 20.0, 20.0),
            kind: NewFieldKind::Checkbox,
            name: None,
        },
        FieldAuthoring::Remove { id },
        FieldAuthoring::Move {
            id,
            rect: boxed(10.0, 10.0, 20.0, 20.0),
        },
        FieldAuthoring::Resize {
            id,
            rect: boxed(10.0, 10.0, 20.0, 20.0),
        },
        FieldAuthoring::Rename {
            id,
            name: "x".into(),
        },
    ] {
        let command = model.authoring_command(edit.clone()).expect("builds");
        assert_eq!(edit.class(), EditClass::of(&command), "{edit:?}");
    }
}

#[test]
fn a_bad_page_id_box_or_name_is_refused_and_records_nothing() {
    let mut model = form();
    let id = id_of(&model, "full_name");
    let err = model
        .author_form_field(FieldAuthoring::Add {
            page: 9,
            rect: boxed(10.0, 10.0, 20.0, 20.0),
            kind: NewFieldKind::Text,
            name: None,
        })
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::PageIndexOutOfBounds);
    let err = model
        .author_form_field(FieldAuthoring::Remove { id: 999 })
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::FormFieldNotFound);
    for edit in [
        FieldAuthoring::Resize {
            id,
            rect: boxed(10.0, 10.0, 0.0, 20.0),
        },
        FieldAuthoring::Move {
            id,
            rect: boxed(f64::NAN, 10.0, 20.0, 20.0),
        },
        FieldAuthoring::Rename {
            id,
            name: "country".into(),
        },
        FieldAuthoring::Rename {
            id,
            name: "  ".into(),
        },
    ] {
        let err = model.author_form_field(edit.clone()).unwrap_err();
        assert_eq!(err.kind, ErrorKind::UnsupportedOperation, "{edit:?}");
    }
    assert!(add(
        &mut model,
        NewFieldKind::Text,
        boxed(1.0, 1.0, 5.0, 5.0),
        Some("plan")
    )
    .is_err());
    assert!(!model.can_undo());
    assert!(!model.preview_stale());
}

#[test]
fn a_document_that_only_lets_its_fields_be_filled_refuses_authoring_with_the_reason() {
    let mut model = DocumentModel::open(
        &pdfs::fill_only_form(),
        &OpenCredentials::Password(pdfs::USER_PASSWORD.into()),
    )
    .expect("the user password opens it");
    assert!(model.form_fill_allowed());
    assert_eq!(
        model.form_field_editing_refusal().as_deref(),
        Some("this document does not permit creating or modifying its form fields")
    );
    let id = id_of(&model, "full_name");
    for edit in [
        FieldAuthoring::Add {
            page: 0,
            rect: boxed(10.0, 10.0, 20.0, 20.0),
            kind: NewFieldKind::Text,
            name: None,
        },
        // The permission is asked before the id.
        FieldAuthoring::Remove { id: 999 },
        FieldAuthoring::Move {
            id,
            rect: boxed(10.0, 10.0, 20.0, 20.0),
        },
        FieldAuthoring::Rename {
            id,
            name: "x".into(),
        },
    ] {
        let err = model.author_form_field(edit).unwrap_err();
        assert_eq!(err.kind, ErrorKind::EditNotPermitted);
    }
    assert!(!model.can_undo());
    // Filling still works.
    fill(&mut model, "full_name", text("Grace")).unwrap();

    assert_eq!(
        user_open_of_the_restricted_form()
            .form_field_editing_refusal()
            .as_deref(),
        Some("annotation editing is not permitted")
    );
    assert_eq!(form().form_field_editing_refusal(), None);
}

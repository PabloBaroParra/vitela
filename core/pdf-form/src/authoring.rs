//! Placing, removing, moving, resizing, restyling and renaming a field, as
//! the commands a boundary records (T-270, from `pdf-ffi`'s `form` module).
//!
//! Every boundary that authors fields — `pdf-ffi` for the native shells,
//! `pdf-wasm` for the web — needs the same three decisions, so they live here
//! once instead of in each:
//!
//! - **Identity**: a new field takes the id one past the highest the set
//!   already holds ([`next_field_id`]). An opened document arrives with the
//!   ids `read_form_fields` assigned to its own fields, so a counter that
//!   started at zero would hand a new field an id another one answers to.
//! - **Naming**: `FormFieldSet::unique_name` picks the `/T` from one base per
//!   kind ([`name_base`]), so two shells editing the same document produce
//!   the same names; a caller that wants its own name passes it, and it is
//!   checked like a rename ([`crate::rename_field`]: trimmed, non-empty, not
//!   another field's).
//! - **Validation**: a box must be finite with a positive width and height.
//!   The model's `apply` trusts the rect it is given, and a field with no
//!   area is one nobody can see, click or remove again from the page.
//!
//! Every builder reads the set and returns a command; nothing is mutated.
//! The command carries its own inverse data (the removed field, the `from`
//! rect), so undo never has to look anything up.

use pdf_document::{
    Color, Command, FontFamily, FormField, FormFieldId, FormFieldKind, FormFieldSet, PageId, Rect,
    TextStyle,
};

use crate::FormError;

/// The look every shell gives a field it places: 12 pt black Helvetica (the
/// Windows and Android shells' constant).
pub const DEFAULT_FIELD_STYLE: TextStyle = TextStyle {
    font: FontFamily::Helvetica,
    size_pt: 12.0,
    color: Color { r: 0, g: 0, b: 0 },
};

/// The four kinds a shell can place. `FormFieldKind` also carries each
/// kind's layout (a radio group's buttons, a dropdown's choices);
/// [`NewFieldKind::layout`] gives a freshly placed one the shells' defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewFieldKind {
    Text,
    Checkbox,
    RadioGroup,
    Dropdown,
}

impl NewFieldKind {
    /// What a field of this kind placed at `rect` holds: a single-line text
    /// field with no maximum length, a checkbox, two radio buttons stacked
    /// inside the box ([`crate::default_radio_options`]), or a dropdown
    /// offering "Option 1" and "Option 2" — what every native shell places.
    pub fn layout(self, rect: Rect) -> FormFieldKind {
        match self {
            NewFieldKind::Text => FormFieldKind::Text {
                multiline: false,
                max_len: None,
            },
            NewFieldKind::Checkbox => FormFieldKind::Checkbox,
            NewFieldKind::RadioGroup => FormFieldKind::RadioGroup {
                options: crate::default_radio_options(rect),
            },
            NewFieldKind::Dropdown => FormFieldKind::Dropdown {
                options: vec!["Option 1".to_string(), "Option 2".to_string()],
                editable: false,
            },
        }
    }
}

/// The id a newly placed field should take in `fields`: one past the highest
/// already in use, `0` when it holds none.
///
/// Read from the set rather than kept as a counter, because removing a field
/// and undoing move fields in and out of it between calls, and the set is
/// the only thing that always knows which ids are spent.
pub fn next_field_id(fields: &FormFieldSet) -> FormFieldId {
    FormFieldId(
        fields
            .iter()
            .map(|field| field.id.0)
            .max()
            .map_or(0, |highest| highest + 1),
    )
}

/// The `/T` prefix each kind's generated name is built from — the GTK4
/// shell's four (`app::state::FieldKind::name_base`), so a document edited on
/// two platforms does not grow two naming schemes.
pub fn name_base(kind: &FormFieldKind) -> &'static str {
    match kind {
        FormFieldKind::Text { .. } => "Text",
        FormFieldKind::Checkbox => "Checkbox",
        FormFieldKind::RadioGroup { .. } => "RadioGroup",
        FormFieldKind::Dropdown { .. } => "Dropdown",
        _ => "Field",
    }
}

/// The `AddFormField` command for a field of `kind` at `rect` on `page`,
/// with its id allocated and its `/T` either `name` (checked like a rename)
/// or generated from its kind when `name` is `None`.
///
/// Refused with `InvalidValue` for a box with no area or a non-finite side,
/// or a name that is blank or already another field's.
pub fn add_field_command(
    fields: &FormFieldSet,
    page: PageId,
    rect: Rect,
    style: TextStyle,
    kind: FormFieldKind,
    name: Option<String>,
) -> Result<Command, FormError> {
    check_box(rect)?;
    let id = next_field_id(fields);
    let generated = fields.unique_name(name_base(&kind));
    let mut field = match kind {
        FormFieldKind::Text { multiline, max_len } => {
            crate::text_field(id, page, generated, rect, style, multiline, max_len)
        }
        FormFieldKind::Checkbox => crate::checkbox(id, page, generated, rect, style),
        FormFieldKind::RadioGroup { options } => {
            crate::radio_group(id, page, generated, rect, style, options)
        }
        FormFieldKind::Dropdown { options, editable } => {
            crate::dropdown(id, page, generated, rect, style, options, editable)
        }
        // `FormFieldKind` is `#[non_exhaustive]` here: a kind no builder
        // makes is not one a shell can place.
        _ => {
            return Err(FormError::UnsupportedOperation(
                "placing this kind of field",
            ))
        }
    };
    if let Some(name) = name {
        crate::rename_field(&mut field, fields, name)?;
    }
    Ok(Command::AddFormField(field))
}

/// Looks up the field `id` names, or reports it missing. Every command below
/// carries its own inverse data, so all of them resolve the field first.
fn existing(fields: &FormFieldSet, id: FormFieldId) -> Result<&FormField, FormError> {
    fields.get(id).ok_or(FormError::FieldNotFound(id))
}

/// The `RemoveFormField` command for field `id`, carrying the whole field so
/// undo puts it back as it was.
pub fn remove_field_command(fields: &FormFieldSet, id: FormFieldId) -> Result<Command, FormError> {
    Ok(Command::RemoveFormField(existing(fields, id)?.clone()))
}

/// The `MoveFormField` command that puts field `id` at `to`.
pub fn move_field_command(
    fields: &FormFieldSet,
    id: FormFieldId,
    to: Rect,
) -> Result<Command, FormError> {
    let field = existing(fields, id)?;
    check_box(to)?;
    Ok(Command::MoveFormField {
        id,
        from: field.rect,
        to,
    })
}

/// The `ResizeFormField` command that gives field `id` the box `to`.
pub fn resize_field_command(
    fields: &FormFieldSet,
    id: FormFieldId,
    to: Rect,
) -> Result<Command, FormError> {
    let field = existing(fields, id)?;
    check_box(to)?;
    Ok(Command::ResizeFormField {
        id,
        from: field.rect,
        to,
    })
}

/// The `RestyleFormField` command that gives field `id` the look `to`.
pub fn restyle_field_command(
    fields: &FormFieldSet,
    id: FormFieldId,
    to: TextStyle,
) -> Result<Command, FormError> {
    let field = existing(fields, id)?;
    Ok(Command::RestyleFormField {
        id,
        from: field.style,
        to,
    })
}

/// The `RenameFormField` command for field `id`, after checking `name`
/// against the rest of the set ([`crate::rename_field`], against a copy).
/// Records the trimmed name, not the caller's string.
pub fn rename_field_command(
    fields: &FormFieldSet,
    id: FormFieldId,
    name: String,
) -> Result<Command, FormError> {
    let field = existing(fields, id)?;
    let mut validated = field.clone();
    crate::rename_field(&mut validated, fields, name)?;
    Ok(Command::RenameFormField {
        id,
        from: field.name.clone(),
        to: validated.name,
    })
}

/// Refuses a box with a non-finite coordinate or no area.
fn check_box(rect: Rect) -> Result<(), FormError> {
    let finite = [rect.x, rect.y, rect.width, rect.height]
        .iter()
        .all(|value| value.is_finite());
    if finite && rect.width > 0.0 && rect.height > 0.0 {
        Ok(())
    } else {
        Err(FormError::InvalidValue(
            "a field needs a finite box with a positive width and height".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_document::{Document, FieldValue};

    fn rect() -> Rect {
        Rect {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 20.0,
        }
    }

    fn text_kind() -> FormFieldKind {
        NewFieldKind::Text.layout(rect())
    }

    /// `apply` is what puts the built field in the set; these go through it
    /// so the id and name allocation sees what came before.
    fn place(document: &mut Document, kind: FormFieldKind, name: Option<&str>) -> FormFieldId {
        let command = add_field_command(
            &document.form_fields,
            PageId(0),
            rect(),
            DEFAULT_FIELD_STYLE,
            kind,
            name.map(str::to_string),
        )
        .expect("a valid placement");
        let Command::AddFormField(field) = &command else {
            panic!("expected AddFormField, got {command:?}");
        };
        let id = field.id;
        apply(document, command);
        id
    }

    fn apply(document: &mut Document, command: Command) {
        let mut log = std::mem::take(&mut document.pending_edits);
        assert!(log.apply(document, command));
        document.pending_edits = log;
    }

    #[test]
    fn the_first_field_on_an_empty_set_takes_id_zero() {
        assert_eq!(next_field_id(&FormFieldSet::new()), FormFieldId(0));
    }

    #[test]
    fn an_id_is_never_reused_while_a_higher_one_is_still_in_the_set() {
        let mut document = Document::blank();
        let first = place(&mut document, text_kind(), None);
        place(&mut document, text_kind(), None);
        document.form_fields.remove(first);

        assert_eq!(next_field_id(&document.form_fields), FormFieldId(2));
    }

    #[test]
    fn generated_names_follow_one_base_per_kind_and_never_collide() {
        let mut document = Document::blank();
        for kind in [
            NewFieldKind::Text,
            NewFieldKind::Text,
            NewFieldKind::Checkbox,
            NewFieldKind::RadioGroup,
            NewFieldKind::Dropdown,
        ] {
            place(&mut document, kind.layout(rect()), None);
        }

        let names: Vec<_> = document
            .form_fields
            .iter()
            .map(|field| field.name.clone())
            .collect();
        assert_eq!(
            names,
            [
                "Text_1",
                "Text_2",
                "Checkbox_1",
                "RadioGroup_1",
                "Dropdown_1"
            ]
        );
    }

    #[test]
    fn a_given_name_is_trimmed_and_used_instead_of_a_generated_one() {
        let mut document = Document::blank();
        let id = place(&mut document, text_kind(), Some("  Signatory  "));

        assert_eq!(document.form_fields.get(id).unwrap().name, "Signatory");
    }

    #[test]
    fn a_given_name_another_field_has_or_a_blank_one_is_refused() {
        let mut document = Document::blank();
        place(&mut document, text_kind(), Some("Signatory"));

        for name in ["Signatory", "   "] {
            let refused = add_field_command(
                &document.form_fields,
                PageId(0),
                rect(),
                DEFAULT_FIELD_STYLE,
                text_kind(),
                Some(name.to_string()),
            );
            assert!(
                matches!(refused, Err(FormError::InvalidValue(_))),
                "{name:?}"
            );
        }
    }

    #[test]
    fn a_box_with_no_area_or_a_non_finite_side_is_refused_everywhere() {
        let mut document = Document::blank();
        let id = place(&mut document, text_kind(), None);
        for bad in [
            Rect {
                width: 0.0,
                ..rect()
            },
            Rect {
                height: -1.0,
                ..rect()
            },
            Rect {
                x: f64::NAN,
                ..rect()
            },
            Rect {
                width: f64::INFINITY,
                ..rect()
            },
        ] {
            let fields = &document.form_fields;
            let placed = add_field_command(
                fields,
                PageId(0),
                bad,
                DEFAULT_FIELD_STYLE,
                text_kind(),
                None,
            );
            for result in [
                placed,
                move_field_command(fields, id, bad),
                resize_field_command(fields, id, bad),
            ] {
                assert!(matches!(result, Err(FormError::InvalidValue(_))), "{bad:?}");
            }
        }
    }

    #[test]
    fn each_kind_is_placed_with_the_shells_default_layout_and_no_value() {
        let mut document = Document::blank();
        let radio = place(&mut document, NewFieldKind::RadioGroup.layout(rect()), None);
        let dropdown = place(&mut document, NewFieldKind::Dropdown.layout(rect()), None);

        let radio = document.form_fields.get(radio).unwrap();
        assert!(matches!(
            &radio.kind,
            FormFieldKind::RadioGroup { options } if options.len() == 2
        ));
        assert_eq!(radio.value, FieldValue::Choice(None));
        let dropdown = document.form_fields.get(dropdown).unwrap();
        assert!(matches!(
            &dropdown.kind,
            FormFieldKind::Dropdown { options, editable: false }
                if options == &["Option 1".to_string(), "Option 2".to_string()]
        ));
    }

    #[test]
    fn move_and_resize_resolve_their_from_half_from_the_field_they_name() {
        let mut document = Document::blank();
        let id = place(&mut document, text_kind(), None);
        let to = Rect {
            x: 10.0,
            y: 20.0,
            width: 50.0,
            height: 30.0,
        };

        let moved = move_field_command(&document.form_fields, id, to).unwrap();
        let resized = resize_field_command(&document.form_fields, id, to).unwrap();

        assert_eq!(
            moved,
            Command::MoveFormField {
                id,
                from: rect(),
                to
            }
        );
        assert_eq!(
            resized,
            Command::ResizeFormField {
                id,
                from: rect(),
                to
            }
        );
    }

    #[test]
    fn a_removal_carries_the_whole_field_for_its_undo() {
        let mut document = Document::blank();
        let id = place(&mut document, text_kind(), None);
        let field = document.form_fields.get(id).unwrap().clone();

        assert_eq!(
            remove_field_command(&document.form_fields, id),
            Ok(Command::RemoveFormField(field))
        );
    }

    #[test]
    fn a_rename_records_the_trimmed_name() {
        let mut document = Document::blank();
        let id = place(&mut document, text_kind(), None);

        let command =
            rename_field_command(&document.form_fields, id, "  Signatory ".to_string()).unwrap();

        assert!(matches!(command, Command::RenameFormField { to, .. } if to == "Signatory"));
    }

    #[test]
    fn every_command_that_names_a_field_reports_an_absent_one_by_id() {
        let fields = FormFieldSet::new();
        let missing = FormFieldId(7);
        for result in [
            remove_field_command(&fields, missing),
            move_field_command(&fields, missing, rect()),
            resize_field_command(&fields, missing, rect()),
            restyle_field_command(&fields, missing, DEFAULT_FIELD_STYLE),
            rename_field_command(&fields, missing, "x".to_string()),
        ] {
            assert_eq!(result, Err(FormError::FieldNotFound(missing)));
        }
    }
}

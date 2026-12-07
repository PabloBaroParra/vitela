//! `pdf-form`: AcroForm field builders, edit operations, `/DA` styling,
//! appearance-stream construction, and existing-AcroForm read interop
//! (Batch 20, `docs/batch-forms.md`).
//!
//! Isolated from `pdf-annotate` (decision 1): form fields carry
//! document-level state (`/AcroForm`, `/DR`, unique `/T` names, a field
//! tree) that markup annotations do not — same isolation criterion as
//! `pdf-sign`.
//!
//! - [`builders`] (T-133): pure-data `FormField` constructors, one per kind.
//! - [`ops`] (T-134): move/resize/restyle/set-value operations on fields.
//! - [`da`] (T-135): `/DA` string ↔ `TextStyle` serialization.
//! - [`appearance`] (T-136): `/AP` content stream construction per kind.
//! - [`read`] (T-137): parses an existing `/AcroForm` into `FormField`s.
//! - [`fill`] (T-235): the `SetFieldValue` command a boundary records.
//! - [`authoring`] (T-270): the commands that place, remove, move, resize,
//!   restyle and rename a field.
//! - [`error`]: `FormError`, the shared error type across this crate.

pub mod appearance;
pub mod authoring;
pub mod builders;
pub mod da;
pub mod error;
pub mod fill;
pub mod frame;
pub mod ops;
pub mod read;

pub use appearance::{
    build_field_appearance, checkmark_ink_box, FieldAppearance, InkBox, RadioButtonAppearance,
    CHECKBOX_ON_STATE, ZAPF_DINGBATS_RESOURCE,
};
pub use authoring::{
    add_field_command, move_field_command, name_base, next_field_id, remove_field_command,
    rename_field_command, resize_field_command, restyle_field_command, NewFieldKind,
    DEFAULT_FIELD_STYLE,
};
pub use builders::{checkbox, default_radio_options, dropdown, radio_group, text_field};
pub use da::{base_font_name, format_button_da, format_da, parse_da, resource_name};
pub use error::FormError;
pub use fill::fill_field;
pub use frame::{BorderStyle, FrameShape, WidgetFrame};
pub use ops::{move_field, rename_field, resize_field, restyle_field, set_value};
pub use read::read_form_fields;

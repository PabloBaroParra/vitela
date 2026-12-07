//! The `Engine`'s forms surface (B26 T-242, T-270): the fill and authoring
//! `EditCommand`s `applyEdit` records, the field list a forms panel reads,
//! and the fill and authoring permissions.
//!
//! The rules live in [`crate::model`]'s form module, over the core; this is
//! the JavaScript boundary. One constructor per kind of value, since a
//! field's kind decides which one it takes: text for a text field, checked
//! for a checkbox, a choice for a radio group or a dropdown. Unlike an
//! annotation edit, a fill makes `previewStale` true: pdfium paints the
//! field, so the shell refreshes the preview before rendering again.

use pdf_document::FieldValue;
use wasm_bindgen::prelude::*;

use super::edit::Edit;
use super::{js_error, EditCommand, Engine};
use crate::convert::annotation::rect;
use crate::dto::FormFieldEntry;
use crate::model::{FieldAuthoring, FieldFill, NewFieldKind};

fn fill(id: u32, value: FieldValue) -> EditCommand {
    EditCommand(Edit::Form(FieldFill { id, value }))
}

fn author(edit: FieldAuthoring) -> EditCommand {
    EditCommand(Edit::FormAuthoring(edit))
}

#[allow(clippy::too_many_arguments)]
fn place(
    page: u32,
    kind: NewFieldKind,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    name: Option<String>,
) -> EditCommand {
    author(FieldAuthoring::Add {
        page,
        rect: rect(x, y, width, height),
        kind,
        name,
    })
}

#[wasm_bindgen]
impl EditCommand {
    /// Types `text` into text field `id`. `UnsupportedOperation` on apply
    /// when the field is not a text field or the text is past its
    /// `maxLength`.
    #[wasm_bindgen(js_name = setFieldText)]
    pub fn set_field_text(id: u32, text: String) -> Self {
        fill(id, FieldValue::Text(text))
    }

    /// Turns checkbox `id` on or off. `UnsupportedOperation` on apply when
    /// the field is not a checkbox.
    #[wasm_bindgen(js_name = setFieldChecked)]
    pub fn set_field_checked(id: u32, checked: bool) -> Self {
        fill(id, FieldValue::Checked(checked))
    }

    /// Chooses `option` in radio group or dropdown `id` (an export value for
    /// a radio group), or nothing when it is absent. `UnsupportedOperation`
    /// on apply for a choice the field does not offer (an editable dropdown
    /// takes any) or a field that is neither.
    #[wasm_bindgen(js_name = setFieldChoice)]
    pub fn set_field_choice(id: u32, option: Option<String>) -> Self {
        fill(id, FieldValue::Choice(option))
    }
}

/// Authoring (T-270). Boxes are `x, y, width, height` in the page's
/// unrotated PDF space. Every one is refused on apply with `EditNotPermitted`
/// when the document withholds creating or modifying its fields (asked
/// first: see `formFieldEditingRefusal`). A placement is then refused with
/// `PageIndexOutOfBounds`, the others with `FormFieldNotFound`; a box with
/// no area or a name that is blank or another field's is
/// `UnsupportedOperation`. Like a fill, each makes `previewStale` true.
#[wasm_bindgen]
impl EditCommand {
    /// Places a single-line text field on page `page`, named `name` (or
    /// after its kind, `Text_1`, when absent).
    #[wasm_bindgen(js_name = addTextField)]
    pub fn add_text_field(
        page: u32,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        name: Option<String>,
    ) -> Self {
        place(page, NewFieldKind::Text, x, y, width, height, name)
    }

    /// Places an unchecked checkbox.
    #[wasm_bindgen(js_name = addCheckbox)]
    pub fn add_checkbox(
        page: u32,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        name: Option<String>,
    ) -> Self {
        place(page, NewFieldKind::Checkbox, x, y, width, height, name)
    }

    /// Places a radio group of two buttons, "Option 1" over "Option 2",
    /// stacked inside the box, nothing chosen.
    #[wasm_bindgen(js_name = addRadioGroup)]
    pub fn add_radio_group(
        page: u32,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        name: Option<String>,
    ) -> Self {
        place(page, NewFieldKind::RadioGroup, x, y, width, height, name)
    }

    /// Places a dropdown offering "Option 1" and "Option 2", nothing chosen.
    #[wasm_bindgen(js_name = addDropdown)]
    pub fn add_dropdown(
        page: u32,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        name: Option<String>,
    ) -> Self {
        place(page, NewFieldKind::Dropdown, x, y, width, height, name)
    }

    /// Removes field `id` (undo puts it back as it was).
    #[wasm_bindgen(js_name = removeFormField)]
    pub fn remove_form_field(id: u32) -> Self {
        author(FieldAuthoring::Remove { id })
    }

    /// Puts field `id` at the box given; a radio group's buttons go with it.
    #[wasm_bindgen(js_name = moveFormField)]
    pub fn move_form_field(id: u32, x: f64, y: f64, width: f64, height: f64) -> Self {
        author(FieldAuthoring::Move {
            id,
            rect: rect(x, y, width, height),
        })
    }

    /// Gives field `id` the box given; a radio group's buttons scale with it.
    #[wasm_bindgen(js_name = resizeFormField)]
    pub fn resize_form_field(id: u32, x: f64, y: f64, width: f64, height: f64) -> Self {
        author(FieldAuthoring::Resize {
            id,
            rect: rect(x, y, width, height),
        })
    }

    /// Renames field `id`'s `/T` to `name`, trimmed.
    #[wasm_bindgen(js_name = renameFormField)]
    pub fn rename_form_field(id: u32, name: String) -> Self {
        author(FieldAuthoring::Rename { id, name })
    }
}

#[wasm_bindgen]
impl Engine {
    /// Every AcroForm field the document holds, in `/Fields` order, each
    /// with the position its page is at now — the opened file's fields
    /// included. Changes with every fill, undo and redo. Read-only: answers
    /// however restricted the document is.
    #[wasm_bindgen(js_name = formFields)]
    pub fn form_fields(&self, doc: u32) -> Result<Vec<FormFieldEntry>, JsValue> {
        self.document(doc)
            .map(|open| {
                open.model
                    .form_fields()
                    .into_iter()
                    .map(Into::into)
                    .collect()
            })
            .map_err(js_error)
    }

    /// Whether the document lets its fields be filled in — what a fill
    /// `applyEdit` refuses with `EditNotPermitted`.
    #[wasm_bindgen(js_name = formFillAllowed)]
    pub fn form_fill_allowed(&self, doc: u32) -> Result<bool, JsValue> {
        self.document(doc)
            .map(|open| open.model.form_fill_allowed())
            .map_err(js_error)
    }

    /// Why the document refuses creating, moving, resizing, renaming or
    /// removing a field, in the reader's words, or absent when it does not
    /// (the annotate and modify-contents permissions; never the rewrite).
    #[wasm_bindgen(js_name = formFieldEditingRefusal)]
    pub fn form_field_editing_refusal(&self, doc: u32) -> Result<Option<String>, JsValue> {
        self.document(doc)
            .map(|open| open.model.form_field_editing_refusal())
            .map_err(js_error)
    }
}

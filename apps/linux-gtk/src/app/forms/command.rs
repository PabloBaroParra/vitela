//! The one door from a UI action to the document's undoable command log, for
//! form fields (T-141) — the forms twin of `annotations::command`.
//!
//! Unlike the page-content commands in `content_edit`, every form-field
//! `Command` variant applies directly to `Document.form_fields`
//! (`Command::is_content_edit` excludes all of them) and
//! `move_field`/`resize_field`/`restyle_field` are infallible
//! (`pdf-form::ops`'s own doc) — so there is no validate-before-record probe.
//!
//! A save→reopen→re-render cycle there is, though, and that is where a form
//! field parts company with an annotation. A field is a `/Widget`, which
//! pdfium rasterizes from its own `/AP`, and the canvas lets it: the overlay
//! draws a value only where pdfium has nothing
//! (`selection::overlay_owns_field_value`), because the real `/DA` font and
//! the real comb and multiline layout are things an overlay can only
//! approximate. The price of that is this refresh. Without it the canvas
//! would keep showing a field exactly as the opened file had it, however the
//! user moved, restyled or deleted it.
//!
//! [`command`] pays it directly — placing, moving, resizing, restyling and
//! renaming are discrete gestures, one refresh each. [`fill_command`] must
//! not: `SetFieldValue` is recorded on every keystroke, and a save and reopen
//! per keystroke is neither affordable nor survivable by the `Entry` being
//! typed into. `fill::connect_settle` spends it once, when focus leaves the
//! fill panel.

use pdf_document::{Command, Document};

use crate::app::content_edit::inspector;
use crate::app::i18n::tr;
use crate::app::selection;
use crate::app::state::{annotation_model_unavailable, DocumentSession, Viewer};

use super::toolbar::update_forms_controls;

const NO_DOCUMENT: &str = "forms-no-document";

/// The permission gate for a *structural* form-field edit — placing,
/// moving, resizing, or restyling a field, as opposed to filling one in
/// (T-142's job, not this module's).
///
/// ISO 32000-1 Table 22 bit 6 ("Add or modify text annotations, fill in
/// interactive form fields") only covers filling in an *existing* field on
/// its own; the same bit's text continues "…and, if bit 4 is also set,
/// create or modify interactive form fields (including signature fields)".
/// A document can grant bit 6 without bit 4 — real and legal, and this
/// crate's `annotation_editing_is_allowed`/`content_editing_is_allowed`
/// already deliberately keep those two bits independent
/// (`core/pdf-manip/src/security.rs`) — so gating structural edits on the
/// annotate bit alone would let this shell create/move/resize/restyle
/// fields a document never actually authorized. Every entry point in this
/// module that records a structural command must call this, not
/// `Viewer::annotation_editing_refusal` directly.
pub(crate) fn structural_edit_refusal(viewer: &Viewer) -> Option<String> {
    viewer
        .annotation_editing_refusal()
        .or_else(|| viewer.content_edit_refusal())
}

/// Runs one form-field command against the open document, then reports the
/// outcome and repaints.
pub(super) fn command(
    viewer: &Viewer,
    operation: impl FnOnce(&mut DocumentSession) -> Result<String, String>,
) {
    if let Some(refusal) = structural_edit_refusal(viewer) {
        viewer.refuse(&refusal);
        return;
    }
    let before = inspector::before_edit(viewer);
    let result = {
        let mut state = viewer.state.borrow_mut();
        match state.session.as_mut() {
            Some(session) => operation(session),
            None => Err(tr(NO_DOCUMENT)),
        }
    };
    let recorded = match result {
        Ok(message) => {
            if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
                session.edit_revision += 1;
                session.unsaved_to_disk = true;
            }
            // As after an annotation's edit: a content selection outlives it.
            inspector::after_edit(viewer, before);
            viewer.info(&message);
            Some(message)
        }
        Err(error) => {
            viewer.refuse(&error);
            None
        }
    };
    update_forms_controls(viewer);
    selection::redraw(viewer);
    // Only on success: a refused or failed command recorded nothing, so the
    // raster already matches the model and a reopen would cost a full rebuild
    // for no change. See the module doc for why this runs at all.
    //
    // The command's own message is handed on rather than replaced: the
    // refresh is what finally puts the result on the canvas, so it should
    // leave "Field moved." up, not a generic word for all six commands.
    if let Some(message) = recorded {
        crate::app::write::refresh_preview(viewer, message);
    }
}

/// The editable model for the open document — mirrors
/// `annotations::command::model`. Reports `annotation_model_unavailable`
/// rather than a forms-specific message: this path is unreachable in
/// practice, since [`structural_edit_refusal`] already requires the
/// annotate permission (and with it the built model it depends on) before
/// [`command`] ever calls an operation that reaches here.
pub(super) fn model(session: &mut DocumentSession) -> Result<&mut Document, String> {
    session
        .document_model
        .as_mut()
        .ok_or_else(annotation_model_unavailable)
}

/// Records `command` in the document's own `EditLog` — mirrors
/// `annotations::command::apply_command`.
pub(super) fn apply_command(document: &mut Document, command: Command) {
    let mut log = std::mem::take(&mut document.pending_edits);
    log.apply(document, command);
    document.pending_edits = log;
}

/// Runs one form-field **fill** command — setting a field's current value
/// (T-142) — then reports the outcome and repaints. The fill twin of
/// [`command`], with two deliberate differences:
///
/// - Gated on [`Viewer::annotation_editing_refusal`] alone, not
///   [`structural_edit_refusal`]: filling in an *existing* field is covered
///   by ISO 32000-1 Table 22 bit 6 by itself — see that function's own doc
///   for why placing/moving/restyling a field needs the extra bit and this
///   does not.
/// - Never calls `update_forms_controls`: that rebuilds the fill panel's
///   rows from the model (`fill::refresh`), and this is what just recorded
///   the very value that would be rebuilt from — running it here would
///   destroy the `Entry`/`DropDown`/`CheckButton` the user is still
///   interacting with and drop focus on every keystroke. Nothing else the
///   forms toolbar's sensitivity depends on can change from a fill, so
///   skipping it costs nothing.
pub(super) fn fill_command(
    viewer: &Viewer,
    operation: impl FnOnce(&mut DocumentSession) -> Result<String, String>,
) {
    if let Some(refusal) = viewer.annotation_editing_refusal() {
        viewer.refuse(&refusal);
        return;
    }
    let before = inspector::before_edit(viewer);
    let result = {
        let mut state = viewer.state.borrow_mut();
        match state.session.as_mut() {
            Some(session) => operation(session),
            None => Err(tr(NO_DOCUMENT)),
        }
    };
    match result {
        Ok(message) => {
            if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
                session.edit_revision += 1;
                session.unsaved_to_disk = true;
            }
            // As after an annotation's edit: a content selection outlives it.
            inspector::after_edit(viewer, before);
            viewer.info(&message);
        }
        Err(error) => viewer.refuse(&error),
    }
    selection::redraw(viewer);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::content_edit::test_support::Fixture;
    use crate::app::content_edit::tracked::testing::{click, page, BLUE};
    use crate::app::content_edit::{offers, turning};

    fn handle_is_there(fixture: &Fixture) -> bool {
        let viewer = fixture.viewer();
        turning::handle(viewer, &viewer.state.borrow(), 0).is_some()
    }

    /// Neither kind of form edit lets go of the shape selected on the page,
    /// so neither takes its rotation handle away.
    #[gtk::test]
    fn gtk_ui_a_form_edit_leaves_the_selection_its_rotation_handle() {
        let fixture = page();
        click(&fixture, BLUE);
        assert!(handle_is_there(&fixture));
        fill_command(fixture.viewer(), |_| Ok("filled".to_string()));
        assert!(handle_is_there(&fixture), "after a fill");
        command(fixture.viewer(), |_| Ok("moved".to_string()));
        assert!(handle_is_there(&fixture), "after a field was changed");
    }

    /// A value typed in a field asks the page nothing: asking copies the
    /// document.
    #[gtk::test]
    fn gtk_ui_a_fill_does_not_ask_the_page_about_the_selection() {
        let fixture = page();
        click(&fixture, BLUE);
        let asked = offers::queries_of(|| {
            fill_command(fixture.viewer(), |session| {
                let fill = Command::SetFieldValue {
                    id: pdf_document::FormFieldId(1),
                    from: pdf_document::FieldValue::Text(String::new()),
                    to: pdf_document::FieldValue::Text("typed".to_string()),
                };
                apply_command(model(session)?, fill);
                Ok("filled".to_string())
            });
        });
        assert_eq!(asked, 0);
        assert!(handle_is_there(&fixture));
    }
}

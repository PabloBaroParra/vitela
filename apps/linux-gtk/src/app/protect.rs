//! Protect: giving a document password protection it does not already have.
//!
//! The mode bar's "Protect" button and Home's "Protect" tile both land here, the
//! same way Annotate/Edit/Sign land on their own controls — except this one
//! opens a dialog instead of revealing a panel, because there is no ambient
//! state to reveal: protection is a decision made once, with two passwords,
//! and then written.
//!
//! ## Two passwords, not one
//!
//! Every consumer PDF tool asks for "a password". A PDF has **two** password
//! roles, and they are not interchangeable:
//!
//! - the **open** (user) password, without which the file does not open;
//! - the **permissions** (owner) password, which governs what a reader may do
//!   with the file once open, and which bypasses the restrictions.
//!
//! A single-field dialog has to write one string into both roles, which means
//! everyone who can open the document can also lift its restrictions. That is
//! not a simplification, it is a different security policy — and it is
//! precisely the substitution `pdf_save::RewriteBlocker::IncompleteCredentials`
//! refuses to make on its own when it meets a document that knows only one of
//! its two passwords. Doing by hand what the core refuses to do silently would
//! be a strange thing for this shell to do, so the dialog asks for both and
//! [`validate`] refuses to let them be equal.
//!
//! ## What is *not* decided here
//!
//! The `/P` permission bitmask is written wide open ([`GRANTED_PERMISSIONS`]).
//! Protection here means "this file needs a password", not "this file forbids
//! printing" — a restrictions matrix is its own feature with its own UI, and
//! inventing a default for it would silently impose a policy the user never
//! chose.
//!
//! ## Where the work happens
//!
//! This module owns the dialog and the policy; `write::begin_protect`
//! onwards owns the chooser → confirm → background-save → reopen chain, next
//! to the `save` and `sign` chains it is modelled on.

use gtk::prelude::*;
use gtk::{
    ApplicationWindow, Box as GtkBox, Button, Label, Orientation as GtkOrientation, PasswordEntry,
    Window,
};
use pdf_document::{
    Credential, EncryptionCredentials, Permissions, SecurityContext, SecurityHandler,
};

use crate::app::dialog::{action_row, close_on_escape, Primary};
use crate::app::i18n::tr;
use crate::app::state::{SessionToken, Viewer};
use crate::app::write::{self, ProtectRequest};

/// The `/P` bitmask written into a newly protected document: every
/// permission granted. See the module doc — the passwords are the access
/// control, not a restrictions matrix this dialog never asked about.
///
/// The low two bits are reserved by the PDF spec and must be 0, which is what
/// makes this `…FC` rather than `…FF`.
const GRANTED_PERMISSIONS: u32 = 0xFFFF_FFFC;

/// The handler a new protection is written with.
///
/// AES-128 rather than RC4-128: both are implemented by
/// `pdf_save::build_encryption_state`, and RC4 is only still there to
/// *reproduce* the encryption of documents that arrive carrying it. Nothing
/// should create new RC4 documents in 2026.
const NEW_PROTECTION_HANDLER: SecurityHandler = SecurityHandler::Aes128;

/// Why this document cannot be protected, or `None` when it can.
///
/// Two gates, asked in the order the user would hit them:
///
/// - [`Viewer::content_edit_refusal`] — the general "modify the contents of
///   this document" permission bit, the same one the metadata panel reads.
///   Rewriting a file with a new encryption dictionary is squarely a
///   modification, and none of the narrower bits (annotate, extract, print,
///   assembly) describe it.
/// - [`Viewer::full_rewrite_refusal`] — whether this document's *existing*
///   encryption can survive the rewrite that writing new protection requires.
///   Unprotected documents answer `None` here (there is nothing to
///   reproduce), so this only bites when re-protecting a document that was
///   opened with just one of its two passwords — in which case the user is
///   told to reopen with both, which is exactly what changing its passwords
///   needs.
pub(crate) fn protection_refusal(viewer: &Viewer) -> Option<String> {
    viewer
        .content_edit_refusal()
        .or_else(|| viewer.full_rewrite_refusal())
}

/// Opens the Protect dialog, or says why it cannot.
pub(crate) fn begin_protect(viewer: &Viewer) {
    let Some(window) = viewer.window() else {
        return;
    };
    if !crate::app::content_edit::editor::commit_open_retype(viewer) {
        return;
    }
    if let Some(refusal) = protection_refusal(viewer) {
        viewer.refuse(&refusal);
        return;
    }
    if viewer.state.borrow().session.is_none() {
        viewer.refuse(&tr("protect-no-document"));
        return;
    }
    prompt_for_passwords(
        &window,
        viewer,
        {
            let viewer = viewer.clone();
            move || viewer.info(&tr("protect-cancelled"))
        },
        write::begin_protect,
    );
}

/// What the two entries have to satisfy before a save is attempted, as a
/// pure function of their text so it can be tested without a dialog.
///
/// Returns the message id of the hint to show, or `None` when the pair is
/// usable.
fn validate(open_password: &str, permissions_password: &str) -> Option<&'static str> {
    if open_password.is_empty() {
        return Some("protect-open-missing");
    }
    if permissions_password.is_empty() {
        return Some("protect-permissions-missing");
    }
    if open_password == permissions_password {
        return Some("protect-same-passwords");
    }
    None
}

/// The protection the two entries describe.
pub(crate) fn requested_protection(
    open_password: &str,
    permissions_password: &str,
) -> SecurityContext {
    SecurityContext {
        handler: NEW_PROTECTION_HANDLER,
        // `Owner` is what the person applying the protection holds: they
        // chose both passwords, so they are not merely a reader of the
        // result.
        credential: Credential::Owner,
        credentials: EncryptionCredentials::both(open_password, permissions_password),
        permissions: Permissions(GRANTED_PERMISSIONS),
    }
}

/// The dialog: two `PasswordEntry` rows, an error label, Cancel/Protect.
///
/// Modelled on `document::prompt_for_password` and
/// `sign::prompt_for_pfx_password`, with one entry more and no background
/// work of its own — validation is synchronous, and everything after it is
/// `proceed` (`write::begin_protect`'s chooser chain). `on_cancel` runs when
/// the user backs out — Cancel, Escape or the title bar — and never after a
/// submit.
fn prompt_for_passwords(
    window: &ApplicationWindow,
    viewer: &Viewer,
    on_cancel: impl Fn() + 'static,
    proceed: impl Fn(&ApplicationWindow, &Viewer, ProtectRequest) + 'static,
) {
    let proceed = std::rc::Rc::new(proceed);
    let content = GtkBox::new(GtkOrientation::Vertical, 8);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.set_margin_start(12);
    content.set_margin_end(12);
    let dialog = Window::builder()
        .transient_for(window)
        .modal(true)
        .title(tr("protect-dialog-title"))
        .child(&content)
        .build();

    let open_label = Label::new(Some(&tr("protect-open-label")));
    open_label.set_xalign(0.0);
    let open_entry = PasswordEntry::builder().show_peek_icon(true).build();

    let permissions_label = Label::new(Some(&tr("protect-permissions-label")));
    permissions_label.set_xalign(0.0);
    let permissions_entry = PasswordEntry::builder().show_peek_icon(true).build();
    // The one thing a user cannot be expected to know: why a PDF wants two.
    permissions_entry.set_tooltip_text(Some(&tr("protect-permissions-tooltip")));

    let error_label = Label::new(None);
    error_label.set_xalign(0.0);
    error_label.set_wrap(true);

    let cancel = Button::with_label(&tr("protect-cancel"));
    let protect = Button::with_label(&tr("protect-accept"));
    let buttons = action_row(&dialog, &[], &cancel, &protect, Primary::Suggested);

    content.append(&open_label);
    content.append(&open_entry);
    content.append(&permissions_label);
    content.append(&permissions_entry);
    content.append(&error_label);
    content.append(&buttons);
    open_entry.grab_focus();

    // The passwords protect the document this dialog was opened over, and
    // no other: a submit after the active tab changed is refused.
    let bound = crate::app::tabs::bind_active(viewer);
    let submit = {
        let window = window.clone();
        let viewer = viewer.clone();
        let dialog = dialog.clone();
        let open_entry = open_entry.clone();
        let permissions_entry = permissions_entry.clone();
        let error_label = error_label.clone();
        move || {
            if !bound.ensure_active_or_report(&viewer) {
                dialog.destroy();
                return;
            }
            let open_password = open_entry.text().to_string();
            let permissions_password = permissions_entry.text().to_string();
            if let Some(message) = validate(&open_password, &permissions_password) {
                error_label.set_text(&tr(message));
                return;
            }
            match build_request(&viewer, &open_password, &permissions_password) {
                Some(request) => {
                    dialog.destroy();
                    proceed(&window, &viewer, request);
                }
                None => error_label.set_text(&tr("protect-not-protectable")),
            }
        }
    };

    protect.connect_clicked({
        let submit = submit.clone();
        move |_| submit()
    });
    // Enter in the first entry moves on rather than submitting a half-filled
    // form; Enter in the second submits, the same as every other prompt in
    // this shell.
    open_entry.connect_activate({
        let permissions_entry = permissions_entry.clone();
        move |_| {
            permissions_entry.grab_focus();
        }
    });
    permissions_entry.connect_activate({
        let submit = submit.clone();
        move |_| submit()
    });
    // Cancel, Escape and the title bar's close are one answer: `close` runs
    // `close-request`, which `destroy` — how a submit takes the dialog
    // down — does not.
    cancel.connect_clicked({
        let dialog = dialog.clone();
        move |_| dialog.close()
    });
    dialog.connect_close_request(move |_| {
        on_cancel();
        gtk::glib::Propagation::Proceed
    });
    close_on_escape(&dialog);

    dialog.present();
}

/// Bundles what the save needs out of the live session.
///
/// `None` when the session has no editable model or no save backing — the
/// same two things an ordinary save needs, checked here so the dialog can say
/// so before a chooser opens rather than after one is dismissed.
fn build_request(
    viewer: &Viewer,
    open_password: &str,
    permissions_password: &str,
) -> Option<ProtectRequest> {
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    Some(ProtectRequest {
        token: SessionToken {
            generation: state.generation,
            edit_revision: session.edit_revision,
        },
        document: session.document_model.clone()?,
        backing: session.save_backing.clone()?,
        sources: session.imported_sources.clone(),
        protection: requested_protection(open_password, permissions_password),
        base_breaks_signatures: session.base_breaks_signatures,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::dialog::test_support::{
        assert_no_cancel_after_submit, assert_one_cancel_per_back_out, counter, dialog_titled, Host,
    };
    use crate::app::ui_tests::built_ui;

    /// The gate a cold start hits. The mode-bar button and the Home tile are both
    /// live with no document open -- they route through the file chooser
    /// first -- so reaching this function without a session has to say so,
    /// rather than open a dialog asking for two passwords to protect nothing.
    ///
    /// It also pins the window recovery: `begin_protect` returns silently
    /// when `Viewer::window` finds no `ApplicationWindow` to parent a modal
    /// against, so a status message here is proof that lookup worked.
    #[gtk::test]
    fn gtk_ui_protecting_without_an_open_document_is_refused() {
        let built = built_ui();

        begin_protect(&built.viewer);

        assert_eq!(
            built.viewer.last_said().as_str(),
            "Open a PDF before protecting it."
        );

        built.window.close();
    }

    /// Cancel, Escape and the title bar each report one cancel.
    #[gtk::test]
    fn gtk_ui_every_way_out_reports_one_cancel() {
        let host = Host::new();
        assert_one_cancel_per_back_out(
            &tr("protect-dialog-title"),
            &tr("protect-cancel"),
            |on_cancel| prompt_for_passwords(host.window(), host.viewer(), on_cancel, |_, _, _| {}),
        );
    }

    /// Two valid passwords over an open document: a submit, not a cancel.
    #[gtk::test]
    fn gtk_ui_protecting_reports_no_cancel() {
        let host = Host::new();
        crate::app::tabs::open_and_wait(
            host.window(),
            host.viewer(),
            crate::app::state::DocumentSource::Embedded(crate::app::document::SAMPLE_PDF),
        );
        let (submits, on_submit) = counter();
        assert_no_cancel_after_submit(
            &tr("protect-dialog-title"),
            &tr("protect-accept"),
            |on_cancel| {
                prompt_for_passwords(host.window(), host.viewer(), on_cancel, move |_, _, _| {
                    on_submit()
                });
                let dialog = dialog_titled(&tr("protect-dialog-title"));
                let entries = password_entries(dialog.upcast_ref());
                assert_eq!(entries.len(), 2, "the open and the permissions password");
                entries[0].set_text("open-pw");
                entries[1].set_text("perms-pw");
            },
        );
        assert_eq!(submits.get(), 1, "{}", host.viewer().last_said());
    }

    fn password_entries(widget: &gtk::Widget) -> Vec<PasswordEntry> {
        let mut found = Vec::new();
        if let Some(entry) = widget.downcast_ref::<PasswordEntry>() {
            found.push(entry.clone());
        }
        let mut child = widget.first_child();
        while let Some(current) = child {
            found.extend(password_entries(&current));
            child = current.next_sibling();
        }
        found
    }

    #[test]
    fn an_empty_open_password_is_refused() {
        assert!(validate("", "perms").is_some());
    }

    #[test]
    fn an_empty_permissions_password_is_refused() {
        assert!(validate("open", "").is_some());
    }

    /// The decision this dialog exists to enforce: one password in both roles
    /// is a different security policy, not a shorter form.
    #[test]
    fn the_same_password_in_both_roles_is_refused() {
        assert!(validate("hunter2", "hunter2").is_some());
    }

    #[test]
    fn two_different_passwords_are_accepted() {
        assert_eq!(validate("open-pw", "perms-pw"), None);
    }

    /// Every hint `validate` can return, then the dialog's own text, in the
    /// order the user meets them.
    fn dialog_text() -> Vec<String> {
        [
            validate("", "perms"),
            validate("open", ""),
            validate("same", "same"),
        ]
        .into_iter()
        .map(|hint| tr(hint.expect("each pair is refused")))
        .chain(
            [
                "protect-no-document",
                "protect-dialog-title",
                "protect-open-label",
                "protect-permissions-label",
                "protect-permissions-tooltip",
                "protect-cancel",
                "protect-accept",
                "protect-not-protectable",
                "protect-cancelled",
            ]
            .map(tr),
        )
        .collect()
    }

    #[test]
    fn the_dialog_keeps_its_english() {
        assert_eq!(
            dialog_text(),
            [
                "Enter the password the document will ask for when it is opened.",
                "Enter the permissions password.",
                "The two passwords must be different. If they were the same, everyone who can \
                 open the document could also change what it permits.",
                "Open a PDF before protecting it.",
                "Protect with a password",
                "Password to open the document",
                "Permissions password",
                "Governs what readers may do with the document once it is open, and lifts those \
                 restrictions for whoever holds it. It must not be the same as the open password.",
                "Cancel",
                "Protect",
                "This document cannot be protected.",
                "Protection cancelled.",
            ]
        );
    }

    #[test]
    fn the_dialog_speaks_spanish() {
        use crate::app::i18n::{speak, Language};
        let _spanish = speak(Language::Spanish);

        assert_eq!(
            dialog_text(),
            [
                "Introduce la contraseña que pedirá el documento al abrirlo.",
                "Introduce la contraseña de permisos.",
                "Las dos contraseñas deben ser distintas. Si fueran iguales, cualquiera que \
                 pueda abrir el documento podría cambiar también lo que permite.",
                "Abre un PDF antes de protegerlo.",
                "Proteger con contraseña",
                "Contraseña para abrir el documento",
                "Contraseña de permisos",
                "Determina qué pueden hacer los lectores con el documento una vez abierto y \
                 levanta esas restricciones para quien la tenga. No puede ser igual que la \
                 contraseña de apertura.",
                "Cancelar",
                "Proteger",
                "Este documento no se puede proteger.",
                "Protección cancelada.",
            ]
        );
    }

    /// The context handed to `pdf-save` must carry *both* roles, or
    /// `build_encryption_state` refuses it as `IncompleteCredentials` — the
    /// refusal would arrive as an error string long after the dialog closed.
    #[test]
    fn the_requested_protection_carries_both_password_roles() {
        let protection = requested_protection("open-pw", "perms-pw");

        assert_eq!(
            protection.credentials.complete(),
            Some(("open-pw", "perms-pw"))
        );
        assert_eq!(protection.handler, SecurityHandler::Aes128);
        assert_eq!(protection.permissions, Permissions(GRANTED_PERMISSIONS));
    }
}

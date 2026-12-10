//! The Export images dialog itself: the widgets, and the one handler that
//! reads them.
//!
//! Every rule the handler applies — which pages a choice names, whether a page
//! can be rastered at the chosen resolution, what the status line says
//! afterwards — lives in `options`, as a plain function of its arguments. A
//! rule worth a test should not need three widgets driven to reach it, and a
//! widget tree is not where a reader should have to go looking for the
//! reason the DPI ceiling is 400.

use gtk::prelude::*;
use gtk::{
    ApplicationWindow, Box as GtkBox, Button, CheckButton, DropDown, Entry, Label,
    Orientation as GtkOrientation, SpinButton, Window,
};

use crate::app::dialog::{action_row, close_on_escape, Primary};
use crate::app::i18n::{tr, tr_args};

use super::options::{
    format_at, oversized_page, resolve_pages, ExportOptions, PageChoice, DEFAULT_DPI, FORMATS,
    MAX_DPI, MIN_DPI,
};

/// The dialog. Calls `submit` with the validated options once every answer is
/// usable; says why in its own error label when one is not, so a mistyped
/// range never costs the user the folder chooser.
pub(super) fn prompt_for_options<F>(
    window: &ApplicationWindow,
    page_sizes: Vec<(f32, f32)>,
    current_page: u32,
    on_cancel: impl Fn() + 'static,
    submit: F,
) where
    F: Fn(&ApplicationWindow, ExportOptions) + 'static,
{
    let total_pages = page_sizes.len() as u32;

    let content = GtkBox::new(GtkOrientation::Vertical, 8);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.set_margin_start(12);
    content.set_margin_end(12);
    let dialog = Window::builder()
        .transient_for(window)
        .modal(true)
        .title(tr("export-dialog-title"))
        .child(&content)
        .build();

    let pages_label = Label::new(Some(&tr("export-pages-label")));
    pages_label.set_xalign(0.0);
    let all = CheckButton::with_label(&tr("export-all-pages"));
    all.set_active(true);
    let current = CheckButton::with_label(&tr("export-current-page"));
    current.set_group(Some(&all));
    let custom = CheckButton::with_label(&tr("export-custom-pages"));
    custom.set_group(Some(&all));
    let custom_entry = Entry::builder()
        .placeholder_text("1-3,7")
        .sensitive(false)
        .build();
    // The entry belongs to its radio button, so it wakes with it rather than
    // sitting live next to an unselected choice.
    custom.connect_toggled({
        let custom_entry = custom_entry.clone();
        move |button| {
            custom_entry.set_sensitive(button.is_active());
            if button.is_active() {
                custom_entry.grab_focus();
            }
        }
    });
    let custom_row = GtkBox::new(GtkOrientation::Horizontal, 8);
    custom_row.append(&custom);
    custom_row.append(&custom_entry);

    let format_label = Label::new(Some(&tr("export-format-label")));
    format_label.set_xalign(0.0);
    let names: Vec<&str> = FORMATS.iter().map(|&(name, _)| name).collect();
    let format = DropDown::from_strings(&names);

    let dpi_label = Label::new(Some(&tr("export-resolution-label")));
    dpi_label.set_xalign(0.0);
    let dpi = SpinButton::with_range(MIN_DPI, MAX_DPI, 1.0);
    dpi.set_value(DEFAULT_DPI);

    let error_label = Label::new(None);
    error_label.set_xalign(0.0);
    error_label.set_wrap(true);

    let cancel = Button::with_label(&tr("export-cancel"));
    let export = Button::with_label(&tr("export-accept"));
    let buttons = action_row(&dialog, &[], &cancel, &export, Primary::Suggested);

    content.append(&pages_label);
    content.append(&all);
    content.append(&current);
    content.append(&custom_row);
    content.append(&format_label);
    content.append(&format);
    content.append(&dpi_label);
    content.append(&dpi);
    content.append(&error_label);
    content.append(&buttons);

    export.connect_clicked({
        let window = window.clone();
        let dialog = dialog.clone();
        let error_label = error_label.clone();
        let all = all.clone();
        let current = current.clone();
        let custom_entry = custom_entry.clone();
        let format = format.clone();
        let dpi = dpi.clone();
        move |_| {
            let choice = if all.is_active() {
                PageChoice::All
            } else if current.is_active() {
                PageChoice::Current
            } else {
                PageChoice::Custom
            };
            let pages = match resolve_pages(
                choice,
                custom_entry.text().as_str(),
                current_page,
                total_pages,
            ) {
                Ok(pages) => pages,
                Err(message) => {
                    error_label.set_text(&message);
                    return;
                }
            };
            let dpi = dpi.value_as_int().max(1) as u32;
            if let Some(page) = oversized_page(&page_sizes, &pages, dpi) {
                error_label.set_text(&tr_args(
                    "export-page-too-large",
                    &[("page", page.into()), ("dpi", dpi.into())],
                ));
                return;
            }
            dialog.destroy();
            submit(
                &window,
                ExportOptions {
                    pages,
                    dpi,
                    format: format_at(format.selected()),
                },
            );
        }
    });
    // Cancel, Escape and the title bar's close are one answer: `close` runs
    // `close-request`, which `destroy` — how Export takes the dialog down —
    // does not.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::dialog::test_support::{
        assert_no_cancel_after_submit, assert_one_cancel_per_back_out, counter, Host,
    };

    /// Two US Letter pages: small enough that the default DPI is accepted.
    fn pages() -> Vec<(f32, f32)> {
        vec![(612.0, 792.0); 2]
    }

    /// Cancel, Escape and the title bar each report one cancel.
    #[gtk::test]
    fn gtk_ui_every_way_out_reports_one_cancel() {
        let host = Host::new();
        assert_one_cancel_per_back_out(
            &tr("export-dialog-title"),
            &tr("export-cancel"),
            |on_cancel| prompt_for_options(host.window(), pages(), 0, on_cancel, |_, _| {}),
        );
    }

    #[gtk::test]
    fn gtk_ui_exporting_reports_no_cancel() {
        let host = Host::new();
        let (submits, on_submit) = counter();
        assert_no_cancel_after_submit(
            &tr("export-dialog-title"),
            &tr("export-accept"),
            |on_cancel| {
                prompt_for_options(host.window(), pages(), 0, on_cancel, move |_, _| {
                    on_submit()
                })
            },
        );
        assert_eq!(submits.get(), 1);
    }
}

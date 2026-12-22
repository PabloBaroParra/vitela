//! The "Repeat on other pages" dialog: which pages, and how many that is.
//! Every rule it applies lives in `options`.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{
    accessible, ApplicationWindow, Box as GtkBox, Button, CheckButton, Entry, Label,
    Orientation as GtkOrientation, Window,
};

use super::options::{count_line, PageChoice, Pages};
use crate::app::dialog::{action_row, close_on_escape, Primary};
use crate::app::i18n::tr;

/// Asks which of `pages` get a copy. One line says how many the answer so
/// far comes to, or why it is none, and Repeat is off while it is.
///
/// Calls `submit` with zero-based positions. The dialog closes only when it
/// answers `Ok`: a refusal, a page that is too small for one, takes that
/// line's place and leaves the reader to choose others.
pub(super) fn prompt_for_pages<F>(
    window: &ApplicationWindow,
    pages: Pages,
    on_cancel: impl Fn() + 'static,
    submit: F,
) where
    F: Fn(Vec<u32>) -> Result<(), String> + 'static,
{
    let content = GtkBox::new(GtkOrientation::Vertical, 8);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.set_margin_start(12);
    content.set_margin_end(12);
    let dialog = Window::builder()
        .transient_for(window)
        .modal(true)
        .title(tr("edit-repeat-title"))
        .child(&content)
        .build();

    let heading = Label::new(Some(&tr("edit-repeat-pages")));
    heading.set_xalign(0.0);
    let all = CheckButton::with_label(&tr("edit-repeat-all"));
    all.set_active(true);
    let grouped = |key: &str| {
        let button = CheckButton::with_label(&tr(key));
        button.set_group(Some(&all));
        button
    };
    let odd = grouped("edit-repeat-odd");
    let even = grouped("edit-repeat-even");
    let range = grouped("edit-repeat-range");
    let entry = Entry::builder()
        .placeholder_text("1-3,7")
        .sensitive(false)
        .activates_default(true)
        .build();
    entry.update_property(&[accessible::Property::Label(&tr("edit-repeat-range"))]);
    let range_row = GtkBox::new(GtkOrientation::Horizontal, 8);
    range_row.append(&range);
    range_row.append(&entry);

    // A status, so that a screen reader says it when it changes.
    let outcome = Label::builder()
        .accessible_role(gtk::AccessibleRole::Status)
        .xalign(0.0)
        .wrap(true)
        .max_width_chars(48)
        .build();

    let cancel = Button::with_label(&tr("edit-repeat-cancel"));
    let accept = Button::with_label(&tr("edit-repeat-accept"));
    let buttons = action_row(&dialog, &[], &cancel, &accept, Primary::Suggested);

    content.append(&heading);
    for button in [&all, &odd, &even] {
        content.append(button);
    }
    content.append(&range_row);
    content.append(&outcome);
    content.append(&buttons);

    let chosen = Rc::new({
        let (odd, even, range) = (odd.clone(), even.clone(), range.clone());
        let entry = entry.clone();
        move || {
            let choice = if odd.is_active() {
                PageChoice::Odd
            } else if even.is_active() {
                PageChoice::Even
            } else if range.is_active() {
                PageChoice::Range
            } else {
                PageChoice::AllOthers
            };
            pages.chosen(choice, entry.text().as_str())
        }
    });
    let update = {
        let (chosen, outcome, accept) = (chosen.clone(), outcome.clone(), accept.clone());
        move || {
            let chosen = chosen();
            accept.set_sensitive(chosen.is_ok());
            outcome.set_text(&chosen.map_or_else(|why| why, |pages| count_line(pages.len())));
        }
    };
    update();
    for button in [&all, &odd, &even, &range] {
        button.connect_toggled({
            let update = update.clone();
            // Each change toggles two of them; the one turned on is enough.
            move |button| {
                if button.is_active() {
                    update();
                }
            }
        });
    }
    // The entry wakes with its radio button, as in Export images.
    range.connect_toggled({
        let entry = entry.clone();
        move |button| {
            entry.set_sensitive(button.is_active());
            if button.is_active() {
                entry.grab_focus();
            }
        }
    });
    entry.connect_changed(move |_| update());

    accept.connect_clicked({
        let dialog = dialog.clone();
        move |_| {
            // Off while there is no answer, so there is one.
            let Ok(pages) = chosen() else {
                return;
            };
            match submit(pages) {
                Ok(()) => dialog.destroy(),
                Err(message) => outcome.set_text(&message),
            }
        }
    });
    // Cancel, Escape and the title bar's close are one answer: `close` runs
    // `close-request`, which `destroy` does not.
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
    all.grab_focus();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::dialog::test_support::{
        assert_no_cancel_after_submit, assert_one_cancel_per_back_out, counter, Host,
    };

    const PAGES: Pages = Pages {
        total: 3,
        source: 0,
    };

    #[gtk::test]
    fn gtk_ui_every_way_out_reports_one_cancel() {
        let host = Host::new();
        assert_one_cancel_per_back_out(
            &tr("edit-repeat-title"),
            &tr("edit-repeat-cancel"),
            |on_cancel| prompt_for_pages(host.window(), PAGES, on_cancel, |_| Ok(())),
        );
    }

    #[gtk::test]
    fn gtk_ui_repeating_reports_no_cancel() {
        let host = Host::new();
        let (submits, on_submit) = counter();
        assert_no_cancel_after_submit(
            &tr("edit-repeat-title"),
            &tr("edit-repeat-accept"),
            |on_cancel| {
                prompt_for_pages(host.window(), PAGES, on_cancel, move |pages| {
                    assert_eq!(pages, [1, 2]);
                    on_submit();
                    Ok(())
                })
            },
        );
        assert_eq!(submits.get(), 1);
    }
}

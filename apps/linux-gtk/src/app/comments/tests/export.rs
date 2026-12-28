//! Exporting a review summary (issue #911) against a real window: the
//! header's menu, which comments go (shown or all), the overwrite guard,
//! the file written and the status line. The native file chooser is
//! stepped over: `export::begin` hands its request to the test instead.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gtk::prelude::*;

use super::{labels, plain, prompts_over, reply, Window};
use crate::app::comments::column::WIDTH;
use crate::app::comments::export::{begin, confirm_and_write, destination, scope_dialog, Request};
use crate::app::comments::summary::{markdown, Format};
use crate::app::i18n::{speak, tr, Language};
use crate::app::palette::entries::{catalog, Availability, ClickTool, Target};
use crate::app::state::TextAccess;
use crate::app::test_support::{pump, wait_until};

type Slot = Rc<RefCell<Option<Request>>>;

impl Window {
    fn window_owner(&self) -> gtk::Window {
        self.built.window.clone().upcast()
    }

    fn query(&self, query: &str) {
        self.column().search.set_text(query);
        pump();
    }

    /// Starts an export in `format`, keeping the request the chooser would
    /// have been opened with.
    fn export(&self, format: Format) -> Slot {
        let slot: Slot = Rc::default();
        begin(self.viewer(), format, {
            let slot = slot.clone();
            move |_, _, request| *slot.borrow_mut() = Some(request)
        });
        pump();
        slot
    }

    /// Waits for a prompt and presses its button reading `label`.
    fn press(&self, label: &str) {
        let owner = self.window_owner();
        assert!(wait_until(|| prompts_over(&owner) > 0), "a prompt opened");
        let button = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
            .filter(|window| window.is_visible() && window.transient_for().as_ref() == Some(&owner))
            .find_map(|window| button_labelled(window.upcast_ref(), label))
            .unwrap_or_else(|| panic!("no {label:?} button"));
        button.emit_clicked();
        assert!(
            wait_until(|| prompts_over(&owner) == 0),
            "the prompt closed"
        );
        pump();
    }
}

fn button_labelled(widget: &gtk::Widget, label: &str) -> Option<gtk::Button> {
    if let Some(button) = widget.downcast_ref::<gtk::Button>() {
        if button.label().as_deref() == Some(label) {
            return Some(button.clone());
        }
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = button_labelled(&current, label) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

/// "Totals" (+ reply "Done"), "Typo", "Totals again".
fn three() -> Window {
    Window::new(
        1,
        vec![
            plain(1, 0, 100.0, "Totals"),
            reply(2, 0, 1, "Done"),
            plain(3, 0, 300.0, "Typo"),
            plain(4, 0, 500.0, "Totals again"),
        ],
    )
}

fn texts(request: &Request) -> Vec<String> {
    let threads = &request.summary.threads;
    threads.iter().map(|thread| thread.text.clone()).collect()
}

/// A fresh path in the temporary folder, removed first.
fn scratch(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("vitela-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

#[gtk::test]
fn gtk_ui_the_export_menu_offers_two_formats_then_a_flattened_copy_and_fits_the_column() {
    let window = three();
    let export = &window.column().export;
    assert!(export.is_visible() && export.is_sensitive());
    assert_eq!(export.tooltip_text().as_deref(), Some("Export summary"));
    assert!(
        export.is_focusable() || export.can_focus(),
        "reachable by Tab"
    );
    let popover = export.popover().expect("a menu");
    let entries = labels(popover.upcast_ref());
    assert_eq!(
        entries,
        [
            "Markdown (.md)…",
            "CSV spreadsheet (.csv)…",
            "Flatten annotations into a copy…"
        ]
    );
    // Laid out on a later frame: wait for it rather than read a width of 0.
    let root = &window.column().root;
    assert!(wait_until(|| root.width() > 0), "the column is laid out");
    let width = root.width();
    assert!(width > WIDTH - 4 && width <= WIDTH, "{width}");
}

#[gtk::test]
fn gtk_ui_with_nothing_hidden_every_comment_goes_without_a_question() {
    let window = three();
    let slot = window.export(Format::Markdown);
    let request = slot.borrow_mut().take().expect("the chooser opened");
    assert_eq!(prompts_over(&window.window_owner()), 0, "no question asked");
    assert_eq!(texts(&request), ["Totals", "Typo", "Totals again"]);
    assert_eq!(request.summary.total, 3);
    assert_eq!(request.summary.threads[0].replies[0].text, "Done");
    assert_eq!(request.file_name, "Fixture document-comments.md");
    assert_eq!(
        window
            .export(Format::Csv)
            .borrow()
            .as_ref()
            .map(|r| r.file_name.clone()),
        Some("Fixture document-comments.csv".to_string())
    );
}

#[gtk::test]
fn gtk_ui_with_a_search_the_question_offers_shown_or_all() {
    let window = three();
    window.query("totals");
    let slot = window.export(Format::Markdown);
    assert!(slot.borrow().is_none(), "asked first");
    window.press("Shown (2)");
    let request = slot.borrow_mut().take().expect("the chooser opened");
    assert_eq!(texts(&request), ["Totals", "Totals again"]);
    assert_eq!(request.summary.total, 3);

    let slot = window.export(Format::Markdown);
    window.press("All (3)");
    let request = slot.borrow_mut().take().expect("the chooser opened");
    assert_eq!(texts(&request), ["Totals", "Typo", "Totals again"]);

    let said = window.viewer().said_log();
    let slot = window.export(Format::Markdown);
    window.press(&tr("comments-cancel"));
    assert!(slot.borrow().is_none(), "nothing exported");
    assert!(said.borrow().contains(&tr("comments-export-cancelled")));
}

/// Enter takes the shown comments; Escape cancels. With none shown, only
/// All is offered.
#[gtk::test]
fn gtk_ui_the_scope_question_defaults_to_the_shown_comments() {
    let dialog = scope_dialog(2, 3);
    let buttons: Vec<String> = dialog.buttons().iter().map(|b| b.to_string()).collect();
    assert_eq!(
        buttons,
        [tr("comments-cancel"), "All (3)".into(), "Shown (2)".into()]
    );
    assert_eq!((dialog.default_button(), dialog.cancel_button()), (2, 0));
    let none = scope_dialog(0, 3);
    assert_eq!(none.buttons().len(), 2);
    assert_eq!(none.default_button(), 1);
}

#[gtk::test]
fn gtk_ui_a_hidden_column_exports_everything() {
    let window = three();
    window.query("totals");
    window.column().toggle.set_active(false);
    pump();
    let slot = window.export(Format::Markdown);
    let request = slot.borrow_mut().take().expect("no question asked");
    assert_eq!(request.summary.threads.len(), 3);
}

#[gtk::test]
fn gtk_ui_the_summary_is_written_and_the_status_line_says_where() {
    let window = three();
    let request = window
        .export(Format::Markdown)
        .borrow_mut()
        .take()
        .expect("a request");
    let path = scratch("summary.md");
    let said = window.viewer().said_log();
    confirm_and_write(
        &window.built.window,
        window.viewer(),
        path.clone(),
        Format::Markdown,
        request.summary.clone(),
    );
    let written = std::fs::read_to_string(&path).expect("written");
    let _ = std::fs::remove_file(&path);
    assert_eq!(written, markdown(&request.summary));
    assert!(
        written.contains("> Totals\n\n- **No author**: Done\n"),
        "{written}"
    );
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    assert!(said
        .borrow()
        .contains(&format!("Summary of 3 comments saved to {name}.")));
}

#[gtk::test]
fn gtk_ui_an_existing_file_is_replaced_only_when_confirmed() {
    let window = three();
    let request = window
        .export(Format::Csv)
        .borrow_mut()
        .take()
        .expect("a request");
    let path = scratch("summary.csv");
    std::fs::write(&path, "keep me").unwrap();
    let write = || {
        confirm_and_write(
            &window.built.window,
            window.viewer(),
            path.clone(),
            Format::Csv,
            request.summary.clone(),
        )
    };

    write();
    window.press(&tr("write-replace-cancel"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "keep me");

    // A second name for the old file: it keeps the old text when the summary
    // takes the file's place, and would show the new one had it been
    // written over the old, where a failure half way loses both.
    let old = path.with_extension("old");
    let _ = std::fs::remove_file(&old);
    std::fs::hard_link(&path, &old).unwrap();
    write();
    window.press(&tr("write-replace"));
    let written = std::fs::read_to_string(&path).unwrap();
    let kept = std::fs::read_to_string(&old).unwrap();
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(&old);
    assert_eq!(kept, "keep me");
    assert!(written.starts_with("\u{FEFF}Thread,Page,"), "{written}");
    assert!(
        written.contains("1,1,Note,Reply,No author,,,Open,Done\r\n"),
        "{written}"
    );
}

#[test]
fn a_typed_extension_decides_the_format() {
    let at = |name: &str, format| destination(PathBuf::from(name), format);
    assert_eq!(
        at("a.csv", Format::Markdown),
        (PathBuf::from("a.csv"), Format::Csv)
    );
    assert_eq!(
        at("a.MD", Format::Csv),
        (PathBuf::from("a.MD"), Format::Markdown)
    );
    assert_eq!(at("a", Format::Csv), (PathBuf::from("a.csv"), Format::Csv));
    assert_eq!(
        at("notes.v2", Format::Markdown),
        (PathBuf::from("notes.v2.md"), Format::Markdown)
    );
}

#[gtk::test]
fn gtk_ui_export_is_refused_where_text_extraction_is() {
    let window = three();
    let mut state = window.viewer().state.borrow_mut();
    state.session.as_mut().unwrap().text_access = TextAccess::Forbidden;
    drop(state);
    let said = window.viewer().said_log();
    let slot = window.export(Format::Markdown);
    let refusal = window.viewer().text_extraction_refusal().unwrap();
    assert!(slot.borrow().is_none());
    assert_eq!(prompts_over(&window.window_owner()), 0);
    assert!(said.borrow().contains(&refusal));
    let entry = catalog()
        .into_iter()
        .find(|entry| entry.target == Target::Click(ClickTool::ExportCommentsCsv))
        .expect("a palette entry");
    assert_eq!(
        entry.availability(window.viewer()),
        Availability::Refused(refusal)
    );
}

#[gtk::test]
fn gtk_ui_the_palette_entries_follow_the_comments() {
    let entries: Vec<_> = catalog()
        .into_iter()
        .filter(|entry| {
            matches!(
                entry.target,
                Target::Click(ClickTool::ExportCommentsMarkdown | ClickTool::ExportCommentsCsv)
            )
        })
        .collect();
    assert_eq!(entries.len(), 2);
    let empty = Window::new(1, Vec::new());
    for entry in &entries {
        assert_eq!(
            entry.availability(empty.viewer()),
            Availability::Refused(tr("comments-export-none"))
        );
    }
    drop(empty);
    let window = three();
    for entry in &entries {
        assert_eq!(entry.availability(window.viewer()), Availability::Available);
    }
}

#[gtk::test]
fn gtk_ui_the_export_reads_in_spanish() {
    let _spanish = speak(Language::Spanish);
    let window = three();
    assert_eq!(
        window.column().export.tooltip_text().as_deref(),
        Some("Exportar resumen")
    );
    window.query("totals");
    let slot = window.export(Format::Csv);
    window.press("Mostrados (2)");
    let request = slot.borrow_mut().take().expect("a request");
    assert_eq!(request.file_name, "Fixture document-comentarios.csv");
}

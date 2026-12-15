//! Remembering against a real window and a scratch file: what is applied
//! when a window is built, what is written when something changes, and that
//! none of it can get in the way of an open or a close.
//!
//! Every case goes through [`Remembering`], whose `Drop` turns remembering
//! off again before the window goes: `#[gtk::test]` cases share one thread,
//! and a timer or a write left behind would land in the next case.

use std::path::{Path, PathBuf};

use super::model::{Panels, State, WindowGeometry};
use super::store::tests::ScratchDir;
use super::*;
use crate::app::layout::{set_zoom, Zoom};
use crate::app::side_panel::Column;
use crate::app::state::DocumentSource;
use crate::app::test_support::{pump, wait_until, FileDocument};
use crate::app::DEFAULT_WINDOW_SIZE;

struct Remembering {
    document: FileDocument,
    scratch: ScratchDir,
}

impl Remembering {
    /// A window with remembering on, over a state file holding `text` —
    /// or no file at all, as on a first run.
    fn over(name: &str, text: Option<&str>) -> Self {
        let scratch = ScratchDir::new();
        let store = scratch.store();
        if let Some(text) = text {
            write_file(&store_file(&scratch), text.as_bytes());
        }
        let document = FileDocument::new(name);
        install_at(
            &document.built.window,
            &document.built.viewer,
            &document.built.chrome,
            store,
        );
        Self { document, scratch }
    }

    fn first_run(name: &str) -> Self {
        Self::over(name, None)
    }

    fn viewer(&self) -> &Viewer {
        &self.document.built.viewer
    }

    fn window(&self) -> &ApplicationWindow {
        &self.document.built.window
    }

    fn chrome(&self) -> &Chrome {
        &self.document.built.chrome
    }

    /// What the file holds now.
    fn written(&self) -> State {
        self.scratch.store().load()
    }

    fn timer_running(&self) -> bool {
        self.viewer().remembered.inner.pending.borrow().is_some()
    }

    fn zoom(&self) -> Option<Zoom> {
        let state = self.viewer().state.borrow();
        state.session.as_ref().map(|session| session.zoom)
    }

    /// Zooms in until the document scrolls, and scrolls it to `offset`.
    fn read_at(&self, zoom: Zoom, offset: f64) {
        set_zoom(self.viewer(), zoom);
        let vertical = self.viewer().scroll.vadjustment();
        assert!(
            wait_until(|| vertical.upper() - vertical.page_size() > offset),
            "the document must scroll past {offset}"
        );
        vertical.set_value(offset);
        pump();
    }
}

impl Drop for Remembering {
    fn drop(&mut self) {
        shut_down(self.viewer());
    }
}

fn store_file(scratch: &ScratchDir) -> PathBuf {
    scratch.0.join("state").join("vitela").join("session-state")
}

fn write_file(file: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
    std::fs::write(file, bytes).expect("the state file");
}

fn uri(path: &Path) -> String {
    gtk::gio::File::for_path(path).uri().to_string()
}

/// Shutting down waits for a write already under way, as `flush` does: the
/// case that dropped it is about to remove the folder that write is in.
#[gtk::test]
fn gtk_ui_shutting_down_waits_for_a_write_under_way() {
    let remembering = Remembering::first_run("remember-shut-down");
    let store = remembering
        .viewer()
        .remembered
        .inner
        .store
        .borrow()
        .clone()
        .expect("remembering is on");
    let finished = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (taken, take) = std::sync::mpsc::channel();
    let writer = std::thread::spawn({
        let finished = finished.clone();
        move || {
            let turn = store.hold_turn_for_test();
            taken.send(()).expect("the test is waiting");
            // Room for a shut-down that does not wait to return first. The
            // assertion below is about order, not about how long this is.
            std::thread::sleep(std::time::Duration::from_millis(100));
            // Still holding the turn: whoever takes it next sees this.
            finished.store(true, std::sync::atomic::Ordering::SeqCst);
            drop(turn);
        }
    });
    take.recv().expect("the writer took its turn");

    shut_down(remembering.viewer());

    let finished_first = finished.load(std::sync::atomic::Ordering::SeqCst);
    writer.join().expect("the writer finished");
    assert!(
        finished_first,
        "shutting down returned with the write still under way"
    );
    assert!(!remembering.viewer().remembered.enabled());
}

/// The document's record as the file holds it now, with its page, its
/// fraction and its zoom replaced — what another window that read further
/// in it would have written, on a clock reading `seen`.
fn rewrite_record(remembering: &Remembering, path: &Path, page_index: usize, seen: i64) {
    let file = store_file(&remembering.scratch);
    let text = std::fs::read_to_string(&file).expect("the state file");
    let record = format!(
        "document\t{seen}\t{page_index}\t0.5000\tfit-page\t{}",
        uri(path)
    );
    let rewritten: Vec<String> = text
        .lines()
        .map(|line| {
            if line.starts_with("document\t") && line.ends_with(&uri(path)) {
                record.clone()
            } else {
                line.to_owned()
            }
        })
        .collect();
    assert!(rewritten.contains(&record), "the file held the document");
    write_file(&file, (rewritten.join("\n") + "\n").as_bytes());
}

/// This window wrote where it was in a document and stays open; another
/// window reads further in it — on a clock behind this one — and writes.
/// This window's next write, over something unrelated, must not put its
/// older position back.
#[gtk::test]
fn gtk_ui_another_window_s_later_position_survives_this_window_s_next_write() {
    let remembering = Remembering::first_run("remember-other-window");
    let viewer = remembering.viewer();
    let path = remembering.document.open_file();
    remembering.read_at(Zoom::Custom(1.5), 300.0);
    flush(viewer);
    rewrite_record(&remembering, &path, 2, 1);

    remembering.window().set_default_size(1111, 700);
    flush(viewer);

    let written = remembering.written();
    let kept = written.document(&path).expect("the document");
    assert_eq!(kept.reading.page_index, 2, "the other window's page");
    assert!(kept.zoom == Zoom::FitPage, "and its zoom");
    assert_eq!(written.window.map(|window| window.width), Some(1111));
}

/// A write that failed put nothing on disk, so what this window recorded
/// still wins at the next one — over a record another window dated later.
#[gtk::test]
fn gtk_ui_after_a_failed_write_this_window_s_position_still_wins() {
    let scratch = ScratchDir::new();
    let file = store_file(&scratch);
    std::fs::create_dir_all(&file).expect("a folder where the file goes");
    let document = FileDocument::new("remember-failed-write");
    let viewer = &document.built.viewer;
    install_at(
        &document.built.window,
        viewer,
        &document.built.chrome,
        scratch.store(),
    );
    let remembering = Remembering { document, scratch };
    let path = remembering.document.open_file();
    remembering.read_at(Zoom::Custom(1.5), 300.0);
    flush(remembering.viewer());
    std::fs::remove_dir(&file).expect("the folder goes again");
    write_file(
        &file,
        format!(
            "document\t{}\t2\t0.5000\tfit-page\t{}\n",
            i64::MAX,
            uri(&path)
        )
        .as_bytes(),
    );

    remembering.window().set_default_size(1111, 700);
    flush(remembering.viewer());

    let kept = remembering.written().document(&path).expect("the document");
    assert!(kept.zoom == Zoom::Custom(1.5), "this window's zoom");
    assert_eq!(kept.reading.page_index, 0, "and its page");
}

/// A window a test builds remembers nothing: no store, no timer, nothing
/// to restore. Only `run` turns it on.
#[gtk::test]
fn gtk_ui_a_window_built_by_a_test_remembers_nothing() {
    let document = FileDocument::new("remember-off");
    let viewer = &document.built.viewer;
    let path = document.open_file();
    set_zoom(viewer, Zoom::Custom(2.0));
    pump();

    remember_active(viewer);
    flush(viewer);

    assert!(!viewer.remembered.enabled());
    assert!(viewer.remembered.inner.pending.borrow().is_none());
    assert!(saved_view(viewer, Some(&path), 3).is_none());
}

#[gtk::test]
fn gtk_ui_a_first_run_opens_at_the_default_size() {
    let remembering = Remembering::first_run("remember-first-run");

    assert_eq!(
        (
            remembering.window().default_width(),
            remembering.window().default_height()
        ),
        DEFAULT_WINDOW_SIZE
    );
    assert!(!remembering.window().is_maximized());
    assert!(remembering.chrome().show_pages.is_active());
    assert!(remembering.chrome().show_tools.is_active());
}

#[gtk::test]
fn gtk_ui_the_window_opens_at_the_size_it_was_left_at() {
    let remembering = Remembering::over("remember-size", Some("window\t1234\t777\t0\n"));

    assert_eq!(remembering.window().default_width(), 1234);
    assert_eq!(remembering.window().default_height(), 777);
    assert!(!remembering.window().is_maximized());
}

/// Maximized comes back maximized, over the size to return to.
#[gtk::test]
fn gtk_ui_a_window_left_maximized_opens_maximized() {
    let scratch = ScratchDir::new();
    write_file(&store_file(&scratch), b"window\t1234\t777\t1\n");
    let built = crate::app::ui_tests::built_ui();

    install_at(&built.window, &built.viewer, &built.chrome, scratch.store());

    assert!(built.window.is_maximized());
    assert_eq!(built.window.default_width(), 1234);
    shut_down(&built.viewer);
    built.window.close();
}

/// A resize starts the timer; the write holds the new size.
#[gtk::test]
fn gtk_ui_a_resized_window_is_written() {
    let remembering = Remembering::first_run("remember-resize");
    assert!(!remembering.timer_running(), "nothing has changed yet");

    remembering.window().set_default_size(1111, 700);
    assert!(remembering.timer_running(), "a change starts the timer");
    flush(remembering.viewer());

    assert!(
        !remembering.timer_running(),
        "the flush was the timer's write"
    );
    assert_eq!(
        remembering.written().window,
        Some(WindowGeometry {
            width: 1111,
            height: 700,
            maximized: false,
        })
    );
}

/// However many changes arrive, one timer runs: a drag is one write.
#[gtk::test]
fn gtk_ui_a_burst_of_changes_is_one_timer() {
    let remembering = Remembering::first_run("remember-burst");

    remembering.window().set_default_size(1100, 700);
    let first = remembering
        .viewer()
        .remembered
        .inner
        .pending
        .borrow()
        .as_ref()
        .map(|timer| timer.as_raw());
    for width in 1101..1120 {
        remembering.window().set_default_size(width, 700);
    }
    let last = remembering
        .viewer()
        .remembered
        .inner
        .pending
        .borrow()
        .as_ref()
        .map(|timer| timer.as_raw());

    assert!(first.is_some());
    assert_eq!(first, last, "the same timer, not a new one per change");
}

/// A window left alone writes nothing: with nothing new to say, a flush
/// does not even put back a file that was removed.
#[gtk::test]
fn gtk_ui_nothing_is_written_when_nothing_changed() {
    let remembering = Remembering::first_run("remember-idle");
    remembering.window().set_default_size(1111, 700);
    flush(remembering.viewer());
    let file = store_file(&remembering.scratch);
    assert!(file.exists());
    std::fs::remove_file(&file).expect("remove the file");

    flush(remembering.viewer());

    assert!(!file.exists());
}

/// Whatever the file holds, the window comes up — on its defaults — and
/// the next write replaces the damage.
#[gtk::test]
fn gtk_ui_a_damaged_file_is_the_defaults_and_is_replaced() {
    let remembering = Remembering::over("remember-damaged", None);
    shut_down(remembering.viewer());
    write_file(
        &store_file(&remembering.scratch),
        &[
            0xff, 0x00, b'w', b'i', b'n', b'd', b'o', b'w', b'\t', 0xfe, b'\n',
        ],
    );
    install_at(
        remembering.window(),
        remembering.viewer(),
        remembering.chrome(),
        remembering.scratch.store(),
    );

    assert_eq!(remembering.window().default_width(), DEFAULT_WINDOW_SIZE.0);
    remembering.document.open_file();
    remembering.window().set_default_size(1111, 700);
    flush(remembering.viewer());

    assert_eq!(
        remembering.written().window.map(|window| window.width),
        Some(1111)
    );
}

/// A state file that cannot be written — its place is taken by a folder —
/// costs nothing but the remembering: a document opens, is read, and its
/// tab closes as if the module were not there.
#[gtk::test]
fn gtk_ui_a_file_that_cannot_be_written_never_fails_an_open_or_a_close() {
    let scratch = ScratchDir::new();
    std::fs::create_dir_all(store_file(&scratch)).expect("a folder where the file goes");
    let document = FileDocument::new("remember-unwritable");
    let viewer = &document.built.viewer;
    install_at(
        &document.built.window,
        viewer,
        &document.built.chrome,
        scratch.store(),
    );

    document.open_file();
    set_zoom(viewer, Zoom::Custom(1.5));
    document.built.window.set_default_size(1111, 700);
    flush(viewer);
    assert_eq!(document.tab_count(), 1, "the open landed");

    crate::app::tabs::close::close_active(&document.built.window, viewer);
    flush(viewer);

    assert_eq!(document.tab_count(), 0, "and the close went through");
    shut_down(viewer);
}

/// The reading position and the zoom of a document are written when its
/// tab is closed, and come back when the file is opened again.
#[gtk::test]
fn gtk_ui_a_document_reopens_where_it_was_being_read() {
    let remembering = Remembering::first_run("remember-view");
    let viewer = remembering.viewer();
    let path = remembering.document.open_file();
    remembering.read_at(Zoom::Custom(1.5), 300.0);

    crate::app::tabs::close::close_active(remembering.window(), viewer);
    assert_eq!(remembering.document.tab_count(), 0);
    flush(viewer);
    assert!(
        remembering.written().document(&path).is_some(),
        "closing the tab recorded it"
    );

    remembering
        .document
        .open(DocumentSource::File(path.clone()));

    assert!(
        wait_until(|| {
            remembering.zoom() == Some(Zoom::Custom(1.5))
                && (viewer.scroll.vadjustment().value() - 300.0).abs() < 2.0
        }),
        "zoom and position come back, not {} at zoom factor {}",
        viewer.scroll.vadjustment().value(),
        crate::app::layout::current_zoom_factor(viewer)
    );
}

/// The same across two runs: what one window wrote, the next one reads.
#[gtk::test]
fn gtk_ui_the_next_run_reopens_a_document_where_the_last_one_left_it() {
    let first = Remembering::first_run("remember-run-one");
    let path = first.document.open_file();
    first.read_at(Zoom::Custom(2.0), 450.0);
    flush(first.viewer());
    let text = std::fs::read_to_string(store_file(&first.scratch)).expect("the state file");

    let second = Remembering::over("remember-run-two", Some(&text));
    second.document.open(DocumentSource::File(path.clone()));

    assert!(
        wait_until(|| {
            second.zoom() == Some(Zoom::Custom(2.0))
                && (second.viewer().scroll.vadjustment().value() - 450.0).abs() < 2.0
        }),
        "the second run lands at {}",
        second.viewer().scroll.vadjustment().value()
    );
}

/// The file was replaced by a shorter one since: the page that was being
/// read is gone, and the view goes to the top of the last page there is.
#[gtk::test]
fn gtk_ui_a_position_past_the_end_of_a_shorter_document_is_clamped() {
    let files = ScratchDir::new();
    let path = files.0.join("report.pdf");
    std::fs::write(&path, crate::app::document::SAMPLE_PDF).expect("the document");
    let text = format!("document\t10\t40\t0.5000\t2.0000\t{}\n", uri(&path));
    let remembering = Remembering::over("remember-clamp", Some(&text));
    let viewer = remembering.viewer();

    remembering.document.open(DocumentSource::File(path));

    assert!(wait_until(|| remembering.zoom() == Some(Zoom::Custom(2.0))));
    let vertical = viewer.scroll.vadjustment();
    let last_page_top = || {
        let state = viewer.state.borrow();
        let stack = &state.session.as_ref().expect("a session").page_stack;
        assert_eq!(stack.len(), 3, "the sample has three pages");
        stack.top(2)
    };
    assert!(
        wait_until(|| last_page_top() > 0.0 && (vertical.value() - last_page_top()).abs() < 2.0),
        "the top of the last page, {}, not {}",
        last_page_top(),
        vertical.value()
    );
}

/// What is handed to a restore: the remembered view, for a document that
/// still has pages and a file.
#[gtk::test]
fn gtk_ui_a_closed_document_s_view_is_there_to_restore() {
    let remembering = Remembering::first_run("remember-background");
    let viewer = remembering.viewer();
    let path = remembering.document.open_file();
    remembering.read_at(Zoom::Custom(1.5), 300.0);
    crate::app::tabs::close::close_active(remembering.window(), viewer);

    let saved = saved_view(viewer, Some(&path), 3).expect("the view is remembered");

    assert!(saved.zoom() == Zoom::Custom(1.5));
    assert!(
        saved_view(viewer, Some(&path), 0).is_none(),
        "no pages, no place"
    );
    assert!(saved_view(viewer, None, 3).is_none(), "no file, no record");
}

/// Leaving a tab records its document at once: by the time the timer
/// fires, another document is the one on screen.
#[gtk::test]
fn gtk_ui_switching_tabs_records_the_document_being_left() {
    let remembering = Remembering::first_run("remember-switch");
    let viewer = remembering.viewer();
    let path = remembering.document.open_file();
    remembering.read_at(Zoom::Custom(1.5), 300.0);

    remembering
        .document
        .open(DocumentSource::Embedded(crate::app::document::SAMPLE_PDF));
    assert_eq!(remembering.document.tab_count(), 2);

    let saved = saved_view(viewer, Some(&path), 3).expect("the tab left behind is recorded");
    assert!(saved.zoom() == Zoom::Custom(1.5));
    flush(viewer);
    assert!(remembering.written().document(&path).is_some());
}

/// A document with no file behind it has nothing to be remembered under.
#[gtk::test]
fn gtk_ui_a_document_with_no_file_is_not_remembered() {
    let remembering = Remembering::first_run("remember-no-file");
    remembering
        .document
        .open(DocumentSource::Embedded(crate::app::document::SAMPLE_PDF));
    set_zoom(remembering.viewer(), Zoom::Custom(2.0));
    pump();

    flush(remembering.viewer());

    assert_eq!(remembering.written().document_count(), 0);
}

/// Both columns were folded and the tools column had been dragged wider:
/// the window comes up that way, and reopening the tools column gives it
/// back the width it had.
#[gtk::test]
fn gtk_ui_the_panels_come_back_as_they_were_left() {
    let remembering = Remembering::over("remember-panels", Some("panels\t0\t0\t420\n"));
    let chrome = remembering.chrome();

    remembering.document.open_file();
    assert!(
        wait_until(|| chrome.tools_paned.width() > 0),
        "the editor is laid out"
    );
    pump();

    assert!(!chrome.show_pages.is_active(), "the pages column is folded");
    assert!(!chrome.show_tools.is_active(), "the tools column is folded");

    chrome.show_tools.set_active(true);
    pump();
    let width = Column::End.width(chrome.tools_paned.position(), chrome.tools_paned.width());
    assert_eq!(width, 420, "it reopens at the width it was left at");
}

/// The state of the panels is written as the user leaves it.
#[gtk::test]
fn gtk_ui_folding_a_panel_and_resizing_the_other_is_written() {
    let remembering = Remembering::first_run("remember-panels-write");
    let chrome = remembering.chrome();
    remembering.document.open_file();
    assert!(wait_until(|| chrome.tools_paned.width() > 0));
    pump();

    chrome.show_pages.set_active(false);
    let total = chrome.tools_paned.width();
    chrome.tools_paned.set_position(total - 440);
    pump();
    flush(remembering.viewer());

    assert_eq!(
        remembering.written().panels,
        Some(Panels {
            pages_open: false,
            tools_open: true,
            tools_width: Some(440),
        })
    );
}

/// The window going writes once more, and nothing after it: no timer is
/// left for the next case, and remembering is off.
#[gtk::test]
fn gtk_ui_closing_the_window_writes_and_stops() {
    let scratch = ScratchDir::new();
    let built = crate::app::ui_tests::built_ui();
    install_at(&built.window, &built.viewer, &built.chrome, scratch.store());
    // On screen: closing a window that was never shown does nothing.
    built.window.present();
    built.window.set_default_size(1111, 700);
    assert!(built.viewer.remembered.inner.pending.borrow().is_some());

    built.window.close();
    pump();

    assert!(
        !built.viewer.remembered.enabled(),
        "the window going turns remembering off"
    );
    assert!(built.viewer.remembered.inner.pending.borrow().is_none());
    assert_eq!(
        scratch.store().load().window.map(|window| window.width),
        Some(1111),
        "{:?}",
        std::fs::read_to_string(store_file(&scratch))
    );
}

/// Issue #841: the ink and rectangle presets are written when one changes,
/// and the next run starts with them — shown in the toolbar as soon as
/// either tool is armed.
#[gtk::test]
fn gtk_ui_drawing_presets_come_back_in_the_next_run() {
    use std::num::NonZeroU8;

    use pdf_document::annotation::{DashPattern, Opacity};

    use crate::app::state::{DrawingStyle, DrawingStyles, Tool};
    use crate::app::test_support::find_button;

    fn arm(viewer: &Viewer, tool: Tool) {
        let (_, button) = viewer
            .annotation_buttons
            .create
            .iter()
            .find(|(armed, _)| *armed == tool)
            .expect("a toolbar button for the tool");
        button.set_active(true);
    }
    fn pick(menu: &gtk::MenuButton, label: &str) {
        let popover = menu.popover().expect("the presets popover");
        find_button(popover.upcast_ref(), label)
            .unwrap_or_else(|| panic!("a {label:?} preset"))
            .emit_clicked();
    }
    fn shown(viewer: &Viewer) -> [String; 3] {
        let buttons = &viewer.annotation_buttons;
        [&buttons.stroke_width, &buttons.opacity, &buttons.dash]
            .map(|menu| menu.label().unwrap_or_default().to_string())
    }
    let expected = DrawingStyles {
        ink: DrawingStyle {
            width_pt: NonZeroU8::new(4).expect("4"),
            opacity: Opacity::from_percent(50).expect("50"),
            dash: DashPattern::Dashed,
            smooth: false,
        },
        shape: DrawingStyle {
            width_pt: NonZeroU8::new(8).expect("8"),
            opacity: Opacity::OPAQUE,
            dash: DashPattern::Dotted,
            smooth: false,
        },
    };

    let first = Remembering::first_run("remember-presets-one");
    first.document.open_file();
    let viewer = first.viewer();
    let buttons = &viewer.annotation_buttons;
    arm(viewer, Tool::Ink);
    pump();
    flush(viewer);
    assert!(
        !first.timer_running(),
        "nothing is due before a preset changes"
    );

    pick(&buttons.stroke_width, "4 pt");
    assert!(first.timer_running(), "a preset change starts the timer");
    pick(&buttons.opacity, "50%");
    pick(&buttons.dash, "Dashed");
    arm(viewer, Tool::Shape);
    pick(&buttons.stroke_width, "8 pt");
    pick(&buttons.dash, "Dotted");
    flush(viewer);

    assert_eq!(first.written().drawing, expected);
    let text = std::fs::read_to_string(store_file(&first.scratch)).expect("the state file");

    let second = Remembering::over("remember-presets-two", Some(&text));
    let viewer = second.viewer();
    assert_eq!(viewer.state.borrow().drawing_styles, expected);
    second.document.open_file();

    arm(viewer, Tool::Ink);
    assert_eq!(
        shown(viewer),
        ["Stroke width: 4 pt", "Opacity: 50%", "Line style: Dashed"]
    );
    arm(viewer, Tool::Shape);
    assert_eq!(
        shown(viewer),
        ["Stroke width: 8 pt", "Opacity: 100%", "Line style: Dotted"]
    );
}

/// Issue #845: the recent colours come back as swatches in the next run,
/// and a swatch picked then is written as the newest.
#[gtk::test]
fn gtk_ui_recent_colors_come_back_in_the_next_run() {
    use pdf_document::{AnnotationId, AnnotationKind, Color, PageId};

    fn swatches(viewer: &Viewer) -> Vec<gtk::Button> {
        let popover = viewer
            .annotation_buttons
            .recent_colors
            .popover()
            .expect("the swatches popover");
        let mut found = Vec::new();
        let mut child = popover.child().and_then(|row| row.first_child());
        while let Some(widget) = child {
            found.push(widget.clone().downcast::<gtk::Button>().expect("a swatch"));
            child = widget.next_sibling();
        }
        found
    }
    fn names(viewer: &Viewer) -> Vec<String> {
        swatches(viewer)
            .iter()
            .map(|swatch| swatch.tooltip_text().unwrap_or_default().to_string())
            .collect()
    }
    let blue = Color { r: 0, g: 0, b: 255 };

    let remembering = Remembering::over(
        "remember-recent-colors",
        Some(
            "vitela-session-state\t1\n\
             recent-color\t#FF8800\n\
             recent-color\tnot-a-colour\n\
             recent-color\t#0000ff\n",
        ),
    );
    let viewer = remembering.viewer();
    assert_eq!(names(viewer), ["#FF8800", "#0000FF"]);
    let menu = &viewer.annotation_buttons.recent_colors;
    assert!(!menu.is_sensitive(), "nothing is selected yet");

    remembering.document.open_file();
    {
        let mut state = viewer.state.borrow_mut();
        let session = state.session.as_mut().expect("a document");
        session
            .document_model
            .as_mut()
            .expect("a model")
            .annotations
            .insert(crate::app::test_fixtures::a_highlight(7, PageId(0)));
        session.selected_annotation = Some(AnnotationId(7));
    }
    crate::app::annotations::update_annotation_controls(viewer);
    assert!(menu.is_sensitive());
    pump();
    flush(viewer);
    assert!(!remembering.timer_running());

    swatches(viewer)
        .into_iter()
        .find(|swatch| swatch.tooltip_text().as_deref() == Some("#0000FF"))
        .expect("the blue swatch")
        .emit_clicked();

    let recoloured = {
        let state = viewer.state.borrow();
        let session = state.session.as_ref().expect("a document");
        session
            .document_model
            .as_ref()
            .expect("a model")
            .annotations
            .get(AnnotationId(7))
            .cloned()
            .expect("the highlight")
    };
    assert!(matches!(
        recoloured.kind,
        AnnotationKind::Highlight { color, .. } if color == blue
    ));
    assert_eq!(names(viewer), ["#0000FF", "#FF8800"]);
    assert!(remembering.timer_running(), "a new order starts the timer");
    flush(viewer);
    let text = std::fs::read_to_string(store_file(&remembering.scratch)).expect("the state file");
    assert!(
        text.contains("recent-color\t#0000FF\nrecent-color\t#FF8800\n"),
        "{text}"
    );
}

/// Issue #853: the measurement unit comes back in the next run, a new one
/// is written, and millimetres write no line.
#[gtk::test]
fn gtk_ui_the_measurement_unit_comes_back_in_the_next_run() {
    use crate::app::measure_unit::MeasureUnit;

    let remembering = Remembering::over(
        "remember-measure-unit",
        Some("vitela-session-state\t1\nmeasure-unit\tin\n"),
    );
    let viewer = remembering.viewer();
    let grid = &viewer.page_grid;
    assert_eq!(grid.unit(), MeasureUnit::In);
    assert_eq!(grid.spacing_label.text(), "Spacing (in)");
    pump();
    flush(viewer);
    assert!(!remembering.timer_running());

    grid.set_unit(MeasureUnit::Cm);
    assert!(remembering.timer_running());
    flush(viewer);
    assert_eq!(remembering.written().unit, MeasureUnit::Cm);

    grid.set_unit(MeasureUnit::Mm);
    flush(viewer);
    let text = std::fs::read_to_string(store_file(&remembering.scratch)).expect("the state file");
    assert!(!text.contains("measure-unit"), "{text}");
}

//! Every way to change an item, tried on a locked one.

use pdf_document::{Affine, Rect, Restack, TextRunLook, TransformItem};
use pdf_edit::Selection;

use super::*;
use crate::app::content_edit::inspector::align::{align, Edge};
use crate::app::content_edit::inspector::center::{center, Direction as Center};
use crate::app::content_edit::inspector::distribute::{distribute, Direction};
use crate::app::content_edit::inspector::matching::{match_side, Side};
use crate::app::content_edit::inspector::nudge::nudge;
use crate::app::content_edit::style_toggles::{self, Style};
use crate::app::content_edit::transform::{self, Change, Direction as Mirror, Quarter};
use crate::app::content_edit::{
    block, command, delete_selection, editor, image, multi, path, restack, text,
};
use crate::app::state::AnnotationDragMode;

fn moved(rect: Rect) -> Rect {
    Rect {
        x: rect.x + 30.0,
        ..rect
    }
}

fn grown(rect: Rect) -> Rect {
    Rect {
        width: rect.width + 30.0,
        ..rect
    }
}

/// Every command that names an item, alone and inside a batch. The guard is
/// at the queue, so no door added later can go round it.
#[gtk::test]
fn gtk_ui_the_queue_takes_no_command_that_names_a_locked_item() {
    let fixture = page_of(BACKDROP);
    let viewer = fixture.viewer();
    // The picture first: a loose one takes the presses of what is on it.
    for item in [BARE, ALPHA, RED] {
        lock(&fixture, &[item]);
    }
    assert_eq!(locked_count(viewer), 3);
    let content = shown(viewer);
    let (run, image, path) = (
        content.text_runs[0].clone(),
        content.images[0].clone(),
        content.paths[0].clone(),
    );
    let plain = TextRunLook::default();
    let commands = [
        Command::ReplaceTextRunContent {
            item: run.clone(),
            after: "Omega".to_string(),
        },
        Command::ReplaceTextRunWithInsertedFont {
            item: run.clone(),
            after: "Omega".to_string(),
        },
        Command::InsertTextRunLike {
            item: run.clone(),
            template: run.clone(),
        },
        Command::RemoveTextRun(run.clone()),
        Command::MoveTextRun {
            to: moved(run.bbox),
            item: run.clone(),
        },
        Command::RestyleTextRun {
            item: run.clone(),
            from: plain,
            to: TextRunLook {
                underline: true,
                ..plain
            },
        },
        Command::SetTextStyle {
            texts: vec![pdf_document::StyledText::single(run.clone())],
            family: None,
            size: Some(9.0),
            fill: None,
            letter_spacing: None,
            arrange: None,
            boxes: Vec::new(),
            word_spacings: Vec::new(),
            lines: Vec::new(),
        },
        Command::RemoveImage {
            item: image.clone(),
            source: None,
        },
        Command::MoveImage {
            to: moved(image.bbox),
            item: image.clone(),
        },
        Command::ResizeImage {
            to: grown(image.bbox),
            item: image.clone(),
        },
        Command::ReplaceImageSource {
            item: image.clone(),
            after: a_png(),
        },
        Command::MovePath {
            to: moved(path.bbox),
            item: path.clone(),
        },
        Command::ResizePath {
            to: grown(path.bbox),
            item: path.clone(),
        },
        Command::RemovePath(path.clone()),
        Command::RestackContent {
            runs: Vec::new(),
            images: Vec::new(),
            paths: vec![path.clone()],
            to: Restack::ToBack,
        },
        Command::TransformContent {
            items: vec![TransformItem::Image(image.clone())],
            by: Affine::mirror_x(200.0),
        },
        Command::TransformContent {
            items: vec![TransformItem::Path(path.clone())],
            by: Affine::mirror_x(200.0),
        },
    ];
    let before = untouched(viewer);
    for command in commands {
        for command in [command.clone(), Command::Batch(vec![command])] {
            let name = format!("{command:?}");
            let refusal = with_session(viewer, |session| command::record(session, command));
            assert_eq!(refusal, Err(tr(LOCKED)), "{name}");
        }
    }
    assert_eq!(untouched(viewer), before);
}

fn a_png() -> Vec<u8> {
    use ::image::{DynamicImage, ImageFormat, RgbImage};
    let mut bytes = std::io::Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(RgbImage::new(2, 3))
        .write_to(&mut bytes, ImageFormat::Png)
        .expect("a PNG");
    bytes.into_inner()
}

/// The doors every selection has: the keys, the menu's entries and the
/// fields all end in one of these.
fn common_doors(viewer: &Viewer, kind: &str) {
    let named = |door: &str| format!("{door} of {kind}");
    refused(viewer, &named("Delete"), || {
        assert!(delete_selection(viewer), "the key is spent here");
    });
    viewer.state.borrow_mut().content_clip = None;
    refused(viewer, &named("Cut"), || {
        assert!(clipboard::try_cut(viewer));
    });
    assert!(
        viewer.state.borrow().content_clip.is_none(),
        "a refused cut holds nothing"
    );
    refused(viewer, &named("an arrow key"), || {
        assert!(nudge(viewer, (5.0, 0.0)));
    });
    refused(viewer, &named("an arrow key off the page"), || {
        assert!(nudge(viewer, (9000.0, 0.0)));
    });
    for direction in Center::ALL {
        refused(viewer, &named("Center"), || center(viewer, direction));
    }
    for to in Restack::ALL {
        refused(viewer, &named("Order"), || restack::restack(viewer, to));
    }
    for direction in Mirror::ALL {
        refused(viewer, &named("Mirror"), || {
            transform::transform(viewer, Change::Mirror(direction))
        });
    }
    for quarter in Quarter::ALL {
        refused(viewer, &named("Rotate"), || {
            transform::transform(viewer, quarter.change())
        });
    }
}

#[gtk::test]
fn gtk_ui_a_locked_shape_refuses_every_door() {
    let fixture = page();
    let viewer = fixture.viewer();
    lock(&fixture, &[RED]);
    click(&fixture, RED);
    common_doors(viewer, "a shape");
    let item = shown(viewer).paths[0].clone();
    refused(viewer, "a typed X", || {
        path::commit(
            viewer,
            item.clone(),
            AnnotationDragMode::Move,
            moved(item.bbox),
        )
    });
}

#[gtk::test]
fn gtk_ui_a_locked_text_block_refuses_every_door_and_opens_no_editor() {
    let fixture = page();
    let viewer = fixture.viewer();
    lock(&fixture, &[ALPHA]);
    click(&fixture, ALPHA);
    common_doors(viewer, "a text block");
    let run = line(viewer, "Alpha");
    refused(viewer, "a typed X", || {
        text::commit_move(viewer, 0, run.clone(), Vec::new(), moved(run.bbox))
    });
    refused(viewer, "F2", || {
        assert!(block::retype_selected(viewer));
    });
    refused(viewer, "a double click", || {
        block::open_editor_at(viewer, 0, ALPHA)
    });
    refused(viewer, "Edit text", || {
        block::edit_text_at(viewer, 0, ALPHA)
    });
    for style in [Style::Bold, Style::Italic, Style::Underline] {
        refused(viewer, "a style", || style_toggles::toggle(viewer, style));
    }
}

/// The line under a word is a shape of its own to the reader, and goes with
/// the word whatever is done to that: locked, it holds the word too.
#[gtk::test]
fn gtk_ui_a_locked_underline_holds_the_edits_that_would_draw_it_again() {
    let fixture = page();
    let viewer = fixture.viewer();
    let plain = TextRunLook::default();
    let under = TextRunLook {
        underline: true,
        ..plain
    };
    let restyle = |run: TextRun, from, to| Command::RestyleTextRun {
        item: run,
        from,
        to,
    };
    record(viewer, restyle(line(viewer, "Alpha"), plain, under));
    // Written, the line is a shape of the page.
    let bytes = with_session(viewer, |session| {
        crate::app::test_fixtures::saved_bytes(session)
    });
    let mut base = lopdf::Document::load_mem(&bytes).expect("the file loads");
    let files = open("locked-underline", &mut base);
    let viewer = &files.built.viewer;
    let content = shown(viewer);
    let run = line(viewer, "Alpha");
    let under_it = |path: &&pdf_document::PathItem| {
        path.bbox.height < 5.0 && (path.bbox.x - run.bbox.x).abs() < 1.0
    };
    let underline = content
        .paths
        .iter()
        .find(under_it)
        .expect("the line")
        .clone();
    let item = Selection {
        paths: vec![underline],
        ..Selection::default()
    };
    with_session(viewer, |session| lock_item(session, run.page, &item));
    let style = Command::SetTextStyle {
        texts: vec![pdf_document::StyledText::single(run.clone())],
        family: None,
        size: Some(40.0),
        fill: None,
        letter_spacing: None,
        arrange: None,
        boxes: Vec::new(),
        word_spacings: Vec::new(),
        lines: Vec::new(),
    };
    let to = moved(run.bbox);
    let before = untouched(viewer);
    for command in [
        style.clone(),
        Command::Batch(vec![Command::RemoveTextRun(run.clone())]),
        Command::MoveTextRun {
            item: run.clone(),
            to,
        },
        restyle(run.clone(), under, plain),
    ] {
        let name = format!("{command:?}");
        let refusal = with_session(viewer, |session| command::record(session, command));
        assert_eq!(refusal, Err(tr(LINE_LOCKED)), "{name}");
    }
    assert_eq!(untouched(viewer), before);
    // What leaves the line alone is free, and so is the rest once unlocked.
    let bold = TextRunLook {
        bold: true,
        ..under
    };
    let bolder = restyle(run.clone(), under, bold);
    with_session(viewer, |session| command::record(session, bolder)).expect("the line stays");
    undo(viewer);
    with_session(viewer, |session| {
        let item = crate::app::content_edit::tracked::keys(&item);
        assert_eq!(session.content_tracked.unlock(run.page, &item), 1);
        command::record(session, style).expect("unlocked");
    });
}

#[gtk::test]
fn gtk_ui_a_locked_image_refuses_every_door_and_opens_no_picker() {
    let fixture = page_of(BACKDROP);
    let viewer = fixture.viewer();
    lock(&fixture, &[BARE]);
    click(&fixture, BARE);
    common_doors(viewer, "an image");
    let item = shown(viewer).images[0].clone();
    refused(viewer, "a typed width", || {
        image::commit(
            viewer,
            item.clone(),
            AnnotationDragMode::Move,
            moved(item.bbox),
        )
    });
    let window = viewer.window().expect("a window");
    refused(viewer, "Replace", || {
        image::replace_selected(&window, viewer)
    });
    // The picture was picked, and the image locked before the answer came.
    refused(viewer, "a picked file", || {
        image::apply_replacement(viewer, a_png())
    });
    refused(viewer, "a double click", || {
        block::open_editor_at(viewer, 0, BARE)
    });
}

/// One locked item is enough to hold the whole selection.
#[gtk::test]
fn gtk_ui_a_selection_with_a_locked_item_refuses_every_door() {
    let fixture = page();
    let viewer = fixture.viewer();
    lock(&fixture, &[RED]);
    pick(&fixture, &[RED, BLUE, GREEN, ALPHA]);
    common_doors(viewer, "several");
    refused(viewer, "Align", || align(viewer, Edge::Left));
    refused(viewer, "Distribute", || {
        distribute(viewer, Direction::Horizontal)
    });
    refused(viewer, "Match size", || match_side(viewer, Side::Width));
    refused(viewer, "a typed X", || {
        multi::commit_move(viewer, 0, 5.0, 5.0)
    });
    refused(viewer, "a style", || {
        style_toggles::toggle(viewer, Style::Bold)
    });

    // The locked one taken out, the rest changes.
    shift_click(&fixture, RED);
    let before = entries(viewer).len();
    align(viewer, Edge::Left);
    assert_eq!(entries(viewer).len(), before + 1);
}

/// A paste still in the queue is moved in place, by a way of its own.
#[gtk::test]
fn gtk_ui_a_locked_paste_is_not_moved_in_the_queue() {
    let fixture = page();
    let viewer = fixture.viewer();
    pick(&fixture, &[RED, BLUE]);
    duplicate(viewer);
    press_lock(viewer);
    refused(viewer, "a move", || multi::commit_move(viewer, 0, 5.0, 5.0));
    refused(viewer, "Delete", || {
        assert!(delete_selection(viewer));
    });
    press_lock(viewer);
    multi::commit_move(viewer, 0, 5.0, 5.0);
    assert_eq!(entries(viewer).len(), 1, "moved in place");
}

/// Text locked under an open retype box: the commit is refused, and the box
/// keeps what was typed.
#[gtk::test]
fn gtk_ui_a_refused_retype_keeps_its_box() {
    let fixture = page();
    let viewer = fixture.viewer();
    click(&fixture, ALPHA);
    assert!(block::retype_selected(viewer));
    let run = line(viewer, "Alpha");
    let field = with_session(viewer, |session| {
        let held = Selection {
            runs: vec![run],
            ..Selection::default()
        };
        lock_item(session, PageId(0), &held);
        let editor = session.content_editor.as_ref().expect("a box");
        editor.field.clone()
    });
    let crate::app::state::EditorField::Line(entry) = field else {
        panic!("one line");
    };
    entry.set_text("Omega");
    refused(viewer, "a retype", || editor::commit(viewer));
    let typed = with_session(viewer, |session| {
        session
            .content_editor
            .as_ref()
            .map(|open| open.field.text())
    });
    assert_eq!(typed.as_deref(), Some("Omega"));
    refused(viewer, "Delete text", || editor::delete_open_run(viewer));
    editor::cancel(viewer);
}

/// Unlocking gives every one of them back.
#[gtk::test]
fn gtk_ui_an_unlocked_item_changes_again() {
    let fixture = page();
    let viewer = fixture.viewer();
    lock(&fixture, &[RED]);
    click(&fixture, RED);
    press_lock(viewer);
    assert!(nudge(viewer, (5.0, 0.0)));
    settle(viewer);
    assert_eq!(shown(viewer).paths[0].bbox.x, 105.0);
    let moved = (RED.0 + 5.0, RED.1);
    drag(&fixture, moved, (moved.0 + 40.0, moved.1));
    assert_eq!(shown(viewer).paths[0].bbox.x, 145.0);
    delete(viewer);
    assert_eq!(shown(viewer).paths.len(), 2);
}

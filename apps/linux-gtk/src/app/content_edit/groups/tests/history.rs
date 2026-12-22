//! Groups across undo, redo and the bases a checkpoint swaps.

use pdf_document::TextRun;

use super::*;
use crate::app::content_edit::duplicate::duplicate_by;
use crate::app::content_edit::test_support;

/// Two edits, the second one the queue cannot take, so that the core writes
/// the first into a new base: a line is copied, and the copy retyped.
fn force_checkpoint(fixture: &Fixture) {
    let viewer = fixture.viewer();
    let line = Selection {
        runs: vec![run(viewer, "Beta")],
        ..Selection::default()
    };
    duplicate_by(viewer, 0, &line, (200.0, -100.0));
    settle(viewer);
    retype_the_copy(viewer);
}

fn run(viewer: &Viewer, text: &str) -> TextRun {
    let mut runs = shown(viewer).text_runs.into_iter();
    runs.find(|run| run.text == text).expect("the line")
}

/// Retypes the line pasted last, which takes a checkpoint.
fn retype_the_copy(viewer: &Viewer) {
    let before = generation(viewer);
    let pasted = |run: &TextRun| pdf_edit::pending_log_index(run.id).is_some();
    let item = shown(viewer).text_runs.into_iter().rfind(pasted);
    record(
        viewer,
        Command::ReplaceTextRunContent {
            item: item.expect("a pasted line"),
            after: "Gamma".to_string(),
        },
    );
    assert_eq!(generation(viewer), before + 1, "a checkpoint was taken");
}

fn record(viewer: &Viewer, command: Command) {
    with_session(viewer, |session| {
        test_support::record(session, command).expect("the edit records");
    });
    settle(viewer);
}

fn assert_grouped(fixture: &Fixture, member: (f64, f64), whole: &[&str]) {
    deselect(fixture);
    click(fixture, member);
    assert_eq!(picked(fixture.viewer()), whole);
}

#[gtk::test]
fn gtk_ui_a_group_follows_its_items_across_a_checkpoint_and_back() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, BLUE]);
    let whole = ["250,300", "Alpha"];

    force_checkpoint(&fixture);
    assert_grouped(&fixture, BLUE, &whole);
    undo(viewer);
    assert_grouped(&fixture, BLUE, &whole);
    undo(viewer);
    assert_grouped(&fixture, ALPHA, &whole);
    redo(viewer);
    redo(viewer);
    assert_grouped(&fixture, ALPHA, &whole);
}

/// A member deleted before the checkpoint is in no base after it, and is
/// still in the group once enough is undone.
#[gtk::test]
fn gtk_ui_a_member_deleted_before_a_checkpoint_comes_back_to_its_group() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, RED, BLUE]);
    let red = shown(viewer).paths[0].clone();
    record(viewer, Command::RemovePath(red));

    force_checkpoint(&fixture);
    assert_grouped(&fixture, BLUE, &["250,300", "Alpha"]);
    for _ in 0..3 {
        undo(viewer);
    }
    assert_grouped(&fixture, BLUE, &["100,300", "250,300", "Alpha"]);
}

/// A group made after a checkpoint is followed back into the base before it.
#[gtk::test]
fn gtk_ui_a_group_made_later_outlives_undoing_what_came_before_it() {
    let fixture = page();
    let viewer = fixture.viewer();
    force_checkpoint(&fixture);
    group(&fixture, &[BETA, RED]);
    undo(viewer);
    undo(viewer);
    assert_grouped(&fixture, RED, &["100,300", "Beta"]);
}

#[gtk::test]
fn gtk_ui_undoing_past_an_ungroup_does_not_bring_the_group_back() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, RED]);
    force_checkpoint(&fixture);
    deselect(&fixture);
    click(&fixture, RED);
    press(viewer, Act::Ungroup);

    undo(viewer);
    undo(viewer);

    deselect(&fixture);
    click(&fixture, RED);
    assert!(picked(viewer).is_empty());
}

/// A pasted item's id is its place in the queue. Once the paste is undone
/// the next one gets the same ids, and must not inherit its group.
#[gtk::test]
fn gtk_ui_an_undone_copy_leaves_no_group_for_the_next_item_with_its_id() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[RED, BLUE]);
    duplicate(viewer);
    let copied: Vec<_> = held(viewer).paths.iter().map(|path| path.id).collect();
    undo(viewer);

    // The same two shapes, loose, copied into the same place in the queue.
    deselect(&fixture);
    click(&fixture, RED);
    press(viewer, Act::Ungroup);
    duplicate(viewer);

    let again: Vec<_> = held(viewer).paths.iter().map(|path| path.id).collect();
    assert_eq!(again, copied, "the ids are used again");
    let copy = shown(viewer).paths[4].bbox;
    deselect(&fixture);
    click(&fixture, (copy.x + copy.width - 3.0, copy.y + 3.0));
    assert!(picked(viewer).is_empty(), "the second copy is loose");
}

#[gtk::test]
fn gtk_ui_redoing_a_copy_brings_its_group_back() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[RED, BLUE]);
    duplicate(viewer);
    undo(viewer);
    redo(viewer);

    let copy = shown(viewer).paths[4].bbox;
    deselect(&fixture);
    click(&fixture, (copy.x + copy.width - 3.0, copy.y + 3.0));
    assert_eq!(held(viewer).paths.len(), 2);
}

/// A copied group whose text is then retyped: its pending items become the
/// new base's own, and pending ones again once that is undone.
#[gtk::test]
fn gtk_ui_a_copied_group_is_followed_out_of_the_queue_and_back() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[BETA, BLUE]);
    let whole = held(viewer);
    duplicate_by(viewer, 0, &whole, (150.0, -120.0));
    settle(viewer);
    let blue_copy = (BLUE.0 + 150.0, BLUE.1 - 120.0);
    let pending = |viewer: &Viewer| {
        held(viewer)
            .paths
            .iter()
            .any(|path| pdf_edit::pending_log_index(path.id).is_some())
    };

    // A second step in the same queue, so that stepping back into it leaves
    // the copy pending there.
    let red = shown(viewer).paths[0].clone();
    record(viewer, Command::RemovePath(red));

    retype_the_copy(viewer);
    assert_grouped(&fixture, blue_copy, &["400,180", "Gamma"]);
    assert!(!pending(viewer));
    undo(viewer);
    undo(viewer);
    assert_grouped(&fixture, blue_copy, &["400,180", "Beta"]);
    assert!(pending(viewer));
    assert_grouped(&fixture, BLUE, &["250,300", "Beta"]);
    redo(viewer);
    redo(viewer);
    assert_grouped(&fixture, blue_copy, &["400,180", "Gamma"]);
    assert_grouped(&fixture, BLUE, &["250,300", "Beta"]);
}

/// The same, for a group made of the copy only once it is in the new base:
/// undoing into the old one has to find what each item was written from.
#[gtk::test]
fn gtk_ui_a_group_of_written_copies_is_traced_back_to_the_pending_ones() {
    let fixture = page();
    let viewer = fixture.viewer();
    deselect(&fixture);
    shift_click(&fixture, BETA);
    shift_click(&fixture, BLUE);
    let both = held(viewer);
    duplicate_by(viewer, 0, &both, (150.0, -120.0));
    settle(viewer);
    let red = shown(viewer).paths[0].clone();
    record(viewer, Command::RemovePath(red));
    retype_the_copy(viewer);
    let blue_copy = (BLUE.0 + 150.0, BLUE.1 - 120.0);
    group(&fixture, &[blue_copy, (BETA.0 + 150.0, BETA.1 - 120.0)]);

    undo(viewer);
    undo(viewer);

    assert_grouped(&fixture, blue_copy, &["400,180", "Beta"]);
}

/// Two shapes with one box, one of them grouped: the new base cannot say
/// which is which, so the group is let go of.
#[gtk::test]
fn gtk_ui_a_group_whose_item_cannot_be_told_apart_is_dissolved() {
    let fixture = page_of(
        b"BT /F1 24 Tf 100 700 Td (Alpha) Tj ET\n\
        BT /F1 24 Tf 100 500 Td (Beta) Tj ET\n\
        1 0 0 rg 100 300 50 50 re f\n0 0 1 rg 100 300 50 50 re f\n\
        0 1 0 rg 400 600 30 30 re f",
    );
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, RED]);
    assert_grouped(&fixture, ALPHA, &["100,300", "Alpha"]);

    force_checkpoint(&fixture);

    deselect(&fixture);
    click(&fixture, ALPHA);
    assert!(picked(viewer).is_empty());
    assert!(with_session(viewer, |session| session
        .content_groups
        .is_empty()));
}

/// The survivor of a deleted partner is selected alone; the undo that
/// brings the partner back selects the group.
#[gtk::test]
fn gtk_ui_an_undo_that_completes_a_group_selects_all_of_it() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[RED, BLUE]);
    let red = shown(viewer).paths[0].clone();
    record(viewer, Command::RemovePath(red));
    deselect(&fixture);
    click(&fixture, BLUE);
    assert!(picked(viewer).is_empty(), "one item is no group");

    undo(viewer);

    assert_eq!(picked(viewer), ["100,300", "250,300"]);
}

/// The rules of a table meet at its corners, so two of them start at one
/// point and only their sizes tell them apart.
#[gtk::test]
fn gtk_ui_a_grouped_table_is_followed_across_a_checkpoint_and_back() {
    let fixture = page_of(TABLE);
    let viewer = fixture.viewer();
    group(&fixture, &RULES);
    let assert_whole = || {
        for rule in RULES {
            deselect(&fixture);
            click(&fixture, rule);
            assert_eq!(held(viewer).paths.len(), 4, "from {rule:?}");
        }
    };

    force_checkpoint(&fixture);
    assert_whole();
    undo(viewer);
    undo(viewer);
    assert_whole();
    redo(viewer);
    redo(viewer);
    assert_whole();
}

/// [`PAGE`] with one more shape. The first is deleted before a checkpoint,
/// so every shape after it has another id on the other side.
fn page_of_four() -> Fixture {
    let mut content = PAGE.to_vec();
    content.extend(b"\n0 1 1 rg 480 400 30 30 re f");
    page_of(&content)
}

const CYAN: (f64, f64) = (495.0, 415.0);

fn selected_path(viewer: &Viewer) -> Option<pdf_document::PathItem> {
    with_session(viewer, |session| {
        let selected = session.selected_path.as_ref();
        selected.map(|selected| selected.item.clone())
    })
}

/// A shape selected on one side of a checkpoint is named by an id that
/// belongs to a grouped one on the other. The step across must not take
/// that group for the selection.
#[gtk::test]
fn gtk_ui_a_step_across_a_checkpoint_never_selects_an_unrelated_group() {
    let fixture = page_of_four();
    let viewer = fixture.viewer();
    group(&fixture, &[BLUE, GREEN]);
    let red = shown(viewer).paths[0].clone();
    record(viewer, Command::RemovePath(red));
    force_checkpoint(&fixture);
    deselect(&fixture);
    click(&fixture, CYAN);
    let id = selected_path(viewer).expect("selected").id;

    undo(viewer);
    undo(viewer);

    let there = shown(viewer).paths;
    assert_eq!(there[1].id, id, "the id is a grouped shape's now");
    assert!(picked(viewer).is_empty(), "the group was not selected");
    assert_eq!(selected_path(viewer).as_ref(), Some(&there[2]));

    // And forward again.
    redo(viewer);
    redo(viewer);
    assert!(picked(viewer).is_empty());
    assert_eq!(selected_path(viewer).as_ref(), shown(viewer).paths.get(2));
}

/// The checkpoint itself leaves the selection as stale as a step across it.
#[gtk::test]
fn gtk_ui_a_checkpoint_keeps_the_selected_shape_and_no_other() {
    let fixture = page_of_four();
    let viewer = fixture.viewer();
    group(&fixture, &[GREEN, CYAN]);
    let red = shown(viewer).paths[0].clone();
    record(viewer, Command::RemovePath(red));
    let line = Selection {
        runs: vec![run(viewer, "Beta")],
        ..Selection::default()
    };
    duplicate_by(viewer, 0, &line, (200.0, -100.0));
    settle(viewer);
    deselect(&fixture);
    click(&fixture, BLUE);

    retype_the_copy(viewer);
    assert_eq!(selected_path(viewer).as_ref(), shown(viewer).paths.first());
    undo(viewer);

    assert!(picked(viewer).is_empty(), "the group was not selected");
    assert_eq!(selected_path(viewer).as_ref(), shown(viewer).paths.first());
}

/// The line a paragraph's retype added is pending in the queue that wrote
/// it and an item of the base after: a member on both sides.
#[gtk::test]
fn gtk_ui_a_line_a_retype_added_is_followed_across_a_checkpoint() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, RED]);
    let template = run(viewer, "Alpha");
    let mut added = template.clone();
    added.text = "Added".to_string();
    added.bbox.y -= 60.0;
    record(
        viewer,
        Command::Batch(vec![
            Command::InsertTextRunLike {
                item: added,
                template: template.clone(),
            },
            Command::ReplaceTextRunContent {
                item: template,
                after: "First".to_string(),
            },
        ]),
    );
    let whole = ["100,300", "Added", "First"];
    assert_grouped(&fixture, RED, &whole);

    force_checkpoint(&fixture);
    let line = run(viewer, "Added");
    assert_eq!(pdf_edit::pending_log_index(line.id), None, "written");
    assert_grouped(&fixture, RED, &whole);
    assert_grouped(&fixture, (line.bbox.x + 5.0, line.bbox.y + 5.0), &whole);

    undo(viewer);
    undo(viewer);
    assert_grouped(&fixture, RED, &whole);
    undo(viewer);
    assert_grouped(&fixture, RED, &["100,300", "Alpha"]);
    for _ in 0..3 {
        redo(viewer);
    }
    assert_grouped(&fixture, RED, &whole);
}

/// One shape of a paste is dragged on its own, which takes a checkpoint: it
/// stays selected, where it was dropped and as the new base names it.
#[gtk::test]
fn gtk_ui_a_drag_that_takes_a_checkpoint_keeps_its_shape_selected() {
    let fixture = page();
    let viewer = fixture.viewer();
    shift_click(&fixture, RED);
    shift_click(&fixture, BLUE);
    let both = held(viewer);
    duplicate_by(viewer, 0, &both, (0.0, -200.0));
    settle(viewer);
    deselect(&fixture);
    let copy = (RED.0, RED.1 - 200.0);
    let before = generation(viewer);

    drag(&fixture, copy, (copy.0 + 60.0, copy.1 - 40.0));

    assert_eq!(generation(viewer), before + 1, "a checkpoint was taken");
    let selected = selected_path(viewer).expect("still selected");
    assert_eq!(pdf_edit::pending_log_index(selected.id), None);
    assert!(shown(viewer).paths.contains(&selected));
    assert!((selected.bbox.x - 160.0).abs() < 1.0, "{selected:?}");
}

fn shifted(rect: pdf_document::Rect, right: f64) -> pdf_document::Rect {
    pdf_document::Rect {
        x: rect.x + right,
        ..rect
    }
}

/// Two shapes side by side were moved right by their width, so undoing that
/// puts one where the other was selected. Undone across a checkpoint, the
/// selection stays with its shape, and off the other one's group.
#[gtk::test]
fn gtk_ui_a_step_across_a_checkpoint_does_not_select_what_it_put_in_the_shape_s_place() {
    let fixture = page_of(
        b"BT /F1 24 Tf 100 500 Td (Beta) Tj ET\n\
        1 0 0 rg 100 300 50 50 re f\n0 0 1 rg 150 300 50 50 re f\n\
        0 1 0 rg 400 600 30 30 re f",
    );
    let viewer = fixture.viewer();
    group(&fixture, &[(175.0, 325.0), GREEN]);
    let line = Selection {
        runs: vec![run(viewer, "Beta")],
        ..Selection::default()
    };
    duplicate_by(viewer, 0, &line, (200.0, -100.0));
    settle(viewer);
    let paths = shown(viewer).paths;
    let right = |path: &pdf_document::PathItem| Command::MovePath {
        item: path.clone(),
        to: shifted(path.bbox, 50.0),
    };
    record(
        viewer,
        Command::Batch(paths[..2].iter().map(right).collect()),
    );
    retype_the_copy(viewer);
    undo(viewer);
    deselect(&fixture);
    click(&fixture, (175.0, 325.0));
    assert!(selected_path(viewer).is_some_and(|path| path.bbox.x == 150.0));

    undo(viewer);

    assert_eq!(shown(viewer).paths[0].bbox.x, 100.0, "undone");
    assert!(picked(viewer).is_empty(), "the group was not selected");
    let selected = selected_path(viewer);
    assert_eq!(selected.as_ref(), Some(&shown(viewer).paths[0]));
}

/// The same with images, whose selection is kept apart from a shape's.
#[gtk::test]
fn gtk_ui_a_step_across_a_checkpoint_does_not_select_what_it_put_in_the_image_s_place() {
    let mut base = gen_fixtures::content_edit::build_image_page_document();
    let page = *base.get_pages().get(&1).expect("the page");
    let content = b"q 50 0 0 50 100 500 cm /Im1 Do Q\nq 50 0 0 50 150 500 cm /Im1 Do Q\n\
        1 0 0 rg 100 300 50 50 re f\n0 0 1 rg 250 300 60 40 re f";
    base.change_page_content(page, content.to_vec())
        .expect("the page takes the new content");
    let fixture = Fixture::opened_document(base, PageRotation::None);
    let viewer = fixture.viewer();
    viewer.state.borrow_mut().preview_refresh_in_flight = true;
    assert_eq!(shown(viewer).images.len(), 2);
    group(&fixture, &[(175.0, 525.0), BLUE]);
    let content = shown(viewer);
    let shapes = Selection {
        paths: content.paths.clone(),
        ..Selection::default()
    };
    duplicate_by(viewer, 0, &shapes, (0.0, -200.0));
    settle(viewer);
    let right = |image: &pdf_document::ImageItem| Command::MoveImage {
        item: image.clone(),
        to: shifted(image.bbox, 50.0),
    };
    record(
        viewer,
        Command::Batch(content.images.iter().map(right).collect()),
    );
    let before = generation(viewer);
    let pasted = shown(viewer).paths[2].clone();
    let to = shifted(pasted.bbox, 90.0);
    record(viewer, Command::MovePath { item: pasted, to });
    assert_eq!(generation(viewer), before + 1, "a checkpoint was taken");
    undo(viewer);
    deselect(&fixture);
    click(&fixture, (175.0, 525.0));
    let selected_image = || {
        with_session(viewer, |session| {
            let selected = session.selected_image.as_ref();
            selected.map(|selected| selected.item.clone())
        })
    };
    assert!(selected_image().is_some_and(|image| image.bbox.x == 150.0));

    undo(viewer);

    assert_eq!(shown(viewer).images[0].bbox.x, 100.0, "undone");
    assert!(held(viewer).is_empty(), "the group was not selected");
    assert_eq!(selected_image().as_ref(), Some(&shown(viewer).images[0]));
}

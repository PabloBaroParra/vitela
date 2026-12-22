//! What is done to a group is done to all of it.

use super::*;
use crate::app::content_edit::{clipboard, inspector::nudge, test_support};
use pdf_document::Restack;

fn at(viewer: &Viewer, index: usize) -> (f64, f64) {
    let bbox = shown(viewer).paths[index].bbox;
    (bbox.x, bbox.y)
}

fn alpha(viewer: &Viewer) -> (f64, f64) {
    let bbox = shown(viewer).text_runs[0].bbox;
    (bbox.x, bbox.y)
}

/// How far `now` is from `was`, to a hundredth of a point.
fn moved(was: (f64, f64), now: (f64, f64)) -> (i64, i64) {
    let hundredths = |by: f64| (by * 100.0).round() as i64;
    (hundredths(now.0 - was.0), hundredths(now.1 - was.1))
}

#[gtk::test]
fn gtk_ui_dragging_one_member_moves_them_all_as_one_step() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, RED]);
    deselect(&fixture);
    let (red, blue, text) = (at(viewer, 0), at(viewer, 1), alpha(viewer));

    drag(&fixture, RED, (RED.0 + 37.0, RED.1 - 61.0));

    let by = moved(red, at(viewer, 0));
    assert_ne!(by, (0, 0));
    assert_eq!(moved(text, alpha(viewer)), by);
    assert_eq!(at(viewer, 1), blue, "nothing else moved");
    assert_eq!(entries(viewer).len(), 1);

    undo(viewer);
    assert_eq!((at(viewer, 0), alpha(viewer)), (red, text));
    click(&fixture, RED);
    assert_eq!(picked(viewer), ["100,300", "Alpha"], "back where it was");
    redo(viewer);
    deselect(&fixture);
    click(&fixture, (RED.0 + 37.0, RED.1 - 61.0));
    assert_eq!(held(viewer).runs.len(), 1, "and followed there again");
}

#[gtk::test]
fn gtk_ui_the_arrow_keys_nudge_a_picked_group() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, RED]);
    deselect(&fixture);
    click(&fixture, RED);
    let (red, text) = (at(viewer, 0), alpha(viewer));

    assert!(nudge::nudge(viewer, (1.0, 0.0)));

    let by = moved(red, at(viewer, 0));
    assert!(by.0 > 0 && by.1 == 0, "{by:?}");
    assert_eq!(moved(text, alpha(viewer)), by);
}

#[gtk::test]
fn gtk_ui_a_deleted_group_comes_back_as_a_group() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, RED]);
    deselect(&fixture);
    click(&fixture, RED);

    delete(viewer);
    assert_eq!(shown(viewer).paths.len(), 2);
    assert_eq!(shown(viewer).text_runs.len(), 1);
    undo(viewer);

    click(&fixture, ALPHA);
    assert_eq!(picked(viewer), ["100,300", "Alpha"]);
}

/// The copy of a group is a group of its own, and the original stays one.
fn assert_two_groups(fixture: &Fixture, copied_red: (f64, f64)) {
    let viewer = fixture.viewer();
    assert_eq!(shown(viewer).paths.len(), 4);
    deselect(fixture);
    click(fixture, copied_red);
    let copy = held(viewer);
    assert_eq!((copy.runs.len(), copy.paths.len()), (1, 1));
    assert!(pdf_edit::pending_log_index(copy.paths[0].id).is_some());
    assert!(pdf_edit::pending_log_index(copy.runs[0].id).is_some());
    deselect(fixture);
    click(fixture, ALPHA);
    assert_eq!(picked(viewer), ["100,300", "Alpha"]);
}

/// The middle of the red square's copy, the last shape on the page.
fn copied_red(viewer: &Viewer) -> (f64, f64) {
    let bbox = shown(viewer).paths.last().expect("a copy").bbox;
    (
        bbox.x + bbox.width - 3.0,
        bbox.y + 3.0, // off the original, which it overlaps
    )
}

#[gtk::test]
fn gtk_ui_ctrl_d_copies_a_group_as_a_separate_group() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, RED]);
    // With a loose item beside it, which stays loose in the copy.
    shift_click(&fixture, GREEN);

    duplicate(viewer);

    let copied = shown(viewer).paths;
    assert_eq!(copied.len(), 5);
    let middle = |index: usize| {
        let bbox = copied[index].bbox;
        (bbox.x + bbox.width - 3.0, bbox.y + 3.0)
    };
    deselect(&fixture);
    click(&fixture, middle(3));
    let copy = held(viewer);
    assert_eq!((copy.runs.len(), copy.paths.len()), (1, 1));
    deselect(&fixture);
    click(&fixture, middle(4));
    assert!(picked(viewer).is_empty(), "the loose copy is loose");
    deselect(&fixture);
    click(&fixture, ALPHA);
    assert_eq!(picked(viewer), ["100,300", "Alpha"]);
}

#[gtk::test]
fn gtk_ui_a_ctrl_drag_copies_a_group_as_a_separate_group() {
    let fixture = page();
    group(&fixture, &[ALPHA, RED]);
    deselect(&fixture);
    drag_with(&fixture, RED, (RED.0 + 60.0, RED.1 - 130.0), false, true);
    assert_two_groups(&fixture, copied_red(fixture.viewer()));
}

#[gtk::test]
fn gtk_ui_cut_and_paste_keep_a_group_and_every_paste_is_its_own() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, RED]);
    deselect(&fixture);
    click(&fixture, RED);
    assert!(clipboard::try_cut(viewer));
    settle(viewer);
    assert_eq!(shown(viewer).paths.len(), 2);

    for (nth, point) in [(3, (300.0, 560.0)), (4, (420.0, 560.0))] {
        with_session(viewer, |session| session.content_pointer = Some((0, point)));
        assert!(clipboard::try_paste(viewer));
        settle(viewer);
        assert_eq!(shown(viewer).paths.len(), nth);
        deselect(&fixture);
        click(&fixture, copied_red(viewer));
        let paste = held(viewer);
        assert_eq!((paste.runs.len(), paste.paths.len()), (1, 1));
    }
}

#[gtk::test]
fn gtk_ui_a_group_is_restacked_as_one() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[RED, BLUE]);
    deselect(&fixture);
    click(&fixture, RED);

    crate::app::content_edit::restack::restack(viewer, Restack::ToFront);
    settle(viewer);

    let recorded = entries(viewer);
    let [Command::RestackContent { paths, .. }] = recorded.as_slice() else {
        panic!("one restack: {recorded:?}");
    };
    assert_eq!(paths.len(), 2);
    deselect(&fixture);
    click(&fixture, BLUE);
    assert_eq!(picked(viewer), ["100,300", "250,300"]);
}

#[gtk::test]
fn gtk_ui_a_retyped_member_stays_in_its_group() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, RED]);
    let item = shown(viewer).text_runs[0].clone();
    with_session(viewer, |session| {
        test_support::record(
            session,
            Command::ReplaceTextRunContent {
                item,
                after: "Omega".to_string(),
            },
        )
        .expect("the text is retyped");
    });
    settle(viewer);

    deselect(&fixture);
    click(&fixture, RED);
    assert_eq!(picked(viewer), ["100,300", "Omega"]);
}

/// A paragraph retyped onto more lines grows by lines the file never had;
/// they belong to the group of the paragraph they were added to.
#[gtk::test]
fn gtk_ui_the_lines_a_retype_adds_join_the_group() {
    let fixture = page();
    let viewer = fixture.viewer();
    group(&fixture, &[ALPHA, RED]);
    let template = shown(viewer).text_runs[0].clone();
    let mut added = template.clone();
    added.text = "Added".to_string();
    added.bbox.y -= 60.0;
    with_session(viewer, |session| {
        let document = session.document_model.as_mut().expect("a model");
        crate::app::content_edit::command::apply_command(
            document,
            Command::Batch(vec![
                Command::ReplaceTextRunContent {
                    item: template.clone(),
                    after: "First".to_string(),
                },
                Command::InsertTextRunLike {
                    item: added,
                    template,
                },
            ]),
        );
    });
    settle(viewer);

    deselect(&fixture);
    click(&fixture, RED);
    assert_eq!(picked(viewer), ["100,300", "Added", "First"]);
}

#[gtk::test]
fn gtk_ui_ctrl_d_copies_a_grouped_table_as_a_group() {
    let fixture = page_of(TABLE);
    let viewer = fixture.viewer();
    group(&fixture, &RULES);

    duplicate(viewer);

    let copied = shown(viewer).paths;
    assert_eq!(copied.len(), 8);
    let bottom = copied[4].bbox;
    deselect(&fixture);
    click(&fixture, (bottom.x + 100.0, bottom.y));
    let copy = held(viewer).paths;
    assert_eq!(copy.len(), 4);
    assert!((copy.iter()).all(|path| pdf_edit::pending_log_index(path.id).is_some()));
}

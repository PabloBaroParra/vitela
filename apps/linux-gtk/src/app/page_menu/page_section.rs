//! The page's own section of its context menu (issue #926): Insert blank
//! page ▸, Duplicate page, Extract page…, the two quarter-turns and Delete
//! page, each acting on the page that was pressed — or, from the Menu key,
//! the page in view.
//!
//! Every entry runs what Organize or Extract runs and is greyed with the
//! reason that would refuse it, so the canvas never offers a page edit
//! Organize would turn down. Crop is not here: it waits on #762's
//! "Pages › Visual crop".

use crate::app::context_menu::Entry;
use crate::app::i18n::tr;
use crate::app::organize::{self, Side};
use crate::app::state::Viewer;

/// A quarter-turn, in the sign `organize::rotate_shown_page` reads.
const QUARTER_TURN_DEGREES: i32 = 90;

/// The section for the page the canvas shows at `page_index`.
pub(super) fn entries(viewer: &Viewer, page_index: usize) -> Vec<Entry> {
    let insert_refusal = organize::page_edit_refusal(viewer);
    let insert = |label: &str, side: Side| {
        Entry::new(tr(label), {
            let viewer = viewer.clone();
            move || {
                organize::insert_blank_beside_shown_page(&viewer, page_index, side);
            }
        })
        .refused(insert_refusal.clone())
    };
    let insert_blank = Entry::submenu(
        tr("page-menu-insert-blank"),
        vec![vec![
            insert("page-menu-insert-blank-before", Side::Before),
            insert("page-menu-insert-blank-after", Side::After),
        ]],
    )
    .refused(insert_refusal.clone());

    let duplicate = Entry::new(tr("page-menu-duplicate-page"), {
        let viewer = viewer.clone();
        move || {
            organize::duplicate_shown_page(&viewer, page_index);
        }
    })
    .refused(organize::duplicate_refusal(viewer));

    let extract = Entry::new(tr("page-menu-extract-page"), {
        let viewer = viewer.clone();
        move || extract_shown_page(&viewer, page_index)
    })
    .refused(crate::app::write::extract_refusal(viewer));

    let turn_refusal = organize::page_turn_refusal(viewer);
    let turn = |label: &str, delta_degrees: i32| {
        Entry::new(tr(label), {
            let viewer = viewer.clone();
            move || {
                organize::rotate_shown_page(&viewer, page_index, delta_degrees);
            }
        })
        .refused(turn_refusal.clone())
    };

    let delete = Entry::new(tr("page-menu-delete-page"), {
        let viewer = viewer.clone();
        move || {
            organize::delete_shown_page(&viewer, page_index);
        }
    })
    .refused(organize::delete_shown_page_refusal(viewer));

    vec![
        insert_blank,
        duplicate,
        extract,
        turn("organize-page-rotate-left", -QUARTER_TURN_DEGREES),
        turn("organize-page-rotate-right", QUARTER_TURN_DEGREES),
        delete,
    ]
}

/// Extract page…: the shown page alone, through Extract's own chain.
fn extract_shown_page(viewer: &Viewer, page_index: usize) {
    let Some(window) = viewer.window() else {
        return;
    };
    match organize::shown_page_position(viewer, page_index) {
        Some(position) => crate::app::write::begin_extract_page(&window, viewer, position),
        None => viewer.refuse(&tr("organize-page-gone")),
    }
}

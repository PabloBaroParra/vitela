//! The content clipboard (B25 T-209): CTRL+C, CTRL+X and CTRL+V over what a
//! marquee, a SHIFT+click or a single click selected in content-edit mode —
//! the Linux twin of Windows' `TryCopyContent`/`TryPasteContent` and macOS's
//! (#513).
//!
//! The clip is a self-contained one-page PDF (`pdf_edit::clipboard`) the
//! shell holds in [`crate::app::state::ViewerState::content_clip`], so it
//! outlives the page, and the document, it was copied from. The core keeps
//! no clipboard state. The queue rules — what a copy refuses, how a paste is
//! validated, what a pending paste lets a selection do — are
//! `pdf_save::clipboard`'s, shared with every other shell.
//!
//! Each entry point answers whether it handled the key, so the window's
//! existing Ctrl+C (page text) and Ctrl+V (a bitmap as a stamp) still run
//! whenever content editing has nothing to do with it.

use gtk::gio;
use gtk::prelude::*;
use pdf_document::Command;
use pdf_edit::Selection;

use crate::app::i18n::{tr, tr_args};
use crate::app::selection;
use crate::app::state::{ContentSelection, DocumentSession, SelectedImage, Viewer};
use crate::app::update_content_edit_controls;
use crate::app::write::refresh_preview;

use super::groups::{group_pasted, in_clip, HeldClip};
use super::{command, locks, mode_is_active, model, multi};

/// What a copy or a cut would take: the several-item selection, or a single
/// selected text block, image or shape — with the page they are on.
pub(crate) fn current_selection(session: &DocumentSession) -> Option<(usize, Selection)> {
    if let Some(held) = session.content_selection.as_ref() {
        return Some((held.page_index, held.members.clone()));
    }
    if let Some(selected) = session.selected_text_block.as_ref() {
        let runs = if selected.block.is_empty() {
            vec![selected.run.clone()]
        } else {
            selected.block.clone()
        };
        return Some((
            selected.page_index,
            Selection {
                runs,
                ..Selection::default()
            },
        ));
    }
    if let Some(image) = session.selected_image.as_ref() {
        return Some((
            image.page_index,
            Selection {
                images: vec![image.item.clone()],
                ..Selection::default()
            },
        ));
    }
    session.selected_path.as_ref().map(|path| {
        (
            path.page_index,
            Selection {
                paths: vec![path.item.clone()],
                ..Selection::default()
            },
        )
    })
}

pub(crate) fn has_selection(viewer: &Viewer) -> bool {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .is_some_and(anything_selected)
}

/// Whether [`current_selection`] has an answer, without making one.
pub(crate) fn anything_selected(session: &DocumentSession) -> bool {
    session.content_selection.is_some()
        || session.selected_text_block.is_some()
        || session.selected_image.is_some()
        || session.selected_path.is_some()
}

/// A clip of `members` and of the groups among them.
fn held_clip(session: &mut DocumentSession, members: &Selection) -> Result<HeldClip, String> {
    let clip = command::copy(session, members)?;
    let groups = in_clip(session, members, &clip);
    Ok(HeldClip { clip, groups })
}

/// Copies the selected content into the shell's clip. `false` when content
/// editing has nothing selected, so the caller copies page text instead.
pub(crate) fn try_copy(viewer: &Viewer) -> bool {
    if !mode_is_active(viewer) || !has_selection(viewer) {
        return false;
    }
    if let Some(refusal) = viewer.text_extraction_refusal() {
        viewer.refuse(&refusal);
        return true;
    }
    let copied = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return true;
        };
        let Some((_, members)) = current_selection(session) else {
            return true;
        };
        held_clip(session, &members).map(|clip| (clip, multi::item_count(&members)))
    };
    match copied {
        Ok((clip, count)) => {
            viewer.state.borrow_mut().content_clip = Some(clip);
            viewer.info(&copied_message("edit-clipboard-copied", count));
        }
        Err(error) => viewer.refuse(&error),
    }
    true
}

/// Copies the selected content and removes it from the page — one undo step
/// for the removal. `false` when nothing is selected.
pub(crate) fn try_cut(viewer: &Viewer) -> bool {
    if !mode_is_active(viewer) || !has_selection(viewer) {
        return false;
    }
    if let Some(refusal) = viewer
        .text_extraction_refusal()
        .or_else(|| viewer.content_edit_refusal())
    {
        viewer.refuse(&refusal);
        return true;
    }
    if locks::refuse_selected(viewer) {
        return true;
    }
    let result = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return true;
        };
        let Some((_, members)) = current_selection(session) else {
            return true;
        };
        let cut = held_clip(session, &members).and_then(|clip| {
            command::record_selection_removal(session, &members)?;
            Ok((clip, multi::item_count(&members)))
        });
        if cut.is_ok() {
            session.content_selection = None;
            session.selected_text_block = None;
            session.selected_image = None;
            session.selected_path = None;
        }
        if let Ok((clip, _)) = &cut {
            state.content_clip = Some(clip.clone());
        }
        cut
    };
    match result {
        Ok((_, count)) => refresh_preview(viewer, copied_message("edit-clipboard-cut", count)),
        Err(error) => viewer.refuse(&error),
    }
    update_content_edit_controls(viewer);
    selection::redraw(viewer);
    true
}

/// Pastes the held clip where the pointer last was on a page, and selects
/// what it pasted so it can be dragged into place — that drag moves the
/// paste itself, keeping one undo step. `false` when there is no clip or
/// content editing is off, so the caller pastes a bitmap instead.
pub(crate) fn try_paste(viewer: &Viewer) -> bool {
    if !mode_is_active(viewer) || viewer.state.borrow().content_clip.is_none() {
        return false;
    }
    if let Some(refusal) = viewer.content_edit_refusal() {
        viewer.refuse(&refusal);
        return true;
    }
    let result = {
        let mut state = viewer.state.borrow_mut();
        let Some(HeldClip { clip, groups }) = state.content_clip.clone() else {
            return true;
        };
        let Some(session) = state.session.as_mut() else {
            return true;
        };
        let Some((page_index, (left, top))) = paste_point(session) else {
            return true;
        };
        let Some(page) = super::content_page(session, page_index) else {
            drop(state);
            viewer.refuse(&tr("edit-clipboard-paste-off-page"));
            return true;
        };
        let pasted = command::paste(session, page, clip, left, top);
        if pasted.is_ok() {
            group_pasted(session, &groups);
            select_pasted(session, page_index);
        }
        pasted
    };
    match result {
        Ok(()) => refresh_preview(viewer, tr("edit-clipboard-pasted")),
        Err(error) => viewer.refuse(&error),
    }
    update_content_edit_controls(viewer);
    selection::redraw(viewer);
    true
}

/// Where a paste lands: the last pointer position on a page in content-edit
/// mode, or the middle of the first page in view.
fn paste_point(session: &DocumentSession) -> Option<(usize, (f64, f64))> {
    if let Some(pointer) = session.content_pointer {
        return Some(pointer);
    }
    let page_index = session.last_visible.map_or(0, |(first, _)| first);
    let page = session.pages.get(page_index)?;
    Some((
        page_index,
        (
            f64::from(page.width_pt) / 2.0,
            f64::from(page.height_pt) / 2.0,
        ),
    ))
}

/// Selects every item the paste just recorded added: the page is read again
/// with the queue layered on, and the items whose synthetic id points at the
/// last entry are the paste's.
pub(super) fn select_pasted(session: &mut DocumentSession, page_index: usize) {
    let Some(document) = session.document_model.as_ref() else {
        return;
    };
    let Some(index) = document.pending_edits.entries().len().checked_sub(1) else {
        return;
    };
    if !matches!(
        document.pending_edits.entries().get(index),
        Some(Command::PasteContent { .. })
    ) {
        return;
    }
    let Some(base) = session.save_backing.as_ref().map(|backing| &backing.base) else {
        return;
    };
    let Some(page_id) = super::content_page(session, page_index) else {
        return;
    };
    let Some(probe) = super::page_probe(document, base, &session.imported_sources, page_id) else {
        return;
    };
    let Some(page) = session.pages.get_mut(page_index) else {
        return;
    };
    page.content = None;
    let Ok(content) = model::ensure_page_content(
        &mut page.content,
        probe,
        page_id,
        Some(&document.pending_edits),
    ) else {
        return;
    };
    let of_paste = |id| model::pending_log_index(id) == Some(index);
    let members = Selection {
        runs: content
            .text_runs
            .iter()
            .filter(|run| of_paste(run.id))
            .cloned()
            .collect(),
        images: content
            .images
            .iter()
            .filter(|image| of_paste(image.id))
            .cloned()
            .collect(),
        paths: content
            .paths
            .iter()
            .filter(|path| of_paste(path.id))
            .cloned()
            .collect(),
    };
    session.selected_text_block = None;
    session.selected_image = None;
    session.selected_path = None;
    // One image alone is selected the way a click selects it: the image card
    // (Replace, Delete) reads `selected_image`, never a several-item selection.
    if let ([image], true, true) = (
        members.images.as_slice(),
        members.runs.is_empty(),
        members.paths.is_empty(),
    ) {
        session.selected_image = Some(SelectedImage {
            page_index,
            item: image.clone(),
        });
        session.content_selection = None;
        return;
    }
    session.content_selection = (!members.is_empty()).then_some(ContentSelection {
        page_index,
        members,
    });
}

/// `key` names the message: copied or cut.
fn copied_message(key: &str, count: usize) -> String {
    tr_args(key, &[("count", count.into())])
}

/// The window action CTRL+X is bound to.
const CUT_ACTION: &str = crate::app::shortcuts::CUT.action;

/// CTRL+X cuts the selected content. The action is enabled only while
/// something is selected in content-edit mode: a disabled action does not
/// consume its accelerator, so CTRL+X still cuts text in an open editor.
/// While the palette's search or the Find entry has the cursor the key is
/// unbound altogether (`shortcuts::connect_search_field_handoff`), so a
/// selection left on the page does not steal it from the query.
pub(crate) fn connect_cut_shortcut(
    application: &gtk::Application,
    window: &gtk::ApplicationWindow,
    viewer: &Viewer,
) {
    let action = gio::SimpleAction::new(CUT_ACTION, None);
    action.set_enabled(false);
    action.connect_activate({
        let viewer = viewer.clone();
        move |_, _| {
            try_cut(&viewer);
        }
    });
    window.add_action(&action);
    crate::app::shortcuts::CUT.install(application);
}

/// Enables CTRL+X exactly while there is something to cut.
pub(crate) fn update_cut_action(viewer: &Viewer) {
    let enabled = mode_is_active(viewer) && has_selection(viewer);
    if let Some(action) = viewer
        .window()
        .and_then(|window| window.lookup_action(CUT_ACTION))
        .and_then(|action| action.downcast::<gio::SimpleAction>().ok())
    {
        action.set_enabled(enabled);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_document::{PageId, Rect};

    fn line_session() -> (DocumentSession, Selection) {
        let base = gen_fixtures::build_multi_line_page_document(&["Hello world"]);
        let runs = pdf_edit::read_page_content(&base, PageId(0))
            .expect("the page parses")
            .text_runs;
        (
            crate::app::test_fixtures::backed_session(base),
            Selection {
                runs,
                ..Selection::default()
            },
        )
    }

    fn entries(session: &DocumentSession) -> &[Command] {
        session
            .document_model
            .as_ref()
            .expect("a model")
            .pending_edits
            .entries()
    }

    /// What a pending paste puts on the page, as the overlay reads it.
    fn pasted(session: &DocumentSession) -> Selection {
        let Some(Command::PasteContent { page, clip, to }) = entries(session).last() else {
            panic!("the last entry is a paste");
        };
        let content = pdf_edit::pasted_content(clip, *to, *page).expect("the paste reads back");
        let index = entries(session).len() - 1;
        // The overlay numbers a paste's items after its log entry.
        let mut members = Selection {
            runs: content.text_runs,
            images: content.images,
            paths: content.paths,
        };
        for (k, run) in members.runs.iter_mut().enumerate() {
            run.id = pdf_document::ContentItemId(
                model::PENDING_ITEM_ID_BASE + index as u64 + ((k as u64) << 24),
            );
        }
        members
    }

    #[test]
    fn a_copy_pasted_and_dragged_into_place_is_one_queued_paste() {
        let (mut session, members) = line_session();
        let clip = command::copy(&mut session, &members).expect("the line copies");

        command::paste(&mut session, PageId(0), clip, 100.0, 400.0).expect("the clip pastes");
        let before = match entries(&session) {
            [Command::PasteContent { to, .. }] => *to,
            other => panic!("expected one paste, got {other:?}"),
        };

        let held = pasted(&session);
        command::record_selection_move(&mut session, &held, 15.0, -5.0)
            .expect("the whole paste moves");

        match entries(&session) {
            [Command::PasteContent { to, .. }] => assert_eq!(
                *to,
                Rect {
                    x: before.x + 15.0,
                    y: before.y - 5.0,
                    ..before
                }
            ),
            other => panic!("expected the paste amended in place, got {other:?}"),
        }
    }

    /// Undoing a paste takes away the items the paste selected. Their boxes
    /// must go with them: a selection left behind would keep painting the
    /// pasted runs' outlines, and the quick actions, over nothing.
    #[gtk::test]
    fn gtk_ui_undoing_a_paste_drops_the_selection_it_made() {
        let fixture = super::super::test_support::Fixture::new(pdf_render::PageRotation::None);
        let viewer = fixture.viewer();
        {
            let mut state = viewer.state.borrow_mut();
            let session = state.session.as_mut().expect("a session");
            let members = Selection {
                runs: fixture.runs.clone(),
                ..Selection::default()
            };
            let clip = command::copy(session, &members).expect("the lines copy");
            session.content_pointer = Some((0, (100.0, 300.0)));
            state.content_clip = Some(clip.into());
        }
        assert!(try_paste(viewer));
        let selected = |viewer: &Viewer| {
            viewer
                .state
                .borrow()
                .session
                .as_ref()
                .is_some_and(|session| session.content_selection.is_some())
        };
        assert!(selected(viewer), "the paste selects what it pasted");
        assert!(viewer.undo_action.is_enabled());

        viewer.undo_action.activate(None);

        assert!(entries(viewer.state.borrow().session.as_ref().expect("a session")).is_empty());
        assert!(!selected(viewer), "the undone paste is still selected");
    }

    /// The reader's report: a pasted picture came up without Replace until
    /// it was deselected and clicked again. A paste of one image alone must
    /// select it the way a click does, so the image card offers its four
    /// operations straight away.
    #[gtk::test]
    fn gtk_ui_a_pasted_image_alone_is_selected_as_an_image() {
        let mut session = crate::app::test_fixtures::image_page_session();
        session
            .pages
            .push(crate::app::test_fixtures::page_slot(gtk::Overlay::new()));
        let images = crate::app::test_fixtures::shown_images(&session);
        let members = Selection {
            images,
            ..Selection::default()
        };
        let clip = command::copy(&mut session, &members).expect("the image copies");
        command::paste(&mut session, PageId(0), clip, 100.0, 300.0).expect("the clip pastes");

        select_pasted(&mut session, 0);

        assert!(session.content_selection.is_none());
        let selected = session
            .selected_image
            .as_ref()
            .expect("the paste is selected");
        assert_eq!(model::pending_log_index(selected.item.id), Some(0));
        assert_eq!(
            super::super::image_controls(Some(&session)),
            super::super::ImageControls::Ready
        );
    }

    /// Undoing a paste of one image alone drops the image selection it made,
    /// the way undoing any other paste drops its several-item selection: the
    /// card must not keep offering Replace and Delete for an image now gone.
    #[gtk::test]
    fn gtk_ui_undoing_a_lone_image_paste_drops_its_image_selection() {
        let fixture = super::super::test_support::Fixture::image_page();
        let viewer = fixture.viewer();
        {
            let mut state = viewer.state.borrow_mut();
            let session = state.session.as_mut().expect("a session");
            let members = Selection {
                images: crate::app::test_fixtures::shown_images(session),
                ..Selection::default()
            };
            let clip = command::copy(session, &members).expect("the image copies");
            session.content_pointer = Some((0, (100.0, 300.0)));
            state.content_clip = Some(clip.into());
        }
        assert!(try_paste(viewer));
        let held = |viewer: &Viewer| {
            viewer
                .state
                .borrow()
                .session
                .as_ref()
                .is_some_and(|session| session.selected_image.is_some())
        };
        assert!(held(viewer), "the paste selects the image it pasted");

        viewer.undo_action.activate(None);

        assert!(!held(viewer), "the undone image paste is still selected");
    }

    /// `line_session` cannot checkpoint (its backing holds no bytes), so a
    /// pending paste is refused there: undo is what takes it back.
    #[test]
    fn a_pending_paste_cannot_be_deleted() {
        let (mut session, members) = line_session();
        let clip = command::copy(&mut session, &members).expect("the line copies");
        command::paste(&mut session, PageId(0), clip, 100.0, 400.0).expect("the clip pastes");

        let held = pasted(&session);
        assert!(command::record_selection_removal(&mut session, &held).is_err());
        assert_eq!(entries(&session).len(), 1);
    }

    /// The page's runs as the canvas shows them, pending edits layered on.
    fn shown(session: &DocumentSession) -> Selection {
        Selection {
            runs: crate::app::test_fixtures::shown_runs(session),
            ..Selection::default()
        }
    }

    /// A line moved and not saved copies as it reads now: the core writes
    /// the queue in memory for the copy, and the copy itself changes nothing
    /// — no checkpoint, no undo step.
    #[test]
    fn content_with_an_unsaved_edit_is_copied_without_a_save() {
        let mut session = crate::app::test_fixtures::checkpointable_session(&["Hello world"]);
        let line = pdf_edit::move_selection(&shown(&session), 10.0, 10.0);
        command::record_batch(&mut session, line).expect("the line moves");

        let moved = shown(&session);
        let clip = command::copy(&mut session, &moved).expect("the moved line copies");

        assert_eq!(session.content_checkpoints.generation(), 0);
        assert_eq!(entries(&session).len(), 1);
        command::paste(&mut session, PageId(0), clip, 100.0, 300.0).expect("the clip pastes");
        let texts: Vec<String> = crate::app::test_fixtures::saved_runs(&session)
            .into_iter()
            .map(|run| run.text)
            .collect();
        assert_eq!(texts, ["Hello world", "Hello world"]);
    }

    /// The reader's report: cut, paste, drag the paste into place, and cut
    /// it again — the way `try_cut` does it, a copy then a removal.
    #[test]
    fn a_moved_paste_is_cut_again_without_a_save() {
        let mut session = crate::app::test_fixtures::checkpointable_session(&["Hello world"]);
        let members = shown(&session);
        let clip = command::copy(&mut session, &members).expect("the line copies");
        command::record_selection_removal(&mut session, &members).expect("the line is cut");
        command::paste(&mut session, PageId(0), clip, 100.0, 400.0).expect("the clip pastes");
        let fresh = pasted(&session);
        command::record_selection_move(&mut session, &fresh, 15.0, -5.0)
            .expect("the whole paste moves");

        let held = pasted(&session);
        let clip = command::copy(&mut session, &held).expect("the moved paste copies");
        command::record_selection_removal(&mut session, &held).expect("the moved paste is cut");
        assert!(crate::app::test_fixtures::saved_runs(&session).is_empty());

        command::paste(&mut session, PageId(0), clip, 200.0, 300.0).expect("pasted again");
        let saved = crate::app::test_fixtures::saved_runs(&session);
        assert_eq!(saved.len(), 1, "{saved:?}");
        assert_eq!(saved[0].text, "Hello world");
        assert!(
            (saved[0].bbox.x - 200.0).abs() < 0.05,
            "{:?}",
            saved[0].bbox
        );
    }

    /// Where the core may not checkpoint — here, a session holding an
    /// imported PDF — content with an unsaved edit is still refused, and so
    /// is deleting a pending paste.
    #[test]
    fn a_session_that_cannot_checkpoint_keeps_the_refusals() {
        let mut session = crate::app::test_fixtures::checkpointable_session(&["Hello world"]);
        let members = shown(&session);
        let clip = command::copy(&mut session, &members).expect("the line copies");
        command::record_batch(&mut session, pdf_edit::move_selection(&members, 10.0, 10.0))
            .expect("the line moves");
        command::paste(&mut session, PageId(0), clip, 100.0, 400.0).expect("the clip pastes");
        session
            .imported_sources
            .push(crate::app::state::ImportedSource {
                id: pdf_document::ImportedDocumentId(0),
                document: (*session.save_backing.as_ref().expect("a backing").base).clone(),
                name: "imported.pdf".to_string(),
            });

        let mut moved = shown(&session);
        moved
            .runs
            .retain(|run| model::pending_log_index(run.id) != Some(1));
        assert!(command::copy(&mut session, &moved).is_err());
        let fresh = pasted(&session);
        assert!(command::record_selection_removal(&mut session, &fresh).is_err());
        assert_eq!(entries(&session).len(), 2);
        assert_eq!(session.content_checkpoints.generation(), 0);
    }
}

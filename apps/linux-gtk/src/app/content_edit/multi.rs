//! Selecting several content items and moving or deleting them at once
//! (B25 T-208): what a marquee or SHIFT+click gathers on one page — text
//! blocks, images and vector paths. The Linux twin of Windows'
//! `ContentSelection` gestures and macOS's (#512).
//!
//! - A press on empty page starts a **marquee**. It selects every item whose
//!   box touches it, inclusively, so a hairline rule counts; a text run
//!   brings its whole block.
//! - **SHIFT+click** adds the item under the pointer, or takes it out.
//! - A drag inside the dashed box around the selection **moves** all of it;
//!   **Delete** removes it and **Esc** clears it.
//!
//! Every edit is one `Command::Batch` built by `pdf_edit::selection` and
//! recorded through `pdf_save::record_content_batch`, so a selection dragged
//! twice before a save is still one undo step.
//!
//! As elsewhere in this module, the `&Viewer` functions stay thin; what a
//! press, a marquee or a toggle means is pure and carries the tests.

use pdf_document::{ImageItem, PageContent, PathItem, Rect, TextRun};
use pdf_edit::Selection;

use crate::app::i18n::{tr, tr_args};
use crate::app::selection;
use crate::app::state::{ContentSelection, DocumentSession, SelectionGesture, Viewer};
use crate::app::update_content_edit_controls;
use crate::app::write::refresh_preview;

pub(crate) use super::tracked::item_count;
use super::tracked::{Key, Kind};
use super::{block, command, editor, geometry, groups, locks, model, path, tracked};

/// A marquee or a group drag shorter than this, in PDF points on both axes,
/// is a click.
const CLICK_PT: f64 = 1.0;

/// One thing a SHIFT+click adds or takes out: a whole text block, an image,
/// or a path.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Member {
    Runs(Vec<TextRun>),
    Image(ImageItem),
    Path(PathItem),
}

/// Whether two boxes touch, edges included — a flat rule's box has no area
/// and must still count.
pub(crate) fn touches(a: Rect, b: Rect) -> bool {
    a.x <= b.x + b.width && b.x <= a.x + a.width && a.y <= b.y + b.height && b.y <= a.y + a.height
}

/// The box a marquee from `origin` to `current` covers.
pub(crate) fn marquee_rect(origin: (f64, f64), current: (f64, f64)) -> Rect {
    Rect {
        x: origin.0.min(current.0),
        y: origin.1.min(current.1),
        width: (origin.0 - current.0).abs(),
        height: (origin.1 - current.1).abs(),
    }
}

/// Every item on `content` whose box touches `area`. A text run that
/// touches it brings the rest of its block.
pub(crate) fn members_in(content: &PageContent, area: Rect) -> Selection {
    let mut runs = Vec::new();
    for block in pdf_edit::group_text_runs(&content.text_runs) {
        if touches(block.bbox, area) {
            runs.extend(
                block
                    .runs
                    .iter()
                    .filter_map(|id| content.text_run(*id).cloned()),
            );
        }
    }
    Selection {
        runs,
        images: content
            .images
            .iter()
            .filter(|image| touches(image.bbox, area))
            .cloned()
            .collect(),
        paths: content
            .paths
            .iter()
            .filter(|path| touches(path.bbox, area))
            .cloned()
            .collect(),
    }
}

/// The item a SHIFT+click at `point` means, in the order a plain press asks:
/// an image, then text (as its whole block), then a path.
pub(crate) fn member_at(content: &PageContent, point: (f64, f64), reach: f64) -> Option<Member> {
    members_among(content, point, reach, |_| true).next()
}

/// The image, the text and the path at `point`, in that order, of the items
/// `among` lets in.
pub(crate) fn members_among<'a>(
    content: &'a PageContent,
    point: (f64, f64),
    reach: f64,
    among: impl Fn(Key) -> bool + Copy + 'a,
) -> impl Iterator<Item = Member> + 'a {
    let at = (point.0 as f32, point.1 as f32);
    let image = move || {
        let image = model::image_among(content, at, |id| among((Kind::Image, id)));
        image.cloned().map(Member::Image)
    };
    let text = move || {
        let run = model::text_hit_among(content, at, |id| among((Kind::Run, id)))?;
        Some(text_member(content, run))
    };
    let path = move || {
        let path = path::path_among(&content.paths, point, reach, |id| among((Kind::Path, id)));
        path.cloned().map(Member::Path)
    };
    let text = std::iter::once_with(text);
    (std::iter::once_with(image).chain(text))
        .chain(std::iter::once_with(path))
        .flatten()
}

/// The text block `run` is part of, or `run` alone.
pub(crate) fn text_member(content: &PageContent, run: &TextRun) -> Member {
    let block = model::block_runs(content, run);
    Member::Runs(if block.is_empty() {
        vec![run.clone()]
    } else {
        block
    })
}

impl From<Member> for Selection {
    fn from(member: Member) -> Self {
        let mut selection = Self::default();
        match member {
            Member::Runs(runs) => selection.runs = runs,
            Member::Image(image) => selection.images.push(image),
            Member::Path(path) => selection.paths.push(path),
        }
        selection
    }
}

/// `selection` with `member` added, or taken out if it was already in.
pub(crate) fn toggled(selection: Selection, member: Member) -> Selection {
    all_toggled(selection, member.into())
}

/// `selection` with every item of `items` added, or all of them taken out
/// if every one was already in.
fn all_toggled(mut selection: Selection, items: Selection) -> Selection {
    let has_run = |held: &[TextRun], run: &TextRun| held.iter().any(|item| item.id == run.id);
    let has_image =
        |held: &[ImageItem], image: &ImageItem| held.iter().any(|item| item.id == image.id);
    let has_path = |held: &[PathItem], path: &PathItem| held.iter().any(|item| item.id == path.id);
    let already = items.runs.iter().all(|run| has_run(&selection.runs, run))
        && (items.images.iter()).all(|image| has_image(&selection.images, image))
        && items
            .paths
            .iter()
            .all(|path| has_path(&selection.paths, path));
    if already {
        selection.runs.retain(|run| !has_run(&items.runs, run));
        selection
            .images
            .retain(|image| !has_image(&items.images, image));
        selection.paths.retain(|path| !has_path(&items.paths, path));
    } else {
        tracked::add_missing(&mut selection, items);
    }
    selection
}

/// The several-item selection held on `page_index`, if any. Its members wear
/// no outline of their own: the group frame round them is the only thing
/// drawn, so the group reads as one object.
pub(crate) fn held_on(session: &DocumentSession, page_index: usize) -> Option<&Selection> {
    session
        .content_selection
        .as_ref()
        .filter(|held| held.page_index == page_index)
        .map(|held| &held.members)
}

/// The union of every member's box — the dashed box a group drag grabs.
pub(crate) fn union(selection: &Selection) -> Option<Rect> {
    selection
        .runs
        .iter()
        .map(|run| run.bbox)
        .chain(selection.images.iter().map(|image| image.bbox))
        .chain(selection.paths.iter().map(|path| path.bbox))
        .reduce(|union, bbox| {
            let left = union.x.min(bbox.x);
            let bottom = union.y.min(bbox.y);
            let right = (union.x + union.width).max(bbox.x + bbox.width);
            let top = (union.y + union.height).max(bbox.y + bbox.height);
            Rect {
                x: left,
                y: bottom,
                width: right - left,
                height: top - bottom,
            }
        })
}

/// `selection` with every member's box moved by `(dx, dy)` — what the
/// pending overlay reads back after a group move, under the same ids.
pub(crate) fn translated(selection: &Selection, dx: f64, dy: f64) -> Selection {
    let shift = |bbox: Rect| Rect {
        x: bbox.x + dx,
        y: bbox.y + dy,
        ..bbox
    };
    Selection {
        runs: selection
            .runs
            .iter()
            .map(|run| TextRun {
                bbox: shift(run.bbox),
                ..run.clone()
            })
            .collect(),
        images: selection
            .images
            .iter()
            .map(|image| ImageItem {
                bbox: shift(image.bbox),
                ..image.clone()
            })
            .collect(),
        paths: selection
            .paths
            .iter()
            .map(|path| PathItem {
                bbox: shift(path.bbox),
                ..path.clone()
            })
            .collect(),
    }
}

pub(super) fn selected_message(selection: &Selection) -> String {
    let count = item_count(selection);
    tr_args("edit-multi-selected", &[("count", count.into())])
}

/// The page content a press on `page_index` is hit-tested against, parsed
/// on first need — the same door every gesture in this module uses.
pub(super) fn with_content<R>(
    viewer: &Viewer,
    page_index: usize,
    read: impl FnOnce(&PageContent) -> R,
) -> Option<R> {
    let mut state = viewer.state.borrow_mut();
    let session = state.session.as_mut()?;
    let base = session.save_backing.as_ref().map(|backing| &backing.base)?;
    let document = session.document_model.as_ref()?;
    let pending = Some(&document.pending_edits);
    let page_id = super::content_page(session, page_index)?;
    let probe = super::page_probe(document, base, &session.imported_sources, page_id)?;
    let page = session.pages.get_mut(page_index)?;
    model::ensure_page_content(&mut page.content, probe, page_id, pending)
        .ok()
        .map(read)
}

/// SHIFT+click: adds the item under `point` to the selection, or takes it
/// out. A text block, image or shape already selected on its own joins
/// first, as on Windows, so the gesture extends what the reader can see is
/// selected. Claims the press whenever content editing is possible, so a
/// SHIFT press never starts something else.
pub(crate) fn toggle_at(viewer: &Viewer, page_index: usize, point: (f64, f64), reach: f64) -> bool {
    if viewer.content_edit_refusal().is_some()
        || viewer.state.borrow().content_insert_mode.is_some()
    {
        return false;
    }
    editor::commit(viewer);
    if editor::keep_refused_editor(viewer) {
        return true;
    }
    let Some(member) = locks::hit::at(viewer, page_index, point, reach) else {
        return true;
    };
    // The outer half of the hovered item's border band lies off its box,
    // where the hit-test finds nothing; a press there still means the item.
    let member = member.or_else(|| super::hover::border_member(viewer, page_index, point, reach));
    // Reported once the borrow below has ended: the status label mirrors its
    // text into its tooltip, and setting a tooltip makes GTK re-query the
    // tooltip of the widget under the pointer on the spot — the page's own
    // highlight layer, whose handler reads the state.
    let message = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return true;
        };
        let mut current = session
            .content_selection
            .take()
            .filter(|held| held.page_index == page_index)
            .map(|held| held.members)
            .unwrap_or_default();
        if let Some(image) = session.selected_image.take() {
            if image.page_index == page_index {
                current = toggled(current, Member::Image(image.item));
            }
        }
        if let Some(path) = session.selected_path.take() {
            if path.page_index == page_index {
                current = toggled(current, Member::Path(path.item));
            }
        }
        if let Some(selected) = session.selected_text_block.take() {
            if selected.page_index == page_index {
                let runs = if selected.block.is_empty() {
                    vec![selected.run]
                } else {
                    selected.block
                };
                current = toggled(current, Member::Runs(runs));
            }
        }
        session.image_drag = None;
        session.path_drag = None;
        // A group goes in and comes out whole.
        current = groups::expand(session, page_index, current);
        if let Some(member) = member {
            let whole = groups::expand(session, page_index, member.into());
            current = all_toggled(current, whole);
        }
        if current.is_empty() {
            None
        } else {
            let message = selected_message(&current);
            session.content_selection = Some(ContentSelection {
                page_index,
                members: current,
            });
            Some(message)
        }
    };
    if let Some(message) = message {
        viewer.info(&message);
    }
    selection_changed(viewer);
    true
}

/// What is held on `page_index`, when `point` is inside the dashed box
/// around it.
pub(crate) fn grabbed(
    session: &DocumentSession,
    page_index: usize,
    point: (f64, f64),
    reach: f64,
) -> Option<&Selection> {
    let held = held_on(session, page_index)?;
    let bbox = union(held)?;
    let grab = Rect {
        x: bbox.x - reach,
        y: bbox.y - reach,
        width: bbox.width + 2.0 * reach,
        height: bbox.height + 2.0 * reach,
    };
    geometry::contains(grab, point).then_some(held)
}

/// Several items, or locked ones, being dragged: from where, to where.
pub(crate) struct Moving<'a> {
    pub(crate) page_index: usize,
    pub(crate) origin: (f64, f64),
    pub(crate) current: (f64, f64),
    pub(crate) members: &'a Selection,
}

/// What the gesture in flight carries: the selection, or the locked items a
/// Ctrl+drag is copying. Without Ctrl those stay, and the drag is a marquee.
pub(crate) fn moving(session: &DocumentSession) -> Option<Moving<'_>> {
    match session.selection_gesture.as_ref()? {
        SelectionGesture::Move {
            page_index,
            origin,
            current,
        } => Some(Moving {
            page_index: *page_index,
            origin: *origin,
            current: *current,
            members: held_on(session, *page_index)?,
        }),
        SelectionGesture::Locked {
            page_index,
            members,
            origin,
            current,
        } if session.drag_copy.copying => Some(Moving {
            page_index: *page_index,
            origin: *origin,
            current: *current,
            members,
        }),
        _ => None,
    }
}

/// A press inside the dashed box around the selection on `page_index`
/// grabs all of it. Returns whether it did.
pub(crate) fn begin_group_move(
    viewer: &Viewer,
    page_index: usize,
    point: (f64, f64),
    reach: f64,
) -> bool {
    let mut state = viewer.state.borrow_mut();
    let Some(session) = state.session.as_mut() else {
        return false;
    };
    if grabbed(session, page_index, point, reach).is_none() {
        return false;
    }
    session.selection_gesture = Some(SelectionGesture::Move {
        page_index,
        origin: point,
        current: point,
    });
    true
}

/// A press that nothing else claimed starts a marquee — unless an insert is
/// armed, where every click places new content.
pub(crate) fn begin_marquee(viewer: &Viewer, page_index: usize, point: (f64, f64)) -> bool {
    if viewer.content_edit_refusal().is_some() {
        return false;
    }
    let mut state = viewer.state.borrow_mut();
    if state.content_insert_mode.is_some() {
        return false;
    }
    let Some(session) = state.session.as_mut() else {
        return false;
    };
    session.selection_gesture = Some(SelectionGesture::Marquee {
        page_index,
        origin: point,
        current: point,
    });
    true
}

/// Extends the marquee or group drag in flight. Returns whether there was one.
pub(crate) fn extend(viewer: &Viewer, point: (f64, f64)) -> bool {
    {
        let mut state = viewer.state.borrow_mut();
        let Some(gesture) = state
            .session
            .as_mut()
            .and_then(|session| session.selection_gesture.as_mut())
        else {
            return false;
        };
        match gesture {
            SelectionGesture::Marquee { current, .. }
            | SelectionGesture::Move { current, .. }
            | SelectionGesture::Locked { current, .. } => {
                *current = point;
            }
            SelectionGesture::Toggle => {}
        }
    }
    selection::redraw(viewer);
    true
}

/// Finishes the marquee or group drag in flight. A marquee that never grew
/// is the click on empty page it began as, so it reports `false` and the
/// caller resolves that click as before.
pub(crate) fn finish(viewer: &Viewer) -> bool {
    let Some(gesture) = viewer
        .state
        .borrow_mut()
        .session
        .as_mut()
        .and_then(|session| session.selection_gesture.take())
    else {
        return false;
    };
    match gesture {
        SelectionGesture::Marquee {
            page_index,
            origin,
            current,
        } => finish_marquee(viewer, page_index, origin, current),
        SelectionGesture::Move {
            page_index,
            origin,
            current,
        } => {
            finish_group_move(viewer, page_index, origin, current);
            true
        }
        SelectionGesture::Locked {
            page_index,
            members,
            origin,
            current,
        } => {
            locks::finish(viewer, page_index, members, origin, current)
                || finish_marquee(viewer, page_index, origin, current)
        }
        SelectionGesture::Toggle => true,
    }
}

fn is_click(origin: (f64, f64), current: (f64, f64)) -> bool {
    (current.0 - origin.0).abs() < CLICK_PT && (current.1 - origin.1).abs() < CLICK_PT
}

fn finish_marquee(
    viewer: &Viewer,
    page_index: usize,
    origin: (f64, f64),
    current: (f64, f64),
) -> bool {
    if is_click(origin, current) {
        selection::redraw(viewer);
        return false;
    }
    let area = marquee_rect(origin, current);
    let members =
        with_content(viewer, page_index, |content| members_in(content, area)).unwrap_or_default();
    let members = match viewer.state.borrow().session.as_ref() {
        Some(session) => locks::marquee(session, page_index, members),
        None => members,
    };
    {
        let mut state = viewer.state.borrow_mut();
        if let Some(session) = state.session.as_mut() {
            session.selected_image = None;
            session.selected_path = None;
            session.selected_text_block = None;
            session.content_selection = (!members.is_empty()).then(|| ContentSelection {
                page_index,
                members: members.clone(),
            });
        }
    }
    viewer.info(&if members.is_empty() {
        tr("edit-multi-nothing")
    } else {
        selected_message(&members)
    });
    selection_changed(viewer);
    true
}

fn finish_group_move(viewer: &Viewer, page_index: usize, origin: (f64, f64), current: (f64, f64)) {
    if is_click(origin, current) {
        selection::redraw(viewer);
        return;
    }
    commit_move(
        viewer,
        page_index,
        current.0 - origin.0,
        current.1 - origin.1,
    );
}

/// Moves the selection held on `page_index` by `(dx, dy)` as a group drag
/// release does — the door the inspector's X and Y fields (#884) share.
pub(super) fn commit_move(viewer: &Viewer, page_index: usize, dx: f64, dy: f64) {
    if let Some(refusal) = viewer.content_edit_refusal() {
        viewer.refuse(&refusal);
        selection::redraw(viewer);
        return;
    }
    let result = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        let Some(result) = move_held_selection(session, page_index, dx, dy) else {
            return;
        };
        result
    };
    match result {
        Ok(()) => refresh_preview(viewer, tr("edit-multi-moved")),
        Err(error) => viewer.refuse(&error),
    }
    selection_changed(viewer);
}

/// Sends every member of the selection held on `page_index` to its box in
/// `placed` — the same members, each at its own destination, as aligning
/// them (#886) leaves them — as one undo step, refused whole or recorded
/// whole. `done` is what the status line says when it lands.
pub(super) fn commit_placement(
    viewer: &Viewer,
    page_index: usize,
    placed: Selection,
    done: String,
) {
    if let Some(refusal) = viewer.content_edit_refusal() {
        viewer.refuse(&refusal);
        return;
    }
    let result = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        let Some(members) = session
            .content_selection
            .as_ref()
            .filter(|held| held.page_index == page_index)
            .map(|held| held.members.clone())
        else {
            return;
        };
        let generation = session.content_checkpoints.generation();
        // Asked of all of them: one that is already in place is not in the
        // batch, but holds the others back all the same.
        let result = match locks::refusal(session, &members) {
            Some(locked) => Err(locked),
            None => command::record_batch(session, pdf_edit::place_selection(&members, &placed)),
        };
        if result.is_ok() {
            // As after a group move: the selection follows its members.
            follow_members(session, generation, page_index, placed);
        }
        result
    };
    match result {
        Ok(()) => refresh_preview(viewer, done),
        Err(error) => viewer.refuse(&error),
    }
    selection_changed(viewer);
}

/// Moves the selection held on `page_index` by `(dx, dy)` as one undo step;
/// `None` when nothing is held there.
///
/// The selection follows its members to their new boxes
/// ([`follow_members`]).
fn move_held_selection(
    session: &mut DocumentSession,
    page_index: usize,
    dx: f64,
    dy: f64,
) -> Option<Result<(), String>> {
    let members = session
        .content_selection
        .as_ref()
        .filter(|held| held.page_index == page_index)
        .map(|held| held.members.clone())?;
    let generation = session.content_checkpoints.generation();
    let result = command::record_selection_move(session, &members, dx, dy);
    if result.is_ok() {
        // The overlay reads every member back at its new box under the same
        // id, so the selection follows them there, and a second drag folds
        // into this batch.
        follow_members(
            session,
            generation,
            page_index,
            translated(&members, dx, dy),
        );
    }
    Some(result)
}

/// Selects `members`, what a recorded edit made of the selection, unless it
/// went through a checkpoint since `generation`: that wrote the queue into a
/// new base whose items carry ids of their own, and has found the selection
/// again there, or let go of it (`checkpoint::reselect_after_checkpoint`).
fn follow_members(
    session: &mut DocumentSession,
    generation: u64,
    page_index: usize,
    members: Selection,
) {
    if session.content_checkpoints.generation() == generation {
        session.content_selection = Some(ContentSelection {
            page_index,
            members,
        });
    }
}

/// Deletes every selected item as one undo step. Returns whether there was a
/// selection, so the Delete key can fall through to what else it deletes.
pub(crate) fn delete_selected(viewer: &Viewer) -> bool {
    if !has_selection(viewer) {
        return false;
    }
    if let Some(refusal) = viewer.content_edit_refusal() {
        viewer.refuse(&refusal);
        return true;
    }
    let result = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return true;
        };
        let Some(held) = session.content_selection.take() else {
            return true;
        };
        let result = command::record_selection_removal(session, &held.members);
        if result.is_err() {
            session.content_selection = Some(held);
        }
        result
    };
    match result {
        Ok(()) => refresh_preview(viewer, tr("edit-multi-deleted")),
        Err(error) => viewer.refuse(&error),
    }
    selection_changed(viewer);
    true
}

/// Drops the selection and any marquee or group drag in flight.
pub(crate) fn clear(viewer: &Viewer) {
    let cleared = {
        let mut state = viewer.state.borrow_mut();
        state.session.as_mut().is_some_and(|session| {
            session.selection_gesture = None;
            session.content_selection.take().is_some()
        })
    };
    if cleared {
        selection_changed(viewer);
    }
}

/// Lets go of everything a click selected — the several-item selection and
/// the text block alike — and says so. What Escape does once nothing is
/// armed (`escape`).
pub(crate) fn clear_all(viewer: &Viewer) {
    clear(viewer);
    block::clear(viewer);
    viewer.info(&tr("edit-multi-cleared"));
}

/// Whether several-item selection holds anything right now.
pub(crate) fn has_selection(viewer: &Viewer) -> bool {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .is_some_and(|session| session.content_selection.is_some())
}

pub(super) fn selection_changed(viewer: &Viewer) {
    update_content_edit_controls(viewer);
    selection::redraw(viewer);
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::prelude::*;
    use pdf_document::{ContentItemId, FontKind, PageId, PathPaint};

    fn a_rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn a_run(id: u64, bbox: Rect) -> TextRun {
        TextRun {
            id: ContentItemId(id),
            page: PageId(0),
            bbox,
            resource_font_name: "F1".to_string(),
            font_kind: FontKind::Standard14,
            text: "word".to_string(),
        }
    }

    fn a_path(id: u64, bbox: Rect) -> PathItem {
        PathItem {
            id: ContentItemId(id),
            page: PageId(0),
            bbox,
            paint: PathPaint::Stroke,
        }
    }

    /// SHIFT+click reports the selection only once it has let go of the
    /// state. The status label mirrors its text into its tooltip, and GTK
    /// answers a tooltip change by querying the widget under the pointer —
    /// the page layer, which reads the state. Seen on a real desktop as a
    /// `BorrowError` panic inside that query's `extern "C"` trampoline,
    /// which aborts the app; here a status listener stands in for it.
    #[gtk::test]
    fn gtk_ui_a_shift_toggle_reports_after_releasing_the_state() {
        use crate::app::content_edit::test_support::Fixture;
        use std::{cell::Cell, rc::Rc};

        let fixture = Fixture::new(pdf_render::PageRotation::None);
        let viewer = fixture.viewer().clone();
        let held_on_report = Rc::new(Cell::new(false));
        let listener = viewer.status.connect_label_notify({
            let viewer = viewer.clone();
            let held_on_report = held_on_report.clone();
            move |_| held_on_report.set(viewer.state.try_borrow().is_err())
        });

        let point = Fixture::middle(&fixture.runs[0]);
        assert!(toggle_at(&viewer, 0, point, 8.0));
        viewer.status.disconnect(listener);

        assert_eq!(
            viewer.last_said().as_str(),
            tr_args("edit-multi-selected", &[("count", 1usize.into())])
        );
        assert!(
            !held_on_report.get(),
            "the status changed while the state was borrowed"
        );
    }

    #[test]
    fn a_hairline_rule_touching_the_marquee_counts() {
        let rule = a_rect(100.0, 300.0, 200.0, 0.0);
        assert!(touches(rule, a_rect(150.0, 300.0, 10.0, 10.0)));
        assert!(!touches(rule, a_rect(150.0, 300.5, 10.0, 10.0)));
    }

    #[test]
    fn a_marquee_dragged_up_and_left_covers_the_same_box() {
        assert_eq!(
            marquee_rect((200.0, 100.0), (50.0, 300.0)),
            a_rect(50.0, 100.0, 150.0, 200.0)
        );
    }

    #[test]
    fn a_marquee_gathers_paths_and_text_it_touches_and_nothing_else() {
        let content = PageContent {
            text_runs: vec![
                a_run(1, a_rect(100.0, 500.0, 50.0, 12.0)),
                a_run(2, a_rect(100.0, 100.0, 50.0, 12.0)),
            ],
            images: Vec::new(),
            paths: vec![a_path(3, a_rect(90.0, 490.0, 100.0, 30.0))],
        };

        let selection = members_in(&content, a_rect(80.0, 480.0, 40.0, 40.0));

        assert_eq!(
            selection.runs.iter().map(|run| run.id).collect::<Vec<_>>(),
            [ContentItemId(1)]
        );
        assert_eq!(selection.paths.len(), 1);
    }

    #[test]
    fn a_shift_click_adds_an_item_and_a_second_one_takes_it_out() {
        let rule = a_path(3, a_rect(90.0, 490.0, 100.0, 0.0));
        let once = toggled(Selection::default(), Member::Path(rule.clone()));
        assert_eq!(once.paths, std::slice::from_ref(&rule));
        assert!(toggled(once, Member::Path(rule)).is_empty());
    }

    #[test]
    fn a_block_toggles_as_a_whole() {
        let runs = vec![
            a_run(1, a_rect(100.0, 500.0, 30.0, 12.0)),
            a_run(2, a_rect(132.0, 500.0, 30.0, 12.0)),
        ];
        let added = toggled(Selection::default(), Member::Runs(runs.clone()));
        assert_eq!(added.runs.len(), 2);
        assert!(toggled(added, Member::Runs(runs)).is_empty());
    }

    #[test]
    fn the_union_box_covers_every_member() {
        let selection = Selection {
            runs: vec![a_run(1, a_rect(100.0, 500.0, 50.0, 12.0))],
            images: Vec::new(),
            paths: vec![a_path(3, a_rect(90.0, 300.0, 300.0, 0.0))],
        };
        assert_eq!(union(&selection), Some(a_rect(90.0, 300.0, 300.0, 212.0)));
    }

    #[test]
    fn a_moved_selection_keeps_its_ids_at_the_new_boxes() {
        let selection = Selection {
            runs: vec![a_run(1, a_rect(100.0, 500.0, 50.0, 12.0))],
            images: Vec::new(),
            paths: vec![a_path(3, a_rect(90.0, 300.0, 300.0, 0.0))],
        };
        let moved = translated(&selection, 10.0, -20.0);
        assert_eq!(moved.runs[0].id, ContentItemId(1));
        assert_eq!(moved.runs[0].bbox, a_rect(110.0, 480.0, 50.0, 12.0));
        assert_eq!(moved.paths[0].bbox, a_rect(100.0, 280.0, 300.0, 0.0));
    }

    /// A paragraph is one member: a marquee touching one of its lines takes
    /// every line, a SHIFT+click between its lines picks it, and it counts
    /// as one item.
    #[test]
    fn a_paragraph_is_one_member_whole() {
        let base = gen_fixtures::build_multi_line_page_document(&["First line", "Second line"]);
        let content = pdf_edit::read_page_content(&base, PageId(0)).expect("the page parses");
        let (first, second) = (&content.text_runs[0], &content.text_runs[1]);

        let touching_the_last_line = a_rect(second.bbox.x, second.bbox.y, 5.0, 5.0);
        let marquee = members_in(&content, touching_the_last_line);
        assert_eq!(marquee.runs, content.text_runs);
        assert_eq!(item_count(&marquee), 1);

        let between = (
            first.bbox.x + 10.0,
            (first.bbox.y + second.bbox.y + second.bbox.height) / 2.0,
        );
        let Some(Member::Runs(runs)) = member_at(&content, between, 0.0) else {
            panic!("the paragraph is picked between its lines");
        };
        assert_eq!(runs, content.text_runs);
    }

    /// A table — its frame and the text inside — dragged twice before a
    /// save is one batch, recorded through the core.
    #[test]
    fn a_selection_moved_twice_is_one_queued_batch() {
        use pdf_document::Command;

        let base = gen_fixtures::build_multi_line_page_document(&["Hello", "world"]);
        let content = pdf_edit::read_page_content(&base, PageId(0)).expect("the page parses");
        let mut session = crate::app::test_fixtures::backed_session(base);
        let members = Selection {
            runs: content.text_runs.clone(),
            ..Selection::default()
        };

        command::record_batch(
            &mut session,
            pdf_edit::move_selection(&members, 20.0, -10.0),
        )
        .expect("the first move");
        let moved = translated(&members, 20.0, -10.0);
        command::record_batch(&mut session, pdf_edit::move_selection(&moved, 5.0, 5.0))
            .expect("the second move folds");

        let entries = session
            .document_model
            .as_ref()
            .expect("a model")
            .pending_edits
            .entries();
        assert!(
            matches!(entries, [Command::Batch(children)] if children.len() == members.runs.len())
        );
    }

    /// A drag that had to go through a checkpoint lands in a new base whose
    /// items carry ids of their own: the selection names those, where the
    /// drag put them, and the next drag finds them.
    ///
    /// The checkpoint is forced the way a reader meets it: a paragraph
    /// retyped onto one more line, then only its first line dragged — a
    /// move the queue cannot take without keeping the inserted line beside
    /// it (`pdf_save::record_content_batch`).
    #[test]
    fn a_selection_moved_through_a_checkpoint_is_found_again() {
        use crate::app::test_fixtures::{checkpointable_session, shown_runs};

        let mut session = checkpointable_session(&["First line", "Second line"]);
        let block = shown_runs(&session);
        command::record_block_retype(&mut session, &block, "First line\nSecond line\nThird line")
            .expect("the retype records");
        let first = shown_runs(&session)
            .into_iter()
            .find(|run| run.text == "First line")
            .expect("the first line is shown");
        session.content_selection = Some(ContentSelection {
            page_index: 0,
            members: Selection {
                runs: vec![first],
                ..Selection::default()
            },
        });

        move_held_selection(&mut session, 0, 10.0, 0.0)
            .expect("a selection is held")
            .expect("the move records");

        assert_eq!(session.content_checkpoints.generation(), 1);
        let held = |session: &DocumentSession| {
            let held = session.content_selection.as_ref().expect("still selected");
            held.members.runs.clone()
        };
        let moved = shown_runs(&session);
        let moved = moved.iter().find(|run| run.text == "First line");
        assert_eq!(held(&session).iter().collect::<Vec<_>>(), [moved.unwrap()]);
        move_held_selection(&mut session, 0, 10.0, 0.0)
            .expect("a selection is held")
            .expect("the second move records");
        assert_eq!(held(&session).len(), 1);
    }

    #[test]
    fn a_selection_moved_without_a_checkpoint_follows_its_members() {
        use crate::app::test_fixtures::{checkpointable_session, shown_runs};

        let mut session = checkpointable_session(&["Original text"]);
        let held = Selection {
            runs: shown_runs(&session),
            ..Selection::default()
        };
        session.content_selection = Some(ContentSelection {
            page_index: 0,
            members: held.clone(),
        });

        move_held_selection(&mut session, 0, 10.0, 0.0)
            .expect("a selection is held")
            .expect("the move records");

        assert_eq!(session.content_checkpoints.generation(), 0);
        let kept = session.content_selection.expect("the selection follows");
        assert_eq!(kept.members, translated(&held, 10.0, 0.0));
    }
}

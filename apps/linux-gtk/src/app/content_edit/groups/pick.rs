//! Picking whole groups: whatever takes one item of a group takes the rest.

use pdf_edit::Selection;

use super::view::{keys, page_of, View};
use crate::app::content_edit::multi::{self, Member};
use crate::app::content_edit::{clear_selected_image, editor, geometry, hover, image, path};
use crate::app::state::{ContentSelection, DocumentSession, SelectionGesture, Viewer};

/// `selection`, on page `page_index`, with the rest of every group it
/// touches.
pub(crate) fn expand(
    session: &DocumentSession,
    page_index: usize,
    selection: Selection,
) -> Selection {
    let content = session
        .pages
        .get(page_index)
        .and_then(|page| page.content.as_ref());
    match super::view(session).zip(content) {
        Some((view, content)) => view.whole(content, selection),
        None => selection,
    }
}

/// A press at `point` on an item of a group takes hold of the whole group:
/// it is the selection from here on, and a drag moves it. A selected item
/// outside the group keeps its handles and its body, as it does over any
/// other neighbour, and the press goes to it.
///
/// Returns whether the press was taken, by either. `false` leaves it to the
/// item gestures, and only where none of them would find a grouped item: the
/// ones after an image take what the pointer hovers, which would be the
/// member, alone.
///
/// While an insert is armed a press places new content over everything but
/// an image, and so over a group's text and shapes too.
pub(crate) fn press(viewer: &Viewer, page_index: usize, point: (f64, f64), reach: f64) -> bool {
    if !has_groups(viewer) || viewer.content_edit_refusal().is_some() {
        return false;
    }
    // As every item gesture does: whatever editor is open resolves first,
    // and one whose retype was refused keeps the cursor.
    editor::commit(viewer);
    if editor::keep_refused_editor(viewer) {
        return false;
    }
    let Some((member, whole)) = grouped_at(viewer, page_index, point, reach) else {
        return false;
    };
    let inserting = viewer.state.borrow().content_insert_mode.is_some();
    let is_image = matches!(member, Member::Image(_));
    if inserting && !is_image {
        return false;
    }
    let taken = match selected_claim(viewer, page_index, point, reach, &member) {
        Some(Claim::Image) => image::begin_image_drag(viewer, page_index, point, reach),
        Some(Claim::Shape) => path::begin_selected_drag(viewer, page_index, point, reach),
        None => false,
    };
    if taken {
        return true;
    }
    select(viewer, page_index, whole);
    if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
        session.selection_gesture = Some(SelectionGesture::Move {
            page_index,
            origin: point,
            current: point,
        });
    }
    true
}

/// Selects the group with an item at `point`, for a right click that opens
/// the selection's menu. Returns whether there was one.
pub(crate) fn select_at(viewer: &Viewer, page_index: usize, point: (f64, f64), reach: f64) -> bool {
    let editing = |session: &DocumentSession| session.content_editor.is_some();
    if !crate::app::content_edit::mode_is_active(viewer)
        || !has_groups(viewer)
        || viewer.state.borrow().session.as_ref().is_some_and(editing)
    {
        return false;
    }
    let Some((_, whole)) = grouped_at(viewer, page_index, point, reach) else {
        return false;
    };
    select(viewer, page_index, whole);
    true
}

/// An undo that brought back the rest of a group whose one item left was
/// selected on its own: the whole group is the selection again.
pub(crate) fn promote(session: &mut DocumentSession) {
    if session.content_groups.is_empty() || session.content_selection.is_some() {
        return;
    }
    let single = crate::app::content_edit::clipboard::current_selection(session);
    let Some((page_index, single)) = single else {
        return;
    };
    let content = page_of(&single).and_then(|page| image::pending_content(session, page));
    // A selection the page no longer shows as it is held names something
    // else by now, or nothing: its id proves no membership.
    let shown = |content: &pdf_document::PageContent| {
        single
            .runs
            .iter()
            .all(|run| content.text_runs.contains(run))
            && (single.images.iter()).all(|image| content.images.contains(image))
            && single.paths.iter().all(|path| content.paths.contains(path))
    };
    let whole = super::view(session)
        .zip(content.filter(shown))
        .map(|(view, content)| whole_group(&view, &content, &single));
    if let Some(Some(members)) = whole {
        session.selected_image = None;
        session.selected_path = None;
        session.selected_text_block = None;
        session.content_selection = Some(ContentSelection {
            page_index,
            members,
        });
    }
}

fn has_groups(viewer: &Viewer) -> bool {
    viewer
        .state
        .borrow()
        .session
        .as_ref()
        .is_some_and(|session| !session.content_groups.is_empty())
}

/// The item at `point` and the group it is in, if it is in one.
fn grouped_at(
    viewer: &Viewer,
    page_index: usize,
    point: (f64, f64),
    reach: f64,
) -> Option<(Member, Selection)> {
    let at = |content: &_| multi::member_at(content, point, reach);
    let hit = multi::with_content(viewer, page_index, at)?;
    // The order the item gestures ask in: an image, the border band of the
    // hovered item, then text and shapes.
    let member = match hit {
        Some(image @ Member::Image(_)) => image,
        hit => hover::border_member(viewer, page_index, point, reach).or(hit)?,
    };
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let content = session.pages.get(page_index)?.content.as_ref()?;
    let whole = whole_group(&super::view(session)?, content, &member.clone().into())?;
    Some((member, whole))
}

/// The group `items` are in, or `None` when they are in none.
fn whole_group(
    view: &View<'_>,
    content: &pdf_document::PageContent,
    items: &Selection,
) -> Option<Selection> {
    let whole = view.whole(content, items.clone());
    (!view.partition(&whole).is_empty()).then_some(whole)
}

/// An item selected on its own that a press belongs to.
enum Claim {
    Image,
    Shape,
}

/// The image or shape already selected on its own, when the press belongs
/// to it rather than to `member` under the pointer.
fn selected_claim(
    viewer: &Viewer,
    page_index: usize,
    point: (f64, f64),
    reach: f64,
    member: &Member,
) -> Option<Claim> {
    let state = viewer.state.borrow();
    let session = state.session.as_ref()?;
    let image = session
        .selected_image
        .as_ref()
        .filter(|held| held.page_index == page_index)
        .is_some_and(|held| {
            let bbox = held.item.bbox;
            let single = Selection {
                images: vec![held.item.clone()],
                ..Selection::default()
            };
            let on_it = geometry::corner_at(bbox, point, reach).is_some()
                || geometry::contains(bbox, point);
            on_it && !is_grouped(session, page_index, single)
        });
    // Text and images outrank a shape, a selected one too.
    let shape = matches!(member, Member::Path(_))
        && session
            .selected_path
            .as_ref()
            .filter(|held| held.page_index == page_index)
            .is_some_and(|held| {
                let single = Selection {
                    paths: vec![held.item.clone()],
                    ..Selection::default()
                };
                let on_it = geometry::corner_at(held.item.bbox, point, reach).is_some()
                    || path::path_hit(&held.item, point, reach);
                on_it && !is_grouped(session, page_index, single)
            });
    if image {
        Some(Claim::Image)
    } else {
        shape.then_some(Claim::Shape)
    }
}

fn is_grouped(session: &DocumentSession, page_index: usize, item: Selection) -> bool {
    let alone = keys(&item).len();
    keys(&expand(session, page_index, item)).len() > alone
}

/// Makes `members` the selection, in place of whatever was.
fn select(viewer: &Viewer, page_index: usize, members: Selection) {
    clear_selected_image(viewer);
    let message = multi::selected_message(&members);
    if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
        session.content_selection = Some(ContentSelection {
            page_index,
            members,
        });
    }
    viewer.info(&message);
    multi::selection_changed(viewer);
}

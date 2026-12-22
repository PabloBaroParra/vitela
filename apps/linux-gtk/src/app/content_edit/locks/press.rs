//! Presses on a page with locked items on it.
//!
//! A press on a locked item is a click or a marquee, never a move: the
//! release says which. It is held as [`SelectionGesture::Locked`] until
//! then, because with Ctrl it is a third thing, a copy being dragged out of
//! an original that stays (`drag_copy`).
//!
//! The item gestures each ask the page what is under the pointer and know of
//! no locks. So that a locked background does not answer for what lies on
//! it, an unlocked item is handed its press from here, by id.

use pdf_edit::Selection;

use super::{hit, is_locked, selected_refusal};
use crate::app::content_edit::groups::{self, Claim};
use crate::app::content_edit::multi::{self, Member};
use crate::app::content_edit::tracked::keys;
use crate::app::content_edit::{
    block, clear_selected_image, clear_selected_path, clipboard, editor, geometry, hover, image,
    model, path, text, CLICK_EPSILON_PX,
};
use crate::app::state::{
    ContentSelection, SelectedImage, SelectedPath, SelectedTextBlock, SelectionGesture, Viewer,
};

/// A press at `point` on page `page_index`. `None` leaves it to the usual
/// dispatch: nothing on the page is locked, or the press is on bare page or
/// inside a selection that moves. Otherwise, whether it was claimed; one
/// that was not is resolved as a click by its release.
pub(crate) fn press(
    viewer: &Viewer,
    page_index: usize,
    point: (f64, f64),
    reach: f64,
) -> Option<bool> {
    if viewer.content_edit_refusal().is_some() || hit::keys_shown(viewer, page_index).is_empty() {
        return None;
    }
    // As every item gesture does: whatever editor is open resolves first,
    // and one whose retype was refused keeps the cursor.
    editor::commit(viewer);
    if editor::keep_refused_editor(viewer) {
        return None;
    }
    let locked = hit::keys_shown(viewer, page_index);
    let hit = hit::at(viewer, page_index, point, reach).flatten();

    // The selection of several first, as ever: its box has the press, but
    // for one on an item outside a selection that would not move anyway.
    let grabbed = {
        let state = viewer.state.borrow();
        let session = state.session.as_ref()?;
        multi::grabbed(session, page_index, point, reach)
            .map(|held| (held.clone(), is_locked(session, held)))
    };
    if let Some((held, held_is_locked)) = grabbed {
        let outside = |member: &Member| keys(&member.clone().into()).is_disjoint(&keys(&held));
        if !held_is_locked {
            // A held picture gives way to what is locked on it, as one
            // selected alone does.
            let lies_on_one = |member: &Member| {
                let mut under = held.images.iter().map(|image| image.bbox);
                under.any(|bbox| {
                    geometry::contains(bbox, point) && hit::area(member) < bbox.width * bbox.height
                })
            };
            let locked_on_it = hit.as_ref().is_some_and(|member| {
                hit::holds(&locked, member) && outside(member) && lies_on_one(member)
            });
            if !locked_on_it {
                return None;
            }
        } else if !hit.as_ref().is_some_and(outside) {
            hold(viewer, page_index, held, point);
            return Some(true);
        }
    }
    multi::clear(viewer);

    let inserting = viewer.state.borrow().content_insert_mode.is_some();
    let single = {
        let state = viewer.state.borrow();
        let session = state.session.as_ref()?;
        clipboard::current_selection(session)
            .filter(|(on, _)| *on == page_index)
            .map(|(_, held)| (is_locked(session, &held), held))
    };
    let loose_hit = hit.as_ref().filter(|member| !hit::holds(&locked, member));
    if !matches!(single, Some((true, _))) {
        // A selected item keeps its handles and its body — but not what of
        // its body lies under a locked item: that is locked where it is.
        let bbox = single.as_ref().and_then(|(_, held)| multi::union(held));
        let under_locked = (hit.as_ref().zip(bbox)).is_some_and(|(member, bbox)| {
            hit::holds(&locked, member) && hit::area(member) < bbox.width * bbox.height
        });
        let on_corner = bbox.is_some_and(|bbox| geometry::corner_at(bbox, point, reach).is_some());
        // Text and images outrank a selected shape, unless it lies on one
        // that is locked.
        let over_shape = match &hit {
            Some(member @ (Member::Image(_) | Member::Runs(_))) => {
                hit::holds(&locked, member) && !under_locked
            }
            _ => true,
        };
        let taken = match groups::selected_claim(viewer, page_index, point, reach, over_shape) {
            Some(Claim::Image | Claim::Shape) if under_locked && !on_corner => false,
            Some(Claim::Image) => image::begin_image_drag(viewer, page_index, point, reach),
            Some(Claim::Shape) => path::begin_selected_drag(viewer, page_index, point, reach),
            None => false,
        };
        if taken {
            return Some(true);
        }
    }

    // The order the item gestures ask in: an image, the border band of the
    // hovered item, then text and shapes.
    let member = match loose_hit {
        Some(image @ Member::Image(_)) => Some(image.clone()),
        _ => {
            let border = hover::border_member(viewer, page_index, point, reach);
            let border =
                border.filter(|member| loose_hit.is_none() || !hit::holds(&locked, member));
            border.or_else(|| hit.clone())
        }
    };
    let Some(member) = member else {
        // Off every item, but still on the corner of a selected locked one.
        let (_, held) = single.filter(|(locked, _)| *locked)?;
        let bbox = multi::union(&held)?;
        geometry::corner_at(bbox, point, reach)?;
        hold(viewer, page_index, held, point);
        return Some(true);
    };
    if inserting && !matches!(loose_hit, Some(Member::Image(_))) {
        return Some(false);
    }
    if hit::holds(&locked, &member) {
        let whole = {
            let state = viewer.state.borrow();
            groups::expand(state.session.as_ref()?, page_index, member.into())
        };
        hold(viewer, page_index, whole, point);
        return Some(true);
    }
    if groups::take(viewer, page_index, &member, point) {
        return Some(true);
    }
    Some(match member {
        Member::Image(item) => {
            clear_selected_path(viewer);
            block::clear(viewer);
            image::begin_image_move(viewer, page_index, point, item.id)
        }
        Member::Runs(runs) => {
            clear_selected_path(viewer);
            let image = (viewer.state.borrow_mut().session.as_mut())
                .and_then(|session| session.selected_image.take());
            if image.is_some() {
                multi::selection_changed(viewer);
            }
            text::begin_block_move(viewer, page_index, point, runs.first()?.id)
        }
        Member::Path(item) => {
            block::clear(viewer);
            path::begin_path_move(viewer, page_index, point, item.id)
        }
    })
}

fn hold(viewer: &Viewer, page_index: usize, members: Selection, point: (f64, f64)) {
    if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
        session.selection_gesture = Some(SelectionGesture::Locked {
            page_index,
            members,
            origin: point,
            current: point,
        });
    }
}

/// Resolves the release of a press on `members`: they are selected when it
/// was a click. Returns `false` when it travelled, and is a marquee.
pub(crate) fn finish(
    viewer: &Viewer,
    page_index: usize,
    members: Selection,
    origin: (f64, f64),
    current: (f64, f64),
) -> bool {
    let scale = {
        let state = viewer.state.borrow();
        let session = state.session.as_ref();
        let page = session.and_then(|session| session.pages.get(page_index));
        page.map_or(1.0, |page| page.budget.factor)
    };
    let travelled = (current.0 - origin.0)
        .abs()
        .max((current.1 - origin.1).abs());
    if travelled * scale >= CLICK_EPSILON_PX {
        return false;
    }
    select(viewer, page_index, members);
    true
}

/// Selects `members` the way a click on an item that moves would: one on its
/// own, several together.
fn select(viewer: &Viewer, page_index: usize, members: Selection) {
    clear_selected_image(viewer);
    if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
        if multi::item_count(&members) > 1 {
            session.content_selection = Some(ContentSelection {
                page_index,
                members,
            });
        } else if let Some(item) = members.images.into_iter().next() {
            session.selected_image = Some(SelectedImage { page_index, item });
        } else if let Some(item) = members.paths.into_iter().next() {
            session.selected_path = Some(SelectedPath { page_index, item });
        } else if let Some(first) = members.runs.first().cloned() {
            let block = if members.runs.len() > 1 {
                members.runs
            } else {
                Vec::new()
            };
            session.selected_text_block = Some(SelectedTextBlock {
                page_index,
                run: model::block_stand_in(first, &block),
                block,
            });
        }
    }
    block::claim_page_focus(viewer);
    let reason = {
        let state = viewer.state.borrow();
        state.session.as_ref().and_then(selected_refusal)
    };
    if let Some(reason) = reason {
        viewer.info(&reason);
    }
    multi::selection_changed(viewer);
}

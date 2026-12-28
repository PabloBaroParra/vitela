//! Which item a point means when some are locked.
//!
//! The usual order picks an image before the text on it, and a shape by its
//! size. Two things are different where an item is locked:
//!
//! - A locked item gives way to an unlocked one with a smaller box: a locked
//!   background would otherwise take every press aimed at what lies on it.
//! - A loose item gives way to a locked one with a smaller box: under a
//!   picture or a paragraph it could otherwise never be picked to be
//!   unlocked. For the same reason the smallest is picked where everything
//!   is locked. Text gives way to a shape only right on it: a rule has next
//!   to no box and is grabbed from some way off, which would take the presses
//!   of the text beside it.
//!
//! With nothing locked the usual order stands. The items are only looked at:
//! this runs for every motion of the pointer.

use std::collections::HashSet;
use std::sync::Arc;

use pdf_document::{PageContent, TextRun};

use super::keys_at;
use crate::app::content_edit::multi::{self, Member};
use crate::app::content_edit::tracked::{Key, Kind};
use crate::app::content_edit::{hover::member_bbox, model, path::path_hit};
use crate::app::state::Viewer;

/// How much of the usual reach a locked shape keeps over loose text.
const REACH_OVER_TEXT: f64 = 0.25;

/// Whether `member` is locked.
pub(crate) fn holds(locked: &HashSet<Key>, member: &Member) -> bool {
    !locked.is_empty()
        && match member {
            Member::Image(image) => locked.contains(&(Kind::Image, image.id)),
            Member::Path(path) => locked.contains(&(Kind::Path, path.id)),
            Member::Runs(runs) => runs.iter().any(|run| locked.contains(&(Kind::Run, run.id))),
        }
}

/// The item at `point` in `content`, as [`multi::member_at`] finds it when
/// nothing is locked.
pub(crate) fn item_at(
    content: &PageContent,
    locked: &HashSet<Key>,
    point: (f64, f64),
    reach: f64,
) -> Option<Member> {
    let hit = multi::member_at(content, point, reach)?;
    if locked.is_empty() {
        return Some(hit);
    }
    let loose_below = |limit: f64| {
        multi::members_among(content, point, reach, |item| !locked.contains(&item))
            // A line of a block with a locked one in it is no loose item.
            .find(|member| area(member) < limit && !holds(locked, member))
    };
    let smallest_locked = |over: Option<&Member>| {
        multi::members_among(content, point, reach, |item| locked.contains(&item))
            .filter(|member| match (over, member) {
                (Some(Member::Runs(_)), Member::Path(path)) => {
                    path_hit(path, point, reach * REACH_OVER_TEXT)
                }
                _ => true,
            })
            .min_by(|a, b| area(a).total_cmp(&area(b)))
    };
    let loose = if holds(locked, &hit) {
        loose_below(area(&hit))
    } else {
        Some(hit.clone())
    };
    let on_it = smallest_locked(loose.as_ref());
    match (loose, on_it) {
        (Some(loose), Some(on_it)) if area(&on_it) < area(&loose) => {
            loose_below(area(&on_it)).or(Some(on_it))
        }
        (Some(loose), _) => Some(loose),
        (None, smallest) => smallest.or(Some(hit)),
    }
}

/// The run at `point` in `content`, as [`model::text_hit_at`] finds it when
/// nothing is locked.
pub(crate) fn text_at<'a>(
    content: &'a PageContent,
    locked: &HashSet<Key>,
    point: (f32, f32),
) -> Option<&'a TextRun> {
    let hit = model::text_hit_at(content, point)?;
    if locked.is_empty() || !locked.contains(&(Kind::Run, hit.id)) {
        return Some(hit);
    }
    let size = |run: &TextRun| area(&multi::text_member(content, run));
    let nearer = model::text_hit_among(content, point, |id| !locked.contains(&(Kind::Run, id)))
        .filter(|run| size(run) < size(hit));
    Some(nearer.unwrap_or(hit))
}

/// [`item_at`] on the page at `page_index`; `None` when its content cannot
/// be read.
pub(crate) fn at(
    viewer: &Viewer,
    page_index: usize,
    point: (f64, f64),
    reach: f64,
) -> Option<Option<Member>> {
    let locked = keys_shown(viewer, page_index);
    let find = |content: &_| item_at(content, &locked, point, reach);
    multi::with_content(viewer, page_index, find)
}

/// The locked items on the page at `page_index`.
pub(super) fn keys_shown(viewer: &Viewer, page_index: usize) -> Arc<HashSet<Key>> {
    let state = viewer.state.borrow();
    let session = state.session.as_ref();
    session.map_or_else(Arc::default, |session| keys_at(session, page_index))
}

pub(super) fn area(member: &Member) -> f64 {
    member_bbox(member).map_or(0.0, |bbox| bbox.width * bbox.height)
}

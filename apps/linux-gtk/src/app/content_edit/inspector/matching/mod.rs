//! Making a selection's images and shapes one size (#894): "Match width"
//! gives each the width of the widest, "Match height" the height of the
//! tallest.
//!
//! Only what the W and H fields resize (#884) is resized — images and
//! shapes; a text block's size is its font's, so text in the selection is
//! left exactly where and as it is. A side with no extent (a rule's height)
//! has nothing to stretch, as in the fields, so it neither counts nor
//! changes. Two items that can take the side are needed: the reference and
//! one more. A group (#940) keeps its proportions: what is in one is left
//! alone too.
//!
//! **The reference is the largest.** A selection keeps no order to read a
//! "first selected" item from — a marquee gathers by page, and text, images
//! and shapes are held in lists of their own — so the widest (or tallest)
//! item sets the size, the first of equals in content order. Its box is not
//! touched.
//!
//! Sides are the reader's: on a quarter-turned page the displayed width is
//! the PDF height (`pdf_axis`). Each resized item keeps its displayed
//! top-left corner, as a typed W or H does, and only the matched side
//! changes: no aspect lock here. An image at an odd angle (#948) is the
//! exception: other proportions would skew it, so its other side follows.
//!
//! The boxes go into one `Command::Batch` through the door align uses
//! (`multi::commit_placement`), where a changed size records a resize, so a
//! press is one undo step and is refused whole, never applied in part.

#[cfg(test)]
mod tests;

use gtk::prelude::*;
use gtk::{Box as GtkBox, Button, Label, Orientation};
use pdf_document::{ContentItemId, Rect};
use pdf_edit::{is_flat, Selection};
use pdf_render::PageRotation;

use super::align::{pdf_axis, Axis};
use super::frame::MIN_SIDE_PT;
use crate::app::content_edit::groups::{self, loose};
use crate::app::content_edit::{locks, multi, transform};
use crate::app::i18n::tr;
use crate::app::icons::{build_icon, Icon, NEUTRAL_TINT};
use crate::app::state::Viewer;

/// How far, in points, a side may be from the reference's and still count
/// as matched: well under anything the fields show.
const MATCHED_PT: f64 = 0.01;

/// Which side is matched, as the reader sees the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Width,
    Height,
}

impl Side {
    pub(crate) const ALL: [Self; 2] = [Self::Width, Self::Height];

    fn index(self) -> usize {
        self as usize
    }

    fn other(self) -> Self {
        match self {
            Self::Width => Self::Height,
            Self::Height => Self::Width,
        }
    }

    /// The button's tooltip and accessible name.
    pub(crate) fn name_key(self) -> &'static str {
        match self {
            Self::Width => "edit-inspector-match-width",
            Self::Height => "edit-inspector-match-height",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Width => Icon::MatchWidth,
            Self::Height => Icon::MatchHeight,
        }
    }

    /// The PDF axis this side runs along on a page turned by `rotation`,
    /// and whether the displayed top-left corner sits on that axis's low
    /// edge.
    fn axis(self, rotation: PageRotation) -> (Axis, bool) {
        pdf_axis(self == Self::Width, rotation)
    }
}

fn extent(rect: Rect, axis: Axis) -> f64 {
    match axis {
        Axis::X => rect.width,
        Axis::Y => rect.height,
    }
}

/// `rect` given `length` along `axis`, its low edge kept when `low_stays`,
/// its high edge otherwise.
fn sized(rect: Rect, axis: Axis, length: f64, low_stays: bool) -> Rect {
    let grow = length - extent(rect, axis);
    match axis {
        Axis::X => Rect {
            x: if low_stays { rect.x } else { rect.x - grow },
            width: length,
            ..rect
        },
        Axis::Y => Rect {
            y: if low_stays { rect.y } else { rect.y - grow },
            height: length,
            ..rect
        },
    }
}

/// [`sized`] with the other side in proportion, the displayed top-left
/// corner kept along both.
fn scaled(rect: Rect, side: Side, length: f64, rotation: PageRotation) -> Rect {
    let (axis, low_stays) = side.axis(rotation);
    let (other, other_low_stays) = side.other().axis(rotation);
    let along = extent(rect, other) * length / extent(rect, axis);
    let rect = sized(rect, axis, length, low_stays);
    sized(rect, other, along, other_low_stays)
}

/// The boxes of every image, then every shape, that can take `axis`: the
/// ones with some extent along it.
fn resizable(selection: &Selection, axis: Axis) -> impl Iterator<Item = Rect> + '_ {
    selection
        .images
        .iter()
        .map(|image| image.bbox)
        .chain(selection.paths.iter().map(|path| path.bbox))
        .filter(move |rect| !is_flat(extent(*rect, axis)))
}

/// Whether `selection` has something to match on `side`: two images or
/// shapes that can take it and are in none of `groups`, on one page turned
/// by `rotation`.
pub(crate) fn can_match(
    selection: &Selection,
    groups: &[Selection],
    side: Side,
    rotation: PageRotation,
) -> bool {
    let loose = loose(selection, groups);
    let count = resizable(&loose, side.axis(rotation).0).count();
    count >= 2 && selection.is_on_one_page()
}

/// What `matched` makes of a selection.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Matched {
    /// The same members, in the same order, at their new boxes.
    Resized(Selection),
    /// Every item is already within `MATCHED_PT` of the reference.
    Already,
    /// The reference is under the smallest side an item may have.
    TooSmall,
}

/// `selection` with every image and shape given the largest one's `side`
/// on a page turned by `rotation`, what is in one of `groups` left alone
/// and the `oblique` images kept in proportion; `None` when there is nothing
/// to match.
pub(crate) fn matched(
    selection: &Selection,
    groups: &[Selection],
    side: Side,
    rotation: PageRotation,
    oblique: &[ContentItemId],
) -> Option<Matched> {
    if !can_match(selection, groups, side, rotation) {
        return None;
    }
    let loose = loose(selection, groups);
    let (axis, low_stays) = side.axis(rotation);
    // The first of equals: only a strictly larger side takes over.
    let reference = resizable(&loose, axis).map(|rect| extent(rect, axis)).fold(
        f64::NEG_INFINITY,
        |largest, length| {
            if length > largest {
                length
            } else {
                largest
            }
        },
    );
    if !reference.is_finite() {
        return None;
    }
    let differs = |rect: Rect| {
        !is_flat(extent(rect, axis)) && (extent(rect, axis) - reference).abs() >= MATCHED_PT
    };
    if !resizable(&loose, axis).any(differs) {
        return Some(Matched::Already);
    }
    if reference < MIN_SIDE_PT {
        return Some(Matched::TooSmall);
    }
    let mut placed = selection.clone();
    let images = placed.images.iter_mut();
    let paths = placed.paths.iter_mut();
    let boxes = images
        .filter(|image| loose.images.iter().any(|held| held.id == image.id))
        .map(|image| (oblique.contains(&image.id), &mut image.bbox))
        .chain(
            paths
                .filter(|path| loose.paths.iter().any(|held| held.id == path.id))
                .map(|path| (false, &mut path.bbox)),
        );
    for (in_proportion, bbox) in boxes {
        if differs(*bbox) {
            *bbox = if in_proportion {
                scaled(*bbox, side, reference, rotation)
            } else {
                sized(*bbox, axis, reference, low_stays)
            };
        }
    }
    Some(Matched::Resized(placed))
}

/// The two buttons, shown in the inspector's multi-selection view under
/// the distribute row.
#[derive(Clone)]
pub(crate) struct MatchRow {
    pub(crate) root: GtkBox,
    buttons: [Button; 2],
}

impl MatchRow {
    pub(crate) fn build() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 2);
        root.set_visible(false);
        let caption = Label::new(Some(&tr("edit-inspector-match")));
        caption.set_xalign(0.0);
        caption.add_css_class("edit-hint");
        root.append(&caption);
        // Icon-only and homogeneous, like the align row, so it fits the
        // narrowest tools panel.
        let row = GtkBox::new(Orientation::Horizontal, 2);
        row.set_homogeneous(true);
        row.update_property(&[gtk::accessible::Property::Label(&tr(
            "edit-inspector-match",
        ))]);
        let buttons = Side::ALL.map(|side| {
            let button = Button::new();
            button.set_child(Some(&build_icon(side.icon(), 16, NEUTRAL_TINT)));
            button.add_css_class("edit-inspector-lock");
            let name = tr(side.name_key());
            button.set_tooltip_text(Some(&name));
            button.update_property(&[gtk::accessible::Property::Label(&name)]);
            row.append(&button);
            button
        });
        root.append(&row);
        Self { root, buttons }
    }

    pub(crate) fn button(&self, side: Side) -> &Button {
        &self.buttons[side.index()]
    }

    /// `None` hides the row; otherwise it shows, each button taking input
    /// as given.
    pub(super) fn show(&self, offered: Option<[bool; 2]>, locked: Option<&str>) {
        self.root.set_visible(offered.is_some());
        let offered = offered.unwrap_or_default();
        for ((button, offered), side) in self.buttons.iter().zip(offered).zip(Side::ALL) {
            button.set_sensitive(offered && locked.is_none());
            button.set_tooltip_text(Some(&super::tooltip_with(tr(side.name_key()), locked)));
        }
    }
}

pub(super) fn connect(viewer: &Viewer) {
    for side in Side::ALL {
        viewer
            .edit_panel
            .inspector
            .matching
            .button(side)
            .connect_clicked({
                let viewer = viewer.clone();
                move |_| match_side(&viewer, side)
            });
    }
}

/// Gives the held selection's images and shapes one `side` as one undo
/// step, or says why not.
pub(crate) fn match_side(viewer: &Viewer, side: Side) {
    if let Some(refusal) = viewer.content_edit_refusal() {
        viewer.refuse(&refusal);
        return;
    }
    if locks::refuse_selected(viewer) {
        return;
    }
    let held = {
        let state = viewer.state.borrow();
        state.session.as_ref().and_then(|session| {
            // A run open in the editor belongs to it until it closes.
            if session.content_editor.is_some() {
                return None;
            }
            let held = session.content_selection.as_ref()?;
            let rotation = session.pages.get(held.page_index)?.rotation();
            let groups = groups::partition(session, &held.members);
            let oblique = transform::oblique_images(session, &held.members);
            Some((
                held.page_index,
                held.members.clone(),
                groups,
                rotation,
                oblique,
            ))
        })
    };
    let Some((page_index, members, groups, rotation, oblique)) = held else {
        return;
    };
    match matched(&members, &groups, side, rotation, &oblique) {
        Some(Matched::Resized(placed)) => {
            multi::commit_placement(viewer, page_index, placed, tr("edit-inspector-matched"))
        }
        Some(Matched::Already) => viewer.info(&tr("edit-inspector-already-matched")),
        Some(Matched::TooSmall) => viewer.refuse(&tr("edit-inspector-match-too-small")),
        None => {}
    }
}

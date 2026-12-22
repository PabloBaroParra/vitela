//! Lining a several-item selection up by its edges (#886): left, center or
//! right, top, middle or bottom of the selection's bounding box.
//!
//! An item is what the selection counts as one — a whole text block, an
//! image, a shape or a group (`groups::units`) — and moves only along the
//! aligned axis. Edges are the ones the reader sees: on a turned page "left"
//! is the displayed page's left, which is some PDF edge or other
//! (`pdf_axis`), the way the X and Y fields and the rulers count (`frame`).
//!
//! Every item's move goes into one `Command::Batch` through the door a
//! group drag uses (`multi::commit_placement`), so an align is one undo
//! step and is refused whole, never applied in part.

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use gtk::prelude::*;
use gtk::{Box as GtkBox, Button, Label, Orientation};
use pdf_document::Rect;
use pdf_edit::Selection;
use pdf_render::PageRotation;

use crate::app::content_edit::groups::{self, units, Unit};
use crate::app::content_edit::tracked::Kind;
use crate::app::content_edit::{locks, multi};
use crate::app::i18n::tr;
use crate::app::icons::{build_icon, Icon, NEUTRAL_TINT};
use crate::app::state::Viewer;

/// One of the six alignments, named as the reader sees the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

impl Edge {
    pub(crate) const ALL: [Self; 6] = [
        Self::Left,
        Self::Center,
        Self::Right,
        Self::Top,
        Self::Middle,
        Self::Bottom,
    ];

    fn index(self) -> usize {
        self as usize
    }

    /// The button's tooltip and accessible name.
    pub(crate) fn name_key(self) -> &'static str {
        match self {
            Self::Left => "edit-inspector-align-left",
            Self::Center => "edit-inspector-align-center",
            Self::Right => "edit-inspector-align-right",
            Self::Top => "edit-inspector-align-top",
            Self::Middle => "edit-inspector-align-middle",
            Self::Bottom => "edit-inspector-align-bottom",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Left => Icon::AlignLeft,
            Self::Center => Icon::AlignCenter,
            Self::Right => Icon::AlignRight,
            Self::Top => Icon::AlignTop,
            Self::Middle => Icon::AlignMiddle,
            Self::Bottom => Icon::AlignBottom,
        }
    }

    /// Whether items travel along the displayed horizontal.
    fn horizontal(self) -> bool {
        matches!(self, Self::Left | Self::Center | Self::Right)
    }

    /// Which of the displayed span's ends it lines up: `Some(true)` the
    /// left or top one, `Some(false)` the other, `None` the middle.
    fn start(self) -> Option<bool> {
        match self {
            Self::Left | Self::Top => Some(true),
            Self::Right | Self::Bottom => Some(false),
            Self::Center | Self::Middle => None,
        }
    }
}

/// A PDF page axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Axis {
    X,
    Y,
}

/// The PDF axis the displayed horizontal (rightwards) or vertical
/// (downwards) runs along on a page turned by `rotation`, and whether it
/// runs the way that axis grows — `frame::to_pdf`'s mapping, one axis at a
/// time.
pub(super) fn pdf_axis(horizontal: bool, rotation: PageRotation) -> (Axis, bool) {
    match (rotation, horizontal) {
        (PageRotation::None, true) => (Axis::X, true),
        (PageRotation::None, false) => (Axis::Y, false),
        (PageRotation::Clockwise90, true) => (Axis::Y, true),
        (PageRotation::Clockwise90, false) => (Axis::X, true),
        (PageRotation::Clockwise180, true) => (Axis::X, false),
        (PageRotation::Clockwise180, false) => (Axis::Y, true),
        (PageRotation::Clockwise270, true) => (Axis::Y, false),
        (PageRotation::Clockwise270, false) => (Axis::X, false),
    }
}

/// `rect`'s low and high edge along `axis`.
fn span(rect: Rect, axis: Axis) -> (f64, f64) {
    match axis {
        Axis::X => (rect.x, rect.x + rect.width),
        Axis::Y => (rect.y, rect.y + rect.height),
    }
}

fn shifted(rect: Rect, axis: Axis, by: f64) -> Rect {
    match axis {
        Axis::X => Rect {
            x: rect.x + by,
            ..rect
        },
        Axis::Y => Rect {
            y: rect.y + by,
            ..rect
        },
    }
}

/// Whether `selection` holds something to align: two items or more, on one
/// page, each of `groups` counting as one.
pub(crate) fn can_align(selection: &Selection, groups: &[Selection]) -> bool {
    units(selection, groups).len() >= 2 && selection.is_on_one_page()
}

/// `selection` with every item moved so its `edge` lies on the selection's,
/// on a page turned by `rotation` — the same members, in the same order,
/// at their destinations. Each of `groups` moves as one item. `None` when
/// there is nothing to align.
pub(crate) fn aligned(
    selection: &Selection,
    groups: &[Selection],
    edge: Edge,
    rotation: PageRotation,
) -> Option<Selection> {
    if !can_align(selection, groups) {
        return None;
    }
    let (axis, forward) = pdf_axis(edge.horizontal(), rotation);
    let units = units(selection, groups);
    let spans = unit_spans(&units, axis);
    let low = spans
        .iter()
        .map(|span| span.0)
        .fold(f64::INFINITY, f64::min);
    let high = spans
        .iter()
        .map(|span| span.1)
        .fold(f64::NEG_INFINITY, f64::max);
    // Exact for the item that set the edge: it moves by zero, not by a
    // rounding error.
    let offsets: Vec<f64> = spans
        .iter()
        .map(
            |&(from, to)| match edge.start().map(|start| start == forward) {
                Some(true) => low - from,
                Some(false) => high - to,
                None => (low + high) / 2.0 - (from + to) / 2.0,
            },
        )
        .collect();
    shift_units(selection, &units, axis, &offsets)
}

/// Each unit's low and high edge along `axis`.
pub(super) fn unit_spans(units: &[Unit], axis: Axis) -> Vec<(f64, f64)> {
    units.iter().map(|unit| span(unit.bbox, axis)).collect()
}

/// `selection` with each of its `units` moved along `axis` by its own
/// offset — the same members, in the same order. A block's runs travel
/// together, and so does a group.
pub(super) fn shift_units(
    selection: &Selection,
    units: &[Unit],
    axis: Axis,
    offsets: &[f64],
) -> Option<Selection> {
    let offsets: HashMap<_, f64> = units
        .iter()
        .zip(offsets)
        .flat_map(|(unit, offset)| unit.items().map(|item| (item, *offset)))
        .collect();
    let offset_of = |item| offsets.get(&item).copied();
    let mut placed = selection.clone();
    for run in &mut placed.runs {
        run.bbox = shifted(run.bbox, axis, offset_of((Kind::Run, run.id))?);
    }
    for image in &mut placed.images {
        image.bbox = shifted(image.bbox, axis, offset_of((Kind::Image, image.id))?);
    }
    for path in &mut placed.paths {
        path.bbox = shifted(path.bbox, axis, offset_of((Kind::Path, path.id))?);
    }
    Some(placed)
}

/// The six buttons, shown in the inspector's multi-selection view.
#[derive(Clone)]
pub(crate) struct AlignRow {
    pub(crate) root: GtkBox,
    buttons: [Button; 6],
}

impl AlignRow {
    pub(crate) fn build() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 2);
        root.set_visible(false);
        let caption = Label::new(Some(&tr("edit-inspector-align")));
        caption.set_xalign(0.0);
        caption.add_css_class("edit-hint");
        root.append(&caption);
        // Homogeneous and icon-only, so six fit the narrowest tools panel.
        let row = GtkBox::new(Orientation::Horizontal, 2);
        row.set_homogeneous(true);
        row.update_property(&[gtk::accessible::Property::Label(&tr(
            "edit-inspector-align",
        ))]);
        let buttons = Edge::ALL.map(|edge| {
            let button = Button::new();
            button.set_child(Some(&build_icon(edge.icon(), 16, NEUTRAL_TINT)));
            button.add_css_class("edit-inspector-lock");
            let name = tr(edge.name_key());
            button.set_tooltip_text(Some(&name));
            button.update_property(&[gtk::accessible::Property::Label(&name)]);
            row.append(&button);
            button
        });
        root.append(&row);
        Self { root, buttons }
    }

    pub(crate) fn button(&self, edge: Edge) -> &Button {
        &self.buttons[edge.index()]
    }

    /// `None` hides the row; otherwise it shows, taking input as given.
    pub(super) fn show(&self, offered: Option<bool>, locked: Option<&str>) {
        self.root.set_visible(offered.is_some());
        for (button, edge) in self.buttons.iter().zip(Edge::ALL) {
            button.set_sensitive(offered == Some(true) && locked.is_none());
            button.set_tooltip_text(Some(&super::tooltip_with(tr(edge.name_key()), locked)));
        }
    }
}

pub(super) fn connect(viewer: &Viewer) {
    for edge in Edge::ALL {
        viewer
            .edit_panel
            .inspector
            .align
            .button(edge)
            .connect_clicked({
                let viewer = viewer.clone();
                move |_| align(&viewer, edge)
            });
    }
}

/// Lines the held selection up on `edge` as one undo step, or says why not.
pub(crate) fn align(viewer: &Viewer, edge: Edge) {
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
            let held = session.content_selection.as_ref()?;
            let rotation = session.pages.get(held.page_index)?.rotation();
            let groups = groups::partition(session, &held.members);
            Some((held.page_index, held.members.clone(), groups, rotation))
        })
    };
    let Some((page_index, members, groups, rotation)) = held else {
        return;
    };
    let Some(placed) = aligned(&members, &groups, edge, rotation) else {
        return;
    };
    if placed == members {
        viewer.info(&tr("edit-inspector-already-aligned"));
        return;
    }
    multi::commit_placement(viewer, page_index, placed, tr("edit-inspector-aligned"));
}

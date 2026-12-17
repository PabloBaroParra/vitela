//! Lining a several-item selection up by its edges (#886): left, center or
//! right, top, middle or bottom of the selection's bounding box.
//!
//! An item is what the selection counts as one — a whole text block, an
//! image or a shape — and moves only along the aligned axis. Edges are the
//! ones the reader sees: on a turned page "left" is the displayed page's
//! left, which is some PDF edge or other (`pdf_axis`), the way the X and Y
//! fields and the rulers count (`frame`).
//!
//! Every item's move goes into one `Command::Batch` through the door a
//! group drag uses (`multi::commit_placement`), so an align is one undo
//! step and is refused whole, never applied in part.

#[cfg(test)]
mod tests;

use gtk::prelude::*;
use gtk::{Box as GtkBox, Button, Label, Orientation};
use pdf_document::Rect;
use pdf_edit::Selection;
use pdf_render::PageRotation;

use crate::app::content_edit::multi;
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
/// page.
pub(crate) fn can_align(selection: &Selection) -> bool {
    multi::item_count(selection) >= 2 && selection.is_on_one_page()
}

/// `selection` with every item moved so its `edge` lies on the selection's,
/// on a page turned by `rotation` — the same members, in the same order,
/// at their destinations. `None` when there is nothing to align.
pub(crate) fn aligned(
    selection: &Selection,
    edge: Edge,
    rotation: PageRotation,
) -> Option<Selection> {
    if !can_align(selection) {
        return None;
    }
    let (axis, forward) = pdf_axis(edge.horizontal(), rotation);
    let spans = item_spans(selection, axis);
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
    shift_items(selection, axis, &offsets)
}

/// Each item's low and high edge along `axis`: every text block whole,
/// then each image, then each shape — the order `shift_items` reads.
pub(super) fn item_spans(selection: &Selection, axis: Axis) -> Vec<(f64, f64)> {
    pdf_edit::group_text_runs(&selection.runs)
        .iter()
        .map(|block| block.bbox)
        .chain(selection.images.iter().map(|image| image.bbox))
        .chain(selection.paths.iter().map(|path| path.bbox))
        .map(|rect| span(rect, axis))
        .collect()
}

/// `selection` with each item moved along `axis` by its own offset, in
/// `item_spans` order — the same members, in the same order. A block's
/// runs travel together.
pub(super) fn shift_items(selection: &Selection, axis: Axis, offsets: &[f64]) -> Option<Selection> {
    let blocks = pdf_edit::group_text_runs(&selection.runs);
    let (block_offsets, rest) = offsets.split_at_checked(blocks.len())?;
    let (image_offsets, path_offsets) = rest.split_at_checked(selection.images.len())?;
    if path_offsets.len() != selection.paths.len() {
        return None;
    }

    let mut placed = selection.clone();
    for run in &mut placed.runs {
        let block = blocks
            .iter()
            .position(|block| block.runs.contains(&run.id))?;
        run.bbox = shifted(run.bbox, axis, block_offsets[block]);
    }
    for (image, &by) in placed.images.iter_mut().zip(image_offsets) {
        image.bbox = shifted(image.bbox, axis, by);
    }
    for (path, &by) in placed.paths.iter_mut().zip(path_offsets) {
        path.bbox = shifted(path.bbox, axis, by);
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
    pub(super) fn show(&self, offered: Option<bool>) {
        self.root.set_visible(offered.is_some());
        for button in &self.buttons {
            button.set_sensitive(offered == Some(true));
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
    let held = {
        let state = viewer.state.borrow();
        state.session.as_ref().and_then(|session| {
            let held = session.content_selection.as_ref()?;
            let rotation = session.pages.get(held.page_index)?.rotation();
            Some((held.page_index, held.members.clone(), rotation))
        })
    };
    let Some((page_index, members, rotation)) = held else {
        return;
    };
    let Some(placed) = aligned(&members, edge, rotation) else {
        return;
    };
    if placed == members {
        viewer.info(&tr("edit-inspector-already-aligned"));
        return;
    }
    multi::commit_placement(viewer, page_index, placed, tr("edit-inspector-aligned"));
}

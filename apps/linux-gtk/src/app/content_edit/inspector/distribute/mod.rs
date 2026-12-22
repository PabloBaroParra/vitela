//! Spacing a selection evenly (#892): three items or more, the two
//! outermost held where they are and the ones between moved so the gaps
//! between consecutive items are equal — "distribute spacing".
//!
//! An item is what the selection counts as one — a whole text block, an
//! image, a shape or a group (`groups::units`) — and moves only along the chosen axis. "Outermost" and
//! "between" are read the way the reader sees the page: items are ordered by
//! their displayed left (or top) edge, on a turned page too (`pdf_axis`),
//! never by the order they were selected in.
//!
//! Items that overlap so much that the gaps add up to less than nothing
//! still get equal gaps — equal overlaps — rather than a refusal: the press
//! does what the button says, and an undo is one step away.
//!
//! The moves go into one `Command::Batch` through the door align uses
//! (`multi::commit_placement`), so a press is one undo step and is refused
//! whole, never applied in part.

#[cfg(test)]
mod tests;

use gtk::prelude::*;
use gtk::{Box as GtkBox, Button, Label, Orientation};
use pdf_edit::Selection;
use pdf_render::PageRotation;

use super::align::{pdf_axis, shift_units, unit_spans, Axis};
use crate::app::content_edit::groups::{self, units};
use crate::app::content_edit::{locks, multi};
use crate::app::i18n::tr;
use crate::app::icons::{build_icon, Icon, NEUTRAL_TINT};
use crate::app::state::Viewer;

/// How far, in points, an item may sit from its evenly spaced place and
/// still count as there: well under anything the fields show, and over
/// what re-reading a moved box drifts.
const SPACED_PT: f64 = 0.01;

/// Which way the items are spread, as the reader sees the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Horizontal,
    Vertical,
}

impl Direction {
    pub(crate) const ALL: [Self; 2] = [Self::Horizontal, Self::Vertical];

    fn index(self) -> usize {
        self as usize
    }

    /// The button's tooltip and accessible name.
    pub(crate) fn name_key(self) -> &'static str {
        match self {
            Self::Horizontal => "edit-inspector-distribute-horizontal",
            Self::Vertical => "edit-inspector-distribute-vertical",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Horizontal => Icon::DistributeHorizontal,
            Self::Vertical => Icon::DistributeVertical,
        }
    }
}

/// Whether `selection` holds something to distribute: three items or
/// more, on one page, each of `groups` counting as one.
pub(crate) fn can_distribute(selection: &Selection, groups: &[Selection]) -> bool {
    units(selection, groups).len() >= 3 && selection.is_on_one_page()
}

/// What `distributed` makes of a selection.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Spread {
    /// The same members, in the same order, at their new boxes.
    Moved(Selection),
    /// Every item is already within `SPACED_PT` of its place.
    Already,
}

/// `selection` spread evenly along `direction` on a page turned by
/// `rotation`, each of `groups` as one item; `None` when there is nothing
/// to distribute.
pub(crate) fn distributed(
    selection: &Selection,
    groups: &[Selection],
    direction: Direction,
    rotation: PageRotation,
) -> Option<Spread> {
    if !can_distribute(selection, groups) {
        return None;
    }
    let units = units(selection, groups);
    let horizontal = direction == Direction::Horizontal;
    let (axis, forward) = pdf_axis(horizontal, rotation);
    let across = match axis {
        Axis::X => Axis::Y,
        Axis::Y => Axis::X,
    };
    // Displayed spans: along a PDF axis the turn runs backwards, the
    // displayed start is the PDF high edge.
    let sign = if forward { 1.0 } else { -1.0 };
    let spans: Vec<(f64, f64)> = unit_spans(&units, axis)
        .into_iter()
        .map(|(low, high)| if forward { (low, high) } else { (-high, -low) })
        .collect();
    let others = unit_spans(&units, across);
    if spans
        .iter()
        .any(|&(start, end)| !start.is_finite() || !end.is_finite())
    {
        return None;
    }

    // Page order, whatever the selection order: by displayed start, then
    // end, then position across — so only items in the very same spot
    // could swap, and those land on the same boxes either way.
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by(|&a, &b| {
        let key = |i: usize| (spans[i].0, spans[i].1, others[i].0);
        let (ka, kb) = (key(a), key(b));
        ka.0.total_cmp(&kb.0)
            .then(ka.1.total_cmp(&kb.1))
            .then(ka.2.total_cmp(&kb.2))
    });

    let first = order[0];
    let last = order[order.len() - 1];
    let lengths: f64 = spans.iter().map(|&(start, end)| end - start).sum();
    let extent = spans[last].1 - spans[first].0;
    let gap = (extent - lengths) / (order.len() - 1) as f64;

    let mut offsets = vec![0.0; spans.len()];
    let mut cursor = spans[first].0;
    for &item in &order {
        let (start, end) = spans[item];
        // The outer two stay exactly put, not a rounding error away.
        if item != first && item != last {
            offsets[item] = (cursor - start) * sign;
        }
        cursor += end - start + gap;
    }
    if offsets.iter().all(|by| by.abs() < SPACED_PT) {
        return Some(Spread::Already);
    }
    shift_units(selection, &units, axis, &offsets).map(Spread::Moved)
}

/// The two buttons, shown in the inspector's multi-selection view under
/// the align row.
#[derive(Clone)]
pub(crate) struct DistributeRow {
    pub(crate) root: GtkBox,
    buttons: [Button; 2],
}

impl DistributeRow {
    pub(crate) fn build() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 2);
        root.set_visible(false);
        let caption = Label::new(Some(&tr("edit-inspector-distribute")));
        caption.set_xalign(0.0);
        caption.add_css_class("edit-hint");
        root.append(&caption);
        // Icon-only and homogeneous, like the align row, so it fits the
        // narrowest tools panel.
        let row = GtkBox::new(Orientation::Horizontal, 2);
        row.set_homogeneous(true);
        row.update_property(&[gtk::accessible::Property::Label(&tr(
            "edit-inspector-distribute",
        ))]);
        let buttons = Direction::ALL.map(|direction| {
            let button = Button::new();
            button.set_child(Some(&build_icon(direction.icon(), 16, NEUTRAL_TINT)));
            button.add_css_class("edit-inspector-lock");
            let name = tr(direction.name_key());
            button.set_tooltip_text(Some(&name));
            button.update_property(&[gtk::accessible::Property::Label(&name)]);
            row.append(&button);
            button
        });
        root.append(&row);
        Self { root, buttons }
    }

    pub(crate) fn button(&self, direction: Direction) -> &Button {
        &self.buttons[direction.index()]
    }

    /// `None` hides the row; otherwise it shows, taking input as given.
    pub(super) fn show(&self, offered: Option<bool>, locked: Option<&str>) {
        self.root.set_visible(offered.is_some());
        for (button, direction) in self.buttons.iter().zip(Direction::ALL) {
            button.set_sensitive(offered == Some(true) && locked.is_none());
            button.set_tooltip_text(Some(&super::tooltip_with(tr(direction.name_key()), locked)));
        }
    }
}

pub(super) fn connect(viewer: &Viewer) {
    for direction in Direction::ALL {
        viewer
            .edit_panel
            .inspector
            .distribute
            .button(direction)
            .connect_clicked({
                let viewer = viewer.clone();
                move |_| distribute(&viewer, direction)
            });
    }
}

/// Spreads the held selection evenly along `direction` as one undo step,
/// or says why not.
pub(crate) fn distribute(viewer: &Viewer, direction: Direction) {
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
            Some((held.page_index, held.members.clone(), groups, rotation))
        })
    };
    let Some((page_index, members, groups, rotation)) = held else {
        return;
    };
    match distributed(&members, &groups, direction, rotation) {
        Some(Spread::Moved(placed)) => {
            multi::commit_placement(viewer, page_index, placed, tr("edit-inspector-distributed"))
        }
        Some(Spread::Already) => viewer.info(&tr("edit-inspector-already-distributed")),
        None => {}
    }
}

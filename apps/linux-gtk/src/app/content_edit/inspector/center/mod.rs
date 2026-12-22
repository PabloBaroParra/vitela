//! Centering the selection on the page (#888): a single text block, image
//! or shape, or a several-item selection taken as a whole, moved so its box
//! sits in the middle of the page along one axis.

#[cfg(test)]
mod tests;

use gtk::prelude::*;
use gtk::{Box as GtkBox, Button, Label, Orientation};
use pdf_document::Rect;
use pdf_render::PagePlacement;

use super::align::{pdf_axis, Axis};
use super::{apply, Kind, Target};
use crate::app::content_edit::locks;
use crate::app::i18n::tr;
use crate::app::icons::{build_icon, Icon, NEUTRAL_TINT};
use crate::app::state::{DocumentSession, Viewer};

/// How far off the middle, in points, still counts as centered: well under
/// anything the fields show, and over what re-reading a moved box drifts.
const CENTERED_PT: f64 = 0.01;

/// Which way a selection travels to the middle, as the reader sees the page.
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
            Self::Horizontal => "edit-inspector-center-horizontal",
            Self::Vertical => "edit-inspector-center-vertical",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Horizontal => Icon::CenterHorizontal,
            Self::Vertical => Icon::CenterVertical,
        }
    }
}

/// Where the PDF-space `rect` goes to sit in the middle of `page` along
/// `direction`, as the reader sees the page; `None` when it already does.
///
/// The page is the box the center lines (#797) and the rulers draw: the
/// displayed page from its top-left corner, which content boxes reach
/// through `place_rect` with the page's origin at PDF `(0, 0)`. Its middle
/// along a displayed axis is therefore the middle of the PDF axis that axis
/// runs along, whichever way the turn runs it — so the move stays on one PDF
/// axis, in `f64`, and the other axis is left exactly as it was.
pub(crate) fn centered(rect: Rect, direction: Direction, page: PagePlacement) -> Option<Rect> {
    let (axis, _) = pdf_axis(direction == Direction::Horizontal, page.rotation);
    let (width, height) = page.unrotated();
    let by = match axis {
        Axis::X => width / 2.0 - (rect.x + rect.width / 2.0),
        Axis::Y => height / 2.0 - (rect.y + rect.height / 2.0),
    };
    if !by.is_finite() || by.abs() < CENTERED_PT {
        return None;
    }
    Some(match axis {
        Axis::X => Rect {
            x: rect.x + by,
            ..rect
        },
        Axis::Y => Rect {
            y: rect.y + by,
            ..rect
        },
    })
}

/// Whether `target`, the inspector's selection, can be centered: anything
/// a drag can move, and a multi-selection only while it is on one page.
pub(crate) fn can_center(session: &DocumentSession, target: Target) -> bool {
    match target.kind {
        Kind::Editing => false,
        Kind::Group => session
            .content_selection
            .as_ref()
            .is_some_and(|held| held.members.is_on_one_page()),
        Kind::Text | Kind::Image | Kind::Shape => true,
    }
}

/// The two buttons, shown under the fields whenever something is selected,
/// and above the align row in the multi-selection view.
#[derive(Clone)]
pub(crate) struct CenterRow {
    pub(crate) root: GtkBox,
    buttons: [Button; 2],
}

impl CenterRow {
    pub(crate) fn build() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 2);
        root.set_visible(false);
        let caption = Label::new(Some(&tr("edit-inspector-center")));
        caption.set_xalign(0.0);
        caption.add_css_class("edit-hint");
        root.append(&caption);
        // Icon-only and homogeneous, like the align row, so it fits the
        // narrowest tools panel.
        let row = GtkBox::new(Orientation::Horizontal, 2);
        row.set_homogeneous(true);
        row.update_property(&[gtk::accessible::Property::Label(&tr(
            "edit-inspector-center",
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
            .center
            .button(direction)
            .connect_clicked({
                let viewer = viewer.clone();
                move |_| center(&viewer, direction)
            });
    }
}

/// Centers the selection on the page along `direction` as one undo step,
/// or says why not. It goes through the door a typed X or Y goes through
/// (`apply`): a single item's own move command, or one batch moving every
/// member of a multi-selection by the same distance — refused whole, never
/// applied in part.
pub(crate) fn center(viewer: &Viewer, direction: Direction) {
    if let Some(refusal) = viewer.content_edit_refusal() {
        viewer.refuse(&refusal);
        return;
    }
    if locks::refuse_selected(viewer) {
        return;
    }
    let found = {
        let state = viewer.state.borrow();
        state.session.as_ref().and_then(|session| {
            let target = super::selected(session).filter(|&target| can_center(session, target))?;
            let page = session.pages.get(target.page_index)?.placement();
            Some((target, page))
        })
    };
    let Some((target, page)) = found else {
        return;
    };
    match centered(target.rect, direction, page) {
        Some(to) => apply::apply(viewer, target, to),
        None => viewer.info(&tr("edit-inspector-already-centered")),
    }
    // As after a typed value: the fields read the session again.
    viewer.edit_panel.inspector.written.target.set(None);
    super::refresh(viewer);
}

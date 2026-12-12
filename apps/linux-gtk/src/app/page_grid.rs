//! A page grid with optional snapping for content edits. Like the rulers, each
//! displayed page starts at its own top-left corner, including after rotation.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{cairo, Box as GtkBox, CheckButton, Label, MenuButton, Orientation, Popover, SpinButton};

use super::i18n::{tr, tr_args};
use super::rulers::POINTS_PER_MM;
use super::state::Viewer;

pub(crate) struct PageGrid {
    pub(crate) menu: MenuButton,
    pub(crate) show: CheckButton,
    pub(crate) snap: CheckButton,
    pub(crate) spacing: SpinButton,
}

impl PageGrid {
    pub(crate) fn build() -> Rc<Self> {
        let menu = MenuButton::builder().label(tr("editor-grid")).build();
        menu.add_css_class("page-grid");
        let popover = Popover::new();
        let content = GtkBox::new(Orientation::Vertical, 10);
        let show = CheckButton::with_label(&tr("editor-grid-show"));
        content.append(&show);
        let snap = CheckButton::with_label(&tr("editor-grid-snap"));
        show.bind_property("active", &snap, "sensitive")
            .sync_create()
            .build();
        content.append(&snap);
        let row = GtkBox::new(Orientation::Horizontal, 10);
        let name = tr("editor-grid-spacing");
        row.append(&Label::new(Some(&name)));
        let spacing = SpinButton::with_range(1.0, 100.0, 1.0);
        spacing.set_value(10.0);
        spacing.set_numeric(true);
        spacing.update_property(&[gtk::accessible::Property::Label(&name)]);
        row.append(&spacing);
        content.append(&row);
        popover.set_child(Some(&content));
        menu.set_popover(Some(&popover));
        Rc::new(Self {
            menu,
            show,
            snap,
            spacing,
        })
    }

    fn spacing_points(&self) -> Option<f64> {
        self.show
            .is_active()
            .then(|| f64::from(self.spacing.value_as_int()) * POINTS_PER_MM)
    }

    pub(crate) fn snap_interval(&self) -> Option<f64> {
        self.spacing_points().filter(|_| self.snap.is_active())
    }

    pub(crate) fn draw(&self, cr: &cairo::Context, zoom: f64) {
        let Some(spacing) = self.spacing_points() else {
            return;
        };
        let Some(step) = visible_step(spacing * zoom) else {
            return;
        };
        let Ok((left, top, right, bottom)) = cr.clip_extents() else {
            return;
        };
        if cr.save().is_err() {
            return;
        }
        cr.set_line_width(1.0);
        cr.set_source_rgba(0.20, 0.39, 0.68, 0.22);
        for x in lines(left, right, step) {
            cr.move_to(x, top);
            cr.line_to(x, bottom);
        }
        for y in lines(top, bottom, step) {
            cr.move_to(left, y);
            cr.line_to(right, y);
        }
        let _ = cr.stroke();
        let _ = cr.restore();
    }
}

/// Thin out dense grids by whole multiples so the surviving lines still
/// coincide with the requested physical spacing.
fn visible_step(pixels: f64) -> Option<f64> {
    if !pixels.is_finite() || pixels <= 0.0 {
        return None;
    }
    let step = pixels * (8.0 / pixels).ceil().max(1.0);
    step.is_finite().then_some(step)
}

fn lines(start: f64, end: f64, step: f64) -> impl Iterator<Item = f64> {
    let first = (start / step).ceil().max(1.0) as i64;
    let last = (end / step).floor() as i64;
    (first..=last).map(move |index| (index as f64 * step).floor() + 0.5)
}

pub(crate) fn connect(viewer: &Viewer) {
    let grid = &viewer.page_grid;
    viewer
        .page_dimensions
        .bind_property("visible", &grid.menu, "visible")
        .sync_create()
        .build();
    let weak = Rc::downgrade(grid);
    let state = Rc::downgrade(&viewer.state);
    let update = move || {
        let Some(grid) = weak.upgrade() else { return };
        let label = if grid.show.is_active() {
            tr_args(
                "editor-grid-enabled",
                &[("spacing", grid.spacing.value_as_int().into())],
            )
        } else {
            tr("editor-grid")
        };
        grid.menu.set_label(&label);
        if let Some(state) = state.upgrade() {
            if let Some(session) = &state.borrow().session {
                for page in &session.pages {
                    page.highlights.queue_draw();
                }
            }
        }
    };
    grid.show.connect_toggled({
        let update = update.clone();
        move |_| update()
    });
    grid.spacing.connect_value_changed(move |_| update());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoomed_out_lines_remain_multiples_of_the_requested_interval() {
        assert_eq!(visible_step(3.0), Some(9.0));
        assert_eq!(visible_step(12.5), Some(12.5));
        assert_eq!(visible_step(0.0), None);
    }

    #[test]
    fn clipping_does_not_move_the_grid_origin() {
        let full = lines(0.0, 55.0, 12.5).collect::<Vec<_>>();
        assert_eq!(full, [12.5, 25.5, 37.5, 50.5]);
        assert_eq!(lines(20.0, 44.0, 12.5).collect::<Vec<_>>(), full[1..3]);
    }
}

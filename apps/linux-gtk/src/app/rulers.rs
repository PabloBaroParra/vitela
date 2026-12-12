//! Millimetre scales outside the scrolling canvas. The top scale follows the
//! first visible page, just like the page field. Each sheet resets the left
//! scale to zero, leaving the gaps between sheets unmarked.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{cairo, CheckButton, DrawingArea, Grid, Label, Overlay};

use super::i18n::tr;
use super::state::{PageSlot, Viewer};

const THICKNESS: i32 = 26;
pub(crate) const POINTS_PER_MM: f64 = 72.0 / 25.4;

pub(crate) struct Rulers {
    pub(crate) toggle: CheckButton,
    pub(crate) horizontal: DrawingArea,
    pub(crate) vertical: DrawingArea,
    unit: Label,
}

impl Rulers {
    fn sync(&self) {
        let show = self.toggle.get_visible() && self.toggle.is_active();
        self.horizontal.set_visible(show);
        self.vertical.set_visible(show);
        self.unit.set_visible(show);
    }

    pub(crate) fn redraw(&self) {
        if self.horizontal.get_visible() {
            self.horizontal.queue_draw();
            self.vertical.queue_draw();
        }
    }
}

pub(crate) fn build(page_area: &Overlay) -> (Rc<Rulers>, Grid) {
    let grid = Grid::new();
    grid.set_hexpand(true);
    let horizontal = DrawingArea::new();
    horizontal.set_content_height(THICKNESS);
    let vertical = DrawingArea::new();
    vertical.set_content_width(THICKNESS);
    let unit = Label::new(Some("mm"));
    unit.add_css_class("page-ruler");
    horizontal.add_css_class("page-ruler");
    vertical.add_css_class("page-ruler");
    grid.attach(&unit, 0, 0, 1, 1);
    grid.attach(&horizontal, 1, 0, 1, 1);
    grid.attach(&vertical, 0, 1, 1, 1);
    grid.attach(page_area, 1, 1, 1, 1);
    let toggle = CheckButton::with_label(&tr("editor-rulers"));
    toggle.set_tooltip_text(Some(&tr("editor-rulers-tooltip")));
    let rulers = Rc::new(Rulers {
        toggle,
        horizontal,
        vertical,
        unit,
    });
    rulers.sync();
    (rulers, grid)
}

pub(crate) fn connect(viewer: &Viewer) {
    let rulers = &viewer.rulers;
    viewer
        .page_dimensions
        .bind_property("visible", &rulers.toggle, "visible")
        .sync_create()
        .build();
    let weak = Rc::downgrade(rulers);
    rulers.toggle.connect_toggled(move |_| {
        if let Some(rulers) = weak.upgrade() {
            rulers.sync();
        }
    });
    let weak = Rc::downgrade(rulers);
    rulers.toggle.connect_visible_notify(move |_| {
        if let Some(rulers) = weak.upgrade() {
            rulers.sync();
        }
    });
    let horizontal = rulers.horizontal.clone();
    viewer.scroll.hadjustment().connect_value_changed(move |_| {
        if horizontal.get_visible() {
            horizontal.queue_draw();
        }
    });
    for (area, vertical) in [(&rulers.horizontal, false), (&rulers.vertical, true)] {
        let state = Rc::downgrade(&viewer.state);
        area.set_draw_func(move |area, cr, width, height| {
            let Some(state) = state.upgrade() else { return };
            let Ok(state) = state.try_borrow() else {
                return;
            };
            let Some(session) = state.session.as_ref() else {
                return;
            };
            let Some((first, last)) = session.last_visible else {
                return;
            };
            let last = if vertical { last } else { first };
            let Some(pages) = session.pages.get(first..=last) else {
                return;
            };
            let color = area.color();
            cr.set_source_rgb(
                color.red().into(),
                color.green().into(),
                color.blue().into(),
            );
            cr.set_line_width(1.0);
            cr.set_font_size(10.0);
            let (length, depth) = if vertical {
                cr.translate(f64::from(width), 0.0);
                cr.rotate(std::f64::consts::FRAC_PI_2);
                (height, width)
            } else {
                (width, height)
            };
            for page in pages {
                if let Some(scale) = Scale::for_page(page, area, vertical) {
                    scale.draw(cr, length.into(), depth.into(), vertical);
                }
            }
        });
    }
}

struct Scale {
    start: f64,
    end: f64,
    pixels_per_mm: f64,
}

impl Scale {
    fn for_page(page: &PageSlot, area: &DrawingArea, vertical: bool) -> Option<Self> {
        // The highlight layer already accounts for centring, scroll offsets,
        // padding and the displayed orientation. Its units are logical pixels.
        let bounds = page.highlights.compute_bounds(area)?;
        let (start, extent) = if vertical {
            (bounds.y(), bounds.height())
        } else {
            (bounds.x(), bounds.width())
        };
        Some(Self {
            start: start.into(),
            end: f64::from(start) + f64::from(extent),
            pixels_per_mm: page.budget.factor * POINTS_PER_MM,
        })
    }

    fn draw(&self, cr: &cairo::Context, length: f64, depth: f64, vertical: bool) {
        let major = major_mm(self.pixels_per_mm);
        let step = major * self.pixels_per_mm / 10.0;
        if !step.is_finite() || step <= 0.0 {
            return;
        }
        // Only visit ticks in the viewport, even on a zoomed-in poster.
        let first = ((-self.start).max(0.0) / step).ceil() as i64;
        let last = ((self.end.min(length) - self.start) / step).floor() as i64;
        let edge = if vertical { 0.0 } else { depth };
        for i in first..=last {
            let x = (self.start + i as f64 * step).floor() + 0.5;
            let tick = match i % 10 {
                0 => 10.0,
                5 => 7.0,
                _ => 4.0,
            };
            cr.move_to(x, edge);
            cr.line_to(x, if vertical { tick } else { depth - tick });
            if i % 10 == 0 {
                let label = format!("{:.0}", (i / 10) as f64 * major);
                if x + 3.0 + label.len() as f64 * 7.0 < self.end.min(length) {
                    cr.move_to(x + 3.0, if vertical { depth - 4.0 } else { 12.0 });
                    let _ = cr.show_text(&label);
                }
            }
        }
        let _ = cr.stroke();
    }
}

/// Pick a 1/2/5 interval with enough room for numbers and subdivisions.
fn major_mm(pixels_per_mm: f64) -> f64 {
    let minimum = (48.0 / pixels_per_mm).max(1.0);
    let decade = 10.0_f64.powf(minimum.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|factor| factor * decade)
        .find(|step| *step >= minimum)
        .unwrap_or(minimum)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_changes_label_density_without_changing_units() {
        for (factor, expected) in [(0.1, 200.0), (1.0, 20.0), (2.0, 10.0), (8.0, 5.0)] {
            assert_eq!(major_mm(factor * POINTS_PER_MM), expected);
        }
    }
}

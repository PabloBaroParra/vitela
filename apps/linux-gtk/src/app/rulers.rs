//! Scales in the chosen unit outside the scrolling canvas. The top scale follows the
//! first visible page, just like the page field. Each sheet resets the left
//! scale to zero, leaving the gaps between sheets unmarked. Dragging from
//! a scale places a guide (`guides`).

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::prelude::*;
use gtk::{cairo, Button, CheckButton, DrawingArea, Grid, Label, Overlay};

use super::i18n::{fixed, tr};
use super::measure_unit::{label_decimals, MeasureUnit};
use super::state::{PageSlot, Viewer};

const THICKNESS: i32 = 26;
pub(crate) const POINTS_PER_MM: f64 = 72.0 / 25.4;

pub(crate) struct Rulers {
    pub(crate) toggle: CheckButton,
    pub(crate) horizontal: DrawingArea,
    pub(crate) vertical: DrawingArea,
    /// "Clear guides", beside the toggle and shown with the scales.
    pub(crate) clear: Button,
    pub(crate) guide_drag: RefCell<Option<super::guides::Drag>>,
    unit: Label,
    measure_unit: Cell<MeasureUnit>,
}

impl Rulers {
    fn sync(&self) {
        let show = self.toggle.get_visible() && self.toggle.is_active();
        self.horizontal.set_visible(show);
        self.vertical.set_visible(show);
        self.unit.set_visible(show);
        self.clear.set_visible(show);
    }

    /// Whether the scales are on screen, and with them the guides.
    pub(crate) fn shown(&self) -> bool {
        self.horizontal.get_visible()
    }

    pub(crate) fn set_unit(&self, unit: MeasureUnit) {
        self.measure_unit.set(unit);
        self.unit.set_text(unit.symbol());
        self.redraw();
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
    let unit = Label::new(Some(MeasureUnit::Mm.symbol()));
    unit.add_css_class("page-ruler");
    horizontal.add_css_class("page-ruler");
    vertical.add_css_class("page-ruler");
    grid.attach(&unit, 0, 0, 1, 1);
    grid.attach(&horizontal, 1, 0, 1, 1);
    grid.attach(&vertical, 0, 1, 1, 1);
    grid.attach(page_area, 1, 1, 1, 1);
    for area in [&horizontal, &vertical] {
        area.set_tooltip_text(Some(&tr("editor-guides-ruler-tooltip")));
    }
    let toggle = CheckButton::with_label(&tr("editor-rulers"));
    toggle.set_tooltip_text(Some(&tr("editor-rulers-tooltip")));
    let clear = Button::with_label(&tr("editor-guides-clear"));
    clear.set_tooltip_text(Some(&tr("editor-guides-clear-tooltip")));
    let rulers = Rc::new(Rulers {
        toggle,
        horizontal,
        vertical,
        clear,
        guide_drag: RefCell::default(),
        unit,
        measure_unit: Cell::default(),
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
        let weak = Rc::downgrade(rulers);
        area.set_draw_func(move |area, cr, width, height| {
            let (Some(state), Some(rulers)) = (state.upgrade(), weak.upgrade()) else {
                return;
            };
            let unit = rulers.measure_unit.get();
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
                if let Some(scale) = Scale::for_page(page, area, vertical, unit) {
                    scale.draw(cr, length.into(), depth.into(), vertical);
                }
            }
        });
    }
}

struct Scale {
    start: f64,
    end: f64,
    pixels_per_unit: f64,
    unit: MeasureUnit,
}

impl Scale {
    fn for_page(
        page: &PageSlot,
        area: &DrawingArea,
        vertical: bool,
        unit: MeasureUnit,
    ) -> Option<Self> {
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
            pixels_per_unit: page.budget.factor * unit.points_per_unit(),
            unit,
        })
    }

    fn draw(&self, cr: &cairo::Context, length: f64, depth: f64, vertical: bool) {
        let ruler = self.unit.ruler_step(self.pixels_per_unit);
        let (major, divisions) = (ruler.major, ruler.divisions);
        let step = major * self.pixels_per_unit / divisions as f64;
        let decimals = label_decimals(major);
        if !step.is_finite() || step <= 0.0 {
            return;
        }
        // Only visit ticks in the viewport, even on a zoomed-in poster.
        let first = ((-self.start).max(0.0) / step).ceil() as i64;
        let last = ((self.end.min(length) - self.start) / step).floor() as i64;
        let edge = if vertical { 0.0 } else { depth };
        for i in first..=last {
            let x = (self.start + i as f64 * step).floor() + 0.5;
            let tick = if i % divisions == 0 {
                10.0
            } else if i % (divisions / 2) == 0 {
                7.0
            } else if divisions == 8 && i % 2 == 0 {
                5.5
            } else {
                4.0
            };
            cr.move_to(x, edge);
            cr.line_to(x, if vertical { tick } else { depth - tick });
            if i % divisions == 0 {
                let label = fixed((i / divisions) as f64 * major, decimals);
                if x + 3.0 + label.len() as f64 * 7.0 < self.end.min(length) {
                    cr.move_to(x + 3.0, if vertical { depth - 4.0 } else { 12.0 });
                    let _ = cr.show_text(&label);
                }
            }
        }
        let _ = cr.stroke();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gtk::test]
    fn gtk_ui_the_corner_names_the_chosen_unit() {
        let (rulers, _) = build(&Overlay::new());
        assert_eq!(rulers.unit.text(), "mm");
        rulers.set_unit(MeasureUnit::In);
        assert_eq!(rulers.unit.text(), "in");
        assert_eq!(rulers.measure_unit.get(), MeasureUnit::In);
    }
}

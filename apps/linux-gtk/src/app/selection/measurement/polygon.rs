use std::cell::RefCell;

use super::{area_mm2, cairo, draw_label, glib, place_point, DrawingArea, PagePlacement, Point};
use crate::app::i18n::tr;
use gtk::prelude::*;

// Keep page identity tied to the actual layer, not a reusable page number.
#[derive(Default)]
pub(crate) struct Polygon(RefCell<Option<Outline>>);

struct Outline {
    layer: glib::WeakRef<DrawingArea>,
    points: Vec<Point>,
    label: Option<String>,
}

impl Polygon {
    pub(crate) fn belongs_to(&self, area: &DrawingArea) -> bool {
        self.0
            .borrow()
            .as_ref()
            .and_then(|p| p.layer.upgrade())
            .as_ref()
            == Some(area)
    }

    pub(crate) fn clear(&self) {
        if let Some(layer) = self.0.take().and_then(|p| p.layer.upgrade()) {
            layer.queue_draw();
        }
    }

    pub(super) fn push(&self, layer: &DrawingArea, point: Point) {
        if !self.belongs_to(layer) {
            self.clear();
        }
        let mut state = self.0.borrow_mut();
        let outline = state.get_or_insert_with(|| Outline {
            layer: layer.downgrade(),
            points: Vec::new(),
            label: None,
        });
        let points = &mut outline.points;
        if points.last() == Some(&point) || points.first() == Some(&point) {
            return;
        }
        points.push(point);
        if points.len() >= 3 {
            outline.label = Some(match area(points) {
                Some(value) => format!("{} mm²", area_mm2(value)),
                None => tr("editor-measure-crossing"),
            });
        }
        layer.queue_draw();
    }

    pub(super) fn draw(&self, cr: &cairo::Context, page: PagePlacement, width: i32, height: i32) {
        let state = self.0.borrow();
        let Some(outline) = state.as_ref() else {
            return;
        };
        if cr.save().is_err() {
            return;
        }
        let points = &outline.points;
        let first = place_point(points[0], page);
        cr.set_source_rgba(0.08, 0.39, 0.78, 1.0);
        cr.set_line_width(2.0);
        cr.move_to(first.0, first.1);
        let mut last = first;
        for &point in &points[1..] {
            last = place_point(point, page);
            cr.line_to(last.0, last.1);
        }
        if points.len() >= 3 {
            cr.line_to(first.0, first.1);
        }
        let _ = cr.stroke();
        for &point in points {
            let (x, y) = place_point(point, page);
            cr.rectangle(x - 3.0, y - 3.0, 6.0, 6.0);
        }
        let _ = cr.fill();
        if let Some(label) = &outline.label {
            draw_label(cr, last, label, width, height);
        }
        let _ = cr.restore();
    }
}

fn cross(a: Point, b: Point, c: Point) -> f64 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

fn intersects(a: Point, b: Point, c: Point, d: Point) -> bool {
    let overlaps = |a: f64, b: f64, c: f64, d: f64| a.min(b) <= c.max(d) && c.min(d) <= a.max(b);
    overlaps(a.0, b.0, c.0, d.0)
        && overlaps(a.1, b.1, c.1, d.1)
        && cross(a, b, c) * cross(a, b, d) <= 0.0
        && cross(c, d, a) * cross(c, d, b) <= 0.0
}

// Signed triangles preserve concave cutouts. Crossing edges would instead
// cancel lobes, so reject those outlines rather than reporting a false area.
fn area(points: &[Point]) -> Option<f64> {
    let n = points.len();
    let mut twice = 0.0;
    for i in 0..n {
        let a = points[i];
        let b = points[(i + 1) % n];
        twice += cross(points[0], a, b);
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if intersects(a, b, points[j], points[(j + 1) % n]) {
                return None;
            }
        }
    }
    Some(twice.abs() / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concave_cutout_is_subtracted_in_both_directions() {
        let mut points = [(1., 1.), (5., 1.), (5., 5.), (3., 3.), (1., 5.)];
        assert_eq!(area(&points), Some(12.0));
        points.reverse();
        assert_eq!(area(&points), Some(12.0));
        assert_eq!(area(&[(0., 0.), (3., 0.), (0., 3.), (3., 3.)]), None);
    }

    #[gtk::test]
    fn gtk_ui_vertices_stay_on_one_layer_and_ignore_duplicate_clicks() {
        let polygon = Polygon::default();
        let first = DrawingArea::new();
        let second = DrawingArea::new();
        for p in [(0., 0.), (72., 0.), (72., 0.), (0., 72.)] {
            polygon.push(&first, p);
        }
        assert_eq!(
            polygon.0.borrow().as_ref().unwrap().label.as_deref(),
            Some("322.6 mm²")
        );
        polygon.push(&second, (0., 0.));
        assert!(!polygon.belongs_to(&first));
        assert!(polygon.0.borrow().as_ref().unwrap().label.is_none());
        polygon.clear();
        assert!(!polygon.belongs_to(&second));
    }
}

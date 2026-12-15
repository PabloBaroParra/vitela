use std::cell::RefCell;

use super::{area_label, cairo, draw_label, glib, place_point, DrawingArea, PagePlacement, Point};
use crate::app::i18n::{decimal, tr};
use crate::app::measure_unit::MeasureUnit;
use gtk::prelude::*;

// Keep page identity tied to the actual layer, not a reusable page number.
#[derive(Default)]
pub(crate) struct Vertices(RefCell<Option<Outline>>);

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Shape {
    Polygon,
    Angle,
}

/// What the outline measured, kept as a number so the label follows the unit.
#[derive(Clone, Copy)]
enum Reading {
    Degrees(f64),
    /// Square page points, and the drawing scale when they were measured.
    Area(f64, f64),
    Crossing,
}

struct Outline {
    shape: Shape,
    layer: glib::WeakRef<DrawingArea>,
    points: Vec<Point>,
    reading: Option<Reading>,
}

impl Vertices {
    pub(super) fn label(&self, unit: MeasureUnit) -> Option<String> {
        Some(match self.0.borrow().as_ref()?.reading? {
            Reading::Degrees(angle) => format!("{}°", decimal(angle)),
            Reading::Area(value, scale) => area_label(value, scale, unit),
            Reading::Crossing => tr("editor-measure-crossing"),
        })
    }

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

    pub(super) fn push(&self, layer: &DrawingArea, point: Point, shape: Shape, scale: f64) {
        if !self.belongs_to(layer) {
            self.clear();
        }
        let mut state = self.0.borrow_mut();
        let outline = state.get_or_insert_with(|| Outline {
            shape,
            layer: layer.downgrade(),
            points: Vec::new(),
            reading: None,
        });
        let points = &mut outline.points;
        if outline.shape != shape || (shape == Shape::Angle && points.len() == 3) {
            points.clear();
            outline.reading = None;
            outline.shape = shape;
        }
        if points.last() == Some(&point)
            || (shape == Shape::Polygon && points.first() == Some(&point))
        {
            return;
        }
        points.push(point);
        if shape == Shape::Angle {
            if let [a, vertex, b] = points.as_slice() {
                outline.reading = Some(Reading::Degrees(angle(*a, *vertex, *b)));
            }
        } else if points.len() >= 3 {
            outline.reading = Some(match area(points) {
                Some(value) => Reading::Area(value, scale),
                None => Reading::Crossing,
            });
        }
        layer.queue_draw();
    }

    pub(super) fn draw(
        &self,
        cr: &cairo::Context,
        page: PagePlacement,
        width: i32,
        height: i32,
        unit: MeasureUnit,
    ) {
        let label = self.label(unit);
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
        if outline.shape == Shape::Polygon && points.len() >= 3 {
            cr.line_to(first.0, first.1);
        }
        let _ = cr.stroke();
        for &point in points {
            let (x, y) = place_point(point, page);
            cr.rectangle(x - 3.0, y - 3.0, 6.0, 6.0);
        }
        let _ = cr.fill();
        if let Some(label) = &label {
            draw_label(cr, last, label, width, height);
        }
        let _ = cr.restore();
    }
}

// Absolute cross product gives the smaller angle regardless of winding.
// Consecutive duplicates are filtered before either arm is constructed.
fn angle(a: Point, vertex: Point, b: Point) -> f64 {
    let dot = (a.0 - vertex.0) * (b.0 - vertex.0) + (a.1 - vertex.1) * (b.1 - vertex.1);
    cross(vertex, a, b).abs().atan2(dot).to_degrees()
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
    fn angle_uses_middle_vertex_and_is_independent_of_winding() {
        let v = (10., 10.);
        let a = (12., 10.);
        for (b, expected) in [
            ((12., 12.), 45.),
            ((8., 12.), 135.),
            ((8., 10.), 180.),
            (a, 0.),
        ] {
            assert!((angle(a, v, b) - expected).abs() < 1e-9);
            assert!((angle(b, v, a) - expected).abs() < 1e-9);
        }
    }

    #[gtk::test]
    fn gtk_ui_angle_ignores_empty_arms_and_restarts_after_three_points() {
        let vertices = Vertices::default();
        let layer = DrawingArea::new();
        let click = |p| vertices.push(&layer, p, Shape::Angle, 2.0);
        click((0., 0.));
        click((0., 0.));
        click((1., 1.));
        click((1., 1.));
        assert_eq!(vertices.label(MeasureUnit::In), None);
        click((0., 0.));
        assert_eq!(vertices.label(MeasureUnit::In).as_deref(), Some("0.0°"));
        click((0., 0.));
        assert_eq!(vertices.label(MeasureUnit::In), None);
        click((1., 1.));
        click((2., 2.));
        assert_eq!(vertices.label(MeasureUnit::In).as_deref(), Some("180.0°"));
    }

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
        let polygon = Vertices::default();
        let first = DrawingArea::new();
        let second = DrawingArea::new();
        for p in [(0., 0.), (72., 0.), (72., 0.), (0., 72.)] {
            polygon.push(&first, p, Shape::Polygon, 1.0);
        }
        assert_eq!(polygon.label(MeasureUnit::Mm).as_deref(), Some("322.6 mm²"));
        assert_eq!(polygon.label(MeasureUnit::In).as_deref(), Some("0.50 in²"));
        polygon.push(&second, (0., 0.), Shape::Polygon, 1.0);
        assert!(!polygon.belongs_to(&first));
        assert!(polygon.label(MeasureUnit::Mm).is_none());
        polygon.clear();
        assert!(!polygon.belongs_to(&second));
    }
}

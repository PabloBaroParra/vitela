//! A measurement belongs to one page layer, never to the document or undo log.

use std::cell::Cell;

use gtk::{cairo, glib, prelude::*, DrawingArea};
use pdf_render::{place_point, point_to_pdf, PagePlacement};

use super::Viewer;
use crate::app::i18n::{area, length, tr};
use crate::app::measure_unit::MeasureUnit;
use crate::app::page_grid::lock_axis;
use crate::app::rulers::POINTS_PER_MM;

mod vertices;
use vertices::Shape;
pub(crate) use vertices::Vertices;

type Point = (f64, f64);

fn placement(viewer: &Viewer, index: usize) -> Option<PagePlacement> {
    let state = viewer.state.borrow();
    Some(state.session.as_ref()?.pages.get(index)?.placement())
}

fn endpoint(page: PagePlacement, x: f64, y: f64) -> Point {
    let (x, y) = point_to_pdf(x, y, page);
    clamp_to_page(page, (x.into(), y.into()))
}

fn clamp_to_page(page: PagePlacement, (x, y): Point) -> Point {
    let visible = page.visible();
    (
        x.clamp(visible.left, visible.right),
        y.clamp(visible.bottom, visible.top),
    )
}

#[derive(Clone, Copy)]
enum Kind {
    /// The reference length in millimetres.
    Calibrate(f64),
    Distance,
    Rectangle,
}

#[derive(Clone, Copy)]
struct Segment {
    scale: f64,
    kind: Kind,
    start: Point,
    end: Point,
}

fn reading(value: String, scale: f64) -> String {
    if scale == 1.0 {
        value
    } else {
        format!("{value} ({})", tr("editor-scaled"))
    }
}

/// The drawing scale is real length per page length, unitless, so a scaled
/// reading converts to `unit` like any other: real points, squared for areas.
fn area_label(square_points: f64, scale: f64, unit: MeasureUnit) -> String {
    reading(area(unit, square_points * scale.powi(2)), scale)
}

impl Segment {
    fn length(self) -> f64 {
        (self.end.0 - self.start.0).hypot(self.end.1 - self.start.1)
    }

    /// Built at draw time, so a unit change relabels a drag in progress.
    fn label(self, unit: MeasureUnit) -> String {
        match self.kind {
            // The reference drag reads the page itself, never the old scale.
            Kind::Calibrate(_) => length(unit, self.length()),
            Kind::Distance => reading(length(unit, self.length() * self.scale), self.scale),
            Kind::Rectangle => {
                let area = ((self.end.0 - self.start.0) * (self.end.1 - self.start.1)).abs();
                area_label(area, self.scale, unit)
            }
        }
    }
}

pub(super) struct Measurement {
    layer: glib::WeakRef<DrawingArea>,
    segment: Cell<Option<Segment>>,
    vertex_press: Cell<bool>,
}

impl Measurement {
    pub(super) fn new(area: &DrawingArea) -> Self {
        Self {
            layer: area.downgrade(),
            segment: Cell::new(None),
            vertex_press: Cell::new(false),
        }
    }

    fn redraw(&self) {
        if let Some(area) = self.layer.upgrade() {
            area.queue_draw();
        }
    }

    pub(super) fn begin(&self, viewer: &Viewer, index: usize, x: f64, y: f64) -> bool {
        let grid = &viewer.page_grid;
        let scale = viewer
            .state
            .borrow()
            .session
            .as_ref()
            .map_or(1.0, |s| s.drawing_scale);
        if grid.vertex_tool_active() {
            self.vertex_press.set(true);
            if let (Some(page), Some(layer)) = (placement(viewer, index), self.layer.upgrade()) {
                let shape = if grid.measure_angle.is_active() {
                    Shape::Angle
                } else {
                    Shape::Polygon
                };
                grid.vertices
                    .push(&layer, endpoint(page, x, y), shape, scale);
            }
            return true;
        }
        let (button, kind) = if grid.calibrate.is_active() {
            grid.reference.update();
            let kind = Kind::Calibrate(grid.reference.mm());
            (&grid.calibrate, kind)
        } else if grid.measure_area.is_active() {
            (&grid.measure_area, Kind::Rectangle)
        } else if grid.measure.is_active() {
            (&grid.measure, Kind::Distance)
        } else {
            return false;
        };
        let Some(page) = placement(viewer, index) else {
            return false;
        };
        // Consume the tool once. The segment owns the rest of this gesture,
        // including release, even if the editor mode changes mid-drag.
        button.set_active(false);
        let start = endpoint(page, x, y);
        self.segment.set(Some(Segment {
            scale,
            kind,
            start,
            end: start,
        }));
        self.redraw();
        true
    }

    pub(super) fn update(
        &self,
        viewer: &Viewer,
        index: usize,
        x: f64,
        y: f64,
        shift: bool,
    ) -> bool {
        if self.vertex_press.get() {
            return true;
        }
        let Some(mut segment) = self.segment.get() else {
            return false;
        };
        if let Some(page) = placement(viewer, index) {
            let (x, y) = point_to_pdf(x, y, page);
            let raw = (x.into(), y.into());
            let bounded = clamp_to_page(page, raw);
            segment.end = if shift && matches!(segment.kind, Kind::Distance | Kind::Calibrate(..)) {
                lock_axis(segment.start, raw, bounded)
            } else {
                bounded
            };
            self.segment.set(Some(segment));
            self.redraw();
        }
        true
    }

    // Only a release on the original page commits a reference. Cancellation
    // shares cleanup with ordinary drags but never changes the scale.
    pub(super) fn release(
        &self,
        viewer: &Viewer,
        index: usize,
        start: Option<Point>,
        dx: f64,
        dy: f64,
        shift: bool,
    ) -> bool {
        if let Some(Segment {
            kind: Kind::Calibrate(mm),
            ..
        }) = self.segment.get()
        {
            if let Some((x, y)) = start {
                self.update(viewer, index, x + dx, y + dy, shift);
            }
            if let (Some(segment), Some(layer), Some(session)) = (
                self.segment.get(),
                self.layer.upgrade(),
                viewer.state.borrow_mut().session.as_mut(),
            ) {
                let length = segment.length();
                if length > 0.0
                    && session
                        .pages
                        .get(index)
                        .is_some_and(|p| p.highlights == layer)
                {
                    session.drawing_scale = mm * POINTS_PER_MM / length;
                }
            }
        }
        self.finish()
    }

    fn finish(&self) -> bool {
        if self.vertex_press.replace(false) {
            return true;
        }
        if self.segment.take().is_none() {
            return false;
        }
        self.redraw();
        true
    }

    pub(super) fn cancel(&self, viewer: &Viewer) {
        if self.vertex_press.get() {
            viewer.page_grid.clear_vertex_tool();
        }
        self.finish();
    }

    pub(super) fn draw(
        &self,
        viewer: &Viewer,
        index: usize,
        cr: &cairo::Context,
        width: i32,
        height: i32,
    ) {
        let vertices = &viewer.page_grid.vertices;
        if viewer.page_grid.vertex_tool_active()
            && self
                .layer
                .upgrade()
                .is_some_and(|layer| vertices.belongs_to(&layer))
        {
            if let Some(page) = placement(viewer, index) {
                vertices.draw(cr, page, width, height, viewer.page_grid.unit());
            }
            return;
        }
        let Some(segment) = self.segment.get() else {
            return;
        };
        let Some(page) = placement(viewer, index) else {
            return;
        };
        if cr.save().is_err() {
            return;
        }
        let a = place_point(segment.start, page);
        let b = place_point(segment.end, page);
        cr.set_source_rgba(0.08, 0.39, 0.78, 1.0);
        cr.set_line_width(2.0);
        match segment.kind {
            Kind::Distance | Kind::Calibrate(..) => {
                cr.move_to(a.0, a.1);
                cr.line_to(b.0, b.1);
            }
            Kind::Rectangle => cr.rectangle(
                a.0.min(b.0),
                a.1.min(b.1),
                (b.0 - a.0).abs(),
                (b.1 - a.1).abs(),
            ),
        }
        let _ = cr.stroke();
        for (x, y) in [a, b] {
            cr.rectangle(x - 3.0, y - 3.0, 6.0, 6.0);
        }
        let _ = cr.fill();
        let label = segment.label(viewer.page_grid.unit());
        draw_label(cr, b, &label, width, height);
        let _ = cr.restore();
    }
}

/// A readout box beside `b`, kept inside the `width` × `height` layer.
pub(crate) fn draw_label(cr: &cairo::Context, b: Point, label: &str, width: i32, height: i32) {
    let box_width = label.chars().count() as f64 * 8.0 + 12.0;
    let x = (b.0 + 10.0).min(f64::from(width) - box_width).max(0.0);
    let y = (b.1 - 30.0).min(f64::from(height) - 22.0).max(0.0);
    cr.set_source_rgba(0.06, 0.15, 0.27, 0.95);
    cr.rectangle(x, y, box_width, 22.0);
    let _ = cr.fill();
    cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
    cr.set_font_size(12.0);
    cr.move_to(x + 6.0, y + 15.0);
    let _ = cr.show_text(label);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::content_edit::test_support::Fixture;
    use crate::app::i18n::coordinate;
    use pdf_render::PageRotation;

    #[test]
    fn a_drag_stops_at_the_edges_of_a_page_that_starts_elsewhere() {
        let page = PagePlacement {
            origin_x_pt: -20.0,
            origin_y_pt: 8.0,
            ..PagePlacement::upright(300.0, 400.0, 2.0)
        };
        assert_eq!(endpoint(page, -20.0, 900.0), (-20.0, 8.0));
        assert_eq!(endpoint(page, 800.0, -5.0), (280.0, 408.0));
    }

    #[test]
    fn zoomed_drag_stops_at_page_edges() {
        let page = PagePlacement::upright(300.0, 400.0, 2.0);
        let segment = Segment {
            scale: 1.0,
            kind: Kind::Distance,
            start: endpoint(page, -20.0, 0.0),
            end: endpoint(page, 800.0, 900.0),
        };
        assert_eq!(segment.length(), 500.0);
        let rectangle = Segment {
            kind: Kind::Rectangle,
            ..segment
        };
        assert_eq!(rectangle.label(MeasureUnit::Mm), "14934.3 mm²");
    }

    /// Issue #855: a one-inch drag and a one-inch square, plain and at a 2:1
    /// drawing scale, in every unit.
    #[test]
    fn readouts_follow_the_unit_and_the_drawing_scale() {
        let distance = Segment {
            scale: 1.0,
            kind: Kind::Distance,
            start: (0.0, 0.0),
            end: (72.0, 0.0),
        };
        let rectangle = Segment {
            kind: Kind::Rectangle,
            end: (72.0, 72.0),
            ..distance
        };
        let scaled = |segment: Segment| Segment {
            scale: 2.0,
            ..segment
        };
        for (unit, length, area, scaled_length, scaled_area) in [
            (
                MeasureUnit::Mm,
                "25.4 mm",
                "645.2 mm²",
                "50.8 mm (scaled)",
                "2580.6 mm² (scaled)",
            ),
            (
                MeasureUnit::Cm,
                "2.54 cm",
                "6.45 cm²",
                "5.08 cm (scaled)",
                "25.81 cm² (scaled)",
            ),
            (
                MeasureUnit::In,
                "1.00 in",
                "1.00 in²",
                "2.00 in (scaled)",
                "4.00 in² (scaled)",
            ),
            (
                MeasureUnit::Pt,
                "72.0 pt",
                "5184 pt²",
                "144.0 pt (scaled)",
                "20736 pt² (scaled)",
            ),
        ] {
            assert_eq!(distance.label(unit), length);
            assert_eq!(rectangle.label(unit), area);
            assert_eq!(scaled(distance).label(unit), scaled_length);
            assert_eq!(scaled(rectangle).label(unit), scaled_area);
        }
    }

    /// Issue #853: the reference is typed, and the drag shown, in inches.
    #[gtk::test]
    fn gtk_ui_calibration_takes_its_reference_in_the_chosen_unit() {
        let fixture = Fixture::new(PageRotation::None);
        let viewer = fixture.viewer();
        let grid = &viewer.page_grid;
        let layer = viewer.state.borrow().session.as_ref().unwrap().pages[0]
            .highlights
            .clone();
        let tool = Measurement::new(&layer);
        let start = fixture.on_screen((30., 50.));
        let end = fixture.on_screen((102., 50.));
        grid.set_unit(MeasureUnit::In);
        assert!((grid.reference.value() - 100.0 / 25.4).abs() < 1e-9);
        grid.reference.set_value(2.0);
        assert!((grid.reference.mm() - 50.8).abs() < 1e-9);
        grid.calibrate.set_active(true);
        assert!(tool.begin(viewer, 0, start.0, start.1));
        assert!(tool.update(viewer, 0, end.0, end.1, false));
        assert_eq!(tool.segment.get().unwrap().label(grid.unit()), "1.00 in");
        assert!(tool.release(viewer, 0, Some(start), end.0 - start.0, 0., false));
        let scale = viewer
            .state
            .borrow()
            .session
            .as_ref()
            .unwrap()
            .drawing_scale;
        assert!((scale - 2.0).abs() < 1e-6, "{scale}");
    }

    #[gtk::test]
    fn gtk_ui_rotated_calibration_scales_lengths_and_areas_until_reset() {
        let fixture = Fixture::new(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        let grid = &viewer.page_grid;
        let layer = viewer.state.borrow().session.as_ref().unwrap().pages[0]
            .highlights
            .clone();
        let tool = Measurement::new(&layer);
        let start = fixture.on_screen((30., 50.));
        let end = fixture.on_screen((102., 50.));
        let arm = || {
            grid.calibrate.set_active(true);
            assert!(tool.begin(viewer, 0, start.0, start.1));
        };
        grid.reference.set_value(50.8);
        arm();
        let diagonal = fixture.on_screen((102., 74.));
        assert!(tool.update(viewer, 0, diagonal.0, diagonal.1, true));
        assert_eq!(tool.segment.get().unwrap().label(grid.unit()), "25.4 mm");
        assert!(tool.release(
            viewer,
            0,
            Some(start),
            diagonal.0 - start.0,
            diagonal.1 - start.1,
            true
        ));
        grid.reference.set_value(100.);
        arm();
        tool.update(viewer, 0, end.0, end.1, false);
        tool.cancel(viewer);
        arm();
        assert!(tool.release(viewer, 0, Some(start), 0., 0., false));
        grid.measure.set_active(true);
        assert!(tool.begin(viewer, 0, start.0, start.1));
        tool.update(viewer, 0, end.0, end.1, false);
        assert_eq!(
            tool.segment.get().unwrap().label(grid.unit()),
            "50.8 mm (scaled)"
        );
        tool.finish();
        grid.measure_polygon.set_active(true);
        for point in [(30., 50.), (102., 50.), (30., 122.)] {
            let (x, y) = fixture.on_screen(point);
            assert!(tool.begin(viewer, 0, x, y));
            tool.finish();
        }
        assert_eq!(
            grid.vertices.label(grid.unit()).as_deref(),
            Some("1290.3 mm² (scaled)")
        );
        // Issue #855: the outline on the canvas reads the new unit.
        grid.set_unit(MeasureUnit::Cm);
        assert_eq!(
            grid.vertices.label(grid.unit()).as_deref(),
            Some("12.90 cm² (scaled)")
        );
        grid.set_unit(MeasureUnit::Mm);
        grid.reset_scale.emit_clicked();
        assert!(grid.vertices.label(grid.unit()).is_none());
        assert_eq!(
            viewer
                .state
                .borrow()
                .session
                .as_ref()
                .unwrap()
                .drawing_scale,
            1.0
        );
    }

    #[gtk::test]
    fn gtk_ui_polygon_consumes_rotated_clicks_until_switching_tools() {
        let fixture = Fixture::new(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        let grid = &viewer.page_grid;
        let layer = DrawingArea::new();
        let tool = Measurement::new(&layer);
        grid.measure_polygon.set_active(true);
        for point in [(30., 50.), (102., 50.), (30., 122.)] {
            let (x, y) = fixture.on_screen(point);
            assert!(tool.begin(viewer, 0, x, y));
            assert!(tool.update(viewer, 0, x, y, false));
            assert!(tool.finish());
        }
        assert!(grid.vertices.belongs_to(&layer));
        let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 900, 900).unwrap();
        {
            let cr = cairo::Context::new(&surface).unwrap();
            tool.draw(viewer, 0, &cr, 900, 900);
        }
        assert!(surface.data().unwrap().iter().any(|pixel| *pixel != 0));
        grid.measure_angle.set_active(true);
        assert!(!grid.measure_polygon.is_active());
        assert!(!grid.vertices.belongs_to(&layer));
        for point in [(30., 50.), (102., 50.), (102., 122.)] {
            let (x, y) = fixture.on_screen(point);
            assert!(tool.begin(viewer, 0, x, y));
            assert!(tool.finish());
        }
        assert_eq!(grid.vertices.label(grid.unit()).as_deref(), Some("90.0°"));
        grid.measure.set_active(true);
        assert!(!grid.measure_angle.is_active());
        assert!(!grid.vertices.belongs_to(&layer));
    }

    #[gtk::test]
    fn gtk_ui_area_replaces_distance_and_measures_a_rotated_reverse_drag() {
        let fixture = Fixture::new(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        let grid = &viewer.page_grid;
        grid.measure.set_active(true);
        grid.measure_area.set_active(true);
        assert!(!grid.measure.is_active());
        let layer = DrawingArea::new();
        let tool = Measurement::new(&layer);
        let (x, y) = fixture.on_screen((122.0, 100.0));
        assert!(tool.begin(viewer, 0, x, y));
        assert!(!grid.measure_area.is_active());
        assert_eq!(tool.segment.get().unwrap().label(grid.unit()), "0.0 mm²");
        let (x, y) = fixture.on_screen((50.0, 136.0));
        assert!(tool.update(viewer, 0, x, y, true));
        assert_eq!(tool.segment.get().unwrap().label(grid.unit()), "322.6 mm²");
        let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 900, 900).unwrap();
        {
            let cr = cairo::Context::new(&surface).unwrap();
            tool.draw(viewer, 0, &cr, 900, 900);
        }
        assert!(surface.data().unwrap().iter().any(|pixel| *pixel != 0));
        assert!(tool.finish());
        assert!(tool.segment.get().is_none());
        assert!(!tool.begin(viewer, 0, x, y));
    }

    #[gtk::test]
    fn gtk_ui_rotated_measurement_consumes_only_one_drag() {
        let fixture = Fixture::new(PageRotation::Clockwise90);
        let viewer = fixture.viewer();
        let layer = DrawingArea::new();
        let tool = Measurement::new(&layer);
        let (x, y) = fixture.on_screen((50.0, 100.0));
        assert!(!tool.begin(viewer, 0, x, y));
        viewer.page_grid.measure.set_active(true);
        assert!(tool.begin(viewer, 0, x, y));
        let (x, y) = fixture.on_screen((90.0, 115.0));
        assert!(tool.update(viewer, 0, x, y, true));
        assert_eq!(tool.segment.get().unwrap().end, (90., 100.));
        let (x, y) = fixture.on_screen((80.0, 140.0));
        assert!(tool.update(viewer, 0, x, y, true));
        assert_eq!(tool.segment.get().unwrap().end, (50., 140.));
        assert!(tool.update(viewer, 0, x, y, false));
        let length = tool.segment.get().unwrap().length();
        assert!((length - 50.0).abs() < 0.01);
        assert_eq!(coordinate(MeasureUnit::Mm, length), "17.6");
        assert!(tool.finish());
        assert!(!tool.update(viewer, 0, x, y, false));
        assert!(!tool.begin(viewer, 0, x, y));
        assert!(!tool.finish());
    }
}

//! A measurement belongs to one page layer, never to the document or undo log.

use std::cell::Cell;

use gtk::{cairo, glib, prelude::*, DrawingArea};
use pdf_render::{place_point, point_to_pdf, PagePlacement};

use super::{coordinate_mm, Viewer};

type Point = (f64, f64);

fn placement(viewer: &Viewer, index: usize) -> Option<PagePlacement> {
    let state = viewer.state.borrow();
    Some(state.session.as_ref()?.pages.get(index)?.placement())
}

fn endpoint(page: PagePlacement, x: f64, y: f64) -> Point {
    let (x, y) = point_to_pdf(x, y, page);
    let (w, h) = page.unrotated();
    (f64::from(x).clamp(0.0, w), f64::from(y).clamp(0.0, h))
}

#[derive(Clone, Copy)]
struct Segment {
    start: Point,
    end: Point,
}

impl Segment {
    fn length(self) -> f64 {
        (self.end.0 - self.start.0).hypot(self.end.1 - self.start.1)
    }
}

pub(super) struct Measurement {
    layer: glib::WeakRef<DrawingArea>,
    segment: Cell<Option<Segment>>,
}

impl Measurement {
    pub(super) fn new(area: &DrawingArea) -> Self {
        Self {
            layer: area.downgrade(),
            segment: Cell::new(None),
        }
    }

    fn redraw(&self) {
        if let Some(area) = self.layer.upgrade() {
            area.queue_draw();
        }
    }

    pub(super) fn begin(&self, viewer: &Viewer, index: usize, x: f64, y: f64) -> bool {
        let button = &viewer.page_grid.measure;
        if !button.is_active() {
            return false;
        }
        let Some(page) = placement(viewer, index) else {
            return false;
        };
        // Consume the tool once. The segment owns the rest of this gesture,
        // including release, even if the editor mode changes mid-drag.
        button.set_active(false);
        let start = endpoint(page, x, y);
        self.segment.set(Some(Segment { start, end: start }));
        self.redraw();
        true
    }

    pub(super) fn update(&self, viewer: &Viewer, index: usize, x: f64, y: f64) -> bool {
        let Some(mut segment) = self.segment.get() else {
            return false;
        };
        if let Some(page) = placement(viewer, index) {
            segment.end = endpoint(page, x, y);
            self.segment.set(Some(segment));
            self.redraw();
        }
        true
    }

    pub(super) fn finish(&self) -> bool {
        if self.segment.take().is_none() {
            return false;
        }
        self.redraw();
        true
    }

    pub(super) fn draw(
        &self,
        viewer: &Viewer,
        index: usize,
        cr: &cairo::Context,
        width: i32,
        height: i32,
    ) {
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
        cr.move_to(a.0, a.1);
        cr.line_to(b.0, b.1);
        let _ = cr.stroke();
        for (x, y) in [a, b] {
            cr.rectangle(x - 3.0, y - 3.0, 6.0, 6.0);
        }
        let _ = cr.fill();
        let label = format!("{} mm", coordinate_mm(segment.length()));
        let box_width = label.len() as f64 * 8.0 + 12.0;
        let x = (b.0 + 10.0).min(f64::from(width) - box_width).max(0.0);
        let y = (b.1 - 30.0).min(f64::from(height) - 22.0).max(0.0);
        cr.set_source_rgba(0.06, 0.15, 0.27, 0.95);
        cr.rectangle(x, y, box_width, 22.0);
        let _ = cr.fill();
        cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
        cr.set_font_size(12.0);
        cr.move_to(x + 6.0, y + 15.0);
        let _ = cr.show_text(&label);
        let _ = cr.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::content_edit::test_support::Fixture;
    use pdf_render::PageRotation;

    #[test]
    fn zoomed_drag_stops_at_page_edges() {
        let page = PagePlacement::upright(300.0, 400.0, 2.0);
        let segment = Segment {
            start: endpoint(page, -20.0, 0.0),
            end: endpoint(page, 800.0, 900.0),
        };
        assert_eq!(segment.length(), 500.0);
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
        let (x, y) = fixture.on_screen((80.0, 140.0));
        assert!(tool.update(viewer, 0, x, y));
        let length = tool.segment.get().unwrap().length();
        assert!((length - 50.0).abs() < 0.01);
        assert_eq!(coordinate_mm(length), "17.6");
        assert!(tool.finish());
        assert!(!tool.update(viewer, 0, x, y));
        assert!(!tool.begin(viewer, 0, x, y));
        assert!(!tool.finish());
    }
}

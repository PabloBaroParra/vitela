//! A page grid with optional snapping for content, annotations and fields. Like the rulers, each
//! displayed page starts at its own top-left corner, including after rotation.

use std::{
    cell::{Cell, RefCell},
    ops::Deref,
    rc::Rc,
};

use gtk::prelude::*;
use gtk::{cairo, Box as GtkBox, CheckButton, Label, MenuButton, Orientation, Popover, SpinButton};
use pdf_document::Rect;
use pdf_render::{place_point, PagePlacement, PageRotation};

use super::i18n::{fixed, tr, tr_args};
use super::measure_unit::MeasureUnit;
use super::rulers::POINTS_PER_MM;
use super::state::{AnnotationDragMode, DocumentSession, Viewer};

type Point = (f64, f64);

/// One drag update, not document state: only an actual edge match produces a
/// guide, and the painted pointer must still belong to that active drag.
#[derive(Clone, Copy)]
pub(crate) struct EdgeGuide {
    pub(crate) page_index: usize,
    pub(crate) pointer: Point,
    pub(crate) x: Option<f64>,
    pub(crate) y: Option<f64>,
}

/// Choose the axis from raw travel, then restore the fixed coordinate.
/// Snapping first could otherwise change the axis or pull an off-grid item sideways.
pub(crate) fn lock_axis(origin: Point, raw: Point, adjusted: Point) -> Point {
    if (raw.0 - origin.0).abs() >= (raw.1 - origin.1).abs() {
        (adjusted.0, origin.1)
    } else {
        (origin.0, adjusted.1)
    }
}

/// How near an edge or guide pulls a dragged object, in screen pixels, so
/// the reach does not change with zoom.
pub(crate) const SNAP_REACH_PX: f64 = 8.0;

/// The closest alignment found on one PDF axis: the travel to add, and the
/// edge or guide it lands on.
#[derive(Clone, Copy)]
pub(crate) struct EdgeMatch {
    pub(crate) correction: f64,
    pub(crate) edge: f64,
}

/// Keeps in `best` the smallest correction, within `tolerance`, that brings
/// one of `moving` onto `fixed`.
pub(crate) fn nearest(best: &mut Option<EdgeMatch>, moving: &[f64], fixed: f64, tolerance: f64) {
    for start in moving {
        let correction = fixed - start;
        if correction.abs() <= tolerance
            && best.is_none_or(|previous| correction.abs() < previous.correction.abs())
        {
            *best = Some(EdgeMatch {
                correction,
                edge: fixed,
            });
        }
    }
}

/// Lets ruler guides compete for `best` on each PDF axis: the moved box's
/// edges and centre align to them.
pub(crate) fn add_guides(
    best: &mut [Option<EdgeMatch>; 2],
    lines: &super::guides::SnapLines,
    bounds: Rect,
    delta: Point,
    tolerance: f64,
) {
    let spans = [
        (bounds.x + delta.0, bounds.width),
        (bounds.y + delta.1, bounds.height),
    ];
    for ((best, lines), (start, size)) in best.iter_mut().zip(lines).zip(spans) {
        for line in lines {
            nearest(
                best,
                &[start, start + size / 2.0, start + size],
                *line,
                tolerance,
            );
        }
    }
}

/// Shared by form and annotation drags: the grid when `step` is set, then a
/// nearby guide on each axis. A small wobble must not move an off-grid
/// object when the user only meant to select it.
pub(crate) fn snap_drag(
    page: PagePlacement,
    mode: AnnotationDragMode,
    bounds: Rect,
    origin: Point,
    point: Point,
    step: Option<f64>,
    guides: &super::guides::SnapLines,
) -> Point {
    const SNAP_THRESHOLD_PX: f64 = 4.0;
    let delta = (point.0 - origin.0, point.1 - origin.1);
    if delta.0.abs().max(delta.1.abs()) * page.scale < SNAP_THRESHOLD_PX {
        return origin;
    }
    // A resize follows the pointer, so align just that point.
    let (base, bounds, travel) = match mode {
        AnnotationDragMode::Resize(_) => (
            point,
            Rect {
                x: point.0,
                y: point.1,
                width: 0.0,
                height: 0.0,
            },
            (0.0, 0.0),
        ),
        AnnotationDragMode::Move => (origin, bounds, delta),
    };
    let (dx, dy) = step.map_or(travel, |step| translation(page, bounds, travel, step));
    let mut matched = [None, None];
    add_guides(
        &mut matched,
        guides,
        bounds,
        travel,
        SNAP_REACH_PX / page.scale,
    );
    let [x, y] = matched;
    (
        base.0 + x.map_or(dx, |m| travel.0 + m.correction),
        base.1 + y.map_or(dy, |m| travel.1 + m.correction),
    )
}

pub(crate) fn snap_point(page: PagePlacement, point: Point, step: f64) -> Point {
    let bounds = Rect {
        x: point.0,
        y: point.1,
        width: 0.0,
        height: 0.0,
    };
    let (dx, dy) = translation(page, bounds, (0.0, 0.0), step);
    (point.0 + dx, point.1 + dy)
}

pub(crate) fn translation(page: PagePlacement, bounds: Rect, delta: Point, step: f64) -> Point {
    // The displayed top-left is a corner of the visible page. On each PDF
    // axis it is either the low edge or the far one. A quarter turn swaps
    // axes, but both use the same step.
    let visible = page.visible();
    let from_right = matches!(
        page.rotation,
        PageRotation::Clockwise180 | PageRotation::Clockwise270
    );
    let from_top = matches!(
        page.rotation,
        PageRotation::None | PageRotation::Clockwise270
    );
    let axis = |from_far: bool, start: f64, size: f64, travel: f64, (low, high): Point| {
        let extent = high - low;
        let (sign, near) = if from_far {
            (-1.0, high - start - size)
        } else {
            (1.0, start - low)
        };
        let target = near + sign * travel;
        let mut snapped = (target / step).round() * step;
        // Never push an otherwise fully visible object past the page edge.
        if (0.0..=extent - size).contains(&target) {
            snapped = snapped.min(((extent - size) / step).floor() * step);
        }
        sign * (snapped - near)
    };
    (
        axis(
            from_right,
            bounds.x,
            bounds.width,
            delta.0,
            (visible.left, visible.right),
        ),
        axis(
            from_top,
            bounds.y,
            bounds.height,
            delta.1,
            (visible.bottom, visible.top),
        ),
    )
}

/// A length field shown in the chosen unit but kept in millimetres, so
/// switching units back and forth never drifts the stored value.
pub(crate) struct UnitSpin {
    spin: SpinButton,
    mm: Rc<Cell<f64>>,
    unit: Rc<Cell<MeasureUnit>>,
    syncing: Rc<Cell<bool>>,
    range_mm: (f64, f64),
    /// Decimals whatever the unit; otherwise [`MeasureUnit::input_digits`].
    digits: Option<u32>,
}

impl Deref for UnitSpin {
    type Target = SpinButton;

    fn deref(&self) -> &SpinButton {
        &self.spin
    }
}

impl UnitSpin {
    fn new(range_mm: (f64, f64), mm: f64, digits: Option<u32>) -> Self {
        let field = Self {
            spin: SpinButton::with_range(range_mm.0, range_mm.1, 1.0),
            mm: Rc::new(Cell::new(mm)),
            unit: Rc::default(),
            syncing: Rc::default(),
            range_mm,
            digits,
        };
        field.spin.set_numeric(true);
        field.show(MeasureUnit::Mm);
        let (stored, unit, syncing) = (field.mm.clone(), field.unit.clone(), field.syncing.clone());
        field.spin.connect_value_changed(move |spin| {
            let unit = unit.get();
            // Committing the shown text must not round what is stored.
            let digits = spin.digits() as i32;
            let shown = |value: f64| (value * 10_f64.powi(digits)).round();
            if !syncing.get() && shown(spin.value()) != shown(unit.of_mm(stored.get())) {
                stored.set(unit.to_mm(spin.value()));
            }
        });
        field
    }

    pub(crate) fn mm(&self) -> f64 {
        self.mm.get()
    }

    fn show(&self, unit: MeasureUnit) {
        self.syncing.set(true);
        self.unit.set(unit);
        let digits = self.digits.unwrap_or(unit.input_digits());
        let step = 10_f64.powi(-(digits as i32));
        self.spin.set_digits(digits);
        self.spin.set_increments(step, step * 10.0);
        self.spin
            .set_range(unit.of_mm(self.range_mm.0), unit.of_mm(self.range_mm.1));
        self.spin.set_value(unit.of_mm(self.mm.get()));
        self.syncing.set(false);
    }
}

pub(crate) struct PageGrid {
    pub(crate) menu: MenuButton,
    pub(crate) show: CheckButton,
    pub(crate) snap: CheckButton,
    pub(crate) edges: CheckButton,
    pub(crate) spacing_overlay: CheckButton,
    pub(crate) measure: CheckButton,
    pub(crate) measure_area: CheckButton,
    pub(crate) measure_polygon: CheckButton,
    pub(crate) measure_angle: CheckButton,
    pub(crate) calibrate: CheckButton,
    pub(crate) reference: UnitSpin,
    pub(crate) reset_scale: gtk::Button,
    pub(crate) vertices: super::selection::Vertices,
    pub(crate) guide: RefCell<Option<EdgeGuide>>,
    pub(crate) spacing: UnitSpin,
    pub(crate) spacing_label: Label,
    pub(crate) units: [CheckButton; 4],
    center: CheckButton,
    pub(crate) margins: CheckButton,
    pub(crate) inset: UnitSpin,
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
        let edges = CheckButton::with_label(&tr("editor-edge-snap"));
        content.append(&edges);
        let spacing_overlay = CheckButton::with_label(&tr("editor-spacing-overlay"));
        content.append(&spacing_overlay);
        let row = GtkBox::new(Orientation::Horizontal, 10);
        let spacing_label = Label::new(None);
        row.append(&spacing_label);
        let spacing = UnitSpin::new((1.0, 100.0), 10.0, None);
        row.append(&*spacing);
        content.append(&row);
        let center = CheckButton::with_label(&tr("editor-page-center"));
        content.append(&center);
        let margin_row = GtkBox::new(Orientation::Horizontal, 10);
        let margins = CheckButton::new();
        let inset = UnitSpin::new((1.0, 100.0), 10.0, None);
        margins
            .bind_property("active", &*inset, "sensitive")
            .sync_create()
            .build();
        margin_row.append(&margins);
        margin_row.append(&*inset);
        content.append(&margin_row);
        let measure = CheckButton::with_label(&tr("editor-measure-distance"));
        let measure_area = CheckButton::with_label(&tr("editor-measure-area"));
        let measure_polygon = CheckButton::with_label(&tr("editor-measure-polygon"));
        let measure_angle = CheckButton::with_label(&tr("editor-measure-angle"));
        // Unlike radio buttons, each tool can be disarmed before drawing.
        let calibrate = CheckButton::new();
        let reference = UnitSpin::new((0.01, 100_000_000.0), 100.0, Some(2));
        let reset_scale = gtk::Button::with_label(&tr("editor-scale-reset"));
        let tools = [
            &measure,
            &measure_area,
            &measure_polygon,
            &measure_angle,
            &calibrate,
        ];
        for tool in [&measure, &measure_area, &measure_polygon, &measure_angle] {
            content.append(tool);
        }
        let row = GtkBox::new(Orientation::Horizontal, 10);
        row.append(&*reference);
        row.append(&calibrate);
        content.append(&row);
        content.append(&reset_scale);
        // Radio buttons: one group, reached by Tab and the arrow keys.
        content.append(&Label::new(Some(&tr("editor-unit"))));
        let units = MeasureUnit::ALL.map(|unit| CheckButton::with_label(&tr(unit.message())));
        for unit in &units {
            if unit != &units[0] {
                unit.set_group(Some(&units[0]));
            }
            content.append(unit);
        }
        units[0].set_active(true);
        for tool in tools {
            let weak = popover.downgrade();
            let buttons = tools.map(|item| item.downgrade());
            tool.connect_toggled(move |button| {
                if button.is_active() {
                    for other in buttons.iter().filter_map(|item| item.upgrade()) {
                        if &other != button {
                            other.set_active(false);
                        }
                    }
                    if let Some(menu) = weak.upgrade() {
                        menu.popdown();
                    }
                }
            });
        }
        popover.set_child(Some(&content));
        menu.set_popover(Some(&popover));
        let grid = Rc::new(Self {
            menu,
            show,
            snap,
            edges,
            spacing_overlay,
            measure,
            measure_area,
            measure_polygon,
            measure_angle,
            calibrate,
            reference,
            reset_scale,
            vertices: Default::default(),
            guide: RefCell::new(None),
            spacing,
            spacing_label,
            units,
            center,
            margins,
            inset,
        });
        grid.relabel();
        grid
    }

    /// The unit lengths are shown in: the checked radio button.
    pub(crate) fn unit(&self) -> MeasureUnit {
        MeasureUnit::ALL
            .into_iter()
            .zip(&self.units)
            .find_map(|(unit, button)| button.is_active().then_some(unit))
            .unwrap_or_default()
    }

    pub(crate) fn set_unit(&self, unit: MeasureUnit) {
        if let Some(index) = MeasureUnit::ALL.iter().position(|item| *item == unit) {
            self.units[index].set_active(true);
        }
    }

    /// Shows every length field and its name in the current unit.
    fn relabel(&self) {
        let unit = self.unit();
        let symbol = [("unit", unit.symbol().into())];
        for (field, name) in [
            (&self.spacing, tr_args("editor-grid-spacing", &symbol)),
            (&self.inset, tr_args("editor-page-margin", &symbol)),
            (&self.reference, tr_args("editor-calibrate", &symbol)),
        ] {
            field.show(unit);
            field.update_property(&[gtk::accessible::Property::Label(&name)]);
        }
        self.spacing_label
            .set_text(&tr_args("editor-grid-spacing", &symbol));
        self.margins
            .set_label(Some(&tr_args("editor-page-margin", &symbol)));
        self.calibrate
            .set_label(Some(&tr_args("editor-calibrate", &symbol)));
    }

    /// The grid menu's label while the grid is shown.
    fn spacing_text(&self) -> String {
        let unit = self.unit();
        let digits = unit.input_digits() as usize;
        tr_args(
            "editor-grid-enabled",
            &[
                (
                    "spacing",
                    fixed(unit.of_mm(self.spacing.mm()), digits).into(),
                ),
                ("unit", unit.symbol().into()),
            ],
        )
    }

    pub(crate) fn vertex_tool_active(&self) -> bool {
        self.measure_polygon.is_active() || self.measure_angle.is_active()
    }

    pub(crate) fn clear_vertex_tool(&self) {
        self.measure_polygon.set_active(false);
        self.measure_angle.set_active(false);
    }

    fn spacing_points(&self) -> Option<f64> {
        self.show
            .is_active()
            .then(|| self.spacing.mm() * POINTS_PER_MM)
    }

    pub(crate) fn snap_interval(&self) -> Option<f64> {
        self.spacing_points().filter(|_| self.snap.is_active())
    }

    pub(crate) fn draw_guide(
        &self,
        cr: &cairo::Context,
        session: &DocumentSession,
        index: usize,
        page: PagePlacement,
    ) {
        let Some(guide) = *self.guide.borrow() else {
            return;
        };
        let current = session
            .image_drag
            .as_ref()
            .filter(|drag| drag.page_index == index)
            .map(|drag| drag.current)
            .or_else(|| {
                session
                    .path_drag
                    .as_ref()
                    .filter(|drag| drag.page_index == index)
                    .map(|drag| drag.current)
            })
            .or_else(|| {
                crate::app::content_edit::multi::moving(session)
                    .filter(|moving| moving.page_index == index)
                    .map(|moving| moving.current)
            })
            .or_else(|| {
                session
                    .text_drag
                    .as_ref()
                    .filter(|drag| drag.page_index == index && drag.refusal.is_none())
                    .map(|drag| drag.current)
            });
        if guide.page_index != index || current != Some(guide.pointer) {
            return;
        }
        let visible = page.visible();
        if cr.save().is_err() {
            return;
        }
        cr.set_source_rgba(0.10, 0.53, 0.73, 0.85);
        cr.set_line_width(1.0);
        cr.set_dash(&[4.0, 3.0], 0.0);
        for (start, end) in [
            guide.x.map(|x| ((x, visible.bottom), (x, visible.top))),
            guide.y.map(|y| ((visible.left, y), (visible.right, y))),
        ]
        .into_iter()
        .flatten()
        {
            let a = place_point(start, page);
            let b = place_point(end, page);
            cr.move_to(a.0, a.1);
            cr.line_to(b.0, b.1);
        }
        let _ = cr.stroke();
        let _ = cr.restore();
    }

    fn overlay_lines(&self, page: PagePlacement) -> Vec<(Point, Point)> {
        // Placement already includes the page turn. Clipping must not shift the center.
        let w = f64::from(page.width_pt) * page.scale;
        let h = f64::from(page.height_pt) * page.scale;
        let mut lines = Vec::with_capacity(6);
        if self.center.is_active() {
            lines.push(((w / 2.0, 0.0), (w / 2.0, h)));
            lines.push(((0.0, h / 2.0), (w, h / 2.0)));
        }
        let m = self.inset.mm() * POINTS_PER_MM * page.scale;
        if self.margins.is_active() && 2.0 * m < w.min(h) {
            let (r, b) = (w - m, h - m);
            lines.extend([
                ((m, m), (r, m)),
                ((r, m), (r, b)),
                ((r, b), (m, b)),
                ((m, b), (m, m)),
            ]);
        }
        lines
    }

    pub(crate) fn draw_overlays(&self, cr: &cairo::Context, page: &super::state::PageSlot) {
        if !self.center.is_active() && !self.margins.is_active() {
            return;
        }
        if cr.save().is_err() {
            return;
        }
        cr.set_source_rgba(0.47, 0.25, 0.75, 0.78);
        cr.set_line_width(1.0);
        cr.set_dash(&[6.0, 4.0], 0.0);
        for ((x, y), (end_x, end_y)) in self.overlay_lines(page.placement()) {
            cr.move_to(x, y);
            cr.line_to(end_x, end_y);
        }
        let _ = cr.stroke();
        let _ = cr.restore();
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
    grid.menu.connect_visible_notify({
        let weak = weak.clone();
        move |menu| {
            if !menu.is_visible() {
                if let Some(grid) = weak.upgrade() {
                    grid.measure.set_active(false);
                    grid.measure_area.set_active(false);
                    grid.clear_vertex_tool();
                    grid.calibrate.set_active(false);
                }
            }
        }
    });
    grid.reset_scale.connect_clicked({
        let state = Rc::downgrade(&viewer.state);
        let weak = weak.clone();
        move |_| {
            if let Some(state) = state.upgrade() {
                if let Some(session) = &mut state.borrow_mut().session {
                    session.drawing_scale = 1.0;
                }
            }
            if let Some(grid) = weak.upgrade() {
                grid.calibrate.set_active(false);
                grid.clear_vertex_tool();
            }
        }
    });
    for tool in [
        &grid.measure,
        &grid.measure_area,
        &grid.measure_polygon,
        &grid.measure_angle,
        &grid.calibrate,
    ] {
        let weak = weak.clone();
        tool.connect_toggled(move |_| {
            if let Some(grid) = weak.upgrade() {
                grid.vertices.clear();
                if grid.measure.is_active()
                    || grid.measure_area.is_active()
                    || grid.vertex_tool_active()
                    || grid.calibrate.is_active()
                {
                    grid.menu.add_css_class("suggested-action");
                } else {
                    grid.menu.remove_css_class("suggested-action");
                }
            }
        });
    }
    let state = Rc::downgrade(&viewer.state);
    let update = move || {
        let Some(grid) = weak.upgrade() else { return };
        let label = if grid.show.is_active() {
            grid.spacing_text()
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
    for toggle in [
        &grid.show,
        &grid.spacing_overlay,
        &grid.center,
        &grid.margins,
    ] {
        let update = update.clone();
        toggle.connect_toggled(move |_| update());
    }
    grid.inset.connect_value_changed({
        let update = update.clone();
        move |_| update()
    });
    grid.spacing.connect_value_changed({
        let update = update.clone();
        move |_| update()
    });
    for button in &grid.units {
        let viewer = viewer.clone();
        let update = update.clone();
        button.connect_toggled(move |button| {
            if !button.is_active() {
                return;
            }
            let grid = &viewer.page_grid;
            grid.relabel();
            update();
            viewer.rulers.set_unit(grid.unit());
            super::render::relabel_page_dimensions(&viewer);
            super::content_edit::inspector::refresh(&viewer);
            super::session_state::measure_unit_changed(&viewer);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guide_pulls_the_nearest_edge_or_centre_and_beats_the_grid() {
        let page = PagePlacement::upright(600.0, 800.0, 2.0);
        let bounds = Rect {
            x: 100.0,
            y: 200.0,
            width: 40.0,
            height: 20.0,
        };
        // x: the centre lands 3 pt short of 153; y: no guide within 4 pt.
        let lines = [vec![153.0, 400.0], vec![250.0]];
        let moved = snap_drag(
            page,
            AnnotationDragMode::Move,
            bounds,
            (0.0, 0.0),
            (30.0, 20.0),
            None,
            &lines,
        );
        assert_eq!(moved, (33.0, 20.0));
        let mut best = [None, None];
        add_guides(&mut best, &lines, bounds, (30.0, 26.0), 4.0);
        assert_eq!(best[0].map(|m| (m.correction, m.edge)), Some((3.0, 153.0)));
        // The bottom edge, 246, is within reach of 250.
        assert_eq!(best[1].map(|m| (m.correction, m.edge)), Some((4.0, 250.0)));
        // A guide outranks the grid on its axis only.
        let step = 10.0;
        let grid = snap_drag(
            page,
            AnnotationDragMode::Move,
            bounds,
            (0.0, 0.0),
            (30.0, 23.0),
            Some(step),
            &lines,
        );
        assert_eq!(grid, (33.0, 20.0));
        // A resize aligns the pointer itself.
        let resized = snap_drag(
            page,
            AnnotationDragMode::Resize(crate::app::state::Corner::TopRight),
            bounds,
            (140.0, 220.0),
            (151.0, 247.0),
            None,
            &lines,
        );
        assert_eq!(resized, (153.0, 250.0));
        // The reach is in screen pixels: zoomed in, 3 pt is out of it.
        let near = PagePlacement::upright(600.0, 800.0, 4.0);
        let free = snap_drag(
            near,
            AnnotationDragMode::Move,
            bounds,
            (0.0, 0.0),
            (30.0, 20.0),
            None,
            &lines,
        );
        assert_eq!(free, (30.0, 20.0));
    }

    #[gtk::test]
    fn gtk_ui_page_guides_follow_displayed_size_without_enabling_grid_snap() {
        let grid = PageGrid::build();
        let page = PagePlacement {
            width_pt: 600.0,
            height_pt: 400.0,
            rotation: pdf_render::PageRotation::Clockwise90,
            scale: 1.5,
            origin_x_pt: 0.0,
            origin_y_pt: 0.0,
        };
        assert!(grid.overlay_lines(page).is_empty());
        assert!(!grid.inset.is_sensitive());
        grid.center.set_active(true);
        let axes = [
            ((450.0, 0.0), (450.0, 600.0)),
            ((0.0, 300.0), (900.0, 300.0)),
        ];
        assert_eq!(grid.overlay_lines(page), axes);
        grid.margins.set_active(true);
        assert!(grid.inset.is_sensitive());
        grid.inset.set_value(25.0);
        let m = 25.0 * POINTS_PER_MM * 1.5;
        let lines = grid.overlay_lines(page);
        assert_eq!(lines.len(), 6);
        assert_eq!(lines[3], ((900.0 - m, m), (900.0 - m, 600.0 - m)));
        grid.center.set_active(false);
        assert_eq!(grid.overlay_lines(page), &lines[2..]);
        assert_eq!(grid.snap_interval(), None);
        grid.inset.set_value(100.0);
        assert!(grid.overlay_lines(page).is_empty());
        grid.center.set_active(true);
        assert_eq!(grid.overlay_lines(page), axes);
    }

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

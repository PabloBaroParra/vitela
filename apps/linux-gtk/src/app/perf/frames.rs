//! Per-frame timing of one widget's window: how long since the last frame,
//! and how much of this one went to layout and to paint (snapshot plus the
//! renderer). Reported as `<name>.frame`, one line per frame, while
//! `active` says the widget is the thing being measured.
//!
//! Read off the window's `GdkFrameClock`. GTK's own handlers for its
//! `layout` and `paint` phases are connected when the surface is created;
//! these are connected when the widget is first mapped, which is later, so
//! they run after GTK's in each phase. That makes the stamp taken at the end
//! of `update` the start of layout, the one at the end of `layout` the end
//! of it, and the one at the end of `paint` the end of the snapshot and its
//! render.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gtk::prelude::*;

use super::line::format_line;

#[derive(Default)]
struct Stamps {
    previous_frame: Cell<Option<Instant>>,
    frame: Cell<Option<Instant>>,
    layout_start: Cell<Option<Instant>>,
    layout_end: Cell<Option<Instant>>,
}

/// Starts reporting `<name>.frame` for `widget`'s window. Does nothing when
/// the traces are off, so it costs nothing to call unconditionally.
pub(crate) fn watch(
    widget: &impl IsA<gtk::Widget>,
    name: &'static str,
    active: impl Fn() -> bool + 'static,
) {
    if !super::enabled() {
        return;
    }
    let connected = Rc::new(Cell::new(false));
    let active: Rc<dyn Fn() -> bool> = Rc::new(active);
    widget.connect_map(move |widget| {
        if connected.replace(true) {
            return;
        }
        let Some(clock) = widget.frame_clock() else {
            connected.set(false);
            return;
        };
        connect(&clock, name, Rc::clone(&active));
    });
}

fn connect(clock: &gtk::gdk::FrameClock, name: &'static str, active: Rc<dyn Fn() -> bool>) {
    let stamps = Rc::new(Stamps::default());
    clock.connect_before_paint({
        let stamps = Rc::clone(&stamps);
        move |_| {
            let now = Instant::now();
            stamps.previous_frame.set(stamps.frame.replace(Some(now)));
            stamps.layout_start.set(None);
            stamps.layout_end.set(None);
        }
    });
    clock.connect_update({
        let stamps = Rc::clone(&stamps);
        move |_| stamps.layout_start.set(Some(Instant::now()))
    });
    clock.connect_layout({
        let stamps = Rc::clone(&stamps);
        move |_| stamps.layout_end.set(Some(Instant::now()))
    });
    clock.connect_paint(move |_| {
        if !active() {
            return;
        }
        let end = Instant::now();
        let (Some(frame), Some(layout_start), Some(layout_end)) = (
            stamps.frame.get(),
            stamps.layout_start.get(),
            stamps.layout_end.get(),
        ) else {
            return;
        };
        let interval = stamps
            .previous_frame
            .get()
            .map_or(std::time::Duration::ZERO, |previous| frame - previous);
        let line = format_line(
            name,
            interval,
            &[
                ("layout", ms(layout_end - layout_start)),
                ("paint", ms(end - layout_end)),
                ("busy", ms(end - frame)),
            ],
        );
        super::emit(&line);
    });
}

fn ms(duration: std::time::Duration) -> super::line::Value {
    (duration.as_secs_f64() * 1000.0).into()
}

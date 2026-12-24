//! The padlock on the frame of a locked selection: the shape says it, not a
//! colour alone.
//!
//! Drawn dark on a white plate of its own, so it reads on any page content.
//! The page is white in both themes, and so is the plate.

use gtk::cairo;
use pdf_document::Rect;
use pdf_render::{place_rect, TextRect};

use super::is_locked;
use crate::app::content_edit::{clipboard, multi};
use crate::app::state::{DocumentSession, PageSlot};

/// The plate's side, in device pixels.
const PLATE_PX: f64 = 16.0;
const PLATE_RADIUS_PX: f64 = 4.0;
const INK_RGB: (f64, f64, f64) = (0.08, 0.20, 0.50);

/// Draws the padlock at the top right corner of what is selected on `page`,
/// if it is locked.
pub(crate) fn draw_on_selection(
    context: &cairo::Context,
    page: &PageSlot,
    session: &DocumentSession,
    page_index: usize,
) {
    // Asked at every redraw, and most pages have nothing locked.
    if !session.content_tracked.has_locks() {
        return;
    }
    let Some((_, held)) = clipboard::current_selection(session)
        .filter(|(on, held)| *on == page_index && is_locked(session, held))
    else {
        return;
    };
    let Some(bbox) = multi::union(&held) else {
        return;
    };
    let placed = |rect: Rect| {
        place_rect(
            TextRect {
                x_pt: rect.x as f32,
                y_pt: rect.y as f32,
                width_pt: rect.width as f32,
                height_pt: rect.height as f32,
            },
            page.placement(),
        )
    };
    let frame = placed(bbox);
    let scale = page.budget.factor;
    let layer = (
        f64::from(page.width_pt) * scale,
        f64::from(page.height_pt) * scale,
    );
    draw(context, (frame.left + frame.width, frame.top), layer);
}

/// Draws the padlock centred on `corner`, kept whole on a layer of size
/// `layer`.
pub(crate) fn draw(context: &cairo::Context, corner: (f64, f64), layer: (f64, f64)) {
    let kept = |at: f64, size: f64| {
        (at - PLATE_PX / 2.0)
            .min(size - PLATE_PX - 1.0)
            .max(1.0)
            .round()
    };
    if context.save().is_err() {
        return;
    }
    context.translate(kept(corner.0, layer.0), kept(corner.1, layer.1));
    context.set_dash(&[], 0.0);
    context.new_path();

    let (low, high) = (PLATE_RADIUS_PX, PLATE_PX - PLATE_RADIUS_PX);
    let quarter = std::f64::consts::FRAC_PI_2;
    for (turn, (x, y)) in [(high, low), (high, high), (low, high), (low, low)]
        .into_iter()
        .enumerate()
    {
        let from = quarter * (turn as f64 - 1.0);
        context.arc(x, y, PLATE_RADIUS_PX, from, from + quarter);
    }
    context.close_path();
    context.set_source_rgb(1.0, 1.0, 1.0);
    let _ = context.fill_preserve();
    let (red, green, blue) = INK_RGB;
    context.set_source_rgb(red, green, blue);
    context.set_line_width(1.0);
    let _ = context.stroke();

    // The shackle, then the body over its feet.
    context.set_line_width(1.6);
    context.move_to(5.6, 8.0);
    context.arc(8.0, 5.8, 2.4, std::f64::consts::PI, 0.0);
    context.line_to(10.4, 8.0);
    let _ = context.stroke();
    context.rectangle(4.0, 7.5, 8.0, 5.5);
    let _ = context.fill();
    let _ = context.restore();
}

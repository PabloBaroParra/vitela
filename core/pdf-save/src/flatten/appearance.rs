//! Appearance streams for the annotations that arrive without one.
//!
//! Most of what Vitela itself writes — highlights, underlines, strike-outs,
//! ink, shapes, notes — has no `/AP`: the writer leaves drawing to the viewer
//! (`crate::annotations`), and pdfium generates the look on the fly. A flatten
//! that only baked existing `/AP` streams would therefore flatten almost
//! nothing the user drew. This module builds the missing stream from the
//! annotation's own keys (`/C`, `/IC`, `/CA`, `/BS`/`/Border`, `/QuadPoints`,
//! `/InkList`, `/L`, `/Vertices`), for the subtypes [`generates`] names.
//!
//! Every generated form uses the annotation's normalised `/Rect` as its
//! `/BBox` with no `/Matrix`, and draws in page coordinates. The placement
//! algorithm (PDF 32000-1 §12.5.5) then maps the form onto that same rect
//! with the identity, so nothing here needs to know about it.

use lopdf::{dictionary, Dictionary, Object, Stream};

mod style;

use style::Style;

use super::geometry::{num, numbers, Bounds};

/// The subtypes this module can draw from their dictionary alone.
pub(super) fn generates(subtype: &[u8]) -> bool {
    matches!(
        subtype,
        b"Highlight"
            | b"Underline"
            | b"StrikeOut"
            | b"Squiggly"
            | b"Square"
            | b"Circle"
            | b"Line"
            | b"Ink"
            | b"Polygon"
            | b"PolyLine"
            | b"Text"
    )
}

/// A Form XObject drawing `annot`, or `None` when its subtype is not one
/// [`generates`] covers or the keys it needs are missing or malformed.
pub(super) fn generate(subtype: &[u8], annot: &Dictionary, rect: Bounds) -> Option<Stream> {
    let style = Style::of(annot, subtype);
    let mut ops = String::new();
    let drawn = match subtype {
        b"Highlight" => highlight(&mut ops, annot, rect, &style),
        b"Underline" | b"StrikeOut" | b"Squiggly" => {
            text_line(&mut ops, subtype, annot, rect, &style)
        }
        b"Square" => square(&mut ops, rect, &style),
        b"Circle" => circle(&mut ops, rect, &style),
        b"Line" => line(&mut ops, annot, &style),
        b"Ink" => ink(&mut ops, annot, &style),
        b"Polygon" | b"PolyLine" => poly(&mut ops, subtype == b"Polygon", annot, &style),
        b"Text" => note_icon(&mut ops, rect, &style),
        _ => false,
    };
    if !drawn || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return None;
    }

    let mut resources = Dictionary::new();
    if let Some(state) = style.graphics_state(subtype) {
        resources.set("ExtGState", dictionary! { "GS0" => state });
        ops.insert_str(0, "/GS0 gs\n");
    }
    let dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Form",
        "BBox" => vec![
            Object::Real(rect.x0 as f32),
            Object::Real(rect.y0 as f32),
            Object::Real(rect.x1 as f32),
            Object::Real(rect.y1 as f32),
        ],
        "Resources" => resources,
    };
    Some(Stream::new(dict, format!("q\n{ops}Q\n").into_bytes()))
}

/// `/QuadPoints` in groups of four corners, or the rect as one quad when the
/// key is missing. Each quad is `[top-left, top-right, bottom-left,
/// bottom-right]`, the order Acrobat and `crate::annotations` both write.
fn quads(annot: &Dictionary, rect: Bounds) -> Vec<[(f64, f64); 4]> {
    let points = annot
        .get(b"QuadPoints")
        .ok()
        .and_then(numbers)
        .unwrap_or_default();
    let quads: Vec<[(f64, f64); 4]> = points
        .as_chunks::<8>()
        .0
        .iter()
        .map(|q| [(q[0], q[1]), (q[2], q[3]), (q[4], q[5]), (q[6], q[7])])
        .collect();
    if !quads.is_empty() {
        return quads;
    }
    vec![[
        (rect.x0, rect.y1),
        (rect.x1, rect.y1),
        (rect.x0, rect.y0),
        (rect.x1, rect.y0),
    ]]
}

fn highlight(ops: &mut String, annot: &Dictionary, rect: Bounds, style: &Style) -> bool {
    let Some(fill) = &style.fill_from_stroke else {
        return false;
    };
    ops.push_str(&format!("{fill}\n"));
    for [tl, tr, bl, br] in quads(annot, rect) {
        ops.push_str(&format!(
            "{} {} m {} {} l {} {} l {} {} l h f\n",
            num(tl.0),
            num(tl.1),
            num(tr.0),
            num(tr.1),
            num(br.0),
            num(br.1),
            num(bl.0),
            num(bl.1)
        ));
    }
    true
}

/// Underline, strike-out and squiggly: one stroke per quad, as thick as a
/// sixteenth of the line height (never thinner than half a point).
fn text_line(
    ops: &mut String,
    subtype: &[u8],
    annot: &Dictionary,
    rect: Bounds,
    style: &Style,
) -> bool {
    let Some(stroke) = &style.stroke else {
        return false;
    };
    ops.push_str(&format!("{stroke}\n"));
    for [tl, tr, bl, br] in quads(annot, rect) {
        let height = (tl.1 - bl.1).abs();
        let width = (height / 16.0).max(0.5);
        ops.push_str(&format!("{} w\n", num(width)));
        match subtype {
            b"StrikeOut" => {
                let (y0, y1) = ((tl.1 + bl.1) / 2.0, (tr.1 + br.1) / 2.0);
                ops.push_str(&segment(bl.0, y0, br.0, y1));
            }
            b"Squiggly" => ops.push_str(&squiggle(bl, br, height / 8.0)),
            _ => ops.push_str(&segment(bl.0, bl.1 + width, br.0, br.1 + width)),
        }
    }
    true
}

fn segment(x0: f64, y0: f64, x1: f64, y1: f64) -> String {
    format!("{} {} m {} {} l S\n", num(x0), num(y0), num(x1), num(y1))
}

/// The most turns of one squiggle; a line of text has some hundreds. Its ends
/// come from the file, so a wider one gets longer turns, not more of them.
const MAX_TURNS: f64 = 1_000.0;

fn squiggle(from: (f64, f64), to: (f64, f64), amplitude: f64) -> String {
    let step = (amplitude * 2.0).max(1.0).max((to.0 - from.0) / MAX_TURNS);
    let mut path = format!("{} {} m", num(from.0), num(from.1 + amplitude));
    let mut x = from.0;
    let mut up = false;
    while x < to.0 {
        x = (x + step).min(to.0);
        let y = if up { from.1 + amplitude * 2.0 } else { from.1 };
        path.push_str(&format!(" {} {} l", num(x), num(y)));
        up = !up;
    }
    path.push_str(" S\n");
    path
}

/// Draws the shape inset by half its stroke, so the stroke stays inside the
/// rect the way viewers draw it. Filled when the annotation has `/IC`.
fn shape(
    ops: &mut String,
    style: &Style,
    path: impl FnOnce(&mut String, Bounds),
    rect: Bounds,
) -> bool {
    let stroked = style.stroke_setup(ops);
    if let Some(interior) = &style.interior {
        ops.push_str(&format!("{interior}\n"));
    }
    let filled = style.interior.is_some();
    if !stroked && !filled {
        return false;
    }
    let inset = if stroked { style.width / 2.0 } else { 0.0 };
    path(ops, rect.inset(inset));
    ops.push_str(match (stroked, filled) {
        (true, true) => "B\n",
        (true, false) => "S\n",
        _ => "f\n",
    });
    true
}

fn square(ops: &mut String, rect: Bounds, style: &Style) -> bool {
    shape(
        ops,
        style,
        |ops, r| {
            ops.push_str(&format!(
                "{} {} {} {} re\n",
                num(r.x0),
                num(r.y0),
                num(r.width()),
                num(r.height())
            ));
        },
        rect,
    )
}

fn circle(ops: &mut String, rect: Bounds, style: &Style) -> bool {
    shape(ops, style, |ops, r| ops.push_str(&ellipse(r)), rect)
}

/// An ellipse inscribed in `r` as four Bézier quarter arcs.
fn ellipse(r: Bounds) -> String {
    const K: f64 = 0.552_284_75;
    let (cx, cy) = ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
    let (rx, ry) = (r.width() / 2.0, r.height() / 2.0);
    let (kx, ky) = (rx * K, ry * K);
    let mut path = format!("{} {} m\n", num(cx + rx), num(cy));
    for (c1, c2, end) in [
        ((cx + rx, cy + ky), (cx + kx, cy + ry), (cx, cy + ry)),
        ((cx - kx, cy + ry), (cx - rx, cy + ky), (cx - rx, cy)),
        ((cx - rx, cy - ky), (cx - kx, cy - ry), (cx, cy - ry)),
        ((cx + kx, cy - ry), (cx + rx, cy - ky), (cx + rx, cy)),
    ] {
        path.push_str(&format!(
            "{} {} {} {} {} {} c\n",
            num(c1.0),
            num(c1.1),
            num(c2.0),
            num(c2.1),
            num(end.0),
            num(end.1)
        ));
    }
    path
}

fn line(ops: &mut String, annot: &Dictionary, style: &Style) -> bool {
    let Some(points) = annot.get(b"L").ok().and_then(numbers) else {
        return false;
    };
    if points.len() != 4 || !style.stroke_setup(ops) {
        return false;
    }
    ops.push_str(&segment(points[0], points[1], points[2], points[3]));
    true
}

/// Every stroke of `/InkList`, with round caps and joins as pens draw.
fn ink(ops: &mut String, annot: &Dictionary, style: &Style) -> bool {
    let Ok(Object::Array(strokes)) = annot.get(b"InkList") else {
        return false;
    };
    let paths: Vec<String> = strokes
        .iter()
        .filter_map(numbers)
        .filter_map(|points| polyline(&points))
        .collect();
    if paths.is_empty() || !style.stroke_setup(ops) {
        return false;
    }
    ops.push_str("1 J 1 j\n");
    for path in paths {
        ops.push_str(&format!("{path} S\n"));
    }
    true
}

fn poly(ops: &mut String, closed: bool, annot: &Dictionary, style: &Style) -> bool {
    let Some(path) = annot
        .get(b"Vertices")
        .ok()
        .and_then(numbers)
        .and_then(|points| polyline(&points))
    else {
        return false;
    };
    let stroked = style.stroke_setup(ops);
    let filled = closed && style.interior.is_some();
    if let (true, Some(interior)) = (filled, &style.interior) {
        ops.push_str(&format!("{interior}\n"));
    }
    let paint = match (stroked, filled) {
        (true, true) => "b",
        (true, false) if closed => "s",
        (true, false) => "S",
        (false, true) => "h f",
        (false, false) => return false,
    };
    ops.push_str(&format!("{path} {paint}\n"));
    true
}

/// `x0 y0 m x1 y1 l …` for a flat list of coordinates, `None` below one
/// point.
fn polyline(points: &[f64]) -> Option<String> {
    let mut pairs = points.as_chunks::<2>().0.iter();
    let first = pairs.next()?;
    let mut path = format!("{} {} m", num(first[0]), num(first[1]));
    for pair in pairs {
        path.push_str(&format!(" {} {} l", num(pair[0]), num(pair[1])));
    }
    Some(path)
}

/// A sticky note: a filled square in the annotation's colour with a dark
/// outline and three text lines, at the top-left of its rect and at most
/// 20 points wide — the icon size viewers draw for `/Name /Note`.
fn note_icon(ops: &mut String, rect: Bounds, style: &Style) -> bool {
    let Some(fill) = &style.fill_from_stroke else {
        return false;
    };
    let size = rect.width().min(rect.height()).min(20.0);
    if size <= 2.0 {
        return false;
    }
    let (x, top) = (rect.x0, rect.y1);
    let y = top - size;
    ops.push_str(&format!(
        "{fill}\n0.25 G 0.75 w\n{} {} {} {} re B\n",
        num(x + 0.5),
        num(y + 0.5),
        num(size - 1.0),
        num(size - 1.0)
    ));
    for line in 1..=3 {
        let ly = top - size * f64::from(line) / 4.0;
        ops.push_str(&segment(x + size * 0.2, ly, x + size * 0.8, ly));
    }
    true
}

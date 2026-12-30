//! Where a box can be painted behind a run without hiding anything the page
//! shows ([`place_beneath`]).
//!
//! What the page paints before the run and in the box is either its backdrop
//! or its ink. A backdrop is a fill or a picture that surely covers what it
//! seems to: an upright rectangle, opaque, clipped by rectangles only. The box
//! goes over the last one behind it and under all ink painted since. Whatever
//! cannot be told to be a backdrop is ink, so in doubt the box goes under it,
//! or is refused where it would not be seen there.

use std::borrow::Cow;
use std::collections::HashSet;

use lopdf::{Dictionary, Document, Object, ObjectId};
use pdf_document::{PathPaint, Rect};

use super::{exact_operator, painted_at, rectangle, relative, replay, touches, PageClips};
use crate::edit::scope_resources;
use crate::error::EditError;
use crate::parse::interpreter::LocatedContent;
use crate::parse::path::{is_flat, rewrite, LocatedPath, PathSegment};
use crate::parse::{
    dereference, form_stream, tokenize, FormStep, LocatedImage, LocatedTextRun, Matrix, Operand,
};
use crate::restyle::background::text_space_box;
use crate::restyle::BackgroundRefusal;
use crate::style::PaintState;

/// How much of the box is over its backdrop. Not all: a browser's highlight
/// is a little lower than the box.
const BACKDROP: f64 = 0.9;

/// How much of the box what is painted over it may cover.
const HIDDEN: f64 = 0.5;

/// The alpha letters are seen from: less makes black on white under 13 levels
/// of 255, and a scan's hidden text may be a little over zero.
const SEEN: f64 = 0.05;

/// A place in the page's streams for something to be seen behind a run.
pub(crate) struct Beneath {
    pub(crate) stream_index: usize,
    pub(crate) offset: usize,
    /// What takes the state there, after a `q`, to the run's CTM and clips.
    /// The first `cm` leaves page space.
    pub(crate) opening: Vec<u8>,
}

/// Something painted in the box, but the run.
struct Layer {
    /// Where on the page it is painted, from and to: a form's, for all in it.
    at: (usize, usize),
    end: (usize, usize),
    /// The part of the box it may be in.
    region: Rect,
    /// How much of the box it may cover.
    hides: f64,
    backdrop: bool,
}

/// The place before `run`, which the page itself paints, for a box covering
/// `bbox`, or why it would hide something or not be seen. The boxes of other
/// runs, which `is_box` tells by their place, count as nothing.
pub(crate) fn place_beneath(
    document: &Document,
    page_object: ObjectId,
    located: &LocatedContent,
    run: &LocatedTextRun,
    bbox: Rect,
    is_box: impl Fn((usize, usize)) -> bool,
) -> Result<Result<Beneath, BackgroundRefusal>, EditError> {
    let page = Page {
        document,
        page_object,
        resources: scope_resources(document, page_object, &[]),
        clips: PageClips::of(document, page_object, &located.streams)?,
    };
    let walk = &page.clips.0;
    let start = (run.stream_index, run.operation_span.start);
    let state = walk.at(start.0, start.1);
    if state.optional > 0 {
        return Ok(Err(BackgroundRefusal::Optional));
    }
    if !page.is_seen(run, start) {
        return Ok(Err(BackgroundRefusal::Invisible));
    }

    let mut layers = page.layers(located, start, bbox, is_box);
    let later = layers.split_off(layers.partition_point(|layer| layer.at < start));
    // Nor is it known what an operator makes of operands in a stream before.
    let mut earlier = located.streams[..run.stream_index].iter();
    let split = earlier.any(|stream| {
        let closed = tokenize(&[&stream.bytes[..], b"\nn"].concat()).unwrap_or_default();
        closed.last().is_none_or(|end| !end.operands.is_empty())
    });
    if split || later.iter().any(|layer| layer.backdrop) {
        return Ok(Err(BackgroundRefusal::Covered));
    }
    let (mut until, mut from, mut hidden) = (start, (0, 0), 0.0);
    while let Some(last) = layers.last() {
        let (at, end) = (last.at, last.end);
        let first = layers.partition_point(|layer| layer.at < at);
        if layers[first..].iter().all(|layer| layer.backdrop) {
            from = end;
            break;
        }
        hidden += layers[first..].iter().map(|layer| layer.hides).sum::<f64>();
        until = at;
        layers.truncate(first);
    }
    // Ink left under the backdrop has to be hidden by one already.
    let kept = layers.iter().all(|ink| {
        let mut over = layers
            .iter()
            .filter(|over| over.backdrop && over.at > ink.at);
        ink.backdrop || over.any(|over| within(ink.region, over.region))
    });

    // The page's first boundary is always one.
    // A state the run is in, or resets itself, may make the box faint.
    let place = (walk.boundaries.iter().rev())
        .filter(|boundary| (boundary.stream_index, boundary.offset) <= until)
        .filter(|boundary| walk.valid_for(boundary, &state))
        .find(|boundary| page.opaque_at((boundary.stream_index, boundary.offset)))
        .ok_or(EditError::ItemNotFound(run.run.id))?;
    if !kept || hidden > HIDDEN || (place.stream_index, place.offset) < from {
        return Ok(Err(BackgroundRefusal::Covered));
    }

    let Some(inverse) = place.ctm.invert() else {
        return Ok(Err(BackgroundRefusal::NoArea));
    };
    let mut opening = format!("{} ", exact_operator(inverse)).into_bytes();
    let mut current = Matrix::IDENTITY;
    let inherited = walk.clips_of(place.clip).len();
    for clip in walk.clips_of(state.clip).into_iter().skip(inherited) {
        if !replay(clip, &mut current, &mut opening)? {
            return Ok(Err(BackgroundRefusal::TextClip));
        }
    }
    opening.extend_from_slice(relative(run.placement.ctm, current)?.as_bytes());
    opening.push(b' ');
    Ok(Ok(Beneath {
        stream_index: place.stream_index,
        offset: place.offset,
        opening,
    }))
}

struct Page<'a> {
    document: &'a Document,
    page_object: ObjectId,
    resources: Dictionary,
    clips: PageClips,
}

impl Page<'_> {
    /// All that is painted in `bbox`, but the run at `start`, in order.
    fn layers(
        &self,
        located: &LocatedContent,
        start: (usize, usize),
        bbox: Rect,
        is_box: impl Fn((usize, usize)) -> bool,
    ) -> Vec<Layer> {
        let mut layers = Vec::new();
        // `plain`: an opaque upright rectangle; `covers`: it is no thin ink.
        let mut add = |form: &[FormStep], at: (usize, usize), end, own, plain: bool, covers| {
            let empty = |region: Rect| region.width <= 1e-6 || region.height <= 1e-6;
            let mut region = shared(own, bbox);
            if at == start || empty(region) {
                return;
            }
            let clips = self.clips.rectangles(at.0, at.1);
            region = (clips.iter().flatten()).fold(region, |seen, clip| shared(seen, *clip));
            if empty(region) {
                return;
            }
            let share = |region: Rect| region.width * region.height / (bbox.width * bbox.height);
            let hides = if covers { share(region) } else { 0.0 };
            let mut backdrop = false;
            if plain && hides >= BACKDROP && clips.is_some() && self.opaque_at(at) {
                if let Some(limits) = self.limits_of(form, at) {
                    let within = limits.map_or(region, |limits| shared(region, limits));
                    backdrop = share(within) >= BACKDROP;
                    region = if backdrop { within } else { region };
                }
            }
            layers.push(Layer {
                at,
                end,
                region,
                hides,
                backdrop,
            });
        };

        for text in &located.text_runs {
            let (index, span) =
                painted_at(&text.form_path, text.stream_index, &text.operation_span);
            // Letters reach out of the em box, up and down.
            let own = text_space_box(text);
            let (y, height) = (own.y - own.height / 4.0, own.height * 1.5);
            let placed = text.placement.text_matrix.then(text.placement.ctm);
            // And sideways: far without a width, or where a `TJ` moves back.
            let run = &text.placement;
            let ends = run.blanks.map(|ends| ends.map(|end| end.advance));
            let [from, after] = ends.unwrap_or_default();
            let width = run.advance - after - from;
            let lean = ends.map_or(0.0, |_| if is_flat(width) { 1.0 } else { 0.2 });
            let lean = (lean + run.back) * run.advance_scale.abs() + (-run.spacing).max(0.0);
            let (x, width) = (from + width.min(0.0) - lean, width.abs() + 2.0 * lean);
            let own = placed.bounding_box(x, y, width, height);
            add(
                &text.form_path,
                (index, span.start),
                (index, span.end),
                own,
                false,
                false,
            );
        }
        for image in &located.images {
            let (index, span) =
                painted_at(&image.form_path, image.stream_index, &image.operation_span);
            let (at, end) = ((index, span.start), (index, span.end));
            let near = is_upright(image.ctm_at_paint) && touches(image.item.bbox, bbox);
            let plain = near && self.is_opaque(image, located);
            add(&image.form_path, at, end, image.item.bbox, plain, true);
        }
        // Asked once for the paths of a form, which come together.
        let mut widest: Option<(&[FormStep], f64)> = None;
        for path in located.paths.iter().chain(&located.unlisted) {
            let (index, span) =
                painted_at(&path.form_path, path.stream_index, &path.operation_span);
            let (at, end) = ((index, span.start), (index, span.end));
            if path.form_path.is_empty() && is_box(at) {
                continue;
            }
            if path.item.paint != PathPaint::Stroke {
                let hairline = is_flat(path.item.bbox.width) || is_flat(path.item.bbox.height);
                let own = padded(path.item.bbox, if hairline { 0.5 } else { 0.0 });
                let operators = rewrite(&path.segments, Matrix::IDENTITY, "n");
                let plain = rectangle(path.ctm, &operators).is_some() && !in_a_pattern(path);
                add(&path.form_path, at, end, own, plain, true);
            }
            if path.item.paint != PathPaint::Fill {
                let form = path.form_path.as_slice();
                let known = widest.filter(|(of, _)| *of == form);
                let (_, width) = *widest.insert(known.unwrap_or_else(|| (form, self.widest(form))));
                for line in lines_of(path, width) {
                    add(&path.form_path, at, end, line, false, true);
                }
            }
        }
        let walk = &self.clips.0;
        let forms = walk.drawn.iter().filter(|(_, name)| {
            let mut entered = HashSet::new();
            shades(self.document, &self.resources, name, &mut entered)
        });
        for at in walk.shadings.iter().chain(forms.map(|(at, _)| at)) {
            add(&[], *at, (at.0, at.1 + 1), bbox, false, true);
        }
        layers.sort_by_key(|layer| layer.at);
        layers
    }

    /// The widest line any state `form` or its callers can name sets: which
    /// is in force there, the form does not tell.
    fn widest(&self, form: &[FormStep]) -> f64 {
        let mut widest: f32 = 0.0;
        for depth in 0..=form.len() {
            let scope = scope_resources(self.document, self.page_object, &form[..depth]);
            let states = scope.get_deref(b"ExtGState", self.document);
            for (_, state) in states.and_then(Object::as_dict).into_iter().flatten() {
                let state = dereference(self.document, state).and_then(|own| own.as_dict().ok());
                let width = state.and_then(|own| own.get_deref(b"LW", self.document).ok());
                widest = widest.max(width.map_or(0.0, |own| own.as_float().unwrap_or(0.0)));
            }
        }
        widest.into()
    }

    /// What the last `gs` in force to set `key` sets; `Null` if unreadable.
    fn set_at(&self, at: (usize, usize), key: &[u8]) -> Option<&Object> {
        let (walk, document) = (&self.clips.0, self.document);
        let mut node = walk.at(at.0, at.1).gs;
        while let Some((parent, operator)) = node.map(|index| &walk.states[index]) {
            node = *parent;
            let states = document.get_dict_in_dict(&self.resources, b"ExtGState");
            let named = tokenize(operator).unwrap_or_default();
            let set = named.first().and_then(|own| match own.operands.first()? {
                Operand::Name(name) => document
                    .get_dict_in_dict(states.ok()?, name.as_bytes())
                    .ok(),
                _ => None,
            });
            if set.is_none_or(|set| set.has(key)) {
                let value = set.and_then(|set| set.get_deref(key, document).ok());
                return value.or(Some(&Object::Null));
            }
        }
        None
    }

    /// Whether anything is seen of the letters of `run`, painted at `at`. What
    /// a soft mask leaves of them is not known.
    fn is_seen(&self, run: &LocatedTextRun, at: (usize, usize)) -> bool {
        let seen = |key| {
            let alpha = self.set_at(at, key).map(Object::as_float);
            alpha.is_none_or(|alpha| alpha.is_ok_and(|alpha| f64::from(alpha) >= SEEN))
        };
        let mode = PaintState::read(&run.paint_state).render_mode % 4;
        let inked = matches!(mode, 0 | 2) && seen(b"ca") || matches!(mode, 1 | 2) && seen(b"CA");
        let mask = self.set_at(at, b"SMask").map(Object::as_name);
        inked && mask.is_none_or(|mask| mask.is_ok_and(|name| name == b"None"))
    }

    /// Whether what the page paints at `at` is neither see-through nor in a
    /// layer that may be hidden.
    fn opaque_at(&self, at: (usize, usize)) -> bool {
        let walk = &self.clips.0;
        let state = walk.at(at.0, at.1);
        let (mut node, mut settled) = (state.gs, HashSet::new());
        while let Some(index) = node {
            let (parent, operator) = &walk.states[index];
            node = *parent;
            let named = tokenize(operator).unwrap_or_default();
            let Some(Operand::Name(name)) = named.first().and_then(|own| own.operands.first())
            else {
                return false;
            };
            let states = self
                .document
                .get_dict_in_dict(&self.resources, b"ExtGState");
            let set = states.and_then(|all| self.document.get_dict_in_dict(all, name.as_bytes()));
            let plain = set.is_ok_and(|set| {
                set.iter().all(|(key, value)| {
                    let value = dereference(self.document, value);
                    match (key.as_slice(), value) {
                        // A later state has the last word.
                        _ if !settled.insert(key.clone()) => true,
                        (b"ca", Some(alpha)) => alpha.as_float().is_ok_and(|alpha| alpha >= 1.0),
                        (b"SMask", Some(Object::Name(name))) => name == b"None",
                        (b"BM", Some(Object::Name(name))) => {
                            name == b"Normal" || name == b"Compatible"
                        }
                        (b"ca" | b"SMask" | b"BM", _) => false,
                        _ => true,
                    }
                })
            });
            if !plain {
                return false;
            }
        }
        state.optional == 0
    }

    /// The box a form drawn at `at` is clipped to (`Some(None)` for what is
    /// in none). `None` for one that clips, hides or fades anything itself,
    /// and in a form another draws: what fills there cover cannot be told.
    fn limits_of(&self, form: &[FormStep], at: (usize, usize)) -> Option<Option<Rect>> {
        let step = match form {
            [] => return Some(None),
            [step] => step,
            _ => return None,
        };
        let entries = &(self
            .document
            .get_object(step.object_id)
            .ok()?
            .as_stream()
            .ok()?)
        .dict;
        let content = form_stream(self.document, step.object_id).ok()?;
        let plain = |own: &crate::parse::SpannedOperation| match own.operator.as_str() {
            "W" | "W*" | "gs" => false,
            "BDC" => own.operands.first() != Some(&Operand::Name("OC".to_string())),
            "Tr" => (own.operands.first().and_then(Operand::as_f64)).is_some_and(|mode| mode < 4.0),
            _ => true,
        };
        if entries.has(b"OC") || !tokenize(&content.bytes).ok()?.iter().all(plain) {
            return None;
        }
        let numbers = |key: &[u8]| -> Option<Vec<f64>> {
            let array = dereference(self.document, entries.get(key).ok()?)?
                .as_array()
                .ok()?;
            let number = |own| {
                dereference(self.document, own)?
                    .as_float()
                    .ok()
                    .map(f64::from)
            };
            array.iter().map(number).collect()
        };
        let matrix = match entries.has(b"Matrix") {
            true => <[f64; 6]>::try_from(numbers(b"Matrix")?).ok()?,
            false => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        };
        let [a, b, c, d, e, f] = matrix;
        let ctm = Matrix::new(a, b, c, d, e, f).then(self.clips.0.at(at.0, at.1).ctm);
        let [left, bottom, right, top] = <[f64; 4]>::try_from(numbers(b"BBox")?).ok()?;
        let corners = PathSegment::Rectangle(left, bottom, right - left, top - bottom);
        rectangle(ctm, &rewrite(&[corners], Matrix::IDENTITY, "n")).map(Some)
    }

    /// Whether nothing is seen through `image`.
    fn is_opaque(&self, image: &LocatedImage, located: &LocatedContent) -> bool {
        let masks: [&[u8]; 5] = [b"SMask", b"Mask", b"ImageMask", b"SMaskInData", b"OC"];
        if let Some(id) = image.xobject {
            let stream = self.document.get_object(id).and_then(Object::as_stream);
            return stream.is_ok_and(|stream| masks.iter().all(|key| !stream.dict.has(key)));
        }
        // An inline one, read where it is: in a form's stream, or the page's.
        let bytes = match image.form_path.last() {
            Some(step) => form_stream(self.document, step.object_id)
                .map(|own| Cow::from(own.bytes))
                .ok(),
            None => (located.streams.get(image.stream_index)).map(|own| Cow::from(&own.bytes)),
        };
        let own = bytes.and_then(|bytes| tokenize(bytes.get(image.paint_span.clone())?).ok());
        let own = own.and_then(|own| own.into_iter().next()?.operands.into_iter().next());
        matches!(own, Some(Operand::Dictionary(entries))
            if entries.iter().all(|(key, _)| key != "IM" && key != "ImageMask"))
    }
}

/// Whether the form `name` names in `resources`, or one it draws, paints a
/// shading: that is no item of the page, and could be anywhere in it.
/// So could one in what cannot be looked up.
fn shades(
    document: &Document,
    resources: &Dictionary,
    name: &str,
    entered: &mut HashSet<ObjectId>,
) -> bool {
    let forms = document.get_dict_in_dict(resources, b"XObject").ok();
    // `name` is what the parser made of bytes that may be no UTF-8.
    let form = (forms.into_iter().flatten()).find(|(key, _)| String::from_utf8_lossy(key) == name);
    let Some(id) = form.and_then(|(_, form)| form.as_reference().ok()) else {
        return true;
    };
    if !entered.insert(id) {
        return false;
    }
    let Ok(form) = document.get_object(id).and_then(Object::as_stream) else {
        return true;
    };
    let kind = form.dict.get(b"Subtype").and_then(Object::as_name);
    if kind.is_ok_and(|kind| kind == b"Image") {
        return false;
    }
    let own = document.get_dict_in_dict(&form.dict, b"Resources");
    let own = own.unwrap_or(resources);
    let operations = form_stream(document, id).and_then(|stream| tokenize(&stream.bytes));
    operations.map_or(true, |operations| {
        operations
            .iter()
            .any(|operation| match operation.operands.first() {
                Some(Operand::Name(name)) if operation.operator == "Do" => {
                    shades(document, own, name, entered)
                }
                _ => operation.operator == "sh",
            })
    })
}

/// Whether `path` is filled with a pattern, which may leave gaps.
fn in_a_pattern(path: &LocatedPath) -> bool {
    let state = tokenize(&path.paint_state).unwrap_or_default();
    let mut colours = state.iter().filter(|own| own.operator == "scn");
    colours.any(|own| matches!(own.operands.last(), Some(Operand::Name(_))))
}

/// The box of each line `path` draws, as wide as it draws it; of the whole
/// where there is a curve. A state may have made them `widest` wide.
fn lines_of(path: &LocatedPath, widest: f64) -> Vec<Rect> {
    let state = tokenize(&path.paint_state).unwrap_or_default();
    let set = state.iter().rfind(|operation| operation.operator == "w");
    let width = set.and_then(|operation| operation.operands.first()?.as_f64());
    let Matrix { a, b, c, d, .. } = path.ctm;
    // The thinnest line is still a pixel.
    let pad = (width.unwrap_or(1.0).max(widest) * a.hypot(b).max(c.hypot(d)) / 2.0).max(0.5);

    let mut lines = Vec::new();
    let (mut first, mut last) = ((0.0, 0.0), (0.0, 0.0));
    let mut line = |from: (f64, f64), to: (f64, f64)| {
        let own = (path.ctm).bounding_box(from.0, from.1, to.0 - from.0, to.1 - from.1);
        lines.push(padded(own, pad));
    };
    // `s` and `b` close the path themselves.
    let closes = path.paint_operator.starts_with(['s', 'b']);
    let close = closes.then_some(&PathSegment::ClosePath);
    for segment in path.segments.iter().chain(close) {
        match *segment {
            PathSegment::MoveTo(x, y) => (first, last) = ((x, y), (x, y)),
            PathSegment::LineTo(x, y) => {
                line(last, (x, y));
                last = (x, y);
            }
            PathSegment::Rectangle(x, y, width, height) => {
                let (right, top) = (x + width, y + height);
                line((x, y), (right, y));
                line((right, y), (right, top));
                line((right, top), (x, top));
                line((x, top), (x, y));
                (first, last) = ((x, y), (x, y));
            }
            PathSegment::ClosePath => {
                line(last, first);
                last = first;
            }
            _ => return vec![padded(path.item.bbox, pad)],
        }
    }
    lines
}

fn is_upright(matrix: Matrix) -> bool {
    let Matrix { a, b, c, d, .. } = matrix;
    is_flat(b) && is_flat(c) || is_flat(a) && is_flat(d)
}

fn padded(own: Rect, pad: f64) -> Rect {
    Rect {
        x: own.x - pad,
        y: own.y - pad,
        width: own.width + 2.0 * pad,
        height: own.height + 2.0 * pad,
    }
}

/// What two boxes share: no width or height, or less, when nothing.
fn shared(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    Rect {
        x,
        y,
        width: (a.x + a.width).min(b.x + b.width) - x,
        height: (a.y + a.height).min(b.y + b.height) - y,
    }
}

/// Whether all of `inner` is in `outer`, but for what rounding makes of it.
fn within(inner: Rect, outer: Rect) -> bool {
    let both = shared(inner, outer);
    both.width >= inner.width - 1e-3 && both.height >= inner.height - 1e-3
}

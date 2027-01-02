//! Underline and strikethrough: a thin filled box in the run's fill colour,
//! under or through its advance, painted in a stream of its own after the
//! page's content — and found again later.
//!
//! A path cannot be painted inside a text object, so the line is not written
//! next to the show operation but appended to the page, in the run's own
//! coordinate system: the page's leftover transform cancelled, then the
//! run's CTM and (upright) text matrix, so a rotated or scaled run gets a
//! rotated or scaled line. The colour is written as device RGB because a
//! colour-space name from a form's resources means nothing at page level.
//!
//! ## Found again by a tag
//!
//! Each line is wrapped in marked content of its own, `/VUnderline BMC … EMC`
//! or `/VStrike BMC … EMC`. Nothing else in a file ties a line to the run it
//! decorates — a producer's underline is just another path, exactly like a
//! table rule — so only a tagged line is read as a run's decoration: it
//! counts when it lies where this crate would draw that run's line (its
//! start and its thickness, not its length, which a retype changes). An
//! untagged line is never reported and never removed.
//!
//! A tagged line moves with its run ([`crate::move_text_run`]) and goes with
//! it ([`crate::remove_text_run`]). A retype keeps the line as long as it
//! was: it is still the run's, and toggling it off and on again redraws it at
//! the new width.

use std::ops::Range;

use lopdf::{Document, ObjectId};
use pdf_document::{ContentItemId, Rect};

use crate::edit::format_number;
use crate::error::EditError;
use crate::parse::interpreter::{LocatedContent, LocatedTextRun};
use crate::parse::matrix::Matrix;
use crate::parse::{tokenize, Operand, PageStream, SpannedOperation};

/// Where an underline sits and how thick it is, in fractions of the font
/// size below / above the baseline.
const UNDERLINE_TOP: f64 = -0.1;
const STRIKE_TOP: f64 = 0.3;
const THICKNESS: f64 = 0.05;

/// How far, in points, a tagged line may sit from where its run's line
/// would be drawn and still be that run's.
const TOLERANCE: f64 = 0.5;

/// The two lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Line {
    Underline,
    Strike,
}

impl Line {
    pub(crate) const ALL: [Line; 2] = [Line::Underline, Line::Strike];

    fn tag(self) -> &'static str {
        match self {
            Line::Underline => "VUnderline",
            Line::Strike => "VStrike",
        }
    }

    fn top(self) -> f64 {
        match self {
            Line::Underline => UNDERLINE_TOP,
            Line::Strike => STRIKE_TOP,
        }
    }

    fn of_tag(tag: &str) -> Option<Line> {
        Line::ALL.into_iter().find(|line| line.tag() == tag)
    }
}

/// What the lines of one run are drawn from.
pub(crate) struct Placement {
    /// Cancels whatever CTM the page's own streams leave behind.
    pub(crate) correction: Matrix,
    pub(crate) ctm: Matrix,
    pub(crate) text_matrix: Matrix,
    pub(crate) font_size: f64,
    /// The run's advance in text space, after any font change.
    pub(crate) advance: f64,
    pub(crate) fill_rgb: [f64; 3],
}

/// The line's box in the run's text space: from its origin across `advance`.
fn text_space_box(line: Line, font_size: f64, advance: f64) -> Rect {
    let size = font_size.abs();
    let thickness = THICKNESS * size;
    Rect {
        x: 0.0,
        y: line.top() * size - thickness,
        width: advance,
        height: thickness,
    }
}

/// The text matrix a line is drawn under: the run's, straightened — a slant
/// leans the glyphs, never the line under them.
pub(crate) fn upright(text_matrix: Matrix) -> Matrix {
    super::synthetic::with_shear(text_matrix, 0.0)
}

/// `/VUnderline BMC q … re f Q EMC`: one tagged line under / through the run.
pub(crate) fn operators(line: Line, at: &Placement) -> Vec<u8> {
    let mut out = format!(
        "\n/{} BMC q {}",
        line.tag(),
        crate::insert::matrix_operator(at.correction)
    )
    .into_bytes();
    out.extend_from_slice(&drawn(line, at, &fill_operator(at.fill_rgb)));
    out.push(b'\n');
    out
}

/// `r g b rg`.
pub(crate) fn fill_operator([r, g, b]: [f64; 3]) -> Vec<u8> {
    format!(
        "{} {} {} rg",
        format_number(r),
        format_number(g),
        format_number(b)
    )
    .into_bytes()
}

/// The line `found` in `stream` as `at` has its run now, in the colour of
/// `fill` or else the one it has: the bytes it takes up and what goes there.
/// Its place among the page's shapes stays.
pub(crate) fn redrawn(
    found: &Found,
    stream: &[u8],
    at: &Placement,
    fill: Option<[f64; 3]>,
) -> (Range<usize>, Vec<u8>) {
    let span = found.translate_at..found.span.end;
    let had = || {
        let bytes = &stream[span.clone()];
        colour_operation(bytes).map(|op| bytes[op.span].to_vec())
    };
    let colour = fill.map(fill_operator).or_else(had);
    let colour = colour.unwrap_or_else(|| fill_operator(at.fill_rgb));
    let drawn = drawn(found.kind, at, &colour);
    (span, drawn)
}

/// The operation that sets the colour of what is `tagged`.
pub(crate) fn colour_operation(tagged: &[u8]) -> Option<SpannedOperation> {
    let operations = tokenize(tagged).unwrap_or_default();
    operations.into_iter().find(|op| op.operator == "rg")
}

/// A tagged line from past its correction to its `EMC`.
fn drawn(line: Line, at: &Placement, colour: &[u8]) -> Vec<u8> {
    let mut out = b" ".to_vec();
    for matrix in [at.ctm, upright(at.text_matrix)] {
        out.extend_from_slice(crate::insert::matrix_operator(matrix).as_bytes());
        out.push(b' ');
    }
    out.extend_from_slice(colour);
    let rect = text_space_box(line, at.font_size, at.advance);
    out.extend_from_slice(
        format!(
            " {} {} {} {} re f Q EMC",
            format_number(rect.x),
            format_number(rect.y),
            format_number(rect.width),
            format_number(rect.height),
        )
        .as_bytes(),
    );
    out
}

/// A tagged line on the page, or something else tagged (`T`) that is painted
/// like one.
#[derive(Debug, Clone)]
pub(crate) struct Found<T = Line> {
    pub(crate) kind: T,
    pub(crate) stream_index: usize,
    /// `BMC` through `EMC`: what a removal takes out.
    pub(crate) span: Range<usize>,
    /// Just past the line's first `cm` (the correction): where a page-space
    /// translation goes to move it.
    pub(crate) translate_at: usize,
    /// The line's box in page space.
    pub(crate) bbox: Rect,
    /// The shape it is among those of the page.
    pub(crate) path: ContentItemId,
}

impl<T> Found<T> {
    /// Where it is in what the page paints.
    pub(super) fn start(&self) -> (usize, usize) {
        (self.stream_index, self.span.start)
    }

    /// The same, whatever it is: lines and boxes can be rewritten together.
    pub(crate) fn untyped(&self) -> Found<()> {
        Found {
            kind: (),
            stream_index: self.stream_index,
            span: self.span.clone(),
            translate_at: self.translate_at,
            bbox: self.bbox,
            path: self.path,
        }
    }
}

/// Every tagged line painted straight onto the page, which is the only place
/// this crate writes them.
pub(crate) fn find(located: &LocatedContent) -> Vec<Found> {
    find_tagged(located, Line::of_tag)
}

/// Everything painted straight onto the page under a tag `of_tag` knows.
pub(crate) fn find_tagged<T: Copy>(
    located: &LocatedContent,
    of_tag: impl Fn(&str) -> Option<T>,
) -> Vec<Found<T>> {
    let mut found = Vec::new();
    for (stream_index, stream) in located.streams.iter().enumerate() {
        let Ok(operations) = tokenize(&stream.bytes) else {
            continue;
        };
        let mut open: Option<(T, usize, Option<usize>)> = None;
        for operation in &operations {
            match (operation.operator.as_str(), &mut open) {
                ("BMC", None) => {
                    if let Some(Operand::Name(tag)) = operation.operands.first() {
                        if let Some(line) = of_tag(tag) {
                            open = Some((line, operation.span.start, None));
                        }
                    }
                }
                ("cm", Some((_, _, translate_at @ None))) => {
                    *translate_at = Some(operation.span.end);
                }
                ("EMC", Some(_)) => {
                    let (line, start, translate_at) = open.take().expect("matched Some");
                    let span = start..operation.span.end;
                    let path = located
                        .paths
                        .iter()
                        .find(|path| {
                            path.form_path.is_empty()
                                && path.stream_index == stream_index
                                && span.contains(&path.operation_span.start)
                        })
                        .map(|path| &path.item);
                    if let (Some(translate_at), Some(path)) = (translate_at, path) {
                        found.push(Found {
                            kind: line,
                            stream_index,
                            span,
                            translate_at,
                            bbox: path.bbox,
                            path: path.id,
                        });
                    }
                }
                _ => {}
            }
        }
    }
    found
}

/// The tagged lines `found` holds for `run`: each lying where this crate
/// would draw that line under it now.
pub(crate) fn of_run<'a>(found: &'a [Found], run: &LocatedTextRun) -> Vec<&'a Found> {
    let is_its = |found: &&Found| lies_at(found.bbox, expected(found.kind, run));
    found.iter().filter(is_its).collect()
}

/// Where this crate would draw `line` for `run` now, in page space.
pub(crate) fn expected(line: Line, run: &LocatedTextRun) -> Rect {
    let placement = &run.placement;
    let transform = upright(placement.text_matrix).then(placement.ctm);
    let rect = text_space_box(line, placement.font_size, placement.advance);
    transform.bounding_box(rect.x, rect.y, rect.width, rect.height)
}

/// Whether a tagged line covering `bbox` is the one of a run that has it
/// `expected`. Its length alone may differ, which a retype changes.
pub(crate) fn lies_at(bbox: Rect, expected: Rect) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() <= TOLERANCE;
    near(bbox.x, expected.x)
        && near(bbox.y, expected.y)
        && (near(bbox.height, expected.height) || near(bbox.width, expected.width))
}

/// Whether `streams` may hold a tagged line, told without reading them.
pub(crate) fn may_be_in(streams: &[PageStream]) -> bool {
    let tags = Line::ALL.map(|line| line.tag().as_bytes());
    streams.iter().any(|stream| {
        let has = |tag: &&[u8]| stream.bytes.windows(tag.len()).any(|at| at == *tag);
        tags.iter().any(has)
    })
}

/// What moves a line by this much in page space, at its `translate_at`.
pub(crate) fn translation((dx, dy): (f64, f64)) -> Vec<u8> {
    format!(" 1 0 0 1 {} {} cm", format_number(dx), format_number(dy)).into_bytes()
}

/// Takes `lines` off the page, or — with `shift` — moves them by that much
/// in page space. Each page stream holding one is rewritten once, in a
/// page-owned copy.
pub(crate) fn rewrite<T>(
    document: &mut Document,
    page_object: ObjectId,
    located: &LocatedContent,
    lines: &[&Found<T>],
    shift: Option<(f64, f64)>,
) -> Result<(), EditError> {
    let mut streams: Vec<usize> = lines.iter().map(|line| line.stream_index).collect();
    streams.sort_unstable();
    streams.dedup();
    for stream_index in streams {
        let Some(stream) = located.streams.get(stream_index) else {
            continue;
        };
        let mut edits: Vec<(Range<usize>, Vec<u8>)> = lines
            .iter()
            .filter(|line| line.stream_index == stream_index)
            .map(|line| match shift {
                None => (line.span.clone(), Vec::new()),
                Some(shift) => (line.translate_at..line.translate_at, translation(shift)),
            })
            .collect();
        edits.sort_by_key(|(span, _)| std::cmp::Reverse(span.start));
        let mut bytes = stream.bytes.clone();
        for (span, replacement) in edits {
            bytes.splice(span, replacement);
        }
        let destination =
            crate::edit::own_page_stream(document, page_object, stream_index, stream.object_id)?;
        crate::edit::splice(document, destination, stream, 0..stream.bytes.len(), &bytes)?;
    }
    Ok(())
}

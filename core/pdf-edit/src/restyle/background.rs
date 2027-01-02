//! A background colour behind a run (#1075): a filled box the size of the
//! run, painted before its letters.
//!
//! A path cannot be painted inside a text object, and at the end of the page,
//! where the underline goes ([`super::decoration`]), it would cover the
//! letters. So the box goes in the page's stream at the last place before the
//! run that hides no ink ([`crate::restack::place_beneath`]): after a page-wide
//! white rectangle, before the text object. What the page paints between that
//! place and the run covers the box, which is refused where that is most of it.
//!
//! It is tagged `/VBackground BMC … EMC` and found again as a line is, by its
//! tag and by lying where this crate would draw it. It is no
//! [`super::decoration::Line`]: those take the colour of their text.
//!
//! It goes with its run when that is deleted ([`crate::remove_text_run`]),
//! restacked ([`crate::restack_selection`]) or moved ([`crate::move_text_run`]),
//! then over whatever is there. Where its run is given another size, font,
//! spacing or place ([`crate::set_text_style`]) it is drawn again around it, in
//! its own place among the shapes and over whatever it reaches; and so it is
//! where a retype or another face makes its run longer, or pushes it along.

use std::ops::Range;

use lopdf::{Document, ObjectId};
use pdf_document::{Command, PageId, Rect, TextRun};

use super::decoration::{self, colour_operation, fill_operator, upright, Found};
use crate::edit::{
    apply_edits, locate_run_for_style, own_page_stream, resolve_text_run, same_rect,
    scope_resources, splice,
};
use crate::error::EditError;
use crate::parse::interpreter::{text_box, LocatedContent, LocatedTextRun};
use crate::parse::matrix::Matrix;
use crate::parse::path::is_flat;
use crate::parse::{page_streams, read_located_content, tokenize, Operand};
use crate::path::resolve_path;
use crate::restack::{exact_operator, place_beneath, PageClips};
use crate::style::{font_dictionary, PaintState};
use crate::text_model::is_vertical;

const TAG: &str = "VBackground";

/// Why a run cannot be given a background.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackgroundRefusal {
    /// It is painted inside a form xobject, which other pages may paint too.
    InForm,
    /// Something painted after the last place the colour can go covers it.
    Covered,
    /// It is in a layer (`/OC`), and the colour would stay when that is hidden.
    Optional,
    /// Its font writes from top to bottom.
    Vertical,
    /// Its matrices, its size or its advance leave nothing to paint behind.
    NoArea,
    /// Its letters are not seen: `3 Tr`, `7 Tr`, no alpha, a soft mask.
    Invisible,
    /// It is clipped by text, which cannot be repeated apart from it.
    TextClip,
    /// A component of the colour is not in `0.0..=1.0`.
    Colour,
}

/// The colour behind `run`, if this crate put one there. A box the file drew
/// on its own is as good as a table cell, and is not reported.
pub fn text_run_background(
    document: &Document,
    page_object: ObjectId,
    run: &TextRun,
) -> Result<Option<[f64; 3]>, EditError> {
    let located = read_located_content(document, page_object)?;
    let run = locate_run_for_style(document, page_object, run)?;
    let boxes = all(&located);
    Ok(behind(&located, &boxes, &run).and_then(|(found, _)| colour_of(&located, found)))
}

/// Paints `to` behind `item`, in place of the colour it has there, or takes
/// that one off (`None`). Nothing is written when it is refused.
pub fn set_text_run_background(
    document: &mut Document,
    page_object: ObjectId,
    item: &TextRun,
    to: Option<[f64; 3]>,
) -> Result<(), EditError> {
    let refused = |why| Err(EditError::BackgroundRefused(why));
    // No run is ever found by such a box.
    let sides = [item.bbox.x, item.bbox.y, item.bbox.width, item.bbox.height];
    if to.is_some() && !sides.iter().all(|side| side.is_finite()) {
        return refused(BackgroundRefusal::NoArea);
    }
    let located = read_located_content(document, page_object)?;
    let run = resolve_text_run(&located, item)?;
    let boxes = all(&located);
    let found = behind(&located, &boxes, run).map(|own| own.0);
    let Some(rgb) = to else {
        return match found {
            Some(found) => decoration::rewrite(document, page_object, &located, &[found], None),
            None => Ok(()),
        };
    };
    if !rgb.iter().all(|part| (0.0..=1.0).contains(part)) {
        return refused(BackgroundRefusal::Colour);
    }

    let (stream_index, span, written) = match found {
        Some(found) => {
            let tagged = &located.streams[found.stream_index].bytes[found.span.clone()];
            let own = colour_operation(tagged).map_or(0..0, |operation| operation.span);
            let span = found.span.start + own.start..found.span.start + own.end;
            (found.stream_index, span, fill_operator(rgb))
        }
        None => {
            if let Err(why) = can_have_one(document, page_object, run) {
                return refused(why);
            }
            let is_box = |(index, at)| {
                (boxes.iter()).any(|own| own.stream_index == index && own.span.contains(&at))
            };
            let bbox = expected(run);
            let place = match place_beneath(document, page_object, &located, run, bbox, is_box)? {
                Ok(place) => place,
                Err(why) => return refused(why),
            };
            let written = operators(&place.opening, run, rgb);
            (place.stream_index, place.offset..place.offset, written)
        }
    };
    let stream = &located.streams[stream_index];
    let destination = own_page_stream(document, page_object, stream_index, stream.object_id)?;
    splice(document, destination, stream, span, &written)
}

/// The background of `run` in `rgb`, where `opening` takes the state to its CTM.
fn operators(opening: &[u8], run: &LocatedTextRun, rgb: [f64; 3]) -> Vec<u8> {
    let mut out = format!("/{TAG} BMC q ").into_bytes();
    out.extend_from_slice(opening);
    let matrix = upright(run.placement.text_matrix);
    out.extend_from_slice(&drawn(matrix, run, &fill_operator(rgb)));
    out.extend_from_slice(b" f Q EMC\n");
    out
}

/// The box of `run` under `matrix`, from its `cm` to its `re`.
fn drawn(matrix: Matrix, run: &LocatedTextRun, colour: &[u8]) -> Vec<u8> {
    let mut out = exact_operator(matrix).into_bytes();
    out.push(b' ');
    out.extend_from_slice(colour);
    let Rect {
        x,
        y,
        width,
        height,
    } = text_space_box(run);
    out.extend_from_slice(format!(" {x:.9} {y:.9} {width:.9} {height:.9} re").as_bytes());
    out
}

/// The box `found`, in its colour, around its run as that is `after` a change:
/// the bytes of its stream that change and what goes there. What is before
/// them, its clips too, stays.
pub(crate) fn redrawn(
    located: &LocatedContent,
    found: &Found<()>,
    after: &LocatedTextRun,
) -> Option<(Range<usize>, Vec<u8>)> {
    let tagged = &located.streams[found.stream_index].bytes[found.span.clone()];
    let operations = tokenize(tagged).ok()?;
    // As [`all`] has it: `cm rg re f Q EMC` at the end.
    let [.., cm, rg, re, _, _, _] = operations.as_slice() else {
        return None;
    };
    let parts: Option<Vec<f64>> = cm.operands.iter().map(Operand::as_f64).collect();
    let [a, b, c, d, e, f] = parts?.try_into().ok()?;
    let mut paths = located.paths.iter();
    let path = paths.find(|path| path.item.id == found.path)?;
    // A box that was moved is not under the CTM of its run, so the matrix is
    // the one it has, and then from where that puts it to where the run is.
    let placed = upright(after.placement.text_matrix).then(after.placement.ctm);
    let matrix = placed
        .then(path.ctm.invert()?)
        .then(Matrix::new(a, b, c, d, e, f));
    let span = found.span.start + cm.span.start..found.span.start + re.span.end;
    Some((span, drawn(matrix, after, &tagged[rg.span.clone()])))
}

/// What is painted after the page's content for the background of `run` to
/// move by `shift` with it: the box, which goes before the run, and its `lines`
/// as they are, which go after it. Left where they are, the box could hide them.
/// Each keeps the `gs` it was under, as the run does, and no clip. `None` for a
/// run without a background.
pub(crate) fn moved(
    document: &Document,
    page_object: ObjectId,
    located: &LocatedContent,
    run: &LocatedTextRun,
    lines: &[&Found],
    shift: (f64, f64),
) -> Result<Option<[Vec<u8>; 2]>, EditError> {
    let boxes = all(located);
    let found = behind(located, &boxes, run);
    let Some((own, rgb)) = found.and_then(|(own, _)| Some((own, colour_of(located, own)?))) else {
        return Ok(None);
    };
    let page = PageClips::of(document, page_object, &located.streams)?;
    let correction = exact_operator(crate::insert::correction_matrix(document, page_object)?);

    let (_, states) = page.state_at(own.stream_index, own.span.start);
    let placed = (run.placement.ctm).then(Matrix::translate(shift.0, shift.1));
    let opening = format!("{correction} {} ", exact_operator(placed));
    let drawn = operators(opening.as_bytes(), run, rgb);
    let behind = [b"\nq ", &states[..], &drawn, b"Q\n"].concat();

    let mut over = Vec::new();
    for line in lines {
        let (ctm, states) = page.state_at(line.stream_index, line.span.start);
        let bytes = &located.streams[line.stream_index].bytes;
        over.extend_from_slice(format!("\nq {correction} {} ", exact_operator(ctm)).as_bytes());
        over.extend_from_slice(&states);
        over.extend_from_slice(&bytes[line.span.start..line.translate_at]);
        over.extend_from_slice(&decoration::translation(shift));
        over.extend_from_slice(&bytes[line.translate_at..line.span.end]);
        over.extend_from_slice(b" Q\n");
    }
    Ok(Some([behind, over]))
}

/// Whether `run` has letters on the page with room behind them.
fn can_have_one(
    document: &Document,
    page_object: ObjectId,
    run: &LocatedTextRun,
) -> Result<(), BackgroundRefusal> {
    if !run.form_path.is_empty() {
        return Err(BackgroundRefusal::InForm);
    }
    // The text of a scan: a colour under it would cover the picture of it.
    if matches!(PaintState::read(&run.paint_state).render_mode, 3 | 7) {
        return Err(BackgroundRefusal::Invisible);
    }
    let resources = scope_resources(document, page_object, &run.form_path);
    let font = font_dictionary(document, &resources, &run.run.resource_font_name);
    if font.is_some_and(|font| is_vertical(document, &font)) {
        return Err(BackgroundRefusal::Vertical);
    }
    let bbox = text_space_box(run);
    let placed = run.placement.text_matrix.then(run.placement.ctm);
    if placed.invert().is_none() || is_flat(bbox.width) || is_flat(bbox.height) {
        return Err(BackgroundRefusal::NoArea);
    }
    Ok(())
}

/// The run's own box ([`TextRun::bbox`]) before its matrices: what a reader
/// is shown as the run is what gets the colour.
pub(crate) fn text_space_box(run: &LocatedTextRun) -> Rect {
    let rise = PaintState::read(&run.paint_state).rise;
    let placement = &run.placement;
    text_box(
        Matrix::IDENTITY,
        placement.font_size,
        rise,
        placement.advance,
    )
}

/// Where this crate would paint the background of `run` now, in page space.
pub(super) fn expected(run: &LocatedTextRun) -> Rect {
    let own = text_space_box(run);
    let transform = upright(run.placement.text_matrix).then(run.placement.ctm);
    transform.bounding_box(own.x, own.y, own.width, own.height)
}

/// The background `boxes` holds for `run`: the last one painted before it,
/// which is the one seen behind it.
pub(crate) fn of_run<'a>(boxes: &'a [Found<()>], run: &LocatedTextRun) -> Option<&'a Found<()>> {
    if !run.form_path.is_empty() {
        return None;
    }
    let start = (run.stream_index, run.operation_span.start);
    let mut own = (boxes.iter().rev()).filter(|own| (own.stream_index, own.span.start) < start);
    own.find(|found| decoration::lies_at(found.bbox, expected(run)))
}

/// The background `run` has, and the places of all the runs it is behind: the
/// one [`of_run`] finds it for and those after it up to where it ends. A retype
/// writes a text as several where its font lacks a letter.
pub(crate) fn behind<'a>(
    located: &LocatedContent,
    boxes: &'a [Found<()>],
    run: &LocatedTextRun,
) -> Option<(&'a Found<()>, Range<usize>)> {
    // Most pages have none, and a line can be of thousands of runs.
    boxes.first()?;
    let runs = &located.text_runs;
    let place = runs.iter().position(|other| other.run.id == run.run.id)?;
    let on_its_line = |first: &usize| whole(&runs[*first..=place]).is_some();
    (0..=place).rev().take_while(on_its_line).find_map(|first| {
        let own = of_run(boxes, &runs[first])?;
        let to = |end| Some((end, expected(&whole(&runs[first..end])?)));
        let mut line = (first + 1..=runs.len()).map_while(to);
        let all = line.find(|(_, bbox)| same_rect(*bbox, own.bbox));
        let range = first..all.map_or(first + 1, |(end, _)| end);
        range.contains(&place).then_some((own, range))
    })
}

/// `runs` as one: the first, as long as to the end of the last. `None` where
/// that is not on its line.
pub(crate) fn whole(runs: &[LocatedTextRun]) -> Option<LocatedTextRun> {
    let (mut whole, last) = (runs.first()?.clone(), runs.last()?.placement);
    let at = (last.text_matrix).then(whole.placement.text_matrix.invert()?);
    whole.placement.advance = at.e + last.advance;
    (at.f.abs() <= 1e-3 * last.font_size.abs()).then_some(whole)
}

/// Whether the page may hold a background, told without reading it.
pub(crate) fn may_be_on(document: &Document, page_object: ObjectId) -> bool {
    let page = document.get_dictionary(page_object);
    let streams = page
        .map_err(EditError::from)
        .and_then(|page| page_streams(document, page));
    let tagged = |bytes: &[u8]| bytes.windows(TAG.len()).any(|at| at == TAG.as_bytes());
    streams.is_ok_and(|streams| streams.iter().any(|stream| tagged(&stream.bytes)))
}

/// Draws the backgrounds of `working` again that do not fit since `target` of
/// `before` was written anew in its place: its own, or gone with its text, and
/// those of what it pushes along. Where the run `leaves` instead, only what else
/// is on its background keeps that.
pub(crate) fn follow(
    before: &Document,
    working: &mut Document,
    page_object: ObjectId,
    target: &LocatedTextRun,
    leaves: bool,
) -> Result<(), EditError> {
    // Nothing on the page follows the text of a form.
    if !target.form_path.is_empty() || !may_be_on(before, page_object) {
        return Ok(());
    }
    let located = read_located_content(before, page_object)?;
    let (boxes, runs) = (all(&located), &located.text_runs);
    let own = behind(&located, &boxes, target);
    if leaves && own.as_ref().is_none_or(|own| own.1.len() == 1) {
        return Ok(());
    }
    let now = read_located_content(working, page_object)?;
    // Written anew, the target is several runs or none, and the rest as it was.
    let more = |at: usize| at > 0 && runs[at - 1].run.id.0 >= target.run.id.0;
    let (new, old) = (now.text_runs.len(), runs.len());
    let after = |at| if more(at) { at + new - old } else { at };
    let mut edits = vec![Vec::new(); now.streams.len()];
    for (was, is) in boxes.iter().zip(&all(&now)) {
        let its = |own: &(&Found<()>, _)| own.0.path == was.path;
        let has = |run| behind(&located, &boxes, run).filter(its);
        let Some((_, range)) = own
            .clone()
            .filter(its)
            .or_else(|| runs.iter().find_map(has))
        else {
            continue;
        };
        let has = if leaves {
            let left = runs[range.clone()]
                .iter()
                .filter(|run| run.run.id != target.run.id);
            whole(&left.cloned().collect::<Vec<_>>())
        } else {
            whole(&now.text_runs[after(range.start)..after(range.end)])
        };
        let had = whole(&runs[range]).map(|had| expected(&had));
        edits[is.stream_index].extend(match has {
            Some(has) if had.is_some_and(|had| same_rect(had, expected(&has))) => None,
            Some(has) => redrawn(&now, is, &has),
            None => of_run_alone(&located, target).map(|_| (is.span.clone(), Vec::new())),
        });
    }
    for (index, (stream, edits)) in now.streams.iter().zip(edits).enumerate() {
        if !edits.is_empty() {
            let bytes = apply_edits(&stream.bytes, edits)?;
            let own = own_page_stream(working, page_object, index, stream.object_id)?;
            splice(working, own, stream, 0..stream.bytes.len(), &bytes)?;
        }
    }
    Ok(())
}

/// The background of `run`, unless another run of the page has the same one,
/// as the two of a bold made by showing text twice do. One of a later stream was
/// moved onto it, and does not count.
pub(crate) fn of_run_alone(located: &LocatedContent, run: &LocatedTextRun) -> Option<Found<()>> {
    let boxes = all(located);
    let own = of_run(&boxes, run)?;
    let beside = |other: &&LocatedTextRun| {
        other.run.id != run.run.id && other.stream_index <= run.stream_index
    };
    let mut others = located.text_runs.iter().filter(beside);
    let shared = others.any(|other| of_run(&boxes, other).is_some_and(|has| has.path == own.path));
    (!shared).then(|| own.clone())
}

/// The lines of `run` among those `found` on the page, but for those over the
/// box of other text put there since. Where it has a background of its own, one
/// of each kind: the first painted after the run.
pub(crate) fn lines_of<'a>(
    boxes: &[Found<()>],
    found: &'a [Found],
    run: &LocatedTextRun,
) -> Vec<&'a Found> {
    let mut lines = decoration::of_run(found, run);
    let own = of_run(boxes, run).map(|own| own.path);
    lines.retain(|line| {
        let mut under = boxes.iter().rev().filter(|own| own.start() < line.start());
        let under = under.find(|found| decoration::lies_at(found.bbox, expected(run)));
        under.is_none_or(|under| Some(under.path) == own)
    });
    if own.is_some() {
        let start = (run.stream_index, run.operation_span.start);
        lines.sort_by_key(|line| (line.kind as u8, line.start() < start));
        lines.dedup_by_key(|line| line.kind);
    }
    lines
}

/// Which commands of `batch`, by their place in it, move on `page` a background
/// or a line that goes anyway with the run it is of, which another command moves
/// as far. Written too, it would be moved twice, or be where the next row
/// looks for its own. Asked before any of `batch` is written.
pub fn carried_in_batch(
    document: &Document,
    page_object: ObjectId,
    page: PageId,
    batch: &[Command],
) -> Vec<usize> {
    let (mut runs, mut paths) = (Vec::new(), Vec::new());
    for (at, command) in batch.iter().enumerate() {
        match command {
            Command::MoveTextRun { item, to } if item.page == page => runs.push((item, to)),
            Command::MovePath { item, to } if item.page == page => paths.push((at, item, to)),
            _ => {}
        }
    }
    if runs.is_empty() || paths.is_empty() {
        return Vec::new();
    }
    // What cannot be read or found is for the write to refuse.
    let Ok(located) = read_located_content(document, page_object) else {
        return Vec::new();
    };
    let (boxes, found) = (all(&located), decoration::find(&located));
    let by = |from: Rect, to: &Rect| (to.x - from.x, to.y - from.y);
    let mut carried = Vec::new();
    for (item, to) in runs {
        let run = resolve_text_run(&located, item).ok();
        let own = run.and_then(|run| Some((run, behind(&located, &boxes, run)?.0)));
        if let Some((run, own)) = own {
            let lines = lines_of(&boxes, &found, run)
                .into_iter()
                .map(|line| line.path);
            carried.extend(lines.chain([own.path]).map(|own| (own, by(item.bbox, to))));
        }
    }
    paths.retain(|(_, item, to)| {
        let shape = resolve_path(&located, item).map(|path| path.item.id);
        let (x, y) = by(item.bbox, to);
        let near = |by: (f64, f64)| (by.0 - x).abs() < 1e-6 && (by.1 - y).abs() < 1e-6;
        shape.is_ok_and(|shape| carried.iter().any(|own| own.0 == shape && near(own.1)))
    });
    paths.into_iter().map(|(at, ..)| at).collect()
}

/// Every background of the page: tagged, with only what this crate writes in it.
pub(crate) fn all(located: &LocatedContent) -> Vec<Found<()>> {
    let mut found = decoration::find_tagged(located, |tag| (tag == TAG).then_some(()));
    found.retain(|found| {
        let tagged = &located.streams[found.stream_index].bytes[found.span.clone()];
        let operations = tokenize(tagged).unwrap_or_default();
        let operators: Vec<_> = operations.iter().map(|own| own.operator.as_str()).collect();
        let clips = (operators.strip_prefix(&["BMC", "q", "cm"]))
            .and_then(|rest| rest.strip_suffix(&["cm", "cm", "rg", "re", "f", "Q", "EMC"]));
        let clip = ["cm", "m", "l", "c", "v", "y", "h", "re", "W", "W*", "n"];
        clips.is_some_and(|clips| clips.iter().all(|own| clip.contains(own)))
    });
    found
}

fn colour_of(located: &LocatedContent, found: &Found<()>) -> Option<[f64; 3]> {
    let tagged = &located.streams[found.stream_index].bytes[found.span.clone()];
    let parts = colour_operation(tagged)?.operands;
    let parts: Option<Vec<f64>> = parts.iter().map(Operand::as_f64).collect();
    parts?.try_into().ok()
}

impl std::fmt::Display for BackgroundRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InForm => "it is painted inside a form xobject",
            Self::Covered => "something painted before it would cover the colour",
            Self::Optional => "it is in a layer, which can be hidden without the colour",
            Self::Vertical => "it is written from top to bottom",
            Self::NoArea => "it takes up no room on the page",
            Self::Invisible => "it is not painted itself, but laid over a picture of it",
            Self::TextClip => "it is clipped by text, which cannot be repeated apart from it",
            Self::Colour => "its colour is not one of red, green and blue between 0 and 1",
        })
    }
}

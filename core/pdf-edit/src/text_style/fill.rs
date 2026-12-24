//! What a change makes of the spaces of a line that fills its width (#970):
//! filled, taken back, or kept so that it can be. [`super::stretch`] says
//! what that is.

use std::collections::HashMap;

use lopdf::{Document, ObjectId};
use pdf_document::{ContentItemId, LineAlign, LineAnchor, TextRun};

use super::arrange::letters_of;
use super::layout::{letters_along, width_of, Placed};
use super::stretch::{Lines, Setting, Shown};
use super::write::{refused, Change};
use super::TextStyleRefusal;
use crate::error::EditError;
use crate::group::group_text_paragraphs;
use crate::parse::{LocatedContent, LocatedTextRun};
use crate::style::PaintState;

/// Gives the runs of `lines`, which `changes` are for, the spaces between
/// words that `align` asks for: wide enough to fill the width of all of them,
/// or as they were before that. Returns that width where any changes.
///
/// Lines that are given another size as well fill as much more of the page,
/// and as much as the longest needs in any case.
pub(super) fn restretched(
    (document, page_object, located): (&Document, ObjectId, &LocatedContent),
    anchor: LineAnchor,
    align: LineAlign,
    lines: &mut [Vec<Placed>],
    changes: &mut [Change],
) -> Result<Option<(f64, f64)>, EditError> {
    let mut rest = changes.iter().map(|change| change.place);
    let places: Vec<Vec<usize>> = (lines.iter())
        .map(|line| rest.by_ref().take(line.len()).collect())
        .collect();
    let no_paragraph = || refused(TextStyleRefusal::NotOneParagraph);
    let Some(parts) = Lines::of(document, page_object, located, &places) else {
        // What is there cannot be told, so it can only stay.
        return match align {
            LineAlign::To(_) => Ok(None),
            LineAlign::Justified => Err(no_paragraph()),
        };
    };
    let width = |lines: &[Vec<Placed>]| {
        let along = letters_along(lines, anchor).ok_or_else(no_paragraph)?;
        Ok::<_, EditError>(width_of(&along))
    };
    let Some(mut across) = width(lines)? else {
        return Ok(None);
    };
    let factors: Vec<Vec<f64>> = (lines.iter())
        .map(|line| line.iter().map(|run| run.factor).collect())
        .collect();
    let (letters, em) = letters_of(located, &places);
    let reading = parts.read(&letters, em);
    if let (LineAlign::To(_), Some(refusal)) = (align, reading.edge_refusal()) {
        return Err(refused(refusal));
    }
    let mut shown = parts.taken_back(&reading, &factors);
    // As they are without what fills them, to tell how much each needs.
    let mut bare = lines.to_vec();
    remeasure(&parts, &shown, located, changes, &mut bare);
    if align == LineAlign::Justified {
        let along = letters_along(&bare, anchor).ok_or_else(no_paragraph)?;
        let last = along.iter().rposition(Option::is_some);
        let mut before = lines.to_vec();
        before.iter_mut().flatten().for_each(Placed::undo);
        let had = width(&before)?.unwrap_or(across);
        let tallest =
            |runs: &dyn Fn(&Placed) -> f64| (lines.iter().flatten().map(runs)).fold(0.0, f64::max);
        let factor = tallest(&|run| run.size * run.factor) / tallest(&|run| run.size);
        let needed = along.iter().flatten().map(|(from, to)| to - from);
        let needed = needed.fold(0.0, f64::max);
        let fill = |room: f64| {
            let line = |(at, line): (usize, &Option<(f64, f64)>)| {
                let had = shown[at].clone();
                let Some((from, to)) = line.filter(|_| Some(at) != last || reading.fills_last)
                else {
                    return Ok(had);
                };
                let em = lines[at].iter().map(|run| run.size * run.factor);
                let em = em.fold(0.0, f64::max);
                parts.filled(at, had, (room - (to - from), em), &factors[at])
            };
            along.iter().enumerate().map(line).collect()
        };
        let mut room = ((had.1 - had.0) * factor).max(needed);
        let mut filled: Result<Vec<Vec<Shown>>, _> = fill(room);
        if filled == Err(TextStyleRefusal::GapsTooWide) && needed < room {
            // Spacing that does not grow with the letters can leave a line
            // too much of that. No narrower than the longest one it fits.
            room = needed;
            filled = fill(room);
        }
        shown = filled.map_err(refused)?;
        across = (had.0, had.0 + room);
        bare = lines.to_vec();
        remeasure(&parts, &shown, located, changes, &mut bare);
    }
    let mut changes = changes.iter_mut();
    let mut any = false;
    for (at, (line, bare)) in lines.iter_mut().zip(bare).enumerate() {
        for (run, (placed, bare)) in line.iter_mut().zip(bare).enumerate() {
            let Some(change) = changes.next() else { break };
            if parts.shows(at, run, &shown[at][run]) {
                continue;
            }
            any = true;
            *placed = bare;
            (change.grown, change.blanks) = (bare.grown, bare.grown_blanks);
            change.show(&shown[at][run]);
        }
    }
    Ok((any || align == LineAlign::Justified).then_some(across))
}

/// Has what the file filled lines with that `changes` leave uneven be this
/// crate's own, so that it can still be told and taken back. It keeps every
/// line as long as `changes` make it.
pub(super) fn keep_what_fills(
    document: &Document,
    page_object: ObjectId,
    located: &LocatedContent,
    changes: &mut [Change],
) {
    let on_the_page = |run: &&LocatedTextRun| run.form_path.is_empty();
    let runs: Vec<TextRun> = (located.text_runs.iter())
        .filter(on_the_page)
        .map(|run| run.run.clone())
        .collect();
    let place_of: HashMap<ContentItemId, usize> = (located.text_runs.iter().enumerate())
        .map(|(place, run)| (run.run.id, place))
        .collect();
    for block in group_text_paragraphs(&runs) {
        let lines: Vec<Vec<usize>> = (block.lines.iter())
            .map(|line| line.runs.iter().map(|id| place_of[id]).collect())
            .collect();
        let is_touched = |place: &usize| changes.iter().any(|change| change.place == *place);
        if lines.len() < 2 || !lines.iter().flatten().any(is_touched) {
            continue;
        }
        let Some(parts) = Lines::of(document, page_object, located, &lines) else {
            continue;
        };
        let (letters, em) = letters_of(located, &lines);
        let reading = parts.read(&letters, em);
        for change in changes.iter_mut() {
            let mut line = lines.iter().enumerate();
            let at = line.find_map(|(at, line)| {
                let run = line.iter().position(|place| *place == change.place)?;
                Some((at, run))
            });
            let shown = at.and_then(|at| parts.converted(&reading, at, change.factor));
            if let Some(shown) = shown {
                change.show(&shown);
            }
        }
    }
}

/// Has `placed` be as long as they are once they show `shown`.
fn remeasure(
    parts: &Lines,
    shown: &[Vec<Shown>],
    located: &LocatedContent,
    changes: &[Change],
    placed: &mut [Vec<Placed>],
) {
    let mut changes = changes.iter();
    for (at, line) in placed.iter_mut().enumerate() {
        for (run, placed) in line.iter_mut().enumerate() {
            let Some(change) = changes.next() else { return };
            // Measured again the last digits can differ, so what stays is not.
            if parts.shows(at, run, &shown[at][run]) {
                continue;
            }
            let placement = &located.text_runs[change.place].placement;
            let state = PaintState::read(&located.text_runs[change.place].paint_state);
            (placed.grown, placed.grown_blanks) = shown[at][run].measure(Setting {
                size: placement.font_size * change.factor,
                letter_spacing: change.letter_spacing.unwrap_or(state.char_spacing),
                word_spacing: state.word_spacing,
                horizontal_scale: placement.advance_scale / placement.font_size,
            });
        }
    }
}

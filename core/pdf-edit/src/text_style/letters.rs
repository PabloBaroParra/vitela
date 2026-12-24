//! The space between the letters of a run (#970): `Tc`, which goes after every
//! code, as the reader sees it.
//!
//! `Tc` is in text space. What is seen of it is scaled by `Tz` and the
//! matrices, and a font size below nothing turns the letters round and leaves
//! `Tc` as it was, so that there it draws them together.

use lopdf::{Document, ObjectId};

use super::write::refused;
use super::{TextStyleRefusal, LETTER_SPACINGS_EM};
use crate::error::EditError;
use crate::parse::{read_located_content, LocatedTextRun, TextPlacement};
use crate::style::PaintState;

/// Points of the page for one of `Tc`; zero where it adds nothing to see.
fn unit(placement: &TextPlacement) -> f64 {
    let transform = placement.text_matrix.then(placement.ctm);
    if placement.font_size == 0.0 {
        return 0.0;
    }
    let scale = (placement.advance_scale / placement.font_size).abs();
    scale * placement.font_size.signum() * transform.a.hypot(transform.b)
}

/// What is added after each letter of `run`, in points of the page.
pub(super) fn spacing_of(run: &LocatedTextRun) -> f64 {
    PaintState::read(&run.paint_state).char_spacing * unit(&run.placement)
}

/// What `Tw` adds to each space of each run of the page, in points of it and
/// in the order [`crate::read_page_object_content`] has them.
pub fn word_spacings(document: &Document, page_object: ObjectId) -> Result<Vec<f64>, EditError> {
    let located = read_located_content(document, page_object)?;
    let of = |run: &LocatedTextRun| {
        PaintState::read(&run.paint_state).word_spacing * unit(&run.placement)
    };
    Ok(located.text_runs.iter().map(of).collect())
}

/// The `Tc` that puts `points` of the page after each letter of `run`, once
/// it is `size` tall; `None` when it is the one the run has.
pub(super) fn operand(
    run: &LocatedTextRun,
    points: f64,
    size: f64,
) -> Result<Option<f64>, EditError> {
    let unit = unit(&run.placement);
    if unit.abs() < 1e-9 {
        return Err(refused(TextStyleRefusal::NoSize));
    }
    let slack = 1e-9;
    let (least, most) = (LETTER_SPACINGS_EM.start(), LETTER_SPACINGS_EM.end());
    if !(least - slack..=most + slack).contains(&(points / size)) {
        return Err(refused(TextStyleRefusal::LetterSpacingOutOfRange));
    }
    let is_there = (points - spacing_of(run)).abs() <= 1e-9;
    Ok((!is_there).then_some(points / unit))
}

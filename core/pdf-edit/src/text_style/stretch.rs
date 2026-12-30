//! The spaces between words made wider so that a line fills its width, told
//! from the ones the text has of its own, and taken back (#970).
//!
//! `Tw` would be the operator for it, but it only reaches the one-byte code
//! 32, so never a font of two bytes. A number of a `TJ` after each space does
//! the same in every font, and grows with the letters when the size does.
//!
//! What this crate adds has to come off again and leave the rest, so it is a
//! number of its own, after the one the space had or a zero, and one more
//! zero: `(one ) 0 0 -250 (two)`. Some writers put two numbers in a row, but
//! none has a use for a zero between two, and all three survive every edit
//! that keeps the letters.
//!
//! In a file that was justified by somebody else what a line was stretched by
//! is how much wider its spaces are, on average, than those of the last line,
//! which nobody stretches; where that has none, than its `Tw` makes them, and
//! where it is as full as the rest, than those of the font. `Tw` is set back
//! for the line, so that nothing of it is left for what is typed there next.
//! What the numbers did comes off every space alike: what kerns the letters
//! stays, and so does the difference between one space and the next. An edit
//! that leaves such lines uneven makes what fills them this crate's own first
//! ([`Lines::converted`]), or nothing would tell it any more.
//!
//! Where the words are put apart with no spaces in between, as TeX does,
//! nothing says how far they would be by themselves, and it can only stay.

use std::collections::HashMap;

use lopdf::{Document, ObjectId};
use pdf_document::Rect;

use super::family::Face;
use super::{TextStyleRefusal, LETTER_SPACINGS_EM};
use crate::edit::{format_number, literal_string, scope_resources};
use crate::encoding::{resolve_font, FontInfo};
use crate::group::EXACT_EDGE;
use crate::parse::{tokenize, LocatedContent, LocatedTextRun, Operand};
use crate::style::{font_dictionary, PaintState};

/// How much wider than its own a space can be made, in ems. As far apart as
/// letters may come: further, the words read as columns.
const MAX_STRETCH: f64 = *LETTER_SPACINGS_EM.end();

/// How much wider than those of the last line the spaces have to be to have
/// been stretched, in ems: less is kerning, or what a file rounds.
const MIN_STRETCH: f64 = 0.02;

/// The same of every space of a line where nothing else says it was filled:
/// the first of two lines ends where the text does whatever it says.
const CLEAR_STRETCH: f64 = 0.1;

/// How far apart two words with no space between them are at least, in ems.
const WORD_GAP: f64 = 0.15;

/// What a `TJ` shows, one by one.
#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Glyph {
        codes: Vec<u8>,
        /// In ems.
        width: f64,
        /// Whether there is nothing of it to see.
        blank: bool,
        /// Whether `Tw` reaches it.
        word: bool,
    },
    Gap(f64),
}

impl Piece {
    fn is_letter(&self) -> bool {
        matches!(self, Piece::Glyph { blank: false, .. })
    }

    fn is_space(&self) -> bool {
        matches!(self, Piece::Glyph { blank: true, .. })
    }
}

/// The state the pieces are shown in.
#[derive(Debug, Clone, Copy)]
pub(super) struct Setting {
    pub(super) size: f64,
    pub(super) letter_spacing: f64,
    pub(super) word_spacing: f64,
    pub(super) horizontal_scale: f64,
}

impl Setting {
    /// That of `run` at `factor` times its size, with `letter_spacing` where
    /// it gets another.
    pub(super) fn of(run: &LocatedTextRun, factor: f64, letter_spacing: Option<f64>) -> Self {
        let state = PaintState::read(&run.paint_state);
        let placement = &run.placement;
        Self {
            size: placement.font_size * factor,
            letter_spacing: letter_spacing.unwrap_or(state.char_spacing),
            word_spacing: state.word_spacing,
            horizontal_scale: placement.advance_scale / placement.font_size,
        }
    }
}

/// What a run shows, piece by piece.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Shown {
    pieces: Vec<Piece>,
    /// Its `Tw`, where that is to be another than it has.
    word_spacing: Option<f64>,
}

impl Shown {
    /// `operand`, a string or an array, in `font`.
    pub(super) fn of(font: &FontInfo, operand: &[u8]) -> Option<Self> {
        let operations = tokenize(&[operand, b" TJ"].concat()).ok()?;
        let shown = operations.first()?.operands.first()?.clone();
        let items = match shown {
            Operand::Array(items) => items,
            string => vec![string],
        };
        let mut pieces = Vec::new();
        for item in &items {
            let Some(bytes) = item.as_bytes() else {
                pieces.push(Piece::Gap(item.as_f64().unwrap_or(0.0)));
                continue;
            };
            pieces.extend(font.glyphs(bytes).map(|codes| {
                let text = font.decode(codes);
                Piece::Glyph {
                    width: font.width_of(codes),
                    blank: !text.is_empty() && text.chars().all(char::is_whitespace),
                    word: font.word_space_count(codes) > 0,
                    codes: codes.to_vec(),
                }
            }));
        }
        Some(Self {
            pieces,
            word_spacing: None,
        })
    }

    /// The same letters in `face`, with what is between them as it is; `None`
    /// when it cannot show one. `words` is the `Tw` they are shown with, by
    /// the size.
    ///
    /// What `Tw` reaches goes by the code, so the space of a font of two bytes
    /// would be made wider by it now. Then it is set to nothing, and what it
    /// did to others is a number.
    pub(super) fn written_in(&self, face: &Face, words: f64) -> Option<Self> {
        let mut moved = false;
        let mut pieces = Vec::with_capacity(self.pieces.len());
        for piece in &self.pieces {
            let Piece::Glyph { codes, word, .. } = piece else {
                pieces.push((piece.clone(), false));
                continue;
            };
            let codes = face.recoded(codes)?;
            let glyphs = Self::of(&face.info, &literal_string(&codes))?.pieces;
            let reached = |piece: &Piece| matches!(piece, Piece::Glyph { word: true, .. });
            moved |= glyphs.iter().filter(|piece| reached(piece)).count() != usize::from(*word);
            pieces.extend(glyphs.into_iter().map(|glyph| (glyph, false)));
            if let Some(last) = pieces.last_mut() {
                last.1 = *word;
            }
        }
        let moved = moved && words != 0.0;
        let with_words = |(piece, word)| {
            let number = (moved && word).then_some(Piece::Gap(-1000.0 * words));
            [Some(piece), number].into_iter().flatten()
        };
        Some(Self {
            pieces: pieces.into_iter().flat_map(with_words).collect(),
            word_spacing: if moved { Some(0.0) } else { self.word_spacing },
        })
    }

    fn has_letters(&self) -> bool {
        self.pieces.iter().any(Piece::is_letter)
    }

    /// How far it takes the pen, and what of that is before its first letter
    /// and after its last, as the page is parsed.
    pub(super) fn measure(&self, at: Setting) -> (f64, Option<[f64; 2]>) {
        let after_glyph = |word: bool| {
            let words = self.word_spacing.unwrap_or(at.word_spacing);
            let word = if word { words } else { 0.0 };
            (at.letter_spacing + word) * at.horizontal_scale
        };
        let advance = |piece: &Piece| match piece {
            Piece::Glyph { width, word, .. } => {
                width * at.size * at.horizontal_scale + after_glyph(*word)
            }
            Piece::Gap(number) => -number / 1000.0 * at.size * at.horizontal_scale,
        };
        let whole = self.pieces.iter().map(advance).sum();
        let ends = (self.pieces.iter().position(Piece::is_letter))
            .zip(self.pieces.iter().rposition(Piece::is_letter));
        let blanks = ends.map(|(first, last)| {
            let before = self.pieces[..first].iter().map(advance).sum();
            let after: f64 = self.pieces[last + 1..].iter().map(advance).sum();
            let word = matches!(self.pieces[last], Piece::Glyph { word: true, .. });
            [before, after + after_glyph(word)]
        });
        (whole, blanks)
    }

    /// The numbers right after the piece at `at`.
    fn gaps_after(&self, at: usize) -> usize {
        let after = self.pieces[at + 1..].iter();
        after.take_while(|p| matches!(p, Piece::Gap(_))).count()
    }

    /// What this crate widened the space at `at` by: see [`self`].
    fn own_at(&self, at: usize) -> Option<f64> {
        let gaps = self.gaps_after(at);
        if !self.pieces[at].is_space() || gaps < 3 || self.pieces[at + gaps - 1] != Piece::Gap(0.0)
        {
            return None;
        }
        match self.pieces[at + gaps] {
            Piece::Gap(number) => Some(number),
            Piece::Glyph { .. } => None,
        }
    }

    /// The same of all of its spaces: every one between two of its letters
    /// has it, and by the same.
    fn own(&self) -> Option<f64> {
        let letters = || (0..self.pieces.len()).filter(|at| self.pieces[*at].is_letter());
        let inside = letters().next().unwrap_or(0)..letters().next_back().unwrap_or(0);
        let mut own = None;
        for at in (0..self.pieces.len()).filter(|at| self.pieces[*at].is_space()) {
            match (self.own_at(at), own) {
                (None, _) if inside.contains(&at) => return None,
                (None, _) => {}
                (Some(number), Some(other)) if number != other => return None,
                (number, _) => own = number,
            }
        }
        own
    }

    /// It without what [`Self::own`] tells.
    fn without_own(&self) -> Self {
        if self.own().is_none() {
            return self.clone();
        }
        let mut pieces = Vec::with_capacity(self.pieces.len());
        let mut at = 0;
        while at < self.pieces.len() {
            pieces.push(self.pieces[at].clone());
            if self.own_at(at).is_none() {
                at += 1;
                continue;
            }
            // The last two are what was added, and a zero before them only
            // held the place.
            let gaps = self.gaps_after(at);
            let had = self.pieces[at + 1..at + gaps - 1].iter();
            pieces.extend(had.filter(|gap| **gap != Piece::Gap(0.0)).cloned());
            at += 1 + gaps;
        }
        Self {
            pieces,
            ..self.clone()
        }
    }

    /// It with `number` after each of the pieces at `spaces`: one of its own
    /// to be told by later, or added to the one that is there.
    fn widened(&self, spaces: &[usize], number: f64, own: bool) -> Self {
        let mut pieces = Vec::with_capacity(self.pieces.len() + 2 * spaces.len());
        let mut at = 0;
        while at < self.pieces.len() {
            pieces.push(self.pieces[at].clone());
            if !spaces.contains(&at) {
                at += 1;
                continue;
            }
            let gaps = self.gaps_after(at);
            let had = self.pieces[at + 1..=at + gaps].iter().map(|gap| match gap {
                Piece::Gap(number) => *number,
                Piece::Glyph { .. } => 0.0,
            });
            let had: f64 = had.sum();
            if own {
                pieces.extend([had, 0.0, number].map(Piece::Gap));
            } else {
                pieces.push(Piece::Gap(had + number));
            }
            at += 1 + gaps;
        }
        Self {
            pieces,
            ..self.clone()
        }
    }

    /// Its new `Tw`, if it gets one.
    pub(super) fn word_spacing(&self) -> Option<f64> {
        self.word_spacing
    }

    /// As the operand of a `TJ`.
    pub(super) fn operand(&self) -> Vec<u8> {
        let mut out = vec![b'['];
        let mut codes: Vec<u8> = Vec::new();
        for piece in &self.pieces {
            match piece {
                Piece::Glyph { codes: glyph, .. } => codes.extend_from_slice(glyph),
                Piece::Gap(number) => {
                    if !codes.is_empty() {
                        out.extend_from_slice(&literal_string(&std::mem::take(&mut codes)));
                    }
                    out.extend_from_slice(format!(" {} ", format_number(*number)).as_bytes());
                }
            }
        }
        if !codes.is_empty() {
            out.extend_from_slice(&literal_string(&codes));
        }
        out.push(b']');
        out
    }
}

/// Whether this crate widened the spaces of `run`, one of `located`.
pub(crate) fn is_stretched(
    document: &Document,
    page_object: ObjectId,
    located: &LocatedContent,
    run: &LocatedTextRun,
) -> bool {
    // Only page content is ever justified.
    if run.operator != "TJ" || !run.form_path.is_empty() {
        return false;
    }
    let resources = scope_resources(document, page_object, &[]);
    let name = run.run.resource_font_name.as_str();
    let shown = || {
        let font = font_dictionary(document, &resources, name)?;
        let font = resolve_font(document, &font, name).ok()?;
        let stream = located.streams.get(run.stream_index)?;
        Shown::of(&font, stream.bytes.get(run.operand_span.clone())?)?.own()
    };
    shown().is_some()
}

/// How much wider something is than its own, in points of the page: what `Tw`
/// does, which another size leaves as it is, and what the numbers do.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Extra {
    words: f64,
    numbers: f64,
}

impl Extra {
    fn sum(self) -> f64 {
        self.words + self.numbers
    }

    fn over(self, natural: Self) -> Self {
        Self {
            words: self.words - natural.words,
            numbers: self.numbers - natural.numbers,
        }
    }
}

/// What makes a line of the file wider than it would be.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Filling {
    /// What `Tw` adds to a space where nothing is filled, in points.
    natural_words: f64,
    /// What the numbers of a `TJ` add to each, over what they would.
    numbers: f64,
}

/// What the lines of a paragraph say of having been justified.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Reading {
    /// Whether they go from edge to edge, all but the last, by more than
    /// chance.
    pub(super) justified: bool,
    /// Whether some of their spaces can be made narrower again.
    pub(super) stretched: bool,
    /// Whether the last line was filled like the others, as where a paragraph
    /// goes on in the next column.
    pub(super) fills_last: bool,
    /// What the file filled each line with.
    of_file: Vec<Option<Filling>>,
}

impl Reading {
    /// Why no edge can be asked of the lines: they are justified, and
    /// nothing says by how much.
    pub(super) fn edge_refusal(&self) -> Option<TextStyleRefusal> {
        (self.justified && !self.stretched).then_some(TextStyleRefusal::WordsPutApart)
    }
}

/// A run, and what is needed to go from its text space to the page.
#[derive(Clone)]
struct Part<'a> {
    run: &'a LocatedTextRun,
    shown: Shown,
}

impl Part<'_> {
    /// Points of the page along the way it reads, for one of its text space.
    fn scale(&self) -> f64 {
        let placement = &self.run.placement;
        let transform = placement.text_matrix.then(placement.ctm);
        transform.a.hypot(transform.b) * placement.advance.signum()
    }

    /// The number of a `TJ` that takes the pen `points` on at `factor` times
    /// the size.
    fn number(&self, points: f64, factor: f64) -> f64 {
        -1000.0 * points / (self.run.placement.advance_scale * factor * self.scale())
    }

    /// What `Tw` adds to a space, in points of the page.
    fn word_spacing(&self) -> f64 {
        let state = PaintState::read(&self.run.paint_state);
        let words = self.shown.word_spacing.unwrap_or(state.word_spacing);
        words * state.horizontal_scale * self.scale()
    }

    /// Without what `filling` says of its `spaces`, at `factor` times the
    /// size.
    fn emptied(&self, filling: Filling, spaces: &[usize], factor: f64) -> Shown {
        if spaces.is_empty() {
            return self.shown.clone();
        }
        let number = self.number(-filling.numbers * factor, factor);
        let mut shown = if filling.numbers.abs() > 1e-9 {
            self.shown.widened(spaces, number, false)
        } else {
            self.shown.clone()
        };
        if (self.over_natural(filling)).abs() > 1e-9 && self.reached(spaces) > 0 {
            let state = PaintState::read(&self.run.paint_state);
            let words = filling.natural_words / (state.horizontal_scale * self.scale());
            shown.word_spacing = Some(words);
        }
        shown
    }

    /// What `Tw` adds to each of its spaces over what it would.
    fn over_natural(&self, filling: Filling) -> f64 {
        self.word_spacing() - filling.natural_words
    }

    /// How many of `spaces` `Tw` reaches.
    fn reached(&self, spaces: &[usize]) -> usize {
        let is_reached =
            |at: &&usize| matches!(self.shown.pieces[**at], Piece::Glyph { word: true, .. });
        spaces.iter().filter(is_reached).count()
    }

    /// How much wider than the font has it the space at `at` is.
    fn extra(&self, at: usize) -> Extra {
        let pieces = &self.shown.pieces;
        let Piece::Glyph { word, .. } = pieces[at] else {
            return Extra::default();
        };
        let number = |piece: &Piece| match piece {
            Piece::Gap(number) => Some(*number),
            Piece::Glyph { .. } => None,
        };
        let after = pieces[at + 1..].iter().map_while(number);
        // What is between two spaces is the first one's.
        let before = pieces[..at].iter().rev().map_while(number);
        let before: Vec<f64> = before.collect();
        let follows_a_space =
            (at.checked_sub(before.len() + 1)).is_some_and(|before| pieces[before].is_space());
        let before = before.into_iter().filter(|_| !follows_a_space);
        let numbers: f64 = after.chain(before).sum();
        Extra {
            words: if word { self.word_spacing() } else { 0.0 },
            numbers: -numbers / 1000.0 * self.run.placement.advance_scale * self.scale(),
        }
    }
}

/// The lines of a paragraph, piece by piece.
#[derive(Clone)]
pub(super) struct Lines<'a>(Vec<Vec<Part<'a>>>);

impl<'a> Lines<'a> {
    /// The runs of `located` at the places in `lines`. `None` where one is in
    /// a form, which is not arranged, or cannot be read.
    pub(super) fn of(
        document: &Document,
        page_object: ObjectId,
        located: &'a LocatedContent,
        lines: &[Vec<usize>],
    ) -> Option<Self> {
        let resources = scope_resources(document, page_object, &[]);
        let mut fonts: HashMap<&str, FontInfo> = HashMap::new();
        let mut parts = Vec::with_capacity(lines.len());
        for line in lines {
            let mut of_line = Vec::with_capacity(line.len());
            for place in line {
                let run = &located.text_runs[*place];
                if !run.form_path.is_empty() {
                    return None;
                }
                let name = run.run.resource_font_name.as_str();
                if !fonts.contains_key(name) {
                    let font = font_dictionary(document, &resources, name)?;
                    fonts.insert(name, resolve_font(document, &font, name).ok()?);
                }
                let stream = located.streams.get(run.stream_index)?;
                let operand = stream.bytes.get(run.operand_span.clone())?;
                let shown = Shown::of(&fonts[name], operand)?;
                of_line.push(Part { run, shown });
            }
            parts.push(of_line);
        }
        Some(Self(parts))
    }

    /// Where the spaces of the line `at` that have a letter on both sides
    /// are, in each of its runs.
    fn spaces(&self, at: usize) -> Vec<Vec<usize>> {
        let line = &self.0[at];
        let lettered: Vec<bool> = line.iter().map(|part| part.shown.has_letters()).collect();
        let of_run = |(run, part): (usize, &Part)| {
            let pieces = &part.shown.pieces;
            let begun = lettered[..run].contains(&true);
            let goes_on = lettered[run + 1..].contains(&true);
            let is_inside = |space: &usize| {
                (begun || pieces[..*space].iter().any(Piece::is_letter))
                    && (goes_on || pieces[*space..].iter().any(Piece::is_letter))
            };
            let spaces = (0..pieces.len()).filter(|space| pieces[*space].is_space());
            spaces.filter(is_inside).collect()
        };
        line.iter().enumerate().map(of_run).collect()
    }

    /// How much wider than the font has them the spaces of the line `at` are.
    fn extras(&self, at: usize) -> Vec<Extra> {
        let spaces = self.spaces(at);
        let parts = self.0[at].iter().zip(&spaces);
        parts
            .flat_map(|(part, spaces)| spaces.iter().map(|space| part.extra(*space)))
            .collect()
    }

    /// The same of its runs that do not have this crate's mark.
    fn unmarked_extras(&self, at: usize) -> Vec<Extra> {
        let spaces = self.spaces(at);
        let parts = self.0[at].iter().zip(&spaces);
        parts
            .filter(|(part, _)| part.shown.own().is_none())
            .flat_map(|(part, spaces)| spaces.iter().map(|space| part.extra(*space)))
            .collect()
    }

    /// What `Tw` would add to a space of the line `last`, which has none, in
    /// points of the page. It may only have what a line above was filled with,
    /// so it is the least any of those at `full` has: they are never made
    /// wider to be taken back.
    fn words_of_state(&self, last: usize, full: impl Iterator<Item = usize>) -> f64 {
        let of_line = |at: usize| {
            let mut parts = self.0[at].iter();
            parts
                .find(|part| part.run.run.font_kind != pdf_document::FontKind::EmbeddedComposite)
                .map(Part::word_spacing)
        };
        let words = of_line(last).unwrap_or(0.0);
        let of_full: Vec<f64> = full.filter_map(of_line).collect();
        let same = |other: &f64| (other - words).abs() <= 1e-9;
        if of_full.iter().all(same) {
            return words;
        }
        // Less than nothing only ever narrows a line that was too long.
        of_full.into_iter().fold(words, f64::min).max(0.0)
    }

    fn is_own(&self) -> bool {
        let mut parts = self.0.iter().flatten();
        parts.any(|part| part.shown.own().is_some())
    }

    /// The same without what this crate widened their spaces by.
    fn without_own(&self) -> Self {
        let mut lines = self.clone();
        for part in lines.0.iter_mut().flatten() {
            part.shown = part.shown.without_own();
        }
        lines
    }

    /// Whether some words of the line `at` are apart without a space.
    fn is_put_apart(&self, at: usize) -> bool {
        let line = &self.0[at];
        let inside = |part: &Part| {
            let mut gaps = part.shown.pieces.iter();
            gaps.any(|piece| matches!(piece, Piece::Gap(number) if -number > 1000.0 * WORD_GAP))
        };
        let between = |pair: &[Part]| {
            let (a, b) = (pair[0].run.run.bbox, pair[1].run.run.bbox);
            b.x - (a.x + a.width) > WORD_GAP * a.height
        };
        line.iter().any(inside) || line.windows(2).any(between)
    }

    /// Whether they are justified, by where the letters of each are, the
    /// lines being `em` tall. That they go from edge to edge is not enough:
    /// the first of two lines often does, and so do lines of as many letters
    /// that are all as wide. So their spaces have to be wider too, or, where
    /// they have none, their words apart in two lines or more.
    pub(super) fn read(&self, letters: &[Option<Rect>], em: f64) -> Reading {
        let own = self.is_own();
        let mut reading = Reading {
            justified: false,
            stretched: own,
            fills_last: false,
            of_file: vec![None; self.0.len()],
        };
        let lines: Vec<(usize, Rect)> = (letters.iter().enumerate())
            .filter_map(|(at, letters)| letters.map(|letters| (at, letters)))
            .collect();
        let Some(((last, end), full)) = lines.split_last() else {
            return reading;
        };
        let right = |bbox: &Rect| bbox.x + bbox.width;
        let from = lines.iter().map(|line| line.1.x).fold(f64::MAX, f64::min);
        let to = (lines.iter().map(|line| right(&line.1))).fold(f64::MIN, f64::max);
        let near = |a: f64, b: f64| (a - b).abs() <= EXACT_EDGE * em;
        let fills = |bbox: &Rect| near(bbox.x, from) && near(right(bbox), to);
        let is_filled =
            !full.is_empty() && near(end.x, from) && full.iter().all(|line| fills(&line.1));
        if !own && !is_filled {
            return reading;
        }

        let of_state = || Extra {
            words: self.words_of_state(*last, full.iter().map(|line| line.0)),
            numbers: 0.0,
        };
        // What this crate added says nothing of what the file did.
        let bare = self.without_own();
        let is_full = !own && fills(end);
        let natural = if is_full {
            Extra::default()
        } else {
            mean(&bare.extras(*last)).unwrap_or_else(of_state)
        };
        let measured = if is_full { &lines[..] } else { full };
        let wider: Vec<(usize, Extra, bool)> = (measured.iter())
            .filter_map(|(at, _)| {
                // What the file did to a run that has this crate's mark was
                // made this crate's with it.
                let unmarked = self.unmarked_extras(*at);
                let is_marked = unmarked.is_empty();
                let extras = if is_marked {
                    bare.extras(*at)
                } else {
                    unmarked
                };
                let mut over = mean(&extras)?.over(natural);
                if own && extras.iter().all(|extra| extra.numbers == 0.0) {
                    // Typed again since: what kerns the last line is its own.
                    over.numbers = 0.0;
                }
                let is_clear =
                    (extras.iter()).all(|extra| extra.over(natural).sum() > CLEAR_STRETCH * em);
                let is_told = if is_marked {
                    // `Tw` is only ever another from line to line to fill
                    // them.
                    over.words.abs() > MIN_STRETCH * em
                } else {
                    is_clear || lines.len() > 2 && over.sum().abs() > MIN_STRETCH * em
                };
                Some((*at, over, is_told))
            })
            .collect();
        let sums = wider.iter().map(|(_, over, _)| over.sum());
        let (least, most) = sums.fold((f64::MAX, f64::MIN), |(least, most), over| {
            (least.min(over), most.max(over))
        });
        // As wide in every line, they are how the text is set.
        let differ = !is_full || most - least > MIN_STRETCH * em;
        for (at, over, _) in wider.iter().filter(|line| differ && line.2) {
            reading.of_file[*at] = Some(Filling {
                natural_words: natural.words,
                numbers: over.numbers,
            });
        }
        reading.stretched |= reading.of_file.iter().any(Option::is_some);
        // Filled before, it has a mark: with nothing where it was the longest.
        let mut own_of_last = (self.0[*last].iter()).filter_map(|part| part.shown.own());
        let was_filled = |number: f64| number != 0.0 || is_filled && fills(end);
        reading.fills_last = is_full && reading.stretched || own_of_last.any(was_filled);
        reading.justified = is_filled
            && (reading.stretched
                || wider.is_empty()
                    && full.len() > 1
                    && full.iter().all(|(at, _)| self.is_put_apart(*at)));
        reading
    }

    /// What each run shows with its spaces as they were before `reading` said
    /// they had been widened, at `factors` times its size.
    pub(super) fn taken_back(&self, reading: &Reading, factors: &[Vec<f64>]) -> Vec<Vec<Shown>> {
        let bare = self.without_own();
        let lines = bare.0.iter().enumerate().map(|(at, line)| {
            let spaces = bare.spaces(at);
            let part = |(run, part): (usize, &Part)| {
                let Some(mut filling) = reading.of_file[at] else {
                    return part.shown.clone();
                };
                if self.0[at][run].shown.own().is_some() {
                    filling.numbers = 0.0;
                }
                part.emptied(filling, &spaces[run], factors[at][run])
            };
            line.iter().enumerate().map(part).collect()
        });
        lines.collect()
    }

    /// What the run `run` of the line `at` shows with what the file filled it
    /// with as this crate's own, as long as it is at `factor` times its size.
    /// A line that was as wide by itself is marked with nothing at all, which
    /// still tells that the others were filled. `None` where none was.
    pub(super) fn converted(
        &self,
        reading: &Reading,
        (at, run): (usize, usize),
        factor: f64,
    ) -> Option<Shown> {
        let (part, spaces) = (&self.0[at][run], &self.spaces(at)[run]);
        let is_filled = reading.of_file.iter().any(Option::is_some);
        if !is_filled || spaces.is_empty() || part.shown.own().is_some() {
            return None;
        }
        let Some(filling) = reading.of_file[at] else {
            return Some(part.shown.widened(spaces, 0.0, true));
        };
        // The same for each, though `Tw` may not have reached them all.
        let reached = part.reached(spaces) as f64 / spaces.len() as f64;
        let each = part.over_natural(filling) * reached + filling.numbers * factor;
        let mut emptied = part.emptied(filling, spaces, factor);
        // The numbers put into a run have its spaces at other places.
        let glyphs = |shown: &Shown| -> Vec<usize> {
            let all = 0..shown.pieces.len();
            all.filter(|at| shown.pieces[*at].is_space()).collect()
        };
        let now_at = |shown: &Shown, wanted: &dyn Fn(usize) -> bool| -> Vec<usize> {
            let places = glyphs(&part.shown).into_iter().zip(glyphs(shown));
            places
                .filter(|(had, _)| wanted(*had))
                .map(|(_, has)| has)
                .collect()
        };
        if emptied.word_spacing.is_some() {
            // The spaces around the line had it too, and fill nothing.
            let around = |at: usize| !spaces.contains(&at) && part.reached(&[at]) > 0;
            let around = now_at(&emptied, &around);
            let number = part.number(part.over_natural(filling), factor);
            emptied = emptied.widened(&around, number, false);
        }
        let spaces = now_at(&emptied, &|at| spaces.contains(&at));
        Some(emptied.widened(&spaces, part.number(each, factor), true))
    }

    /// The runs of the line `at`, that show `shown`, `room` points of the
    /// page longer over all of its spaces, in letters `em` tall. One that needs
    /// no room is marked too, or what kerns its spaces could later be taken
    /// for what the file filled it with.
    pub(super) fn filled(
        &self,
        at: usize,
        shown: Vec<Shown>,
        (room, em): (f64, f64),
        factors: &[f64],
    ) -> Result<Vec<Shown>, TextStyleRefusal> {
        let line = Self(vec![(self.0[at].iter().zip(shown))
            .map(|(part, shown)| Part {
                run: part.run,
                shown,
            })
            .collect()]);
        let spaces = line.spaces(0);
        let count: usize = spaces.iter().map(Vec::len).sum();
        let parts = line.0.into_iter().flatten();
        if room <= 1e-9 {
            let marked = parts.zip(&spaces);
            return Ok(marked
                .map(|(part, spaces)| part.shown.widened(spaces, 0.0, true))
                .collect());
        }
        if count == 0 {
            if room <= EXACT_EDGE * em {
                return Ok(parts.map(|part| part.shown).collect());
            }
            return Err(TextStyleRefusal::NoSpaces);
        }
        let each = room / count as f64;
        if each > MAX_STRETCH * em {
            return Err(TextStyleRefusal::GapsTooWide);
        }
        let filled = parts
            .zip(&spaces)
            .zip(factors)
            .map(|((part, spaces), factor)| {
                part.shown.widened(spaces, part.number(each, *factor), true)
            });
        Ok(filled.collect())
    }

    /// Whether that is what the run `run` of the line `at` shows already.
    pub(super) fn shows(&self, at: usize, run: usize, shown: &Shown) -> bool {
        self.0[at][run].shown == *shown
    }
}

fn mean(extras: &[Extra]) -> Option<Extra> {
    let count = extras.len() as f64;
    (!extras.is_empty()).then(|| Extra {
        words: extras.iter().map(|extra| extra.words).sum::<f64>() / count,
        numbers: extras.iter().map(|extra| extra.numbers).sum::<f64>() / count,
    })
}

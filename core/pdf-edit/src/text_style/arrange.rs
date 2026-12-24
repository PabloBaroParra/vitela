//! Which text can be arranged as a paragraph (#967): its lines put to the
//! left, the centre or the right of the box they share, or closer and further
//! apart. [`super::set_text_style`] does it.
//!
//! No word changes line and nothing around the paragraph moves, so what is
//! asked first is that nothing of it is left behind: that it is all there, is
//! not painted twice, and that no line goes on in text that is not part of it.
//! And that nothing comes to lie between its lines, or under one that was
//! clear of it, except what follows below: there is no other way to make room.
//!
//! A line is where its letters are. The spaces it ends in, or is pushed in
//! by, are not seen, so no edge goes by them.
//!
//! Whether lines are one paragraph is asked of them alone. The page can group
//! them otherwise once they are arranged (`group_picked_runs`), and then a
//! click on it picks only some of them.
//!
//! Lines with text beside each of them, in columns or a table, go to an edge
//! but keep their spacing, which is that of the rows. Cells one above the
//! other with nothing beside them are not told from a paragraph, whatever is
//! ruled between them. And lines set askew, however
//! little, are not level and are refused.
//!
//! Justified text is aligned left as well, which all but its last line is by
//! any edge. That it is more is told by the spaces between its words
//! ([`super::stretch`]), which another edge takes back.

use lopdf::{Document, ObjectId};
use pdf_document::{Arrange, ContentItemId, LineAlign, Rect, StyledText, TextRun};

use super::stretch::{Lines, Reading};
use super::write::{changes_of, refused, Change};
use super::{
    allowed, offers, place_of, styled_texts, TextChange, TextStyleOffer, TextStyleRefusal,
};
use crate::edit::scope_resources;
use crate::error::EditError;
use crate::group::{
    group_picked_runs, group_text_runs, has_rows_of_a_grid, lined_up, union, Alignment, TextBlock,
    TextLine, MAX_LEADING, MAX_OVERLAP, MAX_WORD_GAP, MIN_LEADING,
};
use crate::page_box::visible_page_box;
use crate::parse::{read_located_content, LocatedContent, LocatedTextRun};
use crate::restack::PageClips;

const JUSTIFIED: TextChange = TextChange {
    size: None,
    fill: None,
    letter_spacing: None,
    arrange: Some(Arrange {
        align: Some(LineAlign::Justified),
        leading: None,
    }),
};

/// What a shell shows of selected text, and what of it can be changed.
#[derive(Debug, Clone, PartialEq)]
pub struct TextOffer {
    /// One per run asked about.
    pub runs: Vec<TextStyleOffer>,
    /// `None` when they are not the lines of one paragraph.
    pub paragraph: Option<ParagraphOffer>,
}

/// How the lines of a paragraph are arranged.
#[derive(Debug, Clone, PartialEq)]
pub struct ParagraphOffer {
    /// The edge its lines have in common, which of a justified paragraph is
    /// the left one.
    pub alignment: Alignment,
    /// Whether its lines go from edge to edge, all but the last.
    pub justified: bool,
    /// From one baseline to the next, in points.
    pub leading: f64,
    /// Why they cannot be arranged otherwise.
    pub refusal: Option<TextStyleRefusal>,
    /// Why they cannot be put closer or further apart, where that is all.
    pub spacing_refusal: Option<TextStyleRefusal>,
    /// Why they cannot be justified, where that is all.
    pub justify_refusal: Option<TextStyleRefusal>,
    /// Why they cannot be taken from both edges to one, where that is all.
    pub edge_refusal: Option<TextStyleRefusal>,
    lined_up: [bool; 3],
    /// Whether some of its spaces are wider for the sake of the width.
    stretched: bool,
    evenly_spaced: bool,
}

impl ParagraphOffer {
    /// Whether its lines already are as `align` has them: also true of an
    /// edge that is not [`Self::alignment`], in lines of one width, but not
    /// where that would still take back what justified them.
    pub fn is_at(&self, align: LineAlign) -> bool {
        match align {
            LineAlign::To(edge) => self.lined_up[edge as usize] && !self.stretched,
            LineAlign::Justified => self.justified,
        }
    }

    /// Whether every line is as far below the one above as the next.
    pub fn is_evenly_spaced(&self) -> bool {
        self.evenly_spaced
    }
}

/// [`TextOffer`] of `runs`, in one reading of the page.
pub fn text_offer(
    document: &Document,
    page_object: ObjectId,
    runs: &[TextRun],
) -> Result<TextOffer, EditError> {
    let located = read_located_content(document, page_object)?;
    let places = places_of(&located, runs)?;
    let offers = offers(document, page_object, &located, runs)?;
    let paragraph = paragraph_of(&located, &places).map(|block| {
        let lines = lines_of(&located, &places, &block);
        let (letters, em) = letters_of(&located, &lines);
        let parts = Lines::of(document, page_object, &located, &lines);
        let reading = parts.map(|parts| parts.read(&letters, em));
        let letters: Vec<Rect> = letters.into_iter().flatten().collect();
        let leading = block.leading.unwrap_or_default();
        let clipped = || {
            let clips = PageClips::of(document, page_object, &located.streams)?;
            let known = |place: &usize| {
                let run = &located.text_runs[*place];
                clips.rectangles(run.stream_index, run.operation_span.start)
            };
            (places.iter().all(|place| known(place).is_some()))
                .then_some(())
                .ok_or(refused(TextStyleRefusal::Clipped))
        };
        let refusal = arrangeable(document, page_object, &located, &places)
            .map_err(refused)
            .and_then(|_| clipped());
        let text = text_of(&located, &places, runs, &block);
        let justified = changes_of(document, page_object, &located, &text, JUSTIFIED);
        let justify_refusal = justified.err().and_then(|error| match error {
            EditError::TextStyleRefused(refusal) => Some(refusal),
            _ => None,
        });
        ParagraphOffer {
            alignment: block.alignment,
            justified: reading.as_ref().is_some_and(|reading| reading.justified),
            leading,
            refusal: refusal.err().map(|error| match error {
                EditError::TextStyleRefused(refusal) => refusal,
                // A page that cannot be walked says nothing of its clips.
                _ => TextStyleRefusal::Clipped,
            }),
            spacing_refusal: spacing_of(&located, &block).err(),
            justify_refusal,
            edge_refusal: reading.as_ref().and_then(Reading::edge_refusal),
            stretched: reading.is_some_and(|reading| reading.stretched),
            lined_up: lined_up(&letters, em),
            evenly_spaced: (block.lines.windows(2)).all(|pair| {
                let step = pair[0].baseline - pair[1].baseline;
                (step - leading).abs() <= 0.001 * em
            }),
        }
    });
    Ok(TextOffer {
        runs: offers,
        paragraph,
    })
}

/// What to ask of `selected` so that a paragraph that is justified still is
/// after `asked`, a size or a letter spacing: to be filled again. `asked`
/// itself where it is none or cannot be.
pub fn kept_justified(
    document: &Document,
    page_object: ObjectId,
    selected: &[TextRun],
    asked: TextChange,
) -> Result<TextChange, EditError> {
    let is_aligned = asked.arrange.is_some_and(|arrange| arrange.align.is_some());
    if is_aligned || asked.size.is_none() && asked.letter_spacing.is_none() {
        return Ok(asked);
    }
    let filled = TextChange {
        arrange: Some(Arrange {
            align: Some(LineAlign::Justified),
            leading: asked.arrange.and_then(|arrange| arrange.leading),
        }),
        ..asked
    };
    let keeps = is_justified(document, page_object, selected)?
        && arranged_text(document, page_object, selected, filled).is_ok();
    Ok(if keeps { filled } else { asked })
}

/// Whether `selected`, runs of the page, are one whole paragraph that is
/// justified.
pub fn is_justified(
    document: &Document,
    page_object: ObjectId,
    selected: &[TextRun],
) -> Result<bool, EditError> {
    let located = read_located_content(document, page_object)?;
    let places = places_of(&located, selected)?;
    let Some(paragraph) = paragraph_of(&located, &places) else {
        return Ok(false);
    };
    let lines = lines_of(&located, &places, &paragraph);
    let (letters, em) = letters_of(&located, &lines);
    let parts = Lines::of(document, page_object, &located, &lines);
    Ok(parts.is_some_and(|parts| parts.read(&letters, em).justified))
}

/// `selected`, runs of the page, as the paragraph [`super::set_text_style`]
/// arranges as `asked`. Refused with the reason when it is no such paragraph
/// or that is nothing it can take.
pub fn arranged_text(
    document: &Document,
    page_object: ObjectId,
    selected: &[TextRun],
    asked: TextChange,
) -> Result<StyledText, EditError> {
    let located = read_located_content(document, page_object)?;
    let places = places_of(&located, selected)?;
    let block = arrangeable(document, page_object, &located, &places).map_err(refused)?;
    let text = text_of(&located, &places, selected, &block);
    let changes = changes_of(document, page_object, &located, &text, asked)?;
    if let Some(leading) = asked.arrange.and_then(|arrange| arrange.leading) {
        spacing_of(&located, &block).map_err(refused)?;
        let holds = |em: f64| {
            let ems = leading / asked.size.unwrap_or(em);
            (MIN_LEADING - 1e-9..=MAX_LEADING + 1e-9).contains(&ems)
        };
        if !block.lines.iter().all(|line| holds(line.bbox.height)) {
            return Err(refused(TextStyleRefusal::SpacingOutOfRange));
        }
    }
    let clips = PageClips::of(document, page_object, &located.streams)?;
    let page_box = visible_page_box(document, page_object);
    let stays = |change: &Change| stays_in(&clips, page_box, &located, change);
    if !changes.iter().all(stays) {
        return Err(refused(TextStyleRefusal::Clipped));
    }
    let now: Vec<Rect> = block.lines.iter().map(|line| line.bbox).collect();
    let after = block.lines.iter().map(|line| {
        let of_line = |change: &&Change| {
            let id = located.text_runs[change.place].run.id;
            line.runs.contains(&id)
        };
        let changed = changes.iter().filter(of_line);
        let boxes = changed.filter_map(|change| {
            let run = &located.text_runs[change.place];
            seen_after(run, change)
        });
        boxes.reduce(union).unwrap_or(line.bbox)
    });
    if gets_in_the_way(&now, &after.collect::<Vec<_>>(), &others(&located, &block)) {
        return Err(refused(TextStyleRefusal::InTheWay));
    }
    Ok(text)
}

/// `selected`, runs of a page that holds `all`, as the texts
/// [`super::set_text_style`] gives another size: as the page reads them
/// ([`styled_texts`]), but for a paragraph put to an edge that the page reads
/// as several texts. Each would grow by an edge and from a baseline of its
/// own, so it is one, with that edge.
///
/// That it was put there is only told by its lines being there exactly, and
/// the first two not at the left as well. Two lines nearly as wide as each
/// other, with no third, are one text aligned left to the page: put to the
/// right, they keep their left edge in another size.
pub fn sized_texts(
    document: &Document,
    page_object: ObjectId,
    all: &[TextRun],
    selected: &[TextRun],
) -> Result<Vec<StyledText>, EditError> {
    let as_read = styled_texts(all, selected);
    if as_read.len() < 2 {
        return Ok(as_read);
    }
    let located = read_located_content(document, page_object)?;
    let places = places_of(&located, selected)?;
    let block = arrangeable(document, page_object, &located, &places)
        .and_then(|block| spacing_of(&located, &block).map(|_| block));
    let put_there = |block: &TextBlock| {
        let (letters, em) = letters_of(&located, &lines_of(&located, &places, block));
        let letters: Vec<Rect> = letters.into_iter().flatten().collect();
        let first_two = &letters[..letters.len().min(2)];
        lined_up(&letters, em)[block.alignment as usize]
            && !lined_up(first_two, em)[Alignment::Left as usize]
    };
    Ok(match block {
        Ok(block) if put_there(&block) => vec![text_of(&located, &places, selected, &block)],
        _ => as_read,
    })
}

/// `block`, made of the runs at `places`, with each run as `selected` has it.
fn text_of(
    located: &LocatedContent,
    places: &[usize],
    selected: &[TextRun],
    block: &TextBlock,
) -> StyledText {
    let run_of = |id: &ContentItemId| {
        let mut places = places.iter();
        let place = places.position(|place| located.text_runs[*place].run.id == *id);
        place.map(|at| selected[at].clone())
    };
    StyledText {
        lines: (block.lines.iter())
            .map(|line| line.runs.iter().filter_map(run_of).collect())
            .collect(),
        anchor: block.alignment.into(),
    }
}

fn places_of(located: &LocatedContent, runs: &[TextRun]) -> Result<Vec<usize>, EditError> {
    runs.iter().map(|run| place_of(located, run)).collect()
}

/// The runs at `places` as one paragraph of several lines, when that is all
/// they are: to the eye, or by the spaces a line is pushed in with.
fn paragraph_of(located: &LocatedContent, places: &[usize]) -> Option<TextBlock> {
    let runs = || places.iter().map(|place| &located.text_runs[*place]);
    let picked: Vec<TextRun> = runs().map(|run| run.run.clone()).collect();
    let one = |seen: Vec<Option<Rect>>| {
        let blocks = group_picked_runs(&picked, &seen);
        let [block] = <[TextBlock; 1]>::try_from(blocks).ok()?;
        (block.lines.len() > 1).then_some(block)
    };
    one(runs().map(seen).collect())
        .or_else(|| one(picked.iter().map(|run| Some(run.bbox)).collect()))
}

/// The places among `places` of the runs of each line of `block`.
fn lines_of(located: &LocatedContent, places: &[usize], block: &TextBlock) -> Vec<Vec<usize>> {
    let at = |id: &ContentItemId| {
        let mut places = places.iter().copied();
        places.find(|place| located.text_runs[*place].run.id == *id)
    };
    let of_line = |line: &TextLine| line.runs.iter().filter_map(at).collect();
    block.lines.iter().map(of_line).collect()
}

/// The letters of each of `lines`, the places of their runs, and how tall the
/// first of them is.
pub(super) fn letters_of(
    located: &LocatedContent,
    lines: &[Vec<usize>],
) -> (Vec<Option<Rect>>, f64) {
    let runs = |line: &[usize]| {
        line.iter()
            .map(|place| &located.text_runs[*place])
            .collect()
    };
    let runs: Vec<Vec<&LocatedTextRun>> = lines.iter().map(|line| runs(line)).collect();
    let letters =
        |line: &Vec<&LocatedTextRun>| line.iter().filter_map(|run| seen(run)).reduce(union);
    let tall = runs.first().into_iter().flatten();
    let em = tall.map(|run| run.run.bbox.height).fold(0.0, f64::max);
    (runs.iter().map(letters).collect(), em)
}

/// The text of the page that is not in `block` and can be read, by where its
/// letters are.
fn others(located: &LocatedContent, block: &TextBlock) -> Vec<Rect> {
    (located.text_runs.iter())
        .filter(|run| !block.runs.contains(&run.run.id))
        .filter_map(seen)
        .collect()
}

/// Where the letters of `run` are on the page; `None` when it has none.
fn seen(run: &LocatedTextRun) -> Option<Rect> {
    let placement = &run.placement;
    let [before, after] = placement.blanks?;
    if !is_level(run) || placement.advance == 0.0 {
        return Some(run.run.bbox);
    }
    let blanks = [before.advance, after.advance];
    Some(letters_in(run, 1.0, placement.advance, blanks))
}

/// [`seen`] once `change` is made to `run`.
fn seen_after(run: &LocatedTextRun, change: &Change) -> Option<Rect> {
    if !is_level(run) || run.placement.advance == 0.0 {
        return run.placement.blanks.map(|_| run.run.bbox);
    }
    let there = letters_in(run, change.factor, change.grown, change.blanks?);
    Some(Rect {
        x: there.x + change.shift.0,
        y: there.y + change.shift.1,
        ..there
    })
}

/// The box of the letters of `run` at `factor` times its size, `advance` long
/// with `before` and `after` of that blank, in its text space.
fn letters_in(run: &LocatedTextRun, factor: f64, advance: f64, blanks: [f64; 2]) -> Rect {
    let [before, after] = blanks;
    let had = run.run.bbox;
    // Of the page for one of its text space, whichever way that counts.
    let scale = had.width / run.placement.advance;
    // It grows about its baseline, a quarter of its height up.
    Rect {
        x: had.x + before * scale,
        y: had.y + 0.25 * had.height * (1.0 - factor),
        width: (advance - before - after) * scale,
        height: had.height * factor,
    }
}

/// The runs at `places` as a paragraph whose lines can be moved, whatever to.
fn arrangeable(
    document: &Document,
    page_object: ObjectId,
    located: &LocatedContent,
    places: &[usize],
) -> Result<TextBlock, TextStyleRefusal> {
    for place in places {
        let run = &located.text_runs[*place];
        let resources = scope_resources(document, page_object, &run.form_path);
        allowed(document, &resources, located, run).0?;
        if !run.form_path.is_empty() {
            return Err(TextStyleRefusal::InForm);
        }
        if !is_level(run) {
            return Err(TextStyleRefusal::NotLevel);
        }
    }
    let block = paragraph_of(located, places).ok_or(TextStyleRefusal::NotOneParagraph)?;
    let all: Vec<TextRun> = located
        .text_runs
        .iter()
        .map(|run| run.run.clone())
        .collect();
    let is_part = |run: &TextRun| block.runs.contains(&run.id);
    let twice = |line: &TextLine| {
        let copies = |run: &TextRun| !is_part(run) && is_copy(line, run);
        all.iter().any(copies)
    };
    if block.lines.iter().any(twice) {
        return Err(TextStyleRefusal::PaintedTwice);
    }
    let meets = |run: &TextRun, how: fn(f64, f64) -> bool| {
        let mut lines = block.lines.iter();
        lines.any(|line| beside(line.bbox, run.bbox).is_some_and(|(gap, em)| how(gap, em)))
    };
    // Whether the page has the very same paragraph is not asked. Spread over
    // the text below, its lines read as lines apart or as going on in that
    // text, and it can still be drawn together again.
    let (parts, others): (Vec<_>, Vec<_>) = all.into_iter().partition(is_part);
    let covered = |run: &TextRun| meets(run, |gap, em| gap < -MAX_OVERLAP * em);
    let around = others.iter().filter(|run| !covered(run)).cloned();
    let around: Vec<TextRun> = parts.into_iter().chain(around).collect();
    let left_behind = group_text_runs(&around).into_iter().any(|other| {
        other.runs.iter().any(|id| block.runs.contains(id))
            && !other.runs.iter().all(|id| block.runs.contains(id))
    });
    if left_behind {
        return Err(TextStyleRefusal::NotOneParagraph);
    }
    let goes_on = |run: &TextRun| {
        meets(run, |gap, em| {
            (-MAX_OVERLAP * em..=MAX_WORD_GAP * em).contains(&gap)
        })
    };
    if (others.iter()).any(|run| !run.text.trim().is_empty() && goes_on(run)) {
        return Err(TextStyleRefusal::SharedLine);
    }
    // Text between them may be what they were spread over: then they can be
    // drawn together above it, and what else is asked of them is for the edit
    // to refuse.
    let now: Vec<Rect> = block.lines.iter().map(|line| line.bbox).collect();
    let others = self::others(located, &block);
    let together: Vec<Rect> = (now.iter().enumerate())
        .map(|(at, line)| Rect {
            y: now[0].y - MIN_LEADING * now[0].height * at as f64,
            ..*line
        })
        .collect();
    let between = (others.iter()).any(|other| is_between(&now, *other) && !lies_over(&now, *other));
    if between && gets_in_the_way(&now, &together, &others) {
        return Err(TextStyleRefusal::InTheWay);
    }
    Ok(block)
}

/// Whether the lines of `block` can be put closer or further apart: not where
/// each keeps a row with text beside it, a cell or a line of another column.
/// To an edge of their own box they go without leaving it.
fn spacing_of(located: &LocatedContent, block: &TextBlock) -> Result<(), TextStyleRefusal> {
    let all: Vec<TextRun> = (located.text_runs.iter())
        .map(|run| run.run.clone())
        .collect();
    if has_rows_of_a_grid(&all, block) {
        return Err(TextStyleRefusal::TextBeside);
    }
    Ok(())
}

/// Whether `other` paints what `line` says, or some of it, where the line
/// says it.
fn is_copy(line: &TextLine, other: &TextRun) -> bool {
    let over = beside(line.bbox, other.bbox).is_some_and(|(gap, em)| gap < -MAX_OVERLAP * em);
    let letters =
        |text: &str| -> Vec<char> { text.chars().filter(|c| !c.is_whitespace()).collect() };
    if !over {
        return false;
    }
    let (of_line, of_other) = (letters(&line.text), letters(&other.text));
    if of_line.is_empty() || of_other.is_empty() {
        return false;
    }
    let near =
        |a: (f64, f64), b: (f64, f64), by: f64| (a.0 - b.0).abs() <= by && (a.1 - b.1).abs() <= by;
    let ends = |bbox: Rect| (bbox.x, bbox.x + bbox.width);
    let em = line.bbox.height;
    // Letters that cannot be read are all the same.
    if of_other.contains(&'\u{FFFD}') {
        return near(ends(line.bbox), ends(other.bbox), 0.5 * em);
    }
    let ((long, whole), (short, part)) = if of_line.len() < of_other.len() {
        ((of_other, other.bbox), (of_line, line.bbox))
    } else {
        ((of_line, line.bbox), (of_other, other.bbox))
    };
    // About where they are among the rest, as if all were as wide.
    let each = whole.width / long.len() as f64;
    long.windows(short.len()).enumerate().any(|(at, letters)| {
        let from = whole.x + each * at as f64;
        let place = (from, from + each * short.len() as f64);
        letters == short && near(place, ends(part), em + 0.1 * whole.width)
    })
}

/// Whether `other` is between two of `lines` that follow one another, over
/// the stretch either of them covers.
fn is_between(lines: &[Rect], other: Rect) -> bool {
    lines.windows(2).any(|pair| {
        let margin = 0.2 * pair[0].height;
        baseline(other) < baseline(pair[0]) - margin
            && baseline(other) > baseline(pair[1]) + margin
            && across(union(pair[0], pair[1]), other) > 0.0
    })
}

/// Whether one of `others` is between the lines once they are at `after`, or
/// under one that was clear of it at `now`. What is below the last of them is
/// where they may go, and a watermark over them is no worse off.
fn gets_in_the_way(now: &[Rect], after: &[Rect], others: &[Rect]) -> bool {
    let below = |other: Rect| {
        (now.last()).is_some_and(|last| baseline(other) < baseline(*last) - 0.2 * last.height)
    };
    others.iter().any(|other| {
        let mut lines = now.iter().zip(after);
        let comes_over = lines.any(|(now, after)| !covers(*now, *other) && covers(*after, *other));
        !lies_over(now, *other) && (is_between(after, *other) || !below(*other) && comes_over)
    })
}

/// Whether `other` is a watermark or the like: far taller than one of `lines`
/// that it is painted over or under.
fn lies_over(lines: &[Rect], other: Rect) -> bool {
    (lines.iter()).any(|line| other.height > 2.0 * line.height && covers(*line, other))
}

/// Whether `line` and `other` are painted over each other.
fn covers(line: Rect, other: Rect) -> bool {
    let em = line.height.min(other.height);
    let up = (line.y + line.height).min(other.y + other.height) - line.y.max(other.y);
    up > MAX_OVERLAP * em && across(line, other) > 0.1 * em
}

fn baseline(bbox: Rect) -> f64 {
    bbox.y + 0.25 * bbox.height
}

/// How much two boxes share from left to right.
fn across(a: Rect, b: Rect) -> f64 {
    (a.x + a.width).min(b.x + b.width) - a.x.max(b.x)
}

/// Whether `run` reads from left to right along the page, letters up.
pub(crate) fn is_level(run: &LocatedTextRun) -> bool {
    let placed = run.placement.text_matrix.then(run.placement.ctm);
    let forward = placed.a * run.placement.advance.signum();
    forward > 0.0 && placed.b.abs() <= 1e-6 * placed.a.abs() && placed.d > 0.0
}

/// How far the text in `other` is from the line in `line`, before or after
/// it, less than nothing where they overlap, and how tall they are. `None`
/// when they are not side by side.
fn beside(line: Rect, other: Rect) -> Option<(f64, f64)> {
    // A watermark is far taller, and what is little of that is much of a line.
    let height = line.height.max(other.height.min(2.0 * line.height));
    let shared = (line.y + line.height).min(other.y + other.height) - line.y.max(other.y);
    let gap = (other.x - (line.x + line.width)).max(line.x - (other.x + other.width));
    (shared >= 0.5 * line.height.min(other.height)).then_some((gap, height))
}

/// Whether nothing more of what is seen of a run is cut off after `change`
/// than was before, by its clips or the edge of the page.
fn stays_in(clips: &PageClips, page_box: Rect, located: &LocatedContent, change: &Change) -> bool {
    let run = &located.text_runs[change.place];
    let still = change.shift.0.abs() < 1e-9 && change.shift.1.abs() < 1e-9;
    let as_long = (change.grown - run.placement.advance).abs() < 1e-9;
    if still && as_long && change.factor == 1.0 {
        return true;
    }
    let Some(mut areas) = clips.rectangles(run.stream_index, run.operation_span.start) else {
        return false;
    };
    areas.push(page_box);
    let (Some(had), Some(has)) = (seen(run), seen_after(run, change)) else {
        return true;
    };
    let out = |bbox: Rect, area: Rect| {
        [
            area.x - bbox.x,
            area.y - bbox.y,
            bbox.x + bbox.width - area.x - area.width,
            bbox.y + bbox.height - area.y - area.height,
        ]
    };
    areas.iter().all(|area| {
        let (before, after) = (out(had, *area), out(has, *area));
        // Nothing of it was seen, so there is nothing to lose.
        let was_out = before[0] >= had.width
            || before[2] >= had.width
            || before[1] >= had.height
            || before[3] >= had.height;
        let mut sides = before.iter().zip(after);
        was_out || sides.all(|(before, after)| after <= before.max(0.0) + 1e-4)
    })
}

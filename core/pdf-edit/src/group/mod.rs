//! Text runs grouped into the blocks a reader sees (B25 P2, T-207).
//!
//! A real file rarely paints a phrase with one operator. A report generator
//! writes "PRESUPUESTO Nº 3.725/1" as three show-text operators, and to
//! [`crate::parse`] those are three runs, so content edit "selects by word".
//! This module joins runs that sit next to each other on one line into a
//! line, and lines stacked with a steady leading into a paragraph
//! ([`paragraph`]) — the [`TextBlock`] a shell can select, move, delete and
//! retype as a unit.
//!
//! A block is only a list of the runs it is made of, and every edit of it is
//! a [`Command::Batch`] of ordinary edits of those runs, so a block move or
//! delete is one undo step. Grouping itself measures nothing. Retyping a
//! paragraph does: [`retype_paragraph`] wraps the new text to the
//! paragraph's width, one line per run, which is the only reflow there is —
//! within the block, never pushing anything around it.

mod paragraph;
mod retype;

pub(crate) use paragraph::{lined_up, EXACT_EDGE, MAX_LEADING, MIN_LEADING};
pub use retype::retype_paragraph;

use std::collections::{HashMap, HashSet};

use pdf_document::{Command, ContentItemId, FontKind, LineAlign, LineAnchor, Rect, TextRun};

use paragraph::Edges;

/// The widest gap, as a fraction of the line's height, that still reads as
/// the space between two words. A space is about a quarter to a third of an
/// em and a run's box is about an em tall, so this admits one space and
/// keeps apart the much wider gap between two table columns.
pub(crate) const MAX_WORD_GAP: f64 = 0.4;

/// How far two runs may overlap, as a fraction of height, and still be next
/// to each other — kerning and rounding in the generator, not two runs drawn
/// on top of one another.
pub(crate) const MAX_OVERLAP: f64 = 0.2;

/// How far apart two runs' baselines and heights may be, as a fraction of
/// height, and still be one line in one size.
const LINE_TOLERANCE: f64 = 0.2;

/// A gap wider than this fraction of height is a space the file left out of
/// both runs' text, so the block's text gets one back.
const IMPLIED_SPACE: f64 = 0.15;

/// Runs that read as one piece of text: one line, or lines stacked into a
/// paragraph, in one font.
#[derive(Debug, Clone, PartialEq)]
pub struct TextBlock {
    /// The member runs' ids, line by line from the top, each line left to
    /// right. A run that joins nothing is a block of one, so every run is in
    /// exactly one block.
    pub runs: Vec<ContentItemId>,
    /// The union of the member runs' boxes.
    pub bbox: Rect,
    /// The lines' text, top to bottom, joined with `'\n'` — the line breaks
    /// a reader sees, so an editor shows the paragraph as it is laid out.
    /// A one-line block has no `'\n'`.
    pub text: String,
    /// The block's lines, top to bottom. One for a block that is not a
    /// paragraph.
    pub lines: Vec<TextLine>,
    /// The mean baseline-to-baseline distance, in points; `None` for one line.
    pub leading: Option<f64>,
    /// The edge the lines share. [`Alignment::Left`] for one line.
    pub alignment: Alignment,
}

/// One line of a [`TextBlock`]: runs next to each other on one baseline.
#[derive(Debug, Clone, PartialEq)]
pub struct TextLine {
    /// The member runs' ids, left to right.
    pub runs: Vec<ContentItemId>,
    /// The union of the member runs' boxes.
    pub bbox: Rect,
    /// The baseline of the line's first run, in page space — a quarter of
    /// the run's height above its box's bottom edge, the parser's convention.
    pub baseline: f64,
    /// The member runs' text joined left to right, with a space put back
    /// wherever the file left a word gap out of the text.
    pub text: String,
}

/// Which edge of a paragraph's lines lines up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Alignment {
    /// Left edges — also what a justified paragraph reads as.
    #[default]
    Left,
    /// Centres.
    Center,
    /// Right edges.
    Right,
}

impl From<Alignment> for LineAnchor {
    fn from(alignment: Alignment) -> Self {
        match alignment {
            Alignment::Left => Self::Left,
            Alignment::Center => Self::Center,
            Alignment::Right => Self::Right,
        }
    }
}

impl From<Alignment> for LineAlign {
    fn from(alignment: Alignment) -> Self {
        Self::To(alignment.into())
    }
}

/// Groups `runs` into blocks, in the paint order of each block's first run.
///
/// Two passes: runs next to each other on one baseline become a line, then
/// lines stacked with a steady leading on a shared edge become a paragraph
/// (see [`paragraph`] for exactly when).
///
/// Every run lands in exactly one block. Runs from different pages are never
/// joined, so passing a whole page's [`pdf_document::PageContent::text_runs`]
/// is the expected use.
pub fn group_text_runs(runs: &[TextRun]) -> Vec<TextBlock> {
    let lines: Vec<Line> = line_members(runs)
        .iter()
        .map(|members| line_of(runs, members))
        .collect();
    stacked(&lines, Edges::OfFirstTwo)
}

/// `runs`, picked out as one text, as the paragraphs they are by themselves,
/// each aligned by the edge that all of its lines share. `seen` is the part of
/// each run a reader sees, `None` for one of spaces only: a line is where its
/// letters are, and that is its box in what is returned.
///
/// Not how the page groups them ([`group_text_runs`]): that is what a retype
/// goes by, and lines this joins can be apart there.
pub(crate) fn group_picked_runs(runs: &[TextRun], seen: &[Option<Rect>]) -> Vec<TextBlock> {
    let lines: Vec<Line> = line_members(runs)
        .iter()
        .map(|members| {
            let mut line = line_of(runs, members);
            let letters = members.iter().filter_map(|&index| seen[index]);
            line.line.bbox = letters.reduce(union).unwrap_or(line.line.bbox);
            line
        })
        .collect();
    stacked(&lines, Edges::OfAll)
}

/// Whether two lines of `block` that follow one another are rows of a grid on
/// the page that holds `all`: see [`paragraph`].
pub(crate) fn has_rows_of_a_grid(all: &[TextRun], block: &TextBlock) -> bool {
    let lines: Vec<Line> = line_members(all)
        .iter()
        .map(|members| line_of(all, members))
        .collect();
    let place = |line: &TextLine| {
        let of_page = |other: &Line| line.runs.iter().any(|id| other.line.runs.contains(id));
        lines.iter().position(of_page)
    };
    let places: Vec<usize> = block.lines.iter().filter_map(place).collect();
    (places.windows(2)).any(|pair| paragraph::rows_of_a_grid(&lines, pair[0], pair[1]))
}

fn stacked(lines: &[Line], by: Edges) -> Vec<TextBlock> {
    let mut paragraphs = paragraph::stack(lines, by);
    paragraphs.sort_by_key(|paragraph| {
        paragraph
            .lines
            .iter()
            .map(|&line| lines[line].first_paint)
            .min()
    });
    paragraphs
        .into_iter()
        .map(|paragraph| block_of(lines, &paragraph.lines, paragraph.alignment(lines, by)))
        .collect()
}

/// Groups `runs` into one-line blocks: only the first pass of
/// [`group_text_runs`], so stacked lines never join into a paragraph. The
/// shells that edit a block as one line read blocks this way.
pub fn group_text_lines(runs: &[TextRun]) -> Vec<TextBlock> {
    let mut lines: Vec<Line> = line_members(runs)
        .iter()
        .map(|members| line_of(runs, members))
        .collect();
    lines.sort_by_key(|line| line.first_paint);
    (0..lines.len())
        .map(|index| block_of(&lines, &[index], Alignment::Left))
        .collect()
}

/// A line the first pass built, with what the second pass compares.
struct Line {
    line: TextLine,
    page: pdf_document::PageId,
    /// The line's font, every member's [`effective_font`].
    font: String,
    /// The tallest member run's height — the line's em.
    height: f64,
    /// The lowest paint index among the member runs.
    first_paint: usize,
}

/// The first pass: runs (by index) joined into lines, each left to right.
fn line_members(runs: &[TextRun]) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..runs.len()).collect();
    order.sort_by(|&a, &b| runs[a].bbox.x.total_cmp(&runs[b].bbox.x));

    // Each open line is the runs (by index) it holds so far, left to right,
    // and its own font so far.
    let mut lines: Vec<(Vec<usize>, &str)> = Vec::new();
    for index in order {
        let run = &runs[index];
        let font = effective_font(&run.resource_font_name);
        let best = lines
            .iter()
            .enumerate()
            .filter(|(_, (_, line_font))| *line_font == font)
            .filter_map(|(at, (members, _))| {
                let last = &runs[*members.last().expect("a line is never empty")];
                word_gap(last, run).map(|gap| (at, gap))
            })
            .min_by(|(_, a), (_, b)| a.total_cmp(b));
        match best {
            Some((at, _)) => lines[at].0.push(index),
            None => lines.push((vec![index], font)),
        }
    }
    lines.into_iter().map(|(members, _)| members).collect()
}

/// The gap from `left`'s end to `right`'s start, when `right` continues the
/// same line as the next word or fragment; `None` when it does not.
fn word_gap(left: &TextRun, right: &TextRun) -> Option<f64> {
    let height = left.bbox.height.max(right.bbox.height);
    if height <= 0.0
        || left.page != right.page
        || (left.bbox.y - right.bbox.y).abs() > LINE_TOLERANCE * height
        || (left.bbox.height - right.bbox.height).abs() > LINE_TOLERANCE * height
    {
        return None;
    }
    let gap = right.bbox.x - (left.bbox.x + left.bbox.width);
    (gap >= -MAX_OVERLAP * height && gap <= MAX_WORD_GAP * height).then_some(gap)
}

/// The font a run in `resource` groups as: the owner of a fallback font
/// (see [`crate::encoding::fallback::owner_of`]), else `resource` itself.
fn effective_font(resource: &str) -> &str {
    crate::encoding::fallback::owner_of(resource).unwrap_or(resource)
}

fn line_of(runs: &[TextRun], members: &[usize]) -> Line {
    let first = &runs[members[0]];
    let mut bbox = first.bbox;
    let mut text = first.text.clone();
    let mut height = first.bbox.height;
    for pair in members.windows(2) {
        let (left, right) = (&runs[pair[0]], &runs[pair[1]]);
        let gap = right.bbox.x - (left.bbox.x + left.bbox.width);
        let spaced =
            text.ends_with(char::is_whitespace) || right.text.starts_with(char::is_whitespace);
        if gap > IMPLIED_SPACE * left.bbox.height.max(right.bbox.height) && !spaced {
            text.push(' ');
        }
        text.push_str(&right.text);
        bbox = union(bbox, right.bbox);
        height = height.max(right.bbox.height);
    }
    Line {
        line: TextLine {
            runs: members.iter().map(|&index| runs[index].id).collect(),
            bbox,
            baseline: first.bbox.y + BASELINE_ABOVE_BOTTOM * first.bbox.height,
            text,
        },
        page: first.page,
        font: effective_font(&first.resource_font_name).to_string(),
        height,
        first_paint: members.iter().copied().min().unwrap_or_default(),
    }
}

/// Where a run's baseline sits above its box's bottom edge, as a fraction
/// of its height — the parser's box convention (one em tall, the descender
/// a quarter em), which `crate::insert_text_run` writes by as well.
const BASELINE_ABOVE_BOTTOM: f64 = 0.25;

fn block_of(lines: &[Line], members: &[usize], alignment: Alignment) -> TextBlock {
    let block_lines: Vec<TextLine> = members
        .iter()
        .map(|&index| lines[index].line.clone())
        .collect();
    let bbox = block_lines
        .iter()
        .map(|line| line.bbox)
        .reduce(union)
        .expect("a block has a line");
    let text = block_lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let leading = match block_lines.as_slice() {
        [first, .., last] => {
            Some((first.baseline - last.baseline) / (block_lines.len() - 1) as f64)
        }
        _ => None,
    };
    TextBlock {
        runs: block_lines
            .iter()
            .flat_map(|line| line.runs.iter().copied())
            .collect(),
        bbox,
        text,
        lines: block_lines,
        leading,
        alignment,
    }
}

pub(crate) fn union(a: Rect, b: Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    Rect {
        x,
        y,
        width: (a.x + a.width).max(b.x + b.width) - x,
        height: (a.y + a.height).max(b.y + b.height) - y,
    }
}

/// Moves every run of a block by the same offset, as one undo step.
///
/// `None` for an empty block — there is no command with nothing in it.
pub fn move_block(runs: &[TextRun], dx: f64, dy: f64) -> Option<Command> {
    batch(
        runs.iter()
            .map(|run| Command::MoveTextRun {
                item: run.clone(),
                to: Rect {
                    x: run.bbox.x + dx,
                    y: run.bbox.y + dy,
                    ..run.bbox
                },
            })
            .collect(),
    )
}

/// Removes every run of a block, as one undo step, last painted first.
pub fn remove_block(runs: &[TextRun]) -> Option<Command> {
    batch(retype::removals(runs))
}

/// Retypes a block: the first run (left to right) shows all of `text`, and
/// the others are removed, as one undo step.
///
/// The removals come **first**. Retyping the first run to something longer
/// pushes the text cursor, so a run after it in the same text object is no
/// longer where its snapshot says, and a save could not find it to remove.
///
/// `with_inserted_font` picks [`Command::ReplaceTextRunWithInsertedFont`] for
/// the first run instead of a retype in its own font — the same choice a
/// shell makes for a single composite-font run.
pub fn retype_block(runs: &[TextRun], text: &str, with_inserted_font: bool) -> Option<Command> {
    let (first, rest) = runs.split_first()?;
    let item = first.clone();
    let after = text.to_string();
    let retype = if with_inserted_font {
        Command::ReplaceTextRunWithInsertedFont { item, after }
    } else {
        Command::ReplaceTextRunContent { item, after }
    };
    let mut children: Vec<Command> = rest.iter().cloned().map(Command::RemoveTextRun).collect();
    children.push(retype);
    batch(children)
}

/// [`group_text_runs`], with every paragraph that holds a composite-font run
/// split back into its lines ([`group_text_lines`]) — the blocks a shell
/// with a multi-line editor reads.
///
/// A composite-font run is retyped in an inserted standard font, which a
/// paragraph retype refuses, so reading such a paragraph one block per line
/// keeps that one-line retype path working.
pub fn group_text_paragraphs(runs: &[TextRun]) -> Vec<TextBlock> {
    // Each run's place in paint order, and the composite ones, looked up once.
    let order: HashMap<ContentItemId, usize> = runs
        .iter()
        .enumerate()
        .map(|(index, run)| (run.id, index))
        .collect();
    let composite: HashSet<ContentItemId> = runs
        .iter()
        .filter(|run| run.font_kind == FontKind::EmbeddedComposite)
        .map(|run| run.id)
        .collect();
    group_text_runs(runs)
        .into_iter()
        .flat_map(|block| {
            if block.lines.len() > 1 && block.runs.iter().any(|id| composite.contains(id)) {
                // In paint order, as the page lists them.
                let mut members: Vec<usize> = block
                    .runs
                    .iter()
                    .filter_map(|id| order.get(id).copied())
                    .collect();
                members.sort_unstable();
                let members: Vec<TextRun> = members
                    .into_iter()
                    .map(|index| runs[index].clone())
                    .collect();
                group_text_lines(&members)
            } else {
                vec![block]
            }
        })
        .collect()
}

pub(super) fn batch(children: Vec<Command>) -> Option<Command> {
    (!children.is_empty()).then_some(Command::Batch(children))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_document::{FontKind, PageId};

    fn run(id: u64, x: f64, width: f64, text: &str) -> TextRun {
        TextRun {
            id: ContentItemId(id),
            page: PageId(0),
            bbox: Rect {
                x,
                y: 700.0,
                width,
                height: 10.0,
            },
            resource_font_name: "F1".to_string(),
            font_kind: FontKind::Standard14,
            text: text.to_string(),
        }
    }

    fn ids(block: &TextBlock) -> Vec<u64> {
        block.runs.iter().map(|id| id.0).collect()
    }

    /// A run on `baseline` in the parser's box convention, one em tall.
    fn stacked(id: u64, baseline: f64, text: &str, font_kind: FontKind) -> TextRun {
        TextRun {
            id: ContentItemId(id),
            page: PageId(0),
            bbox: Rect {
                x: 100.0,
                y: baseline - 2.5,
                width: 150.0,
                height: 10.0,
            },
            resource_font_name: "F1".to_string(),
            font_kind,
            text: text.to_string(),
        }
    }

    fn paragraph(font_kind: FontKind) -> [TextRun; 3] {
        [
            stacked(1, 700.0, "first line of", font_kind),
            stacked(2, 686.0, "the paragraph and", font_kind),
            stacked(3, 672.0, "its end.", font_kind),
        ]
    }

    #[test]
    fn a_paragraph_without_a_composite_run_reads_as_one_block() {
        let runs = paragraph(FontKind::Standard14);
        let blocks = group_text_paragraphs(&runs);
        assert_eq!(blocks, group_text_runs(&runs));
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].lines.len(), 3);
    }

    #[test]
    fn a_paragraph_with_a_composite_run_reads_one_block_per_line() {
        let mut runs = paragraph(FontKind::Standard14);
        runs[1].font_kind = FontKind::EmbeddedComposite;
        assert_eq!(group_text_runs(&runs).len(), 1, "a paragraph to split");

        let blocks = group_text_paragraphs(&runs);

        assert_eq!(blocks, group_text_lines(&runs));
        assert_eq!(blocks.len(), 3);
        assert!(blocks.iter().all(|block| block.lines.len() == 1));
    }

    /// The reference file's heading: three operators, one phrase.
    #[test]
    fn touching_fragments_on_one_line_are_one_block() {
        let runs = [
            run(1, 100.0, 50.0, "PRESUPUES"),
            run(2, 150.0, 40.0, "TO Nº 3"),
            run(3, 190.0, 30.0, ".725/1"),
        ];
        let blocks = group_text_runs(&runs);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].text, "PRESUPUESTO Nº 3.725/1");
        assert_eq!(ids(&blocks[0]), [1, 2, 3]);
        assert_eq!(
            blocks[0].bbox,
            Rect {
                x: 100.0,
                y: 700.0,
                width: 120.0,
                height: 10.0
            }
        );
    }

    #[test]
    fn a_word_gap_joins_and_puts_the_space_back() {
        let runs = [run(1, 100.0, 30.0, "Hola"), run(2, 133.0, 30.0, "mundo")];
        let blocks = group_text_runs(&runs);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].text, "Hola mundo");
    }

    #[test]
    fn a_space_already_in_the_text_is_not_doubled() {
        let runs = [run(1, 100.0, 30.0, "Hola "), run(2, 133.0, 30.0, "mundo")];
        assert_eq!(group_text_runs(&runs)[0].text, "Hola mundo");
    }

    /// A table: "Cantidad" and "Precio" are columns, not one phrase.
    #[test]
    fn a_column_gap_keeps_runs_apart() {
        let runs = [
            run(1, 100.0, 40.0, "Cantidad"),
            run(2, 160.0, 30.0, "Precio"),
        ];
        assert_eq!(group_text_runs(&runs).len(), 2);
    }

    #[test]
    fn runs_on_different_lines_are_not_joined() {
        let mut below = run(2, 130.0, 30.0, "abajo");
        below.bbox.y = 685.0;
        let runs = [run(1, 100.0, 30.0, "arriba"), below];
        assert_eq!(group_text_runs(&runs).len(), 2);
    }

    #[test]
    fn a_change_of_font_ends_the_block() {
        let mut bold = run(2, 130.0, 30.0, "negrita");
        bold.resource_font_name = "F2".to_string();
        let runs = [run(1, 100.0, 30.0, "normal"), bold];
        assert_eq!(group_text_runs(&runs).len(), 2);
    }

    /// A letter the line's font lacked, written in a fallback font, is part
    /// of the line — and the paragraph — around it.
    #[test]
    fn a_fallback_stretch_continues_the_line_and_the_paragraph() {
        let mut letter = run(2, 130.0, 6.0, "ñ");
        letter.resource_font_name = "VFb1.F1".to_string();
        let mut below = run(4, 100.0, 40.0, "segunda");
        below.bbox.y = 688.0;
        let runs = [
            run(1, 100.0, 30.0, "peque"),
            letter,
            run(3, 136.0, 10.0, "as"),
            below,
        ];

        let blocks = group_text_runs(&runs);

        assert_eq!(blocks.len(), 1, "{blocks:?}");
        assert_eq!(blocks[0].text, "pequeñas\nsegunda");
    }

    /// A line that starts with the fallback stretch still reads in its own
    /// font, so it stacks under a line in that font.
    #[test]
    fn a_line_led_by_a_fallback_stretch_keeps_its_own_font() {
        let mut letter = run(3, 100.0, 6.0, "Ñ");
        letter.bbox.y = 688.0;
        letter.resource_font_name = "VFb1.F1".to_string();
        let mut rest = run(4, 106.0, 30.0, "andú");
        rest.bbox.y = 688.0;
        let runs = [run(1, 100.0, 40.0, "primera"), letter, rest];

        let blocks = group_text_runs(&runs);

        assert_eq!(blocks.len(), 1, "{blocks:?}");
        assert_eq!(blocks[0].text, "primera\nÑandú");
    }

    /// A fallback stretch never bridges two different fonts of the file's
    /// own: the line keeps the font of its first own-font run.
    #[test]
    fn a_fallback_stretch_does_not_join_two_file_fonts() {
        let mut letter = run(2, 115.0, 5.0, "é");
        letter.resource_font_name = "VFb1.F1".to_string();
        let mut bold = run(3, 122.0, 20.0, "Bold");
        bold.resource_font_name = "F2".to_string();
        let blocks = group_text_runs(&[run(1, 100.0, 15.0, "caf"), letter, bold]);
        assert_eq!(blocks.len(), 2, "{blocks:?}");
        assert_eq!(blocks[0].text, "café");

        let mut letter = run(2, 110.0, 5.0, "ñ");
        letter.resource_font_name = "VFb1.F1".to_string();
        let runs = [run(1, 100.0, 10.0, "a"), letter, run(3, 115.0, 10.0, "b")];
        assert_eq!(group_text_runs(&runs).len(), 1);
    }

    /// Nor does a line wholly in a fallback font bridge two paragraphs in
    /// different fonts.
    #[test]
    fn a_fallback_line_does_not_join_two_file_fonts_into_a_paragraph() {
        let mut middle = run(2, 100.0, 40.0, "ñ");
        middle.bbox.y = 688.0;
        middle.resource_font_name = "VFb1.F1".to_string();
        let mut bold = run(3, 100.0, 40.0, "Bold");
        bold.bbox.y = 676.0;
        bold.resource_font_name = "F2".to_string();
        let runs = [run(1, 100.0, 40.0, "plain"), middle, bold];
        assert_eq!(group_text_runs(&runs).len(), 2);
    }

    /// A fallback stretch joins the font it was written for, not whatever
    /// line lies to its left: a bold label before a word that starts with
    /// a fallback letter keeps the letter with its word.
    #[test]
    fn a_fallback_stretch_joins_its_own_font_not_the_line_to_its_left() {
        let mut label = run(1, 100.0, 30.0, "Label:");
        label.resource_font_name = "F2".to_string();
        let mut letter = run(2, 133.0, 6.0, "Ñ");
        letter.resource_font_name = "VFb1.F1".to_string();
        let blocks = group_text_runs(&[label, letter, run(3, 139.0, 20.0, "andú")]);
        let texts: Vec<&str> = blocks.iter().map(|block| block.text.as_str()).collect();
        assert_eq!(texts, ["Label:", "Ñandú"], "{blocks:?}");
    }

    /// Only this crate's reserved names relax the rule: a font that merely
    /// starts like one is a different font.
    #[test]
    fn a_name_that_only_looks_like_a_fallback_still_ends_the_block() {
        let mut other = run(2, 130.0, 30.0, "otra");
        other.resource_font_name = "VFbX".to_string();
        let runs = [run(1, 100.0, 30.0, "normal"), other];
        assert_eq!(group_text_runs(&runs).len(), 2);
    }

    #[test]
    fn a_change_of_size_ends_the_block() {
        let mut big = run(2, 130.0, 30.0, "grande");
        big.bbox.height = 16.0;
        let runs = [run(1, 100.0, 30.0, "chico"), big];
        assert_eq!(group_text_runs(&runs).len(), 2);
    }

    /// Paint order and reading order disagree: a generator may draw the end
    /// of a line first. The block still reads left to right.
    #[test]
    fn a_block_reads_left_to_right_whatever_the_paint_order() {
        let runs = [run(1, 133.0, 30.0, "mundo"), run(2, 100.0, 30.0, "Hola")];
        let blocks = group_text_runs(&runs);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].text, "Hola mundo");
        assert_eq!(ids(&blocks[0]), [2, 1]);
    }

    #[test]
    fn every_run_is_in_exactly_one_block_in_paint_order() {
        let mut other_line = run(3, 100.0, 30.0, "c");
        other_line.bbox.y = 600.0;
        let runs = [
            run(1, 100.0, 30.0, "a"),
            run(2, 300.0, 30.0, "b"),
            other_line,
            run(4, 130.0, 30.0, "d"),
        ];
        let blocks = group_text_runs(&runs);
        let all: Vec<Vec<u64>> = blocks.iter().map(ids).collect();
        assert_eq!(all, vec![vec![1, 4], vec![2], vec![3]]);
    }

    #[test]
    fn a_zero_height_run_stays_on_its_own() {
        let mut flat = run(2, 130.0, 30.0, "x");
        flat.bbox.height = 0.0;
        let mut first = run(1, 100.0, 30.0, "y");
        first.bbox.height = 0.0;
        assert_eq!(group_text_runs(&[first, flat]).len(), 2);
    }

    #[test]
    fn nothing_groups_into_nothing() {
        assert!(group_text_runs(&[]).is_empty());
    }

    #[test]
    fn a_block_moves_every_run_by_the_same_offset() {
        let runs = [run(1, 100.0, 30.0, "Hola"), run(2, 133.0, 30.0, "mundo")];
        let Some(Command::Batch(children)) = move_block(&runs, 10.0, -5.0) else {
            panic!("a block move is a batch");
        };
        let destinations: Vec<(f64, f64)> = children
            .iter()
            .map(|child| match child {
                Command::MoveTextRun { to, .. } => (to.x, to.y),
                other => panic!("unexpected {other:?}"),
            })
            .collect();
        assert_eq!(destinations, [(110.0, 695.0), (143.0, 695.0)]);
    }

    #[test]
    fn a_block_removal_removes_every_run() {
        let runs = [run(1, 100.0, 30.0, "Hola"), run(2, 133.0, 30.0, "mundo")];
        assert_eq!(
            remove_block(&runs),
            Some(Command::Batch(vec![
                Command::RemoveTextRun(runs[1].clone()),
                Command::RemoveTextRun(runs[0].clone()),
            ]))
        );
    }

    #[test]
    fn a_block_retype_removes_the_rest_before_retyping_the_first() {
        let runs = [run(1, 100.0, 30.0, "Hola"), run(2, 133.0, 30.0, "mundo")];
        assert_eq!(
            retype_block(&runs, "Chau mundo", false),
            Some(Command::Batch(vec![
                Command::RemoveTextRun(runs[1].clone()),
                Command::ReplaceTextRunContent {
                    item: runs[0].clone(),
                    after: "Chau mundo".to_string(),
                },
            ]))
        );
        assert!(matches!(
            retype_block(&runs[..1], "x", true),
            Some(Command::Batch(children))
                if matches!(children[..], [Command::ReplaceTextRunWithInsertedFont { .. }])
        ));
    }

    /// The grouping on boxes the parser measured, not hand-made ones: the
    /// reference file's split heading, then a column far to its right.
    #[test]
    fn a_parsed_heading_is_one_block_and_a_far_column_is_another() {
        let (document, page) = crate::fixture::document_with_content(
            b"BT /F1 12 Tf 100 700 Td (PRESUPUES) Tj (TO N 3) Tj (.725/1) Tj               200 0 Td (Total) Tj ET",
            crate::fixture::helvetica_resources(),
        );
        let runs = crate::read_page_object_content(&document, page, PageId(0))
            .expect("readable page")
            .text_runs;
        assert_eq!(runs.len(), 4);

        let texts: Vec<String> = group_text_runs(&runs)
            .into_iter()
            .map(|block| block.text)
            .collect();
        assert_eq!(texts, ["PRESUPUESTO N 3.725/1", "Total"]);
    }

    /// The whole retype, written: the block reads back as one run with all
    /// of the text, and nothing else is left on the line.
    #[test]
    fn a_retyped_block_reads_back_as_one_run() {
        let (mut document, page) = crate::fixture::document_with_content(
            b"BT /F1 12 Tf 100 700 Td (PRESUPUES) Tj (TO) Tj ET",
            crate::fixture::helvetica_resources(),
        );
        let runs = crate::read_page_object_content(&document, page, PageId(0))
            .expect("readable page")
            .text_runs;
        let Some(Command::Batch(children)) = retype_block(&runs, "FACTURA", false) else {
            panic!("a retype is a batch");
        };
        for child in &children {
            match child {
                Command::RemoveTextRun(run) => {
                    crate::remove_text_run(&mut document, page, run).expect("removable")
                }
                Command::ReplaceTextRunContent { item, after } => {
                    crate::replace_text_run(&mut document, page, item, after).expect("retypable")
                }
                other => panic!("unexpected {other:?}"),
            }
        }

        let after = crate::read_page_object_content(&document, page, PageId(0))
            .expect("readable page")
            .text_runs;
        let texts: Vec<&str> = after.iter().map(|run| run.text.as_str()).collect();
        assert_eq!(texts, ["FACTURA"]);
    }

    #[test]
    fn an_empty_block_builds_no_command() {
        assert_eq!(move_block(&[], 1.0, 1.0), None);
        assert_eq!(remove_block(&[]), None);
        assert_eq!(retype_block(&[], "x", false), None);
    }
}

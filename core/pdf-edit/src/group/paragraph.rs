//! Lines stacked into paragraphs — the second pass of [`super::group_text_runs`].
//!
//! A line joins the paragraph above it when the two read as consecutive
//! lines of one piece of text:
//!
//! - same page, same font (a fallback stretch counts as its owner's), sizes
//!   within [`SIZE_TOLERANCE`];
//! - the baseline step is a plausible leading, between [`MIN_LEADING`] and
//!   [`MAX_LEADING`] ems, and every step after the first stays within
//!   [`LEADING_TOLERANCE`] of it — a bigger gap is a paragraph break;
//! - the lines share an edge (left, centre or right, within
//!   [`EDGE_TOLERANCE`]) and overlap horizontally;
//! - no other line sits between them, and they are not two rows of a grid —
//!   a table, or columns of prose — where each has a neighbour on its own
//!   baseline and those neighbours stack too.
//!
//! Which edge that is goes by the first two lines, except where all the lines
//! are asked about: see [`Edges`].
//!
//! Everything is measured in the paragraph's em: the height of its lines.

use super::{union, Alignment, Line, LINE_TOLERANCE};
use pdf_document::Rect;

/// How far a line's size may differ from the paragraph's, as a fraction of
/// the size — rounding in the generator, not a second size of type.
const SIZE_TOLERANCE: f64 = 0.1;

/// The tightest baseline step that is still two lines, in ems: set solid
/// with a little negative leading.
pub(crate) const MIN_LEADING: f64 = 0.9;

/// The widest baseline step that is still one paragraph, in ems.
///
/// Typeset text sits between 1.0 and 1.5; 2.4 also admits double spacing,
/// which the shipped sample uses (14 pt type on a 32 pt step, 2.29 em) for
/// a sentence that runs on over three lines. A blank line in such a layout
/// doubles the step, which the steady-leading rule then refuses.
pub(crate) const MAX_LEADING: f64 = 2.4;

/// How far a later step may drift from the first, in ems, and still be the
/// same leading.
const LEADING_TOLERANCE: f64 = 0.15;

/// How far two lines' shared edge may be out of line, in ems.
const EDGE_TOLERANCE: f64 = 0.5;

/// How far apart the edges of lines that were put there may be, in ems: what
/// a file's few decimals make of it.
pub(crate) const EXACT_EDGE: f64 = 0.01;

/// The same for a leading at one of its limits, for [`Edges::OfAll`].
const LIMIT_SLACK: f64 = 0.001;

/// How the edge a paragraph is aligned by is told from its lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Edges {
    /// The first that its first two lines share, left before centre before
    /// right; a line below that is off it starts another paragraph. How a
    /// page is read, and what a paragraph is laid out again by.
    OfFirstTwo,
    /// Any that all of its lines share: two lines nearly as wide as each
    /// other share all three, and the third tells which it is. For lines
    /// already picked out as one text, that may have been put there by it.
    OfAll,
}

const EDGES: [Alignment; 3] = [Alignment::Left, Alignment::Center, Alignment::Right];

/// A paragraph being built: its lines (indices into the pass's lines) top to
/// bottom, which of [`EDGES`] it can still be aligned by, and the first baseline step.
pub(super) struct Paragraph {
    pub(super) lines: Vec<usize>,
    edges: [bool; 3],
    step: Option<f64>,
}

impl Paragraph {
    /// The edge its lines read as aligned by: the first they share, left
    /// before centre before right. For [`Edges::OfAll`] one they line up on
    /// exactly goes before one they are only near: text put to the right
    /// whose lines are nearly as wide as each other is not left-aligned.
    pub(super) fn alignment(&self, lines: &[Line], by: Edges) -> Alignment {
        let first = |wanted: [bool; 3]| {
            let mut edges = EDGES.into_iter().zip(wanted);
            edges.find_map(|(edge, wanted)| wanted.then_some(edge))
        };
        let exact = (by == Edges::OfAll).then(|| {
            let boxes: Vec<Rect> = self.lines.iter().map(|&at| lines[at].line.bbox).collect();
            let exact = lined_up(&boxes, lines[self.lines[0]].height);
            [0, 1, 2].map(|at| self.edges[at] && exact[at])
        });
        exact
            .and_then(first)
            .or_else(|| first(self.edges))
            .unwrap_or_default()
    }
}

/// On which of [`EDGES`] the lines in `boxes`, `em` tall, line up exactly.
pub(crate) fn lined_up(boxes: &[Rect], em: f64) -> [bool; 3] {
    EDGES.map(|alignment| {
        let at = boxes.iter().map(|bbox| edge(alignment, *bbox));
        let (low, high) = at.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| {
            (low.min(at), high.max(at))
        });
        high - low <= EXACT_EDGE * em
    })
}

/// Whether lines `em` tall and `leading` apart still read as one paragraph.
fn is_leading(leading: f64, em: f64, by: Edges) -> bool {
    let slack = match by {
        Edges::OfFirstTwo => 0.0,
        Edges::OfAll => LIMIT_SLACK,
    };
    ((MIN_LEADING - slack) * em..=(MAX_LEADING + slack) * em).contains(&leading)
}

/// Stacks `lines` into paragraphs. Every line lands in exactly one; a line
/// that joins nothing is a paragraph of one.
pub(super) fn stack(lines: &[Line], by: Edges) -> Vec<Paragraph> {
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (&lines[a], &lines[b]);
        a.page
            .cmp(&b.page)
            .then(b.line.baseline.total_cmp(&a.line.baseline))
            .then(a.line.bbox.x.total_cmp(&b.line.bbox.x))
    });

    let mut paragraphs: Vec<Paragraph> = Vec::new();
    for index in order {
        let best = paragraphs
            .iter()
            .enumerate()
            .filter_map(|(at, paragraph)| {
                joins(lines, paragraph, index, by).map(|(step, edges)| (at, step, edges))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match best {
            Some((at, step, edges)) => {
                let paragraph = &mut paragraphs[at];
                paragraph.lines.push(index);
                paragraph.step.get_or_insert(step);
                paragraph.edges = edges;
            }
            None => paragraphs.push(Paragraph {
                lines: vec![index],
                edges: [true; 3],
                step: None,
            }),
        }
    }
    paragraphs
}

/// The baseline step and the edges still shared when line `next` continues
/// `paragraph`; `None` when it does not.
fn joins(
    lines: &[Line],
    paragraph: &Paragraph,
    next: usize,
    by: Edges,
) -> Option<(f64, [bool; 3])> {
    let last_index = *paragraph.lines.last()?;
    let (first, last, below) = (&lines[paragraph.lines[0]], &lines[last_index], &lines[next]);
    let em = last.height;
    if em <= 0.0
        || last.page != below.page
        || last.font != below.font
        || (below.height - em).abs() > SIZE_TOLERANCE * em
    {
        return None;
    }

    let step = last.line.baseline - below.line.baseline;
    if !is_leading(step, em, by) {
        return None;
    }
    if paragraph
        .step
        .is_some_and(|first_step| (step - first_step).abs() > LEADING_TOLERANCE * em)
    {
        return None;
    }
    if overlap(last.line.bbox, below.line.bbox) <= 0.0 {
        return None;
    }

    let mut edges = paragraph.edges;
    for (shared, alignment) in edges.iter_mut().zip(EDGES) {
        *shared &= aligned(alignment, first.line.bbox, below.line.bbox, em);
    }
    let shared = edges.iter().position(|shared| *shared)?;
    if by == Edges::OfFirstTwo {
        edges = [0, 1, 2].map(|edge| edge == shared);
    }

    if line_between(lines, last_index, next) || rows_of_a_grid(lines, last_index, next) {
        return None;
    }
    Some((step, edges))
}

fn aligned(alignment: Alignment, first: Rect, other: Rect, em: f64) -> bool {
    (edge(alignment, first) - edge(alignment, other)).abs() <= EDGE_TOLERANCE * em
}

/// Where the edge of `rect` that `alignment` names is.
fn edge(alignment: Alignment, rect: Rect) -> f64 {
    match alignment {
        Alignment::Left => rect.x,
        Alignment::Center => rect.x + rect.width / 2.0,
        Alignment::Right => rect.x + rect.width,
    }
}

/// How much two boxes overlap horizontally; zero or less when they do not.
fn overlap(a: Rect, b: Rect) -> f64 {
    (a.x + a.width).min(b.x + b.width) - a.x.max(b.x)
}

/// Whether another line sits between `upper` and `lower`, over the stretch
/// either of them covers — a caption between two labels, a line in another
/// font. Joining across it would swallow it.
fn line_between(lines: &[Line], upper: usize, lower: usize) -> bool {
    let (top, bottom) = (&lines[upper], &lines[lower]);
    let span = union(top.line.bbox, bottom.line.bbox);
    let margin = LINE_TOLERANCE * top.height;
    lines.iter().enumerate().any(|(index, line)| {
        index != upper
            && index != lower
            && line.page == top.page
            && line.line.baseline < top.line.baseline - margin
            && line.line.baseline > bottom.line.baseline + margin
            && overlap(line.line.bbox, span) > 0.0
    })
}

/// Whether `upper` and `lower` are two rows of a grid: each has a neighbour
/// on its own baseline, and those neighbours stack over each other as well.
///
/// That is a table — "1 | Ventana | 450,00" over "2 | Puerta | 890,00" —
/// whose cells line up exactly like short lines of a paragraph. It is also
/// two columns of prose, which this keeps line by line: conservative, since
/// a line a reader edits on its own is today's behaviour. A cell that wraps
/// beside a one-line row still joins: its second line has no neighbour.
pub(super) fn rows_of_a_grid(lines: &[Line], upper: usize, lower: usize) -> bool {
    let neighbours = |of: usize| {
        let line = &lines[of];
        let margin = LINE_TOLERANCE * line.height;
        lines.iter().enumerate().filter(move |(index, other)| {
            *index != of
                && other.page == line.page
                && (other.line.baseline - line.line.baseline).abs() <= margin
                && overlap(other.line.bbox, line.line.bbox) <= 0.0
        })
    };
    neighbours(upper).any(|(_, beside_upper)| {
        neighbours(lower)
            .any(|(_, beside_lower)| overlap(beside_upper.line.bbox, beside_lower.line.bbox) > 0.0)
    })
}

#[cfg(test)]
mod tests {
    use super::super::{group_picked_runs, group_text_runs, TextBlock};
    use super::*;
    use pdf_document::{ContentItemId, FontKind, PageId, Rect, TextRun};

    /// A run whose baseline is `baseline`, in the parser's box convention:
    /// one em tall, the bottom edge a quarter em below the baseline.
    fn run(id: u64, x: f64, baseline: f64, width: f64, height: f64, text: &str) -> TextRun {
        TextRun {
            id: ContentItemId(id),
            page: PageId(0),
            bbox: Rect {
                x,
                y: baseline - 0.25 * height,
                width,
                height,
            },
            resource_font_name: "F1".to_string(),
            font_kind: FontKind::Standard14,
            text: text.to_string(),
        }
    }

    fn texts(blocks: &[TextBlock]) -> Vec<&str> {
        blocks.iter().map(|block| block.text.as_str()).collect()
    }

    #[test]
    fn lines_with_a_steady_leading_and_one_left_edge_are_one_paragraph() {
        let runs = [
            run(1, 100.0, 700.0, 200.0, 10.0, "first line of"),
            run(2, 100.0, 686.0, 180.0, 10.0, "the paragraph and"),
            run(3, 100.0, 672.0, 90.0, 10.0, "its end."),
        ];
        let blocks = group_text_runs(&runs);
        assert_eq!(
            texts(&blocks),
            ["first line of\nthe paragraph and\nits end."]
        );
        let block = &blocks[0];
        assert_eq!(block.lines.len(), 3);
        assert_eq!(block.leading, Some(14.0));
        assert_eq!(block.alignment, Alignment::Left);
        assert_eq!(
            block.runs,
            [ContentItemId(1), ContentItemId(2), ContentItemId(3)]
        );
        let baselines: Vec<f64> = block.lines.iter().map(|line| line.baseline).collect();
        assert_eq!(baselines, [700.0, 686.0, 672.0]);
        assert_eq!(
            block.bbox,
            Rect {
                x: 100.0,
                y: 669.5,
                width: 200.0,
                height: 38.0
            }
        );
    }

    #[test]
    fn a_single_line_is_a_block_of_one_line_with_no_leading() {
        let blocks = group_text_runs(&[run(1, 100.0, 700.0, 50.0, 10.0, "alone")]);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].lines.len(), 1);
        assert_eq!(blocks[0].leading, None);
        assert_eq!(blocks[0].lines[0].text, "alone");
    }

    #[test]
    fn a_heading_far_above_the_body_is_a_block_of_its_own() {
        let runs = [
            run(1, 100.0, 740.0, 120.0, 10.0, "HEADING"),
            run(2, 100.0, 700.0, 200.0, 10.0, "body one"),
            run(3, 100.0, 686.0, 200.0, 10.0, "body two"),
        ];
        assert_eq!(
            texts(&group_text_runs(&runs)),
            ["HEADING", "body one\nbody two"]
        );
    }

    #[test]
    fn a_bigger_heading_right_above_the_body_is_a_block_of_its_own() {
        let runs = [
            run(1, 100.0, 718.0, 120.0, 14.0, "HEADING"),
            run(2, 100.0, 700.0, 200.0, 10.0, "body one"),
            run(3, 100.0, 686.0, 200.0, 10.0, "body two"),
        ];
        assert_eq!(
            texts(&group_text_runs(&runs)),
            ["HEADING", "body one\nbody two"]
        );
    }

    /// A gap that changes the leading is a paragraph break.
    #[test]
    fn a_change_of_leading_starts_a_new_paragraph() {
        let runs = [
            run(1, 100.0, 700.0, 200.0, 10.0, "a"),
            run(2, 100.0, 686.0, 200.0, 10.0, "b"),
            run(3, 100.0, 672.0, 200.0, 10.0, "c"),
            run(4, 100.0, 650.0, 200.0, 10.0, "d"),
            run(5, 100.0, 636.0, 200.0, 10.0, "e"),
        ];
        assert_eq!(texts(&group_text_runs(&runs)), ["a\nb\nc", "d\ne"]);
    }

    #[test]
    fn centred_lines_are_a_centred_paragraph() {
        let runs = [
            run(1, 200.0, 700.0, 200.0, 10.0, "a wide first line"),
            run(2, 240.0, 686.0, 120.0, 10.0, "a middle"),
            run(3, 270.0, 672.0, 60.0, 10.0, "end"),
        ];
        let blocks = group_text_runs(&runs);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].alignment, Alignment::Center);
    }

    #[test]
    fn right_aligned_lines_are_a_right_aligned_paragraph() {
        let runs = [
            run(1, 200.0, 700.0, 200.0, 10.0, "Calle Mayor 1"),
            run(2, 280.0, 686.0, 120.0, 10.0, "28001 Madrid"),
        ];
        let blocks = group_text_runs(&runs);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].alignment, Alignment::Right);
    }

    /// The page's own grouping goes by the first edge the first two lines
    /// share, and retype lays a paragraph out by it: neither a third line nor
    /// an edge they share more exactly changes which it is.
    #[test]
    fn the_first_edge_two_lines_share_is_the_edge_of_the_paragraph() {
        let read = |lines: &[(f64, f64)]| {
            let runs: Vec<TextRun> = (lines.iter().enumerate())
                .map(|(at, (x, width))| {
                    let baseline = 700.0 - 14.0 * at as f64;
                    run(at as u64, *x, baseline, *width, 10.0, "line")
                })
                .collect();
            let blocks = group_text_runs(&runs);
            let read = blocks.iter().map(|it| (it.lines.len(), it.alignment));
            read.collect::<Vec<_>>()
        };
        let (left, center) = (Alignment::Left, Alignment::Center);
        assert_eq!(
            read(&[(100.0, 300.0), (100.0, 300.0), (220.0, 60.0)]),
            [(2, left), (1, left)]
        );
        assert_eq!(read(&[(104.0, 296.0), (100.0, 300.0)]), [(2, left)]);
        assert_eq!(read(&[(103.0, 294.0), (100.0, 300.0)]), [(2, left)]);
        assert_eq!(
            read(&[(120.0, 260.0), (100.0, 300.0), (106.0, 288.0)]),
            [(3, center)]
        );
    }

    #[test]
    fn a_leading_past_the_limit_is_no_paragraph_by_however_little() {
        for (step, blocks) in [(8.999, 2), (9.001, 1), (23.999, 1), (24.001, 2)] {
            let runs = [
                run(1, 100.0, 700.0, 200.0, 10.0, "a"),
                run(2, 100.0, 700.0 - step, 200.0, 10.0, "b"),
            ];
            assert_eq!(group_text_runs(&runs).len(), blocks, "{step}");
        }
    }

    /// Lines picked out as one text, each a run with nothing but letters.
    fn picked(runs: &[TextRun]) -> Vec<TextBlock> {
        let seen: Vec<_> = runs.iter().map(|run| Some(run.bbox)).collect();
        group_picked_runs(runs, &seen)
    }

    /// Among picked lines the edge is told by all of them: the first two can
    /// be nearly as wide as each other, and share all three.
    #[test]
    fn picked_lines_are_aligned_by_the_edge_all_of_them_share() {
        for (part, alignment) in [(0.5, Alignment::Center), (1.0, Alignment::Right)] {
            let line = |id: u64, width: f64| {
                let baseline = 714.0 - 14.0 * id as f64;
                run(id, 300.0 - part * width, baseline, width, 10.0, "line")
            };
            let blocks = picked(&[line(1, 200.0), line(2, 197.0), line(3, 60.0)]);
            assert_eq!(blocks.len(), 1, "{alignment:?}");
            assert_eq!(blocks[0].alignment, alignment);
        }
    }

    /// Left is what they read as within half an em of it, unless they line up
    /// exactly on another edge and not on that one.
    #[test]
    fn an_edge_picked_lines_are_exactly_at_goes_before_one_they_are_near() {
        let read = |first: (f64, f64), second: (f64, f64)| {
            let blocks = picked(&[
                run(1, first.0, 700.0, first.1, 10.0, "a"),
                run(2, second.0, 686.0, second.1, 10.0, "b"),
            ]);
            assert_eq!(blocks.len(), 1);
            blocks[0].alignment
        };
        assert_eq!(read((100.0, 200.0), (103.0, 194.0)), Alignment::Center);
        assert_eq!(read((100.0, 200.0), (103.0, 197.0)), Alignment::Right);
        assert_eq!(read((100.0, 200.0), (100.0, 194.0)), Alignment::Left);
        assert_eq!(read((100.0, 200.0), (100.0, 200.0)), Alignment::Left);
        assert_eq!(read((100.0, 200.0), (102.0, 197.0)), Alignment::Left);
    }

    /// A file keeps its numbers to a few decimals, so a spacing they were
    /// given right at the limit is read back a hair past it.
    #[test]
    fn picked_lines_at_the_limit_are_still_a_paragraph() {
        for step in [8.99999, 24.00001] {
            let runs = [
                run(1, 100.0, 700.0, 200.0, 10.0, "a"),
                run(2, 100.0, 700.0 - step, 200.0, 10.0, "b"),
            ];
            assert_eq!(picked(&runs).len(), 1, "{step}");
        }
    }

    #[test]
    fn lines_on_no_common_edge_are_not_joined() {
        let runs = [
            run(1, 100.0, 700.0, 200.0, 10.0, "a"),
            run(2, 150.0, 686.0, 300.0, 10.0, "b"),
        ];
        assert_eq!(group_text_runs(&runs).len(), 2);
    }

    #[test]
    fn a_line_in_another_font_between_two_lines_keeps_them_apart() {
        let mut between = run(2, 100.0, 690.0, 200.0, 10.0, "other font");
        between.resource_font_name = "F2".to_string();
        let runs = [
            run(1, 100.0, 700.0, 200.0, 10.0, "above"),
            between,
            run(3, 100.0, 680.0, 200.0, 10.0, "below"),
        ];
        assert_eq!(group_text_runs(&runs).len(), 3);
    }

    /// Two columns of prose: no paragraph crosses the gutter.
    #[test]
    fn side_by_side_columns_are_never_joined_to_each_other() {
        let mut runs = Vec::new();
        for (row, baseline) in [700.0, 686.0, 672.0].into_iter().enumerate() {
            let row = row as u64;
            runs.push(run(10 + row, 72.0, baseline, 200.0, 10.0, "left column"));
            runs.push(run(20 + row, 320.0, baseline, 200.0, 10.0, "right column"));
        }
        for block in group_text_runs(&runs) {
            let left = block.runs.iter().all(|id| id.0 < 20);
            let right = block.runs.iter().all(|id| id.0 >= 20);
            assert!(left || right, "{block:?} crosses the gutter");
        }
    }

    /// A table's cells stack exactly like short lines of a paragraph; a row
    /// with cells beside it in step with the row below is a grid, not prose.
    #[test]
    fn table_cells_stay_blocks_of_their_own() {
        let mut runs = Vec::new();
        for (row, baseline) in [700.0, 686.0, 672.0].into_iter().enumerate() {
            let row = row as u64 * 10;
            runs.push(run(row + 1, 72.0, baseline, 30.0, 10.0, "1"));
            runs.push(run(row + 2, 150.0, baseline, 80.0, 10.0, "Ventana"));
            runs.push(run(row + 3, 300.0, baseline, 40.0, 10.0, "450,00"));
        }
        let blocks = group_text_runs(&runs);
        assert_eq!(blocks.len(), 9);
        assert!(blocks.iter().all(|block| block.lines.len() == 1));
    }

    /// A description that wraps inside a table cell is still a paragraph:
    /// only its first line has the quantity and price beside it.
    #[test]
    fn a_wrapped_cell_beside_a_single_line_row_is_a_paragraph() {
        let runs = [
            run(1, 72.0, 700.0, 30.0, 10.0, "1"),
            run(2, 150.0, 700.0, 120.0, 10.0, "Ventana corredera"),
            run(3, 300.0, 700.0, 40.0, 10.0, "450,00"),
            run(4, 150.0, 686.0, 110.0, 10.0, "de dos hojas"),
        ];
        let blocks = group_text_runs(&runs);
        assert!(texts(&blocks).contains(&"Ventana corredera\nde dos hojas"));
    }

    /// The shipped sample sets 14 pt body text 32 pt apart — a leading of
    /// 2.29 em, and still a paragraph a reader edits as one.
    #[test]
    fn a_double_spaced_paragraph_is_one_paragraph() {
        let runs = [
            run(
                1,
                72.0,
                604.0,
                300.0,
                14.0,
                "This file ships inside the app.",
            ),
            run(2, 72.0, 572.0, 290.0, 14.0, "can scroll, search, and print"),
            run(3, 72.0, 540.0, 200.0, 14.0, "no document of your own."),
        ];
        let blocks = group_text_runs(&runs);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].leading, Some(32.0));
    }

    #[test]
    fn the_shipped_samples_first_page_reads_as_heading_paragraph_and_closing_line() {
        let bytes = include_bytes!("../../../../assets/sample/vitela-sample.pdf");
        let document = lopdf::Document::load_mem(bytes).expect("the sample parses");
        let page = crate::page_object_id(&document, PageId(0)).expect("page one");
        let runs = crate::read_page_object_content(&document, page, PageId(0))
            .expect("readable page")
            .text_runs;
        let blocks = group_text_runs(&runs);
        assert_eq!(
            texts(&blocks),
            [
                "Vitela",
                "A sample document",
                "This file ships inside the app. It is here so you\n\
                 can scroll, search, and print straight away, with\n\
                 no document of your own required.",
                "Vitela is Spanish for vellum.",
            ]
        );
    }

    #[test]
    fn runs_on_different_pages_are_never_one_paragraph() {
        let mut other_page = run(2, 100.0, 686.0, 200.0, 10.0, "b");
        other_page.page = PageId(1);
        let runs = [run(1, 100.0, 700.0, 200.0, 10.0, "a"), other_page];
        assert_eq!(group_text_runs(&runs).len(), 2);
    }
}

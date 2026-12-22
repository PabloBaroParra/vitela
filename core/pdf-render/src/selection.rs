//! Text-selection geometry: turning a point on a page into a caret position,
//! a caret range into the rects a shell paints, and into the text it copies.
//!
//! Every shell needs the same three answers to drive a drag-select, and none
//! of them depend on a toolkit — they are arithmetic over the character rects
//! `text_runs` already returns. So they live here, beside [`find_matches`],
//! for the same reason that one does: one implementation shared by the GTK
//! client that links this crate directly and by the shells that reach it
//! through `pdf-ffi`, rather than four private copies that drift apart.
//!
//! [`find_matches`]: crate::text

use std::ops::Range;

use crate::text::{TextRect, TextRun};

/// A caret position: an index *between* characters, from 0 (before the first)
/// to the character count (after the last).
///
/// Carets rather than character indices because that is what a selection
/// actually is. With character indices a click that selects nothing is
/// unrepresentable — the smallest range covers one character — so a plain
/// click would always grab a glyph the user never dragged over.
pub type Caret = usize;

/// A page's characters flattened out of its runs: one entry per Unicode
/// scalar, in reading order, each with its PDF-space rect.
///
/// Built once per page and kept by the shell, because a drag-select asks
/// these questions on every pointer-motion event and re-flattening a
/// text-heavy page's runs each time would allocate thousands of rects per
/// mouse move.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageCharacters {
    characters: Vec<char>,
    bounds: Vec<TextRect>,
}

impl PageCharacters {
    /// Flattens a page's runs, keeping the two vectors the same length.
    ///
    /// `collect_text_runs` promises one rect per character, but a run that
    /// broke that promise would otherwise desynchronise text from geometry
    /// for the whole rest of the page — every later character would report
    /// its neighbour's rect. Truncating each run to the shorter of the two
    /// contains the damage to that run.
    pub fn from_runs(runs: &[TextRun]) -> Self {
        let mut characters = Vec::new();
        let mut bounds = Vec::new();
        for run in runs {
            let paired = run.text.chars().zip(run.character_bounds.iter().copied());
            for (character, rect) in paired {
                characters.push(character);
                bounds.push(rect);
            }
        }
        PageCharacters { characters, bounds }
    }

    pub fn len(&self) -> usize {
        self.characters.len()
    }

    pub fn is_empty(&self) -> bool {
        self.characters.is_empty()
    }

    /// The caret nearest to a point in PDF space (bottom-left origin), or
    /// `None` on a page with no positioned text.
    ///
    /// Resolves the line first and the column second — the same order a
    /// reader's eye uses. A single nearest-rect search would let a click in
    /// the wide margin beside a short line land on a character from the line
    /// above, whichever happened to be closer in a straight line.
    pub fn caret_at(&self, x_pt: f32, y_pt: f32) -> Option<Caret> {
        let line = self.line_at(y_pt)?;
        Some(self.caret_in_line(line, x_pt))
    }

    /// The caret range of the word under a point in PDF space, for a
    /// long-press or double-click that selects without dragging.
    ///
    /// The word never leaves its line: reading order puts the last word of
    /// one line right before the first word of the next, often with no
    /// whitespace character between them, so expanding across lines would
    /// glue the two together. A point on punctuation selects just that mark,
    /// and a point on whitespace selects nothing — there is no word there.
    pub fn word_at(&self, x_pt: f32, y_pt: f32) -> Option<Range<Caret>> {
        let line = self.line_at(y_pt)?;
        let hit = line
            .clone()
            .filter(|index| !is_degenerate(&self.bounds[*index]))
            .min_by(|left, right| {
                horizontal_gap(&self.bounds[*left], x_pt)
                    .total_cmp(&horizontal_gap(&self.bounds[*right], x_pt))
            })?;
        let character = self.characters[hit];
        if character.is_whitespace() {
            return None;
        }
        if !character.is_alphanumeric() {
            return Some(hit..hit + 1);
        }
        let in_word = |index: usize| self.is_word_character(index, line.clone());
        let start = (line.start..hit)
            .rev()
            .take_while(|index| in_word(*index))
            .last()
            .unwrap_or(hit);
        let end = (hit + 1..line.end)
            .take_while(|index| in_word(*index))
            .last()
            .map_or(hit + 1, |last| last + 1);
        Some(start..end)
    }

    /// Whether a character belongs to a word: a letter or digit, or an
    /// apostrophe with a letter or digit on both sides ("it's", "don’t"), so
    /// a quote that opens or closes a phrase is not swallowed into it.
    fn is_word_character(&self, index: usize, line: Range<usize>) -> bool {
        let character = self.characters[index];
        if character.is_alphanumeric() {
            return true;
        }
        let alphanumeric_at =
            |at: usize| line.contains(&at) && self.characters[at].is_alphanumeric();
        matches!(character, '\'' | '\u{2019}')
            && index > 0
            && alphanumeric_at(index - 1)
            && alphanumeric_at(index + 1)
    }

    /// The text covered by a caret range, for the clipboard.
    pub fn text_in(&self, range: Range<Caret>) -> String {
        self.clamp(range)
            .map(|index| self.characters[index])
            .collect()
    }

    /// The rects a shell paints for a caret range: one per visual line, not
    /// one per glyph.
    pub fn rects_in(&self, range: Range<Caret>) -> Vec<TextRect> {
        line_rects(&self.bounds[self.clamp(range)])
    }

    /// Clamps a caret range to the page and orders it, so a range built from
    /// a stale selection can only ever come up short, never panic.
    fn clamp(&self, range: Range<Caret>) -> Range<usize> {
        let end = range.end.min(self.characters.len());
        range.start.min(end)..end
    }

    /// The contiguous span of characters on the line nearest `y_pt`.
    ///
    /// Contiguity is sound because runs arrive in reading order, so a line is
    /// always a slice — never a scattered set of indices.
    fn line_at(&self, y_pt: f32) -> Option<Range<usize>> {
        let seed = (0..self.bounds.len())
            .filter(|index| !is_degenerate(&self.bounds[*index]))
            .min_by(|left, right| {
                vertical_gap(&self.bounds[*left], y_pt)
                    .total_cmp(&vertical_gap(&self.bounds[*right], y_pt))
            })?;
        let seed_rect = self.bounds[seed];

        // Degenerate characters are stepped over rather than treated as line
        // breaks: a space pdfium could not bound sits mid-line, and stopping
        // there would cut the line in two.
        let on_line = |index: usize| {
            let rect = &self.bounds[index];
            is_degenerate(rect) || shares_line(&seed_rect, rect)
        };
        let start = (0..seed)
            .rev()
            .take_while(|i| on_line(*i))
            .last()
            .unwrap_or(seed);
        let end = (seed + 1..self.bounds.len())
            .take_while(|i| on_line(*i))
            .last()
            .map_or(seed + 1, |last| last + 1);
        Some(start..end)
    }

    /// The caret within one line nearest `x_pt`: before the nearest character
    /// if the point falls in its left half, after it otherwise.
    fn caret_in_line(&self, line: Range<usize>, x_pt: f32) -> Caret {
        let nearest = line
            .clone()
            .min_by(|left, right| {
                horizontal_gap(&self.bounds[*left], x_pt)
                    .total_cmp(&horizontal_gap(&self.bounds[*right], x_pt))
            })
            .unwrap_or(line.start);
        let rect = &self.bounds[nearest];
        if x_pt >= rect.x_pt + rect.width_pt / 2.0 {
            nearest + 1
        } else {
            nearest
        }
    }
}

/// Collapses a reading-order run of character rects into one rect per visual
/// line.
///
/// A per-glyph highlight looks striped, because adjacent loose bounds leave
/// hairline gaps between them, and costs one draw call per character.
/// Unioning consecutive same-line characters yields the handful of bars a
/// user expects to see.
///
/// Shared by both things a shell highlights — a drag-selection and a search
/// match — because a [`TextMatch`](crate::text::TextMatch)'s bounds are the
/// same per-character rects in the same reading order.
pub fn line_rects(bounds: &[TextRect]) -> Vec<TextRect> {
    let mut lines = Vec::new();
    let mut current: Option<TextRect> = None;
    for rect in bounds.iter().copied() {
        // Degenerate rects are pdfium's fallback for glyphs it cannot bound —
        // typically whitespace. They carry no area to highlight, and letting
        // one start a line would anchor the union at a point rather than
        // around the text.
        if is_degenerate(&rect) {
            continue;
        }
        current = match current {
            Some(line) if shares_line(&line, &rect) => Some(union(line, rect)),
            Some(line) => {
                lines.push(line);
                Some(rect)
            }
            None => Some(rect),
        };
    }
    lines.extend(current);
    lines
}

/// Orders the two ends of a drag into a range.
///
/// The anchor is where the press landed and the focus where the pointer is
/// now, so dragging up or leftwards puts them in the wrong order — a case
/// every caller would otherwise have to remember on its own.
pub fn caret_range(anchor: Caret, focus: Caret) -> Range<Caret> {
    anchor.min(focus)..anchor.max(focus)
}

/// A rect placed in a shell's drawing space: top-left origin, y growing
/// downwards, scaled to the size the page is displayed at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedRect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// A page's `/Rotate` entry: the quarter-turn a viewer applies to the page
/// before drawing it, clockwise, as pdfium reports it for the page it just
/// rendered.
///
/// Its own type rather than `pdf_document::Rotation` because this crate
/// deliberately depends on nothing but pdfium — see `Cargo.toml`. The two
/// enumerate the same four states and the shells convert at the boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageRotation {
    #[default]
    None,
    Clockwise90,
    Clockwise180,
    Clockwise270,
}

impl PageRotation {
    /// Whether this turn swaps the page's width and height.
    fn is_quarter_turn(self) -> bool {
        matches!(self, PageRotation::Clockwise90 | PageRotation::Clockwise270)
    }

    /// The turn in degrees clockwise.
    pub fn degrees(self) -> f64 {
        match self {
            PageRotation::None => 0.0,
            PageRotation::Clockwise90 => 90.0,
            PageRotation::Clockwise180 => 180.0,
            PageRotation::Clockwise270 => 270.0,
        }
    }

    /// The turn in radians clockwise — the angle both `cairo_rotate` and
    /// `gsk_transform_rotate` take, each of which turns clockwise for a
    /// positive angle because both draw with y growing downwards.
    pub fn radians(self) -> f64 {
        self.degrees().to_radians()
    }
}

/// One page's drawn geometry, as pdfium reports it: the size it rasterizes
/// to and the turn that size already includes.
///
/// The two travel together because neither is usable alone — a shell that
/// knows only the size cannot tell an upright landscape page from a portrait
/// one turned on its side, and those two need different overlay transforms.
/// The origin travels with them for the same reason: see [`PagePlacement`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageGeometry {
    pub width_pt: f32,
    pub height_pt: f32,
    pub rotation: PageRotation,
    /// Where the drawn box's lower-left corner sits in page space.
    pub origin_x_pt: f32,
    pub origin_y_pt: f32,
}

impl PageGeometry {
    /// This page drawn at `scale` display units per point.
    pub fn placement(self, scale: f64) -> PagePlacement {
        PagePlacement {
            width_pt: self.width_pt,
            height_pt: self.height_pt,
            rotation: self.rotation,
            scale,
            origin_x_pt: self.origin_x_pt,
            origin_y_pt: self.origin_y_pt,
        }
    }
}

/// Everything the PDF→screen transform needs to know about one drawn page.
///
/// `width_pt`/`height_pt` are the page's size **as drawn**, i.e. with
/// `rotation` already applied — which is exactly what pdfium reports for a
/// page (`CPDF_Page` swaps the two for a quarter turn) and exactly what the
/// canvas lays the page out at. Content rects, by contrast, are always in the
/// page's *unrotated* space: a `/Rotate` is a viewing instruction and moves
/// nothing in the file. Reconciling those two is this type's whole job.
///
/// Page space does not have to start at the page's corner either: the drawn
/// box is the `/CropBox` on the `/MediaBox`, and a file may put its lower-left
/// corner anywhere. `origin_x_pt`/`origin_y_pt` are that corner, in the same
/// unrotated space as the content. A page starting at 0,0 is only the common
/// case, and assuming it shifts every overlay by exactly that corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PagePlacement {
    pub width_pt: f32,
    pub height_pt: f32,
    pub rotation: PageRotation,
    /// Display units per point.
    pub scale: f64,
    /// Where the drawn box's lower-left corner sits in page space.
    pub origin_x_pt: f32,
    pub origin_y_pt: f32,
}

/// The part of page space a reader sees, in points: what "inside the page"
/// and "the middle of the page" mean for anything placed in page space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisibleBounds {
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
    pub top: f64,
}

impl VisibleBounds {
    pub fn width(self) -> f64 {
        self.right - self.left
    }

    pub fn height(self) -> f64 {
        self.top - self.bottom
    }

    pub fn center(self) -> (f64, f64) {
        (
            (self.left + self.right) / 2.0,
            (self.bottom + self.top) / 2.0,
        )
    }
}

impl PagePlacement {
    /// An unrotated page at `scale` whose box starts at 0,0 — the placement
    /// every caller wanted before `/Rotate` was a thing this shell could
    /// produce.
    pub fn upright(width_pt: f32, height_pt: f32, scale: f64) -> Self {
        PagePlacement {
            width_pt,
            height_pt,
            rotation: PageRotation::None,
            scale,
            origin_x_pt: 0.0,
            origin_y_pt: 0.0,
        }
    }

    /// The drawn box's lower-left corner in page space.
    pub fn origin(self) -> (f64, f64) {
        (f64::from(self.origin_x_pt), f64::from(self.origin_y_pt))
    }

    /// The part of page space this page shows. Clamping to the page or
    /// centring on it goes through this, never through [`Self::unrotated`]
    /// alone, which says how big the page is but not where it starts.
    pub fn visible(self) -> VisibleBounds {
        let (left, bottom) = self.origin();
        let (width, height) = self.unrotated();
        VisibleBounds {
            left,
            bottom,
            right: left + width,
            top: bottom + height,
        }
    }

    /// The page's size in the unrotated space content rects live in — the
    /// drawn size, with a quarter turn's swap undone.
    pub fn unrotated(self) -> (f64, f64) {
        let (width, height) = (f64::from(self.width_pt), f64::from(self.height_pt));
        if self.rotation.is_quarter_turn() {
            (height, width)
        } else {
            (width, height)
        }
    }

    /// A `scale` of zero or worse would divide a pointer into infinity and
    /// hand [`PageCharacters::caret_at`] a NaN that compares false against
    /// everything, so it falls back to 1:1 rather than propagating the poison.
    fn usable_scale(self) -> f64 {
        if self.scale.is_finite() && self.scale > 0.0 {
            self.scale
        } else {
            1.0
        }
    }
}

/// Places a PDF-space rect on the page as it is drawn.
///
/// Three things happen here, and they happen here rather than in each shell's
/// paint code because getting either slightly wrong just looks like a
/// highlight sitting somewhere odd:
///
/// 1. **The origin.** The drawn box may start anywhere in page space, so its
///    lower-left corner is taken off first.
/// 2. **The flip.** PDF space has a bottom-left origin and every toolkit
///    draws from the top left.
/// 3. **The turn.** A page carrying `/Rotate` is rendered turned, but nothing
///    in the file moved: its text runs, images, form fields and annotations
///    are all still in the unrotated space. Painting them without the turn
///    puts every overlay on a rotated page in the wrong place — which is
///    exactly what it did before this argument existed.
pub fn place_rect(rect: TextRect, page: PagePlacement) -> PlacedRect {
    let (origin_x, origin_y) = page.origin();
    let (x, y) = (
        f64::from(rect.x_pt) - origin_x,
        f64::from(rect.y_pt) - origin_y,
    );
    let (width, height) = (f64::from(rect.width_pt), f64::from(rect.height_pt));
    let (drawn_width, drawn_height) = (f64::from(page.width_pt), f64::from(page.height_pt));
    // Each arm places the rect's *near* corner under the turn — the PDF-space
    // corner that ends up top-left once the page is turned — which is why the
    // far edges (`y + height`, `x + width`) appear where they do.
    let (left, top, placed_width, placed_height) = match page.rotation {
        PageRotation::None => (x, drawn_height - (y + height), width, height),
        PageRotation::Clockwise90 => (y, x, height, width),
        PageRotation::Clockwise180 => (drawn_width - (x + width), y, width, height),
        PageRotation::Clockwise270 => (
            drawn_width - (y + height),
            drawn_height - (x + width),
            height,
            width,
        ),
    };
    let scale = page.scale;
    PlacedRect {
        left: left * scale,
        top: top * scale,
        width: placed_width * scale,
        height: placed_height * scale,
    }
}

/// [`place_rect`] for a bare point — an ink polyline's vertex, which has no
/// height to subtract and no width to mirror.
pub fn place_point(point: (f64, f64), page: PagePlacement) -> (f64, f64) {
    let (origin_x, origin_y) = page.origin();
    let (x, y) = (point.0 - origin_x, point.1 - origin_y);
    let (drawn_width, drawn_height) = (f64::from(page.width_pt), f64::from(page.height_pt));
    let (left, top) = match page.rotation {
        PageRotation::None => (x, drawn_height - y),
        PageRotation::Clockwise90 => (y, x),
        PageRotation::Clockwise180 => (drawn_width - x, y),
        PageRotation::Clockwise270 => (drawn_width - y, drawn_height - x),
    };
    (left * page.scale, top * page.scale)
}

/// The inverse of [`place_point`]: a pointer position on a drawn page, back
/// into PDF space, ready for [`PageCharacters::caret_at`] — and for every
/// hit-test the shells run against content that is still unrotated.
pub fn point_to_pdf(x: f64, y: f64, page: PagePlacement) -> (f32, f32) {
    let scale = page.usable_scale();
    let (x, y) = (x / scale, y / scale);
    let (unrotated_width, unrotated_height) = page.unrotated();
    let (pdf_x, pdf_y) = match page.rotation {
        PageRotation::None => (x, unrotated_height - y),
        PageRotation::Clockwise90 => (y, x),
        PageRotation::Clockwise180 => (unrotated_width - x, y),
        PageRotation::Clockwise270 => (unrotated_width - y, unrotated_height - x),
    };
    let (origin_x, origin_y) = page.origin();
    ((pdf_x + origin_x) as f32, (pdf_y + origin_y) as f32)
}

fn is_degenerate(rect: &TextRect) -> bool {
    rect.width_pt <= 0.0 && rect.height_pt <= 0.0
}

/// Whether two rects overlap vertically, i.e. sit on the same line of text.
fn shares_line(a: &TextRect, b: &TextRect) -> bool {
    a.y_pt < b.y_pt + b.height_pt && b.y_pt < a.y_pt + a.height_pt
}

fn vertical_gap(rect: &TextRect, y_pt: f32) -> f32 {
    gap(rect.y_pt, rect.y_pt + rect.height_pt, y_pt)
}

fn horizontal_gap(rect: &TextRect, x_pt: f32) -> f32 {
    gap(rect.x_pt, rect.x_pt + rect.width_pt, x_pt)
}

/// Distance from a value to a span: zero inside it, else the shortfall.
fn gap(low: f32, high: f32, value: f32) -> f32 {
    if value < low {
        low - value
    } else if value > high {
        value - high
    } else {
        0.0
    }
}

fn union(a: TextRect, b: TextRect) -> TextRect {
    let left = a.x_pt.min(b.x_pt);
    let bottom = a.y_pt.min(b.y_pt);
    let right = (a.x_pt + a.width_pt).max(b.x_pt + b.width_pt);
    let top = (a.y_pt + a.height_pt).max(b.y_pt + b.height_pt);
    TextRect {
        x_pt: left,
        y_pt: bottom,
        width_pt: right - left,
        height_pt: top - bottom,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a run of single-width characters on one baseline, laid out left
    /// to right from `x_pt` — the shape of a line of text, in miniature.
    fn line(text: &str, x_pt: f32, y_pt: f32) -> TextRun {
        TextRun {
            text: text.to_string(),
            font_name: "Test".to_string(),
            font_size_pt: 10.0,
            character_bounds: (0..text.chars().count())
                .map(|offset| TextRect {
                    x_pt: x_pt + offset as f32 * 10.0,
                    y_pt,
                    width_pt: 10.0,
                    height_pt: 10.0,
                })
                .collect(),
        }
    }

    /// Two stacked lines: "ab" at y=100 (upper) and "cd" at y=50 (lower).
    fn two_lines() -> PageCharacters {
        PageCharacters::from_runs(&[line("ab", 0.0, 100.0), line("cd", 0.0, 50.0)])
    }

    #[test]
    fn from_runs_pairs_every_character_with_its_rect() {
        let page = PageCharacters::from_runs(&[line("ab", 0.0, 100.0)]);

        assert_eq!(page.len(), 2);
        assert_eq!(page.text_in(0..2), "ab");
    }

    #[test]
    fn from_runs_truncates_a_run_whose_bounds_are_short_instead_of_desyncing() {
        let mut short = line("abc", 0.0, 100.0);
        short.character_bounds.pop();
        let page = PageCharacters::from_runs(&[short, line("de", 0.0, 50.0)]);

        // The third character is dropped with its missing rect, so "d" and
        // "e" still report their own geometry rather than their neighbour's.
        assert_eq!(page.text_in(0..page.len()), "abde");
        assert_eq!(page.rects_in(2..4)[0].y_pt, 50.0);
    }

    #[test]
    fn caret_at_returns_none_on_a_page_without_positioned_text() {
        assert_eq!(PageCharacters::default().caret_at(10.0, 10.0), None);
    }

    #[test]
    fn word_at_spans_the_whole_word_under_the_point() {
        // "say hello there": "hello" is characters 4..9, x 40..90.
        let page = PageCharacters::from_runs(&[line("say hello there", 0.0, 100.0)]);

        assert_eq!(page.word_at(62.0, 105.0), Some(4..9));
        assert_eq!(page.text_in(4..9), "hello");
    }

    #[test]
    fn word_at_stops_at_the_line_so_a_wrapped_word_is_not_joined_to_the_next() {
        // "ab" ends the upper line and "cd" starts the lower one, with no
        // whitespace between them in reading order.
        assert_eq!(two_lines().word_at(15.0, 105.0), Some(0..2));
        assert_eq!(two_lines().word_at(5.0, 55.0), Some(2..4));
    }

    #[test]
    fn word_at_keeps_an_apostrophe_inside_a_word_but_not_trailing_punctuation() {
        let page = PageCharacters::from_runs(&[line("it's done.", 0.0, 100.0)]);

        assert_eq!(page.word_at(5.0, 105.0), Some(0..4));
        assert_eq!(page.word_at(75.0, 105.0), Some(5..9));
    }

    #[test]
    fn word_at_on_punctuation_selects_just_that_character() {
        let page = PageCharacters::from_runs(&[line("a, b", 0.0, 100.0)]);

        assert_eq!(page.word_at(15.0, 105.0), Some(1..2));
    }

    #[test]
    fn word_at_on_whitespace_selects_nothing() {
        let page = PageCharacters::from_runs(&[line("a b", 0.0, 100.0)]);

        assert_eq!(page.word_at(15.0, 105.0), None);
    }

    #[test]
    fn word_at_returns_none_on_a_page_without_positioned_text() {
        assert_eq!(PageCharacters::default().word_at(10.0, 10.0), None);
    }

    #[test]
    fn caret_at_lands_before_a_character_when_the_point_is_in_its_left_half() {
        // "a" spans x 0..10 on the upper line; x=3 is left of its midpoint.
        assert_eq!(two_lines().caret_at(3.0, 105.0), Some(0));
    }

    #[test]
    fn caret_at_lands_after_a_character_when_the_point_is_in_its_right_half() {
        assert_eq!(two_lines().caret_at(7.0, 105.0), Some(1));
    }

    #[test]
    fn caret_at_clamps_to_the_end_of_the_line_when_the_point_is_past_it() {
        // Far right of the upper line: caret 2 is after "b", before "c" on
        // the next line — never inside the lower line.
        assert_eq!(two_lines().caret_at(500.0, 105.0), Some(2));
    }

    #[test]
    fn caret_at_clamps_to_the_start_of_the_line_when_the_point_is_before_it() {
        assert_eq!(two_lines().caret_at(-500.0, 55.0), Some(2));
    }

    #[test]
    fn caret_at_resolves_the_line_before_the_column() {
        // x=500 is far right of every character, so a plain nearest-rect
        // search would pick "b" (the upper line) for a click at y=55, which
        // is 45pt below it and only level with the lower line. Line first
        // puts the caret at the end of the lower line instead.
        assert_eq!(two_lines().caret_at(500.0, 55.0), Some(4));
    }

    #[test]
    fn caret_at_snaps_to_the_nearest_line_when_the_point_is_between_them() {
        // y=97 sits in the gap: 3pt below the upper line, 37pt above the lower.
        assert_eq!(two_lines().caret_at(3.0, 97.0), Some(0));
    }

    #[test]
    fn caret_range_orders_a_backwards_drag() {
        assert_eq!(caret_range(4, 1), 1..4);
        assert_eq!(caret_range(1, 4), 1..4);
    }

    #[test]
    fn caret_range_of_a_click_without_a_drag_is_empty() {
        assert!(caret_range(2, 2).is_empty());
        assert_eq!(two_lines().text_in(caret_range(2, 2)), "");
    }

    #[test]
    fn rects_in_unions_a_run_of_same_line_characters_into_one_bar() {
        let rects = two_lines().rects_in(0..2);

        assert_eq!(rects.len(), 1);
        assert_eq!(
            rects[0],
            TextRect {
                x_pt: 0.0,
                y_pt: 100.0,
                width_pt: 20.0,
                height_pt: 10.0,
            }
        );
    }

    #[test]
    fn rects_in_emits_one_bar_per_line_for_a_selection_that_spans_lines() {
        let rects = two_lines().rects_in(1..3);

        // "b" on the upper line and "c" on the lower: two bars, never one
        // box swallowing the whitespace between them.
        assert_eq!(rects.len(), 2);
        assert_eq!(rects[0].y_pt, 100.0);
        assert_eq!(rects[1].y_pt, 50.0);
    }

    #[test]
    fn rects_in_skips_characters_pdfium_could_not_bound() {
        let mut with_space = line("ab", 0.0, 100.0);
        with_space.character_bounds[0] = TextRect {
            x_pt: 0.0,
            y_pt: 0.0,
            width_pt: 0.0,
            height_pt: 0.0,
        };
        let page = PageCharacters::from_runs(&[with_space]);

        // One bar around "b" alone — the unbounded glyph must not drag the
        // union down to the page's bottom-left corner.
        assert_eq!(page.rects_in(0..2).len(), 1);
        assert_eq!(page.rects_in(0..2)[0].y_pt, 100.0);
    }

    #[test]
    fn rects_in_is_empty_for_an_empty_selection() {
        assert!(two_lines().rects_in(2..2).is_empty());
    }

    #[test]
    fn a_line_survives_a_character_pdfium_could_not_bound_in_its_middle() {
        let mut with_space = line("a b", 0.0, 100.0);
        with_space.character_bounds[1] = TextRect {
            x_pt: 10.0,
            y_pt: 100.0,
            width_pt: 0.0,
            height_pt: 0.0,
        };
        let page = PageCharacters::from_runs(&[with_space]);

        // The unbounded space must not cut the line: a click past "b" still
        // resolves to the caret after it, not to the caret before the space.
        assert_eq!(page.caret_at(500.0, 105.0), Some(3));
    }

    #[test]
    fn a_range_reaching_past_the_page_is_clamped_rather_than_panicking() {
        let page = two_lines();

        assert_eq!(page.text_in(2..99), "cd");
        assert_eq!(page.rects_in(2..99).len(), 1);
    }

    #[test]
    fn line_rects_bars_a_search_matchs_bounds_the_same_way_a_selection_is_barred() {
        // A `TextMatch` carries the same per-character rects in the same
        // order, so the highlight a shell paints for it comes from here too.
        let page = two_lines();
        let matched = line("ab", 0.0, 100.0).character_bounds;

        assert_eq!(line_rects(&matched), page.rects_in(0..2));
    }

    #[test]
    fn place_rect_flips_the_y_axis_and_scales() {
        // A 10pt-tall rect sitting on the baseline at y=100 on a 792pt page
        // is 792 - 110 = 682pt from the top, doubled by the 2x scale.
        let placed = place_rect(
            TextRect {
                x_pt: 5.0,
                y_pt: 100.0,
                width_pt: 20.0,
                height_pt: 10.0,
            },
            PagePlacement::upright(612.0, 792.0, 2.0),
        );

        assert_eq!(
            placed,
            PlacedRect {
                left: 10.0,
                top: 1_364.0,
                width: 40.0,
                height: 20.0,
            }
        );
    }

    /// The unrotated letter page every rotation case below is a turn of, and
    /// the drawn size that turn gives it.
    fn turned(rotation: PageRotation) -> PagePlacement {
        let (width_pt, height_pt) = match rotation {
            PageRotation::Clockwise90 | PageRotation::Clockwise270 => (792.0, 612.0),
            _ => (612.0, 792.0),
        };
        PagePlacement {
            width_pt,
            height_pt,
            rotation,
            scale: 1.0,
            origin_x_pt: 0.0,
            origin_y_pt: 0.0,
        }
    }

    /// A 10x20 rect in the page's bottom-left corner. Deliberately not square
    /// and deliberately cornered: a transform that dropped the turn, or kept
    /// it but forgot to swap width for height, would still land a centred
    /// square in the right place.
    fn corner_rect() -> TextRect {
        TextRect {
            x_pt: 0.0,
            y_pt: 0.0,
            width_pt: 10.0,
            height_pt: 20.0,
        }
    }

    /// The bottom-left corner of an upright page is at its lower left; a
    /// quarter turn clockwise carries it to the top left, a half turn to the
    /// top right, three quarters to the bottom right. A tall-thin rect comes
    /// out wide-short on the two quarter turns, and tall-thin again on the
    /// half turn.
    #[test]
    fn place_rect_carries_a_corner_around_with_the_pages_turn() {
        let cases = [
            (
                PageRotation::None,
                PlacedRect {
                    left: 0.0,
                    top: 772.0,
                    width: 10.0,
                    height: 20.0,
                },
            ),
            (
                PageRotation::Clockwise90,
                PlacedRect {
                    left: 0.0,
                    top: 0.0,
                    width: 20.0,
                    height: 10.0,
                },
            ),
            (
                PageRotation::Clockwise180,
                PlacedRect {
                    left: 602.0,
                    top: 0.0,
                    width: 10.0,
                    height: 20.0,
                },
            ),
            (
                PageRotation::Clockwise270,
                PlacedRect {
                    left: 772.0,
                    top: 602.0,
                    width: 20.0,
                    height: 10.0,
                },
            ),
        ];

        for (rotation, expected) in cases {
            assert_eq!(
                place_rect(corner_rect(), turned(rotation)),
                expected,
                "{rotation:?}"
            );
        }
    }

    /// Whatever the turn, a placed rect has to stay on the page it was placed
    /// on — the failure this whole type exists to stop was overlays landing
    /// off the drawn page entirely.
    #[test]
    fn a_placed_rect_stays_inside_the_drawn_page_at_every_turn() {
        for rotation in [
            PageRotation::None,
            PageRotation::Clockwise90,
            PageRotation::Clockwise180,
            PageRotation::Clockwise270,
        ] {
            let page = turned(rotation);
            let placed = place_rect(corner_rect(), page);

            assert!(placed.left >= 0.0, "{rotation:?} left");
            assert!(placed.top >= 0.0, "{rotation:?} top");
            assert!(
                placed.left + placed.width <= f64::from(page.width_pt),
                "{rotation:?} right edge"
            );
            assert!(
                placed.top + placed.height <= f64::from(page.height_pt),
                "{rotation:?} bottom edge"
            );
        }
    }

    #[test]
    fn point_to_pdf_inverts_place_rect() {
        let rect = TextRect {
            x_pt: 5.0,
            y_pt: 100.0,
            width_pt: 20.0,
            height_pt: 10.0,
        };
        let page = PagePlacement::upright(612.0, 792.0, 1.5);
        let placed = place_rect(rect, page);

        // Round-tripping the placed top-left lands back on the rect's PDF-space
        // top-left, which is its `y_pt + height_pt` edge.
        let (x_pt, y_pt) = point_to_pdf(placed.left, placed.top, page);
        assert!((x_pt - rect.x_pt).abs() < 1e-3);
        assert!((y_pt - (rect.y_pt + rect.height_pt)).abs() < 1e-3);
    }

    /// The pointer half of the transform has to undo exactly what the paint
    /// half did, on every turn: a press that lands on an outline must hit the
    /// content that outline was drawn for. `place_point` is the vertex twin
    /// of `place_rect`, so round-tripping through it tests both directions of
    /// the same turn.
    #[test]
    fn point_to_pdf_inverts_place_point_at_every_turn() {
        let point = (137.0, 431.0);

        for rotation in [
            PageRotation::None,
            PageRotation::Clockwise90,
            PageRotation::Clockwise180,
            PageRotation::Clockwise270,
        ] {
            let page = PagePlacement {
                scale: 1.5,
                ..turned(rotation)
            };
            let (drawn_x, drawn_y) = place_point(point, page);
            let (x_pt, y_pt) = point_to_pdf(drawn_x, drawn_y, page);

            assert!((f64::from(x_pt) - point.0).abs() < 1e-3, "{rotation:?} x");
            assert!((f64::from(y_pt) - point.1).abs() < 1e-3, "{rotation:?} y");
        }
    }

    const EVERY_TURN: [PageRotation; 4] = [
        PageRotation::None,
        PageRotation::Clockwise90,
        PageRotation::Clockwise180,
        PageRotation::Clockwise270,
    ];

    /// The same letter page with its lower-left corner somewhere other than
    /// 0,0 — below it on one axis and past it on the other.
    fn moved(rotation: PageRotation) -> PagePlacement {
        PagePlacement {
            origin_x_pt: -20.0,
            origin_y_pt: 7.75,
            scale: 1.5,
            ..turned(rotation)
        }
    }

    /// Where a page starts in page space is no reader's business: content the
    /// same distance from the page's corner is drawn in the same place.
    #[test]
    fn where_the_page_starts_does_not_move_what_is_drawn_on_it() {
        for rotation in EVERY_TURN {
            let page = moved(rotation);
            let at_zero = PagePlacement {
                origin_x_pt: 0.0,
                origin_y_pt: 0.0,
                ..page
            };
            let rect = TextRect {
                x_pt: 100.0,
                y_pt: 200.0,
                width_pt: 10.0,
                height_pt: 20.0,
            };
            let shifted = TextRect {
                x_pt: rect.x_pt + page.origin_x_pt,
                y_pt: rect.y_pt + page.origin_y_pt,
                ..rect
            };

            assert_eq!(
                place_rect(shifted, page),
                place_rect(rect, at_zero),
                "{rotation:?}"
            );
            assert_eq!(
                place_point((100.0 - 20.0, 200.0 + 7.75), page),
                place_point((100.0, 200.0), at_zero),
                "{rotation:?}"
            );
        }
    }

    #[test]
    fn point_to_pdf_inverts_place_point_wherever_the_page_starts() {
        let point = (137.0, 431.0);
        for rotation in EVERY_TURN {
            let page = moved(rotation);
            let (drawn_x, drawn_y) = place_point(point, page);
            let (x_pt, y_pt) = point_to_pdf(drawn_x, drawn_y, page);

            assert!((f64::from(x_pt) - point.0).abs() < 1e-3, "{rotation:?} x");
            assert!((f64::from(y_pt) - point.1).abs() < 1e-3, "{rotation:?} y");
        }
    }

    /// The visible bounds are in the content's unturned space, so no turn
    /// changes them, and their centre is the drawn page's centre.
    #[test]
    fn the_visible_bounds_are_the_drawn_page_in_page_space() {
        for rotation in EVERY_TURN {
            let page = moved(rotation);
            let visible = page.visible();

            assert_eq!(
                visible,
                VisibleBounds {
                    left: -20.0,
                    bottom: 7.75,
                    right: 592.0,
                    top: 799.75,
                },
                "{rotation:?}"
            );
            assert_eq!(
                place_point(visible.center(), page),
                (
                    f64::from(page.width_pt) * page.scale / 2.0,
                    f64::from(page.height_pt) * page.scale / 2.0,
                ),
                "{rotation:?}"
            );
        }
    }

    #[test]
    fn point_to_pdf_falls_back_to_one_to_one_for_an_unusable_scale() {
        assert_eq!(
            point_to_pdf(30.0, 92.0, PagePlacement::upright(612.0, 792.0, 0.0)),
            (30.0, 700.0)
        );
        assert_eq!(
            point_to_pdf(30.0, 92.0, PagePlacement::upright(612.0, 792.0, f64::NAN)),
            (30.0, 700.0)
        );
    }

    #[test]
    fn an_inverted_range_yields_nothing_rather_than_panicking() {
        // Only reachable from a caller that built a range without
        // `caret_range`; the bounds come from variables because a literal
        // `3..1` reads as a typo to both a reviewer and clippy.
        let (start, end) = (3, 1);

        assert_eq!(two_lines().text_in(start..end), "");
    }
}

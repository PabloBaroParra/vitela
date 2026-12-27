//! Text-run query stub (T-018) — the "Text-Run Data Exposure" future-phase
//! enabler from `spec.md`: MVP performs no text edits, but the render layer
//! must expose per-run text position/font data so a later text-editing
//! phase doesn't require a render-layer rewrite.

use std::ops::Range;

use pdfium_render::prelude::{PdfPageText, PdfPageTextChar, PdfPoints, PdfRect, PdfiumError};

/// A run of consecutive characters sharing the same font and font size,
/// with PDF-space bounds for every character.
#[derive(Debug, Clone, PartialEq)]
pub struct TextRun {
    pub text: String,
    pub font_name: String,
    pub font_size_pt: f32,
    pub character_bounds: Vec<TextRect>,
}

/// One character's bounding rectangle in PDF points with a bottom-left
/// origin. It is kept renderer-owned so shell boundaries can translate it to
/// their own stable DTOs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextRect {
    pub x_pt: f32,
    pub y_pt: f32,
    pub width_pt: f32,
    pub height_pt: f32,
}

/// One match: its 0-indexed page and one PDF-space rect per Unicode scalar
/// of the page's text it covers, line breaks excepted — enough for a shell to
/// highlight it. `text` is the query, whose spacing may differ from the page's.
#[derive(Debug, Clone, PartialEq)]
pub struct TextMatch {
    pub page_index: u32,
    pub text: String,
    pub character_bounds: Vec<TextRect>,
}

/// Whether a search tells upper from lower case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MatchCase {
    /// Exact text: "Hello" does not find "hello".
    #[default]
    Sensitive,
    /// Letters match whatever their case, both in the query and on the page
    /// ([`fold`]).
    Insensitive,
}

/// Finds every occurrence of `query` in one page's text runs, exact or
/// regardless of case (`case`). Empty queries match nothing.
///
/// Runs concatenate into the page's text, and `collect_text_runs` guarantees
/// exactly one rect per Unicode scalar, so a match's rects are simply the
/// character-indexed slice of the flattened bounds. `match_indices` yields
/// byte offsets, hence the conversion to character indices
/// ([`match_character_ranges`]).
///
/// The matching itself is [`match_character_ranges`], the one copy every
/// shell shares — the GTK client that links this crate directly and the
/// `pdf-ffi` boundary that other shells cross. This front end feeds it the
/// text of built runs; [`find_page_matches`] feeds it the same characters
/// read straight off pdfium's text page ([`page_character`] for both).
pub(crate) fn find_matches(
    runs: &[TextRun],
    query: &str,
    page_index: u32,
    case: MatchCase,
) -> Vec<TextMatch> {
    if query.is_empty() {
        return Vec::new();
    }

    let page_text: String = runs.iter().map(|run| run.text.as_str()).collect();
    let characters: Vec<char> = page_text.chars().collect();
    let character_bounds: Vec<TextRect> = runs
        .iter()
        .flat_map(|run| run.character_bounds.iter().copied())
        .collect();

    match_character_ranges(&page_text, query, case)
        .into_iter()
        .filter_map(|range| {
            // `get`, not indexing: a run whose bounds are shorter than its
            // text would otherwise panic the whole document's search.
            let bounds = character_bounds.get(range.clone())?;
            let painted = characters[range]
                .iter()
                .zip(bounds)
                .filter(|(ch, _)| !is_line_break(**ch))
                .map(|(_, rect)| *rect)
                .collect();
            text_match(query, page_index, painted)
        })
        .collect()
}

/// [`find_matches`] read straight off pdfium's text page, without runs.
///
/// Building runs asks pdfium for every character's font name, size and
/// bounds — about half of what a whole-document search cost on the
/// 1600-page reference. Matching needs only each character's code point, so
/// that is all this reads up front; bounds are read for matched characters
/// alone. The page text is the same character sequence `collect_text_runs`
/// concatenates (the same iterator, the same [`page_character`]), so the
/// matches and their rects are identical.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn find_page_matches(
    text: &PdfPageText,
    query: &str,
    page_index: u32,
    case: MatchCase,
) -> Vec<TextMatch> {
    if query.is_empty() {
        return Vec::new();
    }

    let characters = text.chars();
    let page_text: String = characters.iter().map(|ch| page_character(&ch)).collect();

    match_character_ranges(&page_text, query, case)
        .into_iter()
        .filter_map(|range| {
            // A character pdfium cannot hand back drops the match, as a
            // short run does in `find_matches`.
            let bounds = range
                .filter_map(|index| {
                    let Ok(ch) = characters.get(index) else {
                        return Some(None);
                    };
                    (!is_line_break(page_character(&ch)))
                        .then(|| Some(character_rect(ch.loose_bounds(), ch.origin())))
                })
                .collect::<Option<Vec<_>>>()?;
            text_match(query, page_index, bounds)
        })
        .collect()
}

/// One pdfium character as page text: its code point, or `U+FFFD` for a
/// glyph pdfium cannot map to one, so that character still takes its place
/// and every later index still lines up with pdfium's.
fn page_character(ch: &PdfPageTextChar) -> char {
    ch.unicode_char().unwrap_or('\u{FFFD}')
}

/// A match painted at `character_bounds`, or none: a query of nothing but
/// spaces also meets lone line breaks, which leave nothing to show.
fn text_match(query: &str, page_index: u32, character_bounds: Vec<TextRect>) -> Option<TextMatch> {
    (!character_bounds.is_empty()).then(|| TextMatch {
        page_index,
        text: query.to_string(),
        character_bounds,
    })
}

/// Whether pdfium put `ch` between two lines: it is painted nowhere.
fn is_line_break(ch: char) -> bool {
    matches!(ch, '\r' | '\n')
}

/// Where `query` occurs in `page_text`, as character (not byte) ranges, in
/// order. Each match's character index is counted on from the previous
/// match's, not from the start of the page.
///
/// A case-insensitive search matches the [`fold`]ed text against the folded
/// query. Folding keeps every character in its place, so the character
/// ranges found in the folded text are the ranges in the original.
///
/// Whitespace in the query stands for any whitespace on the page, however
/// much of it: words that wrap onto the next line, or are set apart by several
/// spaces or a no-break space, are still those words. It never stands for
/// none, so a query without it does not reach across a line break.
fn match_character_ranges(page_text: &str, query: &str, case: MatchCase) -> Vec<Range<usize>> {
    let ranges = if query.contains(char::is_whitespace) {
        spaced_character_ranges
    } else {
        exact_character_ranges
    };
    match case {
        MatchCase::Sensitive => ranges(page_text, query),
        MatchCase::Insensitive => ranges(&fold(page_text), &fold(query)),
    }
}

/// [`exact_character_ranges`] with every run of whitespace, on both sides,
/// read as one space. The ranges are those of the original `page_text`.
fn spaced_character_ranges(page_text: &str, query: &str) -> Vec<Range<usize>> {
    let (page, starts) = collapse_whitespace(page_text);
    let (query, _) = collapse_whitespace(query);
    exact_character_ranges(&page, &query)
        .into_iter()
        .map(|range| starts[range.start]..starts[range.end])
        .collect()
}

/// `text` with every run of whitespace as one space, and the character index
/// in `text` where each character of the result starts, then `text`'s length.
fn collapse_whitespace(text: &str) -> (String, Vec<usize>) {
    let mut collapsed = String::with_capacity(text.len());
    let mut starts = Vec::with_capacity(text.len() + 1);
    let mut in_whitespace = false;
    let mut length = 0;
    for ch in text.chars() {
        let whitespace = ch.is_whitespace();
        if !(whitespace && in_whitespace) {
            collapsed.push(if whitespace { ' ' } else { ch });
            starts.push(length);
        }
        in_whitespace = whitespace;
        length += 1;
    }
    starts.push(length);
    (collapsed, starts)
}

/// Lowercases `text` one character for one character.
///
/// A character whose lowercase is longer than itself ('İ' becomes "i" plus
/// a combining dot) is kept as it is: matches are mapped to per-character
/// bounds by character index, and a fold that added characters would shift
/// every later match onto its neighbours' rects.
fn fold(text: &str) -> String {
    text.chars()
        .map(|ch| {
            let mut lower = ch.to_lowercase();
            match (lower.next(), lower.next()) {
                (Some(single), None) => single,
                _ => ch,
            }
        })
        .collect()
}

fn exact_character_ranges(page_text: &str, query: &str) -> Vec<Range<usize>> {
    let query_character_count = query.chars().count();
    let (mut counted_to_byte, mut character_index) = (0, 0);
    page_text
        .match_indices(query)
        .map(|(byte_index, _)| {
            character_index += page_text[counted_to_byte..byte_index].chars().count();
            counted_to_byte = byte_index;
            character_index..character_index + query_character_count
        })
        .collect()
}

/// Computes one character's [`TextRect`] from pdfium's per-glyph geometry.
///
/// pdfium can't always compute loose bounds — certain whitespace or
/// missing-glyph entries return an error. Rather than fail the whole page's
/// extraction (and with it whole-document search), a glyph without loose
/// bounds falls back to a zero-size rect at its origin, and one whose origin
/// also fails collapses to the page's bottom-left corner. Either way exactly
/// one rect is produced per character — the invariant callers rely on.
fn character_rect(
    loose_bounds: Result<PdfRect, PdfiumError>,
    origin: Result<(PdfPoints, PdfPoints), PdfiumError>,
) -> TextRect {
    match loose_bounds {
        Ok(bounds) => TextRect {
            x_pt: bounds.left().value,
            y_pt: bounds.bottom().value,
            width_pt: bounds.width().value,
            height_pt: bounds.height().value,
        },
        Err(_) => {
            let (x, y) = origin.unwrap_or((PdfPoints::ZERO, PdfPoints::ZERO));
            TextRect {
                x_pt: x.value,
                y_pt: y.value,
                width_pt: 0.0,
                height_pt: 0.0,
            }
        }
    }
}

/// Groups a page's individual characters (as exposed by pdfium's text-page
/// API) into runs sharing the same font name and font size.
pub(crate) fn collect_text_runs(text: &PdfPageText) -> Vec<TextRun> {
    struct Building {
        text: String,
        font_name: String,
        font_size_pt: f32,
        character_bounds: Vec<TextRect>,
    }

    let mut runs = Vec::new();
    let mut current: Option<Building> = None;

    for ch in text.chars().iter() {
        let font_name = ch.font_name();
        let font_size_pt = ch.scaled_font_size().value;
        let unicode = page_character(&ch);
        let character_bounds = character_rect(ch.loose_bounds(), ch.origin());

        let same_run = current
            .as_ref()
            .map(|b| b.font_name == font_name && (b.font_size_pt - font_size_pt).abs() < 0.01)
            .unwrap_or(false);

        if same_run {
            if let Some(current) = current.as_mut() {
                current.text.push(unicode);
                current.character_bounds.push(character_bounds);
            }
        } else {
            if let Some(building) = current.take() {
                runs.push(TextRun {
                    text: building.text,
                    font_name: building.font_name,
                    font_size_pt: building.font_size_pt,
                    character_bounds: building.character_bounds,
                });
            }
            current = Some(Building {
                text: unicode.to_string(),
                font_name,
                font_size_pt,
                character_bounds: vec![character_bounds],
            });
        }
    }

    if let Some(building) = current {
        runs.push(TextRun {
            text: building.text,
            font_name: building.font_name,
            font_size_pt: building.font_size_pt,
            character_bounds: building.character_bounds,
        });
    }

    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    // pdfium exposes `loose_bounds`/`origin` as fallible FFI calls; the error
    // variant is opaque, so any unit variant stands in for "pdfium said no".
    const PDFIUM_ERR: PdfiumError = PdfiumError::PageIndexOutOfBounds;

    /// A run whose bounds carry one rect per character, each tagged with its
    /// character index via `x_pt` so tests can assert which slice was taken.
    fn run(text: &str, first_index: usize) -> TextRun {
        TextRun {
            text: text.to_string(),
            font_name: "Test".to_string(),
            font_size_pt: 12.0,
            character_bounds: (0..text.chars().count())
                .map(|offset| TextRect {
                    x_pt: (first_index + offset) as f32,
                    y_pt: 0.0,
                    width_pt: 1.0,
                    height_pt: 1.0,
                })
                .collect(),
        }
    }

    #[test]
    fn find_matches_returns_nothing_for_an_empty_query() {
        assert_eq!(
            find_matches(&[run("hello", 0)], "", 0, MatchCase::Sensitive),
            Vec::new()
        );
    }

    #[test]
    fn find_matches_is_case_sensitive() {
        assert_eq!(
            find_matches(&[run("Hello", 0)], "hello", 0, MatchCase::Sensitive),
            Vec::new()
        );
    }

    #[test]
    fn a_sensitive_search_still_finds_the_exact_case() {
        let matches = find_matches(&[run("Hello hello", 0)], "hello", 0, MatchCase::Sensitive);

        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].character_bounds[0].x_pt, 6.0);
    }

    #[test]
    fn an_insensitive_search_ignores_case_in_both_directions() {
        let lower = find_matches(&[run("Hello", 0)], "hello", 0, MatchCase::Insensitive);
        let upper = find_matches(&[run("hello", 0)], "HELLO", 0, MatchCase::Insensitive);

        assert_eq!(lower.len(), 1);
        assert_eq!(lower[0].character_bounds.len(), 5);
        assert_eq!(upper.len(), 1);
    }

    #[test]
    fn an_insensitive_search_folds_letters_beyond_ascii() {
        let matches = find_matches(&[run("xÑANDÚ", 0)], "ñandú", 0, MatchCase::Insensitive);

        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].character_bounds[0].x_pt, 1.0);
    }

    /// 'İ' lowercases to two characters ("i" + a combining dot). Folding it
    /// to both would push every later character one index on, and the
    /// match after it would take its neighbour's rects.
    #[test]
    fn a_character_whose_lowercase_is_longer_keeps_the_bounds_aligned() {
        let matches = find_matches(&[run("İxAB", 0)], "ab", 0, MatchCase::Insensitive);

        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].character_bounds[0].x_pt, 2.0);
        assert_eq!(matches[0].character_bounds[1].x_pt, 3.0);
    }

    #[test]
    fn fold_maps_every_character_to_exactly_one() {
        for ch in ['A', 'a', 'Ñ', 'İ', 'ß', 'Σ', '1', ' '] {
            let folded: Vec<char> = fold(&ch.to_string()).chars().collect();
            assert_eq!(folded.len(), 1, "{ch:?}");
        }
        assert_eq!(fold("HeLLo"), "hello");
    }

    #[test]
    fn find_matches_reports_every_occurrence_with_its_page_index() {
        let matches = find_matches(&[run("abcabc", 0)], "bc", 3, MatchCase::Sensitive);

        assert_eq!(matches.len(), 2);
        assert!(matches.iter().all(|m| m.page_index == 3 && m.text == "bc"));
        // Character bounds are the slice for each occurrence: chars 1..3 and 4..6.
        assert_eq!(matches[0].character_bounds[0].x_pt, 1.0);
        assert_eq!(matches[1].character_bounds[0].x_pt, 4.0);
    }

    #[test]
    fn find_matches_spans_a_run_boundary() {
        // "ab" + "cd" concatenate to "abcd": a match crossing the two runs
        // must still resolve to the flattened bounds 1..3.
        let matches = find_matches(&[run("ab", 0), run("cd", 2)], "bc", 0, MatchCase::Sensitive);

        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].character_bounds.len(), 2);
        assert_eq!(matches[0].character_bounds[0].x_pt, 1.0);
        assert_eq!(matches[0].character_bounds[1].x_pt, 2.0);
    }

    #[test]
    fn find_matches_uses_character_indices_not_byte_offsets() {
        // "ñ" is two bytes: a byte-indexed slice would take the wrong rects.
        let matches = find_matches(&[run("ñab", 0)], "ab", 0, MatchCase::Sensitive);

        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].character_bounds[0].x_pt, 1.0);
    }

    fn match_starts(page: &str, query: &str) -> Vec<Vec<f32>> {
        find_matches(&[run(page, 0)], query, 0, MatchCase::Sensitive)
            .iter()
            .map(|m| m.character_bounds.iter().map(|rect| rect.x_pt).collect())
            .collect()
    }

    #[test]
    fn a_space_in_the_query_matches_a_line_break_which_has_no_rect() {
        assert_eq!(
            match_starts("ñ one\r\ntwo one two", "e t"),
            [vec![4.0, 7.0], vec![13.0, 14.0, 15.0]]
        );
    }

    #[test]
    fn a_space_in_the_query_matches_any_run_of_whitespace_and_back() {
        for page in ["a  b", "a\u{a0}\tb"] {
            assert_eq!(match_starts(page, "a b"), [vec![0.0, 1.0, 2.0, 3.0]]);
        }
        assert_eq!(match_starts("a b", "a \n b"), [vec![0.0, 1.0, 2.0]]);
    }

    #[test]
    fn whitespace_is_never_optional_nor_ignored_at_the_ends() {
        assert!(match_starts("ab", "a b").is_empty());
        assert!(match_starts("a\nb", "ab").is_empty());
        assert_eq!(match_starts("ab a b", "a "), [vec![3.0, 4.0]]);
        assert_eq!(match_starts("ab  ", "b "), [vec![1.0, 2.0, 3.0]]);
        assert_eq!(match_starts("a\nb c", " "), [vec![3.0]]);
    }

    #[test]
    fn an_insensitive_search_crosses_a_line_break_too() {
        let matches = find_matches(
            &[run("İ ONE\nTWO", 0)],
            "one two",
            0,
            MatchCase::Insensitive,
        );

        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].character_bounds.len(), 6);
        assert_eq!(matches[0].character_bounds[0].x_pt, 2.0);
    }

    #[test]
    fn find_matches_skips_a_match_whose_bounds_are_short_instead_of_panicking() {
        let mut short = run("abc", 0);
        short.character_bounds.pop();

        assert_eq!(
            find_matches(&[short], "bc", 0, MatchCase::Sensitive),
            Vec::new()
        );
    }

    #[test]
    fn character_rect_uses_loose_bounds_when_available() {
        // new_from_values(bottom, left, top, right): left=20, bottom=10,
        // width=right-left=30, height=top-bottom=30.
        let rect = character_rect(
            Ok(PdfRect::new_from_values(10.0, 20.0, 40.0, 50.0)),
            Err(PDFIUM_ERR),
        );

        assert_eq!(
            rect,
            TextRect {
                x_pt: 20.0,
                y_pt: 10.0,
                width_pt: 30.0,
                height_pt: 30.0,
            }
        );
    }

    #[test]
    fn character_rect_falls_back_to_a_zero_size_rect_at_the_glyph_origin() {
        let rect = character_rect(
            Err(PDFIUM_ERR),
            Ok((PdfPoints::new(72.0), PdfPoints::new(144.0))),
        );

        // A glyph pdfium can't bound still yields exactly one rect — anchored at
        // its real position so a highlight lands on the glyph, not in a corner.
        assert_eq!(
            rect,
            TextRect {
                x_pt: 72.0,
                y_pt: 144.0,
                width_pt: 0.0,
                height_pt: 0.0,
            }
        );
    }

    #[test]
    fn character_rect_collapses_to_the_origin_when_neither_bounds_nor_origin_resolve() {
        let rect = character_rect(Err(PDFIUM_ERR), Err(PDFIUM_ERR));

        assert_eq!(
            rect,
            TextRect {
                x_pt: 0.0,
                y_pt: 0.0,
                width_pt: 0.0,
                height_pt: 0.0,
            }
        );
    }
}

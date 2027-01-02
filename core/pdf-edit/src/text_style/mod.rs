//! The font family, the size and the colour of text (#958), where the lines of a paragraph go
//! ([`arrange`], #967), the space between its letters (#970), and what a shell
//! shows of them.
//!
//! A run keeps its operands, its font and its place in the stream, but for
//! the spaces of a line that is made to fill its width ([`stretch`]) and for
//! the codes and the font of one given another family ([`family`]). What
//! changes goes around it: another `Tf` size, `Tc` or fill colour before, and
//! after it what the text that follows had, so nothing else on the page
//! changes. `q` and `Q` are not allowed inside a text object, so each is set
//! back by name, as [`crate::restyle`] does.
//!
//! The size is the one a reader sees, the matrices taken in, so it is scaled
//! and never written outright: a run drawn at `1 Tf` under a matrix of 12
//! goes to 24 points as `2 Tf`.
//!
//! Every run is found before the first is written, and each stream is
//! written once, for the reasons [`crate::transform`] gives.
//!
//! The underline and strikethrough this crate drew under a run are drawn
//! again where they are in the page's order, to the run's new size, place
//! and colour. So is the background it put behind one
//! ([`crate::restyle::background`]), in the colour that has.

mod arrange;
mod family;
mod fill;
mod layout;
mod letters;
mod stretch;
mod write;

#[cfg(test)]
mod arrange_tests;
#[cfg(test)]
mod family_tests;
#[cfg(test)]
mod justify_tests;
#[cfg(test)]
mod spacing_tests;
#[cfg(test)]
mod tests;

use std::ops::RangeInclusive;

use lopdf::{Dictionary, Document, ObjectId};
use pdf_document::{Arrange, ContentItemId, FontFamily, StyledText, TextRun};

use crate::edit::{resolve_text_run, scope_resources};
use crate::error::EditError;
use crate::group::group_text_paragraphs;
use crate::parse::{read_located_content, LocatedContent, LocatedTextRun};
use crate::restyle::synthetic::FILL_AND_STROKE;
use crate::restyle::{background, decoration};
use crate::style::{font_dictionary, located_style, name_of, visible_size, PaintState};
use crate::transform::same_forms;
use crate::TextRunStyle;

pub(crate) use arrange::is_level;
pub use arrange::{
    arranged_text, is_justified, kept_justified, sized_texts, text_offer, ParagraphOffer, TextOffer,
};
pub use letters::word_spacings;
pub(crate) use stretch::is_stretched;
pub use write::set_text_style;
pub(crate) use write::strokes_in_its_fill;

/// The sizes text can be given, in points.
pub const TEXT_SIZES_PT: RangeInclusive<f64> = 1.0..=1000.0;

/// What can be added after each letter, in ems. Tighter, the letters of most
/// fonts run into each other; wider, the words come apart into letters.
pub const LETTER_SPACINGS_EM: RangeInclusive<f64> = -0.2..=1.0;

/// What [`set_text_style`] changes about texts; what is `None` stays.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TextChange {
    /// The standard font to write the letters in, as bold and as slanted as
    /// each run's own.
    pub family: Option<FontFamily>,
    /// In points of the page.
    pub size: Option<f64>,
    /// RGB in `0.0..=1.0`.
    pub fill: Option<[f64; 3]>,
    /// What is added after each letter, in points of the page.
    pub letter_spacing: Option<f64>,
    pub arrange: Option<Arrange>,
}

impl TextChange {
    /// Whether it makes words longer or shorter by itself.
    pub fn reshapes_letters(&self) -> bool {
        self.family.is_some() || self.size.is_some() || self.letter_spacing.is_some()
    }
}

/// Why a text cannot be given a size, a colour or another arrangement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextStyleRefusal {
    /// It is not painted at all (`3 Tr`): the text of a scan, laid over the
    /// picture of it.
    Invisible,
    /// It cuts out what is painted after it (`4 Tr` to `7 Tr`).
    Clips,
    /// Only its outline is painted, which the fill colour does not reach.
    OutlineOnly,
    /// Its font draws each letter with a little page of its own (Type 3),
    /// which has its own size and may have its own colours.
    DrawnGlyphs,
    /// It is part of a form the page draws more than once: the form has one
    /// stream, so every drawing of it would change.
    DrawnAgain,
    /// The matrices it is drawn under leave nothing of it to see, so it has
    /// no size to change.
    NoSize,
    /// Its colour comes from outside the form it is in and has a name only
    /// there, so the text after it could not be given it back.
    BorrowedColour,
    /// Not one of [`TEXT_SIZES_PT`].
    SizeOutOfRange,
    /// It is not one paragraph of several lines, with all of its text.
    NotOneParagraph,
    /// One of its lines goes on in text that is not part of it, in another
    /// font say: moved without that, it would slide over it.
    SharedLine,
    /// The page paints it twice, nearly in one place, to thicken it or give it
    /// a shadow: moved, the other copy would be left behind.
    PaintedTwice,
    /// Text that is not part of it is between its lines, or is where one of
    /// them would go.
    InTheWay,
    /// Each of its lines has text beside it that keeps the same rows, as in a
    /// table or in columns: further apart, they would leave them.
    TextBeside,
    /// It does not run level across the page as the reader sees it, so no
    /// edge of it is its left.
    NotLevel,
    /// It is in a form, whose place on the page is the form's to say.
    InForm,
    /// It would leave the area its page lets it be seen in, or that area is
    /// no upright rectangle.
    Clipped,
    /// Its lines would be too close or too far apart to be a paragraph.
    SpacingOutOfRange,
    /// Its letters would run into each other or come apart: not one of
    /// [`LETTER_SPACINGS_EM`].
    LetterSpacingOutOfRange,
    /// A line that would have to be made wider has no space to widen.
    NoSpaces,
    /// A line is so short that its words would come too far apart.
    GapsTooWide,
    /// It is justified with the words put apart and no spaces between them, so
    /// nothing tells how far apart they would be.
    WordsPutApart,
    /// Some of its letters are not known for certain, or are not in the font
    /// family asked for.
    LettersMissing,
}

impl std::fmt::Display for TextStyleRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Invisible => "it is invisible text",
            Self::Clips => "it cuts out what is drawn after it",
            Self::OutlineOnly => "only its outline is painted",
            Self::DrawnGlyphs => "its font draws its own letters",
            Self::DrawnAgain => "it belongs to a form the page draws more than once",
            Self::NoSize => "it is drawn with no size at all",
            Self::BorrowedColour => "its colour is set outside the form it is in",
            Self::SizeOutOfRange => "the size is out of range",
            Self::NotOneParagraph => "it is not one whole paragraph of several lines",
            Self::SharedLine => "one of its lines has other text next to it",
            Self::PaintedTwice => "it is painted twice",
            Self::InTheWay => "other text is in the way of its lines",
            Self::TextBeside => "there is text beside each of its lines",
            Self::NotLevel => "it is not level on the page",
            Self::InForm => "it is inside a form",
            Self::Clipped => "part of it would be cut off",
            Self::SpacingOutOfRange => "the line spacing is out of range",
            Self::LetterSpacingOutOfRange => "the letter spacing is out of range",
            Self::NoSpaces => "one of its lines has no spaces to widen",
            Self::GapsTooWide => "one of its lines is too short to fill the width",
            Self::WordsPutApart => "its words are put apart with no spaces to narrow",
            Self::LettersMissing => "some of its letters cannot be written in that font",
        })
    }
}

/// How a run looks and what of it can be changed.
#[derive(Debug, Clone, PartialEq)]
pub struct TextStyleOffer {
    pub style: TextRunStyle,
    pub size: Result<(), TextStyleRefusal>,
    pub fill: Result<(), TextStyleRefusal>,
    /// What is added after each of its letters, in points as the reader sees
    /// them.
    pub letter_spacing: f64,
}

/// [`TextStyleOffer`] of each of `runs`, in one reading of the page.
pub fn text_style_offer(
    document: &Document,
    page_object: ObjectId,
    runs: &[TextRun],
) -> Result<Vec<TextStyleOffer>, EditError> {
    text_offer(document, page_object, runs).map(|offer| offer.runs)
}

fn offers(
    document: &Document,
    page_object: ObjectId,
    located: &LocatedContent,
    runs: &[TextRun],
) -> Result<Vec<TextStyleOffer>, EditError> {
    runs.iter()
        .map(|run| {
            let run = resolve_text_run(located, run)?;
            let resources = scope_resources(document, page_object, &run.form_path);
            let (size, fill) = allowed(document, &resources, located, run);
            Ok(TextStyleOffer {
                style: located_style(document, &resources, run),
                size,
                fill,
                letter_spacing: letters::spacing_of(run),
            })
        })
        .collect()
}

/// Where some runs and their lines are among the items of a page, as
/// [`crate::read_page_object_content`] lists them. [`set_text_style`] neither
/// adds an item nor takes one, so it is their place after it too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextPlaces {
    /// One per run asked about.
    pub runs: Vec<usize>,
    /// The underlines, strikes and backgrounds of them all, among the shapes.
    pub lines: Vec<usize>,
    /// The underline of each run and its strike, among the same.
    pub lines_of: Vec<[Option<usize>; 2]>,
}

/// [`TextPlaces`] of `runs`.
pub fn text_run_places(
    document: &Document,
    page_object: ObjectId,
    runs: &[TextRun],
) -> Result<TextPlaces, EditError> {
    let located = read_located_content(document, page_object)?;
    let runs = runs.iter().map(|run| place_of(&located, run));
    let runs = runs.collect::<Result<Vec<_>, _>>()?;
    let found = decoration::find(&located);
    let place_of_line = |line: &decoration::Found| {
        located.paths.iter().position(|path| {
            path.form_path.is_empty()
                && line.stream_index == path.stream_index
                && line.span.start <= path.operation_span.start
                && path.operation_span.end <= line.span.end
        })
    };
    let lines_of: Vec<[Option<usize>; 2]> = (runs.iter())
        .map(|place| {
            let own = decoration::of_run(&found, &located.text_runs[*place]);
            decoration::Line::ALL.map(|kind| {
                (own.iter().find(|line| line.kind == kind)).and_then(|line| place_of_line(line))
            })
        })
        .collect();
    let of_them = (runs.iter())
        .flat_map(|place| decoration::of_run(&found, &located.text_runs[*place]))
        .filter_map(place_of_line);
    let boxes = background::all(&located);
    let behind = runs.iter().filter_map(|place| {
        let own = background::behind(&located, &boxes, &located.text_runs[*place])?;
        let own = own.0.path;
        located.paths.iter().position(|path| path.item.id == own)
    });
    let mut lines: Vec<usize> = of_them.chain(behind).collect();
    lines.sort_unstable();
    lines.dedup();
    Ok(TextPlaces {
        runs,
        lines,
        lines_of,
    })
}

/// `selected` runs of a page that holds `all`, as the texts a reader takes
/// them for: what [`pdf_document::Command::SetTextStyle`] is given.
///
/// Grouped with the whole page, not among themselves: two lines of a
/// selection with a third between them are not a paragraph.
pub fn styled_texts(all: &[TextRun], selected: &[TextRun]) -> Vec<StyledText> {
    let run_of = |id: &ContentItemId| selected.iter().find(|run| run.id == *id).cloned();
    let mut texts: Vec<StyledText> = group_text_paragraphs(all)
        .into_iter()
        .map(|block| StyledText {
            lines: (block.lines.iter())
                .map(|line| line.runs.iter().filter_map(run_of).collect::<Vec<_>>())
                .filter(|line| !line.is_empty())
                .collect(),
            anchor: block.alignment.into(),
        })
        .filter(|text| !text.lines.is_empty())
        .collect();
    // One the page does not list, or takes for no text, is for the edit
    // itself to refuse or change.
    let alone: Vec<_> = (selected.iter())
        .filter(|run| (texts.iter().flat_map(StyledText::runs)).all(|other| other.id != run.id))
        .map(|run| StyledText::single(run.clone()))
        .collect();
    texts.extend(alone);
    texts
}

fn place_of(located: &LocatedContent, run: &TextRun) -> Result<usize, EditError> {
    let found = resolve_text_run(located, run)?;
    (located.text_runs.iter())
        .position(|other| other.run.id == found.run.id)
        .ok_or(EditError::ItemNotFound(run.id))
}

/// Whether `run` can be given another size, and another colour.
pub(crate) fn allowed(
    document: &Document,
    resources: &Dictionary,
    located: &LocatedContent,
    run: &LocatedTextRun,
) -> (Result<(), TextStyleRefusal>, Result<(), TextStyleRefusal>) {
    let mode = PaintState::read(&run.paint_state).render_mode;
    let either = match mode {
        3 => Some(TextStyleRefusal::Invisible),
        4..=7 => Some(TextStyleRefusal::Clips),
        _ if is_type3(document, resources, run) => Some(TextStyleRefusal::DrawnGlyphs),
        _ if drawn_again(located, run) => Some(TextStyleRefusal::DrawnAgain),
        _ => None,
    };
    if let Some(refusal) = either {
        return (Err(refusal), Err(refusal));
    }
    let size = if visible_size(&run.placement) > 1e-6 {
        Ok(())
    } else {
        Err(TextStyleRefusal::NoSize)
    };
    let fill = if mode == 1 {
        Err(TextStyleRefusal::OutlineOnly)
    } else if run.foreign_fill || mode == FILL_AND_STROKE && run.foreign_stroke {
        Err(TextStyleRefusal::BorrowedColour)
    } else {
        Ok(())
    };
    (size, fill)
}

fn is_type3(document: &Document, resources: &Dictionary, run: &LocatedTextRun) -> bool {
    font_dictionary(document, resources, &run.run.resource_font_name)
        .and_then(|font| name_of(document, &font, b"Subtype"))
        .is_some_and(|subtype| subtype == "Type3")
}

/// Whether the operators that paint `run` paint another run too: see
/// [`crate::transform`].
fn drawn_again(located: &LocatedContent, run: &LocatedTextRun) -> bool {
    !run.form_path.is_empty()
        && located.text_runs.iter().any(|other| {
            other.run.id != run.run.id
                && other.operation_span == run.operation_span
                && same_forms(&other.form_path, &run.form_path)
        })
}

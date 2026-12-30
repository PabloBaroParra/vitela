//! The format of one text given to another: the Linux shell's format painter
//! (`apps/linux-gtk`, `content_edit/format_painter`) over the same core.
//!
//! - **What is copied** is the size, the letter spacing, the colour and
//!   whether it is bold, italic and underlined, each only where it is the same
//!   all along the source. The font, the alignment and the line spacing are no
//!   part of it. It only reads, and what it answers is a value: it goes to
//!   text on another page or in another document.
//! - **Giving it** is one undo step, whole or not at all: the look of every
//!   run and then the rest, in the batch `pdf_save::record_text_format`
//!   records. What the text has already is left alone, and text that looks so
//!   in all of it records nothing.
//!
//! Which texts are one selection, and what happens to what else is selected,
//! is as for a text style ([`super::text_style`]).

use pdf_document::{Command, StyledText, TextRun, TextRunLook};
use pdf_edit::{RunLook, Selection, TextStyleOffer, TextStyleRefusal};
use pdf_save::ImportedSources;

use super::{ContentMembers, DocumentModel};
use crate::error::{EngineError, ErrorKind};

/// How a text looks, as far as it looks one way; what is `None` leaves what
/// the text it is given to has.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TextFormat {
    /// In points as the reader sees it, to two decimals.
    pub size: Option<f64>,
    /// What is added after each letter, the same way.
    pub letter_spacing: Option<f64>,
    /// RGB, each `0..=255`.
    pub fill: Option<[u8; 3]>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
}

/// What giving a format did.
#[derive(Debug, Clone, PartialEq)]
pub struct FormatGiven {
    /// Whether it is a step: not when the text looked so already.
    pub changed: bool,
    /// Where every member of the selection is now, each kind in the order
    /// given; `None` when one of them cannot be told.
    pub members: Option<ContentMembers>,
}

/// Why a format cannot be copied or given, but for what the text itself does
/// not take ([`EngineError::text_style`] names that).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatBlock {
    /// Nothing about the source is the same all along.
    Mixed,
    /// The page cannot say how the text looks.
    Unreadable,
    /// The text's font is bold itself, with no regular one to write it in.
    BoldFixed,
    /// The same of italic.
    ItalicFixed,
}

impl FormatBlock {
    fn error(self) -> EngineError {
        EngineError::new(ErrorKind::FormatRefused(self), self.to_string())
    }
}

impl std::fmt::Display for FormatBlock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Mixed => "the texts have no format in common",
            Self::Unreadable => "how the text looks cannot be read",
            Self::BoldFixed => "the text's font is bold and the page has no regular version of it",
            Self::ItalicFixed => {
                "the text's font is italic and the page has no upright version of it"
            }
        })
    }
}

/// How some text looks: what its page says of the runs it paints it with, and
/// the style of each of its runs.
struct Looks {
    painted: Vec<TextStyleOffer>,
    styles: Vec<(TextRun, RunLook)>,
}

impl Looks {
    fn size(&self) -> Option<f64> {
        shared(self.painted.iter().map(|run| rounded(run.style.font_size)))
    }

    fn letter_spacing(&self) -> Option<f64> {
        shared(self.painted.iter().map(|run| rounded(run.letter_spacing)))
    }

    /// A colour that cannot be told is none, which is not black.
    fn fill(&self) -> Option<[u8; 3]> {
        let fills = self.painted.iter().map(|run| {
            let rgb = run.style.fill_rgb;
            (run.style.fill_known).then(|| rgb.map(|part| (part.clamp(0.0, 1.0) * 255.0).round()))
        });
        shared(fills)
            .flatten()
            .map(|rgb| rgb.map(|part| part as u8))
    }

    fn style(&self, of: fn(&TextRunLook) -> bool) -> Option<bool> {
        shared(self.styles.iter().map(|(_, run)| of(&run.look)))
    }

    fn format(&self) -> TextFormat {
        // Text whose size cannot be told has no spacing in points either.
        let sized = (self.painted.iter())
            .find_map(|run| run.size.err())
            .is_none_or(|why| why != TextStyleRefusal::NoSize);
        TextFormat {
            size: self.size().filter(|_| sized),
            letter_spacing: self.letter_spacing().filter(|_| sized),
            fill: self.fill(),
            bold: self.style(|look| look.bold),
            italic: self.style(|look| look.italic),
            underline: self.style(|look| look.underline),
        }
    }
}

impl TextFormat {
    /// What gives this format to the text of `looks`, as one command; `None`
    /// when it looks so already.
    fn onto(&self, looks: &Looks) -> Result<Option<Command>, FormatBlock> {
        let mut parts = Vec::with_capacity(looks.styles.len() + 1);
        let mut changes = false;
        for (item, now) in &looks.styles {
            let from = now.look;
            let to = TextRunLook {
                bold: self.bold.unwrap_or(from.bold),
                italic: self.italic.unwrap_or(from.italic),
                underline: self.underline.unwrap_or(from.underline),
                ..from
            };
            if from.bold && !to.bold && !now.can_remove_bold {
                return Err(FormatBlock::BoldFixed);
            }
            if from.italic && !to.italic && !now.can_remove_italic {
                return Err(FormatBlock::ItalicFixed);
            }
            changes |= from != to;
            // Runs whose look stays are named too: the core sees by them
            // which lines the others push along.
            let item = item.clone();
            parts.push(Command::RestyleTextRun { item, from, to });
        }
        let size = self.size.filter(|size| looks.size() != Some(*size));
        let letter_spacing =
            (self.letter_spacing).filter(|points| looks.letter_spacing() != Some(*points));
        let fill = self.fill.filter(|fill| looks.fill() != Some(*fill));
        if !changes && size.is_none() && letter_spacing.is_none() && fill.is_none() {
            return Ok(None);
        }
        let texts = looks.styles.iter().map(|(run, _)| run.clone());
        parts.push(Command::SetTextStyle {
            texts: texts.map(StyledText::single).collect(),
            family: None,
            size,
            fill: fill.map(|rgb| rgb.map(|part| f64::from(part) / 255.0)),
            letter_spacing,
            arrange: None,
            boxes: Vec::new(),
            word_spacings: Vec::new(),
            lines: Vec::new(),
        });
        Ok(Some(Command::Batch(parts)))
    }
}

impl DocumentModel {
    /// The format of the runs `run_ids` of page `page_index`, every pending
    /// edit included.
    ///
    /// Refused with `TextExtractionDenied`, `PageIndexOutOfBounds`,
    /// `UnsupportedOperation` for no runs or an id the page does not hold now,
    /// or `FormatRefused` when they have nothing in common or cannot be read.
    pub fn copy_text_format(
        &self,
        page_index: u32,
        run_ids: &[u64],
    ) -> Result<TextFormat, EngineError> {
        self.ensure_text_extraction_allowed()?;
        let members = ContentMembers {
            runs: run_ids.to_vec(),
            ..ContentMembers::default()
        };
        let runs = self.selection_of(page_index, &members)?.runs;
        let format = self.looks(runs)?.format();
        if format == TextFormat::default() {
            return Err(FormatBlock::Mixed.error());
        }
        Ok(format)
    }

    /// Gives `format` to all the runs of `members` on page `page_index`, as
    /// one undo step, and says where every member is after it.
    ///
    /// Refused, in this order: `EditNotPermitted` (or `UnsupportedOperation`
    /// for an encryption the rewrite could not keep) when the document's
    /// content cannot be edited; `TextExtractionDenied` when its text cannot
    /// be read; `PageIndexOutOfBounds`; `UnsupportedOperation` for members
    /// with no text or an id the page does not hold now; `FormatRefused` when
    /// a run cannot be read or its weight or slant cannot come off; and as
    /// [`Self::set_text_style`] is for the size, the spacing and the colour,
    /// where `EngineError::text_style` names the reason.
    pub fn give_text_format(
        &mut self,
        page_index: u32,
        members: &ContentMembers,
        format: &TextFormat,
    ) -> Result<FormatGiven, EngineError> {
        pdf_save::ensure_content_editing(self.document.security.as_ref())?;
        self.ensure_text_extraction_allowed()?;
        let held = self.selection_of(page_index, members)?;
        let Some(page) = held.runs.first().map(|run| run.page) else {
            return Err(EngineError::new(
                ErrorKind::UnsupportedOperation,
                "the selection has no text in it",
            ));
        };
        let looks = self.looks(held.runs.clone())?;
        let Some(command) = format.onto(&looks).map_err(FormatBlock::error)? else {
            return Ok(FormatGiven {
                changed: false,
                members: Some(members.clone()),
            });
        };
        let before = self.queue_mark();
        self.record_text_format(command)?;
        Ok(FormatGiven {
            changed: true,
            members: self.members_after_style(page, &held, before),
        })
    }

    fn looks(&self, runs: Vec<TextRun>) -> Result<Looks, EngineError> {
        let sources = self.imported.pairs();
        let selection = Selection {
            runs,
            ..Selection::default()
        };
        let offer = pdf_save::selection_offer_of(
            &self.document,
            &self.base,
            ImportedSources::new(&sources),
            &selection,
        );
        let unreadable = || FormatBlock::Unreadable.error();
        let styles = (selection.runs.into_iter())
            .map(|run| {
                let look = self.look_of(&run).ok().flatten();
                look.map(|look| (run, look)).ok_or_else(unreadable)
            })
            .collect::<Result<_, _>>()?;
        Ok(Looks {
            painted: offer.text.ok_or_else(unreadable)?,
            styles,
        })
    }

    fn record_text_format(&mut self, command: Command) -> Result<(), EngineError> {
        let shows = pdf_save::shows_in_session_preview(&command);
        let paints_in_place = command.is_content_edit();
        self.track_content_step(shows, paints_in_place, |model| {
            // What the core says of the text itself, also when only one of
            // the tries, before a checkpoint or after it, got that far.
            let mut refused = None;
            let apply = |model: &mut Self, command| -> Result<(), EngineError> {
                let sources = model.imported.pairs();
                let sources = ImportedSources::new(&sources);
                pdf_save::record_text_format(&mut model.document, &model.base, sources, command)
                    .inspect_err(|error| {
                        refused = pdf_save::text_style_refusal(error).or(refused);
                    })
                    .map_err(Into::into)
            };
            let recorded = pdf_save::content_edit::record_content(model, command, apply);
            recorded.map_err(|error| EngineError {
                text_style: refused,
                ..error
            })
        })
    }
}

/// The one value all of them have.
fn shared<T: PartialEq>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let first = values.next()?;
    values.all(|value| value == first).then_some(first)
}

/// To the decimals a field shows, as it is typed.
fn rounded(points: f64) -> f64 {
    (points * 100.0).round() / 100.0 + 0.0
}

#[cfg(test)]
mod tests;

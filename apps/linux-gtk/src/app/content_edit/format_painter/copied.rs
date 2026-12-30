//! The format taken off one text, and what giving it to another records.
//! Pure: no widgets, no session.

use pdf_document::{Color, Command, StyledText, TextRunLook};
use pdf_edit::TextStyleRefusal;

use crate::app::content_edit::style_toggles::{RunState, BOLD_FIXED, ITALIC_FIXED};
use crate::app::content_edit::text_look::{rgb_of, Look, Shared};

/// How a text looks, as far as it looks one way: what differs along it, or
/// cannot be told, is `None`, and leaves what the text it is given to has.
/// Its font, alignment and line spacing are no part of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CopiedFormat {
    /// In points, as is what is added between the letters.
    pub(super) size: Option<f64>,
    pub(super) letters: Option<f64>,
    pub(super) fill: Option<Color>,
    pub(super) bold: Option<bool>,
    pub(super) italic: Option<bool>,
    pub(super) underline: Option<bool>,
}

impl CopiedFormat {
    /// The format of the text that `look` and `states`, one for each of its
    /// runs, are of. `None` when nothing about it is the same all along.
    pub(super) fn of(look: &Look, states: &[RunState]) -> Option<Self> {
        // Text whose size cannot be told has no spacing in points either.
        let sized = look.size_refusal != Some(TextStyleRefusal::NoSize);
        let shared = |of: fn(&TextRunLook) -> bool| {
            let first = of(&states.first()?.look);
            states
                .iter()
                .all(|state| of(&state.look) == first)
                .then_some(first)
        };
        let copied = Self {
            size: one(&look.size).filter(|_| sized),
            letters: one(&look.letters).filter(|_| sized),
            fill: one(&look.color).flatten(),
            bold: shared(|look| look.bold),
            italic: shared(|look| look.italic),
            underline: shared(|look| look.underline),
        };
        (copied != Self::default()).then_some(copied)
    }

    /// What gives this format to the text of `look` and `states`: the look of
    /// each of its runs and then the rest, one command. `None` when the text
    /// has the format already. Fails with the message that says why when a
    /// run's weight or slant cannot come off.
    pub(super) fn onto(
        &self,
        look: &Look,
        states: &[RunState],
    ) -> Result<Option<Command>, &'static str> {
        let mut restyles = Vec::with_capacity(states.len());
        for state in states {
            let from = state.look;
            let to = TextRunLook {
                bold: self.bold.unwrap_or(from.bold),
                italic: self.italic.unwrap_or(from.italic),
                underline: self.underline.unwrap_or(from.underline),
                ..from
            };
            if from.bold && !to.bold && !state.can_remove_bold {
                return Err(BOLD_FIXED);
            }
            if from.italic && !to.italic && !state.can_remove_italic {
                return Err(ITALIC_FIXED);
            }
            let item = state.run.clone();
            restyles.push((from != to, Command::RestyleTextRun { item, from, to }));
        }
        let size = self.size.filter(|size| look.size != Shared::One(*size));
        let letters = (self.letters).filter(|letters| look.letters != Shared::One(*letters));
        let fill = (self.fill).filter(|fill| look.color != Shared::One(Some(*fill)));
        let looks_change = restyles.iter().any(|(changes, _)| *changes);
        if !looks_change && size.is_none() && letters.is_none() && fill.is_none() {
            return Ok(None);
        }
        let texts = states.iter().map(|state| state.run.clone());
        let style = Command::SetTextStyle {
            texts: texts.map(StyledText::single).collect(),
            family: None,
            size,
            fill: fill.map(rgb_of),
            letter_spacing: letters,
            arrange: None,
            boxes: Vec::new(),
            word_spacings: Vec::new(),
            lines: Vec::new(),
        };
        // Runs whose look stays are named too: the core sees by them which
        // lines the others push along.
        let restyles = restyles.into_iter().map(|(_, restyle)| restyle);
        Ok(Some(Command::Batch(restyles.chain([style]).collect())))
    }
}

fn one<T: Clone>(shared: &Shared<T>) -> Option<T> {
    match shared {
        Shared::One(value) => Some(value.clone()),
        Shared::Mixed => None,
    }
}

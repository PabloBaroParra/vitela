//! How long a run is once it says something else, where its letters are not
//! simply one after the other (#970).
//!
//! [`crate::text_run_bbox`] scales the box a run has by the two texts' widths
//! in its font. That is right as long as the font is all there is to a width.
//! `Tc` comes once after every letter however wide, and what fills a justified
//! line is gone once the line is typed again. So where a run has either, its
//! length is added up from what the page shows it with.

use std::cell::OnceCell;

use lopdf::{Document, ObjectId};
use pdf_document::{Command, LineAlign, Rect, TextPaint, TextRun};

use crate::encoding::resolve_font;
use crate::encoding::tables::STANDARD_14;
use crate::error::EditError;
use crate::insert::{font_resource, standard_font_dictionary};
use crate::parse::{read_located_content, LocatedContent, LocatedTextRun, Matrix};
use crate::restyle::synthetic::{ITALIC_SHEAR, SHEAR_THRESHOLD};
use crate::style::PaintState;
use crate::text_style::{is_level, is_stretched};

/// What the edits in a queue did to the spaces of a run, that the page they
/// are to be written on does not show yet.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct QueuedSpacing {
    letters: Option<f64>,
    /// What `Tw` is left to add, in points of the page.
    words: Option<f64>,
    justified: bool,
    /// Whether a slant was put on it, or taken off.
    slanted: Option<bool>,
    /// What a new text with a look of its own was written with.
    own: Option<Pace>,
    /// The standard font such a text brings to a page that does not have it.
    font: Option<&'static str>,
}

impl QueuedSpacing {
    /// What `entries`, the queue from its start, did to `run`.
    pub(crate) fn in_queue(entries: &[Command], run: &TextRun) -> Self {
        let added = crate::pending_log_index(run.id).and_then(|index| entries.get(index));
        let paint = match added {
            Some(Command::InsertPaintedText { paint, .. }) => Some(paint),
            _ => None,
        };
        let font = paint.and_then(|paint| paint.standard_font.as_deref());
        Self {
            own: paint.and_then(Pace::of_paint),
            font: font.and_then(|font| STANDARD_14.iter().find(|name| **name == font).copied()),
            ..Self::of(entries, run)
        }
    }

    /// What `edits` did to `run`.
    pub fn of<'a>(edits: impl IntoIterator<Item = &'a Command>, run: &TextRun) -> Self {
        let mut queued = Self::default();
        let single = |edit: &'a Command| match edit {
            Command::Batch(children) => children.as_slice(),
            single => std::slice::from_ref(single),
        };
        for edit in edits.into_iter().flat_map(single) {
            if let Command::RestyleTextRun { item, from, to } = edit {
                if item.id == run.id && item.page == run.page && from.italic != to.italic {
                    queued.slanted = Some(to.italic);
                }
                continue;
            }
            let Command::SetTextStyle {
                texts,
                letter_spacing,
                arrange,
                word_spacings,
                ..
            } = edit
            else {
                continue;
            };
            let mut runs = texts.iter().flat_map(|text| text.runs());
            let same = |other: &TextRun| other.id == run.id && other.page == run.page;
            let Some(at) = runs.position(same) else {
                continue;
            };
            queued.words = word_spacings.get(at).copied().or(queued.words);
            queued.letters = letter_spacing.or(queued.letters);
            let align = arrange.and_then(|arrange| arrange.align);
            queued.justified |= align == Some(LineAlign::Justified);
        }
        queued
    }
}

/// What makes up the length of a run, in points of the page.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pace {
    /// For each em of its font's widths, by the height of its box.
    per_em: f64,
    per_letter: f64,
    per_space: f64,
    /// How far it leans past its last letter where the page has it slanted, by
    /// the height of its box.
    lean: f64,
}

impl Pace {
    fn of(run: &LocatedTextRun) -> Option<Self> {
        let (placement, bbox) = (&run.placement, run.run.bbox);
        let is_told = is_level(run)
            && placement.advance != 0.0
            && placement.font_size != 0.0
            && bbox.height > 0.0;
        if !is_told {
            return None;
        }
        let placed = placement.text_matrix.then(placement.ctm);
        // A slant is in the box, and no longer the more there is written.
        let (scale, lean) = if placed.c.abs() > SHEAR_THRESHOLD * placed.a.abs() {
            let scale = placed.a.abs() * placement.advance.signum();
            (scale, bbox.width - scale * placement.advance)
        } else {
            (bbox.width / placement.advance, 0.0)
        };
        let state = PaintState::read(&run.paint_state);
        let spacing = placement.advance_scale / placement.font_size * scale;
        Some(Self {
            per_em: placement.advance_scale * scale / bbox.height,
            per_letter: state.char_spacing * spacing,
            per_space: state.word_spacing * spacing,
            lean: lean / bbox.height,
        })
    }

    /// That of a new text; `None` for one that is not level.
    fn of_paint(paint: &TextPaint) -> Option<Self> {
        let placed = Matrix::from(paint.text_matrix).then(paint.ctm.into());
        let is_told = placed.a > 0.0 && placed.d > 0.0 && placed.b.abs() <= 1e-6 * placed.a;
        if !is_told || paint.font_size <= 0.0 {
            return None;
        }
        let state = PaintState::read(&paint.state);
        let along = state.horizontal_scale * placed.a;
        Some(Self {
            per_em: along / placed.d,
            per_letter: state.char_spacing * along,
            per_space: 0.0,
            lean: placed.c.abs() / placed.d,
        })
    }

    /// The length of `text`, that is `ems` wide in its font and `height` tall.
    fn length(self, text: &str, ems: f64, height: f64) -> f64 {
        let spaces = text.chars().filter(|letter| *letter == ' ').count();
        ems * self.per_em * height
            + text.chars().count() as f64 * self.per_letter
            + spaces as f64 * self.per_space
    }
}

/// Measures the runs of one page, which it reads at most once and only when a
/// run needs it.
pub struct RunMeasures<'a> {
    document: &'a Document,
    page_object: ObjectId,
    located: OnceCell<Option<LocatedContent>>,
    /// Whether the edits that go by its ids are written on it already.
    written: bool,
}

impl<'a> RunMeasures<'a> {
    pub fn new(document: &'a Document, page_object: ObjectId) -> Self {
        Self {
            document,
            page_object,
            located: OnceCell::new(),
            written: false,
        }
    }

    /// The same for a page the queue is written on, where a run can have
    /// another id than the queue has for it.
    pub fn written(document: &'a Document, page_object: ObjectId) -> Self {
        Self {
            written: true,
            ..Self::new(document, page_object)
        }
    }

    /// The page they are of.
    pub(crate) fn page(&self) -> (&'a Document, ObjectId) {
        (self.document, self.page_object)
    }

    /// The box of `run` showing `text` in its own font. `queued` is what the
    /// page does not show of `run` yet.
    pub fn bbox(
        &self,
        run: &TextRun,
        text: &str,
        queued: QueuedSpacing,
    ) -> Result<Rect, EditError> {
        let Some(pace) = self.pace(run, text, queued) else {
            return crate::text_run_bbox(self.document, self.page_object, run, text);
        };
        let ems = self.ems(run, text, queued)?;
        let width = pace.length(text, ems, run.bbox.height) + self.lean(run, pace, queued);
        Ok(Rect { width, ..run.bbox })
    }

    /// The same in the standard font put in for its own.
    pub fn inserted_font_bbox(
        &self,
        run: &TextRun,
        text: &str,
        queued: QueuedSpacing,
    ) -> Result<Rect, EditError> {
        let plain = crate::inserted_font_text_bbox(self.document, run, text)?;
        let Some(pace) = self.pace(run, text, queued) else {
            return Ok(plain);
        };
        let width = pace.length(text, plain.width / run.bbox.height, run.bbox.height)
            + self.lean(run, pace, queued);
        Ok(Rect { width, ..run.bbox })
    }

    /// How wide `text` is in the font of `run`, in ems.
    fn ems(&self, run: &TextRun, text: &str, queued: QueuedSpacing) -> Result<f64, EditError> {
        let name = &run.resource_font_name;
        let brought = (queued.font)
            .filter(|_| font_resource(self.document, self.page_object, name).is_none());
        let Some(brought) = brought else {
            return crate::edit::text_ems(self.document, self.page_object, run, text);
        };
        let font = resolve_font(self.document, &standard_font_dictionary(brought), name)?;
        Ok(font.width_of(&font.encode(text)?))
    }

    /// How far `run` leans past its letters. For a slant the queue put on it
    /// that is 0 when its box was not measured with it, or it has an italic
    /// face instead.
    fn lean(&self, run: &TextRun, pace: Pace, queued: QueuedSpacing) -> f64 {
        match queued.slanted {
            Some(false) => return 0.0,
            _ if pace.lean != 0.0 => return pace.lean * run.bbox.height,
            None => return 0.0,
            Some(true) => {}
        }
        let ems = self.ems(run, &run.text, queued);
        let length = ems.map(|ems| pace.length(&run.text, ems, run.bbox.height));
        let beside = length.map_or(0.0, |length| run.bbox.width - length);
        if (beside - ITALIC_SHEAR * run.bbox.height).abs() < 1e-3 {
            beside
        } else {
            0.0
        }
    }

    /// `None` for a run whose length its font alone tells.
    fn pace(&self, run: &TextRun, text: &str, queued: QueuedSpacing) -> Option<Pace> {
        if run.bbox.height <= 0.0 {
            return None;
        }
        let read = || read_located_content(self.document, self.page_object).ok();
        let located = self.located.get_or_init(read).as_ref();
        // On a page written on, an id tells only with what the run says, which
        // may be what it does after the retype.
        let there = located.and_then(|located| {
            let mut runs = located.text_runs.iter();
            let there = runs.find(|there| there.run.id == run.id)?;
            let says = there.run.text.as_str();
            (!self.written || says == run.text || says == text).then_some((located, there))
        });
        let Some((located, there)) = there else {
            if let Some(own) = queued.own {
                return Some(Pace {
                    per_letter: queued.letters.unwrap_or(own.per_letter),
                    per_space: queued.words.unwrap_or_default(),
                    ..own
                });
            }
            // Only the queue knows it: how wide its letters are is what its
            // own box has beside the spacing.
            let ems = || self.ems(run, &run.text, queued);
            return queued.letters.map(|per_letter| {
                let mut pace = Pace {
                    per_em: 1.0,
                    per_letter,
                    per_space: queued.words.unwrap_or_default(),
                    lean: 0.0,
                };
                let spacing = pace.length(&run.text, 0.0, run.bbox.height);
                let ems = ems().unwrap_or_default() * run.bbox.height;
                if ems > 0.0 && run.bbox.width > spacing && !queued.justified {
                    pace.per_em = (run.bbox.width - spacing) / ems;
                }
                pace
            });
        };
        let mut pace = Pace::of(there)?;
        // To what the queue rounds it is the same.
        let words = (queued.words)
            .filter(|words| (words - pace.per_space).abs() > 1e-6)
            .unwrap_or(pace.per_space);
        let is_spaced = pace.per_letter != 0.0
            || queued.letters.is_some()
            || queued.justified
            || queued.slanted.is_some()
            || pace.lean != 0.0
            || words != pace.per_space
            || is_stretched(self.document, self.page_object, located, there);
        pace.per_letter = queued.letters.unwrap_or(pace.per_letter);
        pace.per_space = words;
        is_spaced.then_some(pace)
    }
}

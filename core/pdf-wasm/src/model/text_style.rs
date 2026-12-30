//! The size, the colour and the letter spacing of text already on a page, and
//! how the lines of a paragraph are aligned and spaced: how it looks now and
//! what of that can be changed, and the change itself. The Linux shell's text
//! card (`apps/linux-gtk`, `content_edit/text_look`) over the same core.
//!
//! Every rule is the core's:
//!
//! - **What it looks like** is `pdf_save::selection_offer_of`, asked of the
//!   page as the reader sees it, pending edits and all, run by run; each run
//!   says why it cannot take another size or letter spacing (one reason for
//!   both), or colour (`pdf_edit::TextStyleRefusal`). Of runs that are exactly one paragraph
//!   of several lines it says how those are arranged too
//!   (`pdf_edit::ParagraphOffer`).
//! - **The change** is one `Command::SetTextStyle` over every run, through
//!   [`DocumentModel::record_content`]: one undo step, refused or measured by
//!   the core, with a checkpoint where the queue needs one. Which runs are one
//!   text (a line pushed along, a line spacing that grows with the letters)
//!   is told by the core too. A reason known only by trying (other text in
//!   the way, a line off the page) comes back by name, in
//!   [`EngineError::text_style`].
//!
//! What was selected is told again after it by what the queue says became of
//! each run, as Linux does (`text_look::shown_now`): text that grew may be
//! anywhere and cover other text, so its place would find the wrong one.
//!
//! A size leaves the letter spacing as it is, in points. A paragraph that is
//! justified is so again in the same step when all of it takes another size
//! or letter spacing; one line of it spaced alone is not justified any more.

use pdf_document::{
    Arrange, Command, LineAlign, PageContent, PageId, PathItem, Rect, StyledText, TextRun,
};
use pdf_edit::{ParagraphOffer, Selection, TextStyleOffer};
use pdf_save::ImportedSources;

use super::{ContentMembers, DocumentModel};
use crate::error::{EngineError, ErrorKind};

/// What to change about texts; what is `None` stays.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TextStyleChange {
    /// In points of the page as the reader sees it.
    pub size: Option<f64>,
    /// RGB, each `0..=255`.
    pub fill: Option<[u8; 3]>,
    /// What is added after each letter, in points; may be less than nothing.
    pub letter_spacing: Option<f64>,
    /// Where the lines go; only for exactly one paragraph of several lines.
    pub align: Option<LineAlign>,
    /// From one baseline to the next, in points; as `align`.
    pub leading: Option<f64>,
}

impl TextStyleChange {
    fn arrange(self) -> Option<Arrange> {
        let Self { align, leading, .. } = self;
        (align.is_some() || leading.is_some()).then_some(Arrange { align, leading })
    }
}

/// How some text looks now and what of it can be changed.
#[derive(Debug, Clone, PartialEq)]
pub struct TextOffer {
    /// For every run the page paints the text with: one written in two fonts
    /// for want of a letter is two.
    pub runs: Vec<TextStyleOffer>,
    /// How the lines are arranged; `None` when the runs are not exactly one
    /// paragraph of several lines.
    pub paragraph: Option<ParagraphOffer>,
}

/// The queue before a step, to tell what the step did to it.
#[derive(Debug, Clone, Copy)]
pub(super) struct QueueMark {
    generation: u64,
    entries: usize,
}

impl DocumentModel {
    /// How the runs `run_ids` of page `page_index` look now, every pending
    /// edit included, and what of it can be changed. `None` when the page
    /// cannot say.
    ///
    /// Refused with `TextExtractionDenied`, `PageIndexOutOfBounds`, or
    /// `UnsupportedOperation` for no runs or an id the page does not hold now.
    pub fn text_offer(
        &self,
        page_index: u32,
        run_ids: &[u64],
    ) -> Result<Option<TextOffer>, EngineError> {
        self.ensure_text_extraction_allowed()?;
        let members = ContentMembers {
            runs: run_ids.to_vec(),
            ..ContentMembers::default()
        };
        let selection = self.selection_of(page_index, &members)?;
        let sources = self.imported.pairs();
        let offer = pdf_save::selection_offer_of(
            &self.document,
            &self.base,
            ImportedSources::new(&sources),
            &selection,
        );
        let paragraph = offer.paragraph;
        Ok(offer.text.map(|runs| TextOffer { runs, paragraph }))
    }

    /// Gives the runs of `members` on page `page_index` what `change` asks
    /// for, as one undo step, and says where every member is
    /// after it: the same runs in the same order, with the images and shapes
    /// selected with them. `None` when one of them cannot be told; the change
    /// is made all the same. A change that asks for nothing records nothing.
    ///
    /// Refused, in this order: `EditNotPermitted` (or `UnsupportedOperation`
    /// for an encryption the rewrite could not keep) when the document's
    /// content cannot be edited; `TextExtractionDenied` when its text cannot
    /// be read; `PageIndexOutOfBounds`; `UnsupportedOperation` for members
    /// with no text or an id the page does not hold now, a size outside
    /// `pdf_edit::TEXT_SIZES_PT`, a letter spacing outside
    /// `pdf_edit::LETTER_SPACINGS_EM`, or text that cannot take the change
    /// ([`Self::text_offer`] says so beforehand, but for what is known only
    /// by trying): `EngineError::text_style` names the reason.
    pub fn set_text_style(
        &mut self,
        page_index: u32,
        members: &ContentMembers,
        change: TextStyleChange,
    ) -> Result<Option<ContentMembers>, EngineError> {
        pdf_save::ensure_content_editing(self.document.security.as_ref())?;
        self.ensure_text_extraction_allowed()?;
        let held = self.selection_of(page_index, members)?;
        let Some(page) = held.runs.first().map(|run| run.page) else {
            return Err(EngineError::new(
                ErrorKind::UnsupportedOperation,
                "the selection has no text in it",
            ));
        };
        if change == TextStyleChange::default() {
            return Ok(Some(members.clone()));
        }
        let texts = held.runs.iter().cloned().map(StyledText::single);
        let command = Command::SetTextStyle {
            texts: texts.collect(),
            family: None,
            size: change.size,
            fill: change
                .fill
                .map(|rgb| rgb.map(|channel| f64::from(channel) / 255.0)),
            letter_spacing: change.letter_spacing,
            arrange: change.arrange(),
            boxes: Vec::new(),
            word_spacings: Vec::new(),
            lines: Vec::new(),
        };
        let before = self.queue_mark();
        self.record_content(command)?;
        Ok(self.members_after_style(page, &held, before))
    }

    /// What [`Self::members_after_style`] has to know of the queue before the
    /// step.
    pub(super) fn queue_mark(&self) -> QueueMark {
        QueueMark {
            generation: self.content_base_generation(),
            entries: self.document.pending_edits.entries().len(),
        }
    }

    /// Where `held`, a selection of `page` made before the text style or the
    /// format just recorded, is after it.
    ///
    /// The runs are read off the queue, which knows what became of each. A
    /// format that is bold, italic or an underline alone moves nothing and may
    /// have gone into an older entry: then they go by their ids or, once a
    /// checkpoint gave them others, by what they say and where. So do the
    /// images and shapes: a line under the text went along with it.
    pub(super) fn members_after_style(
        &self,
        page: PageId,
        held: &Selection,
        before: QueueMark,
    ) -> Option<ContentMembers> {
        let same_base = self.content_base_generation() == before.generation;
        let entries = self.document.pending_edits.entries();
        let folded = same_base && entries.len() == before.entries;
        let last = match entries.last()? {
            Command::Batch(parts) => parts.last()?,
            single => single,
        };
        let queued: Option<(Vec<&TextRun>, _)> = match last {
            Command::SetTextStyle { texts, lines, .. } if !folded => {
                Some((texts.iter().flat_map(StyledText::runs).collect(), lines))
            }
            _ => None,
        };
        let sources = self.imported.pairs();
        let content = pdf_save::read_pending_page_content_of(
            &self.document,
            page,
            &self.base,
            ImportedSources::new(&sources),
        )
        .ok()?;
        let (runs, lines) = match queued {
            Some((queued, lines)) => {
                let runs = in_the_order_of(&held.runs, queued, same_base)?;
                let now = runs.into_iter().map(|run| content.text_run(run.id));
                (now.collect::<Option<Vec<_>>>()?, &lines[..])
            }
            None => {
                let now = held.runs.iter().map(|run| {
                    if same_base {
                        return content.text_run(run.id);
                    }
                    only((content.text_runs.iter()).filter(|now| is_same(now, run)))
                });
                (now.collect::<Option<_>>()?, &[][..])
            }
        };
        let images = held.images.iter().map(|item| {
            if same_base {
                return content.image(item.id).map(|now| now.id.0);
            }
            only((content.images.iter()).filter(|now| now.bbox == item.bbox)).map(|now| now.id.0)
        });
        let paths = held
            .paths
            .iter()
            .map(|item| path_after(&content, item, lines, same_base));
        Some(ContentMembers {
            runs: runs.into_iter().map(|run| run.id.0).collect(),
            images: images.collect::<Option<_>>()?,
            paths: paths.collect::<Option<_>>()?,
        })
    }
}

/// `queued`, the runs of a recorded text style, each in the place that the run
/// it was made from has in `asked`. The queue has them as they were before the
/// change, line by line: by the same ids on the `same_base`, else by what they
/// say and where. `None` when one is not there.
fn in_the_order_of<'a>(
    asked: &[TextRun],
    mut queued: Vec<&'a TextRun>,
    same_base: bool,
) -> Option<Vec<&'a TextRun>> {
    let is_it = |run: &TextRun, asked: &TextRun| {
        if same_base {
            return run.id == asked.id;
        }
        is_same(run, asked)
    };
    // One alone needs no telling.
    if let ([_], [only]) = (asked, &queued[..]) {
        return Some(vec![only]);
    }
    (asked.iter())
        .map(|asked| {
            let at = queued.iter().position(|run| is_it(run, asked))?;
            Some(queued.remove(at))
        })
        .collect()
}

/// Whether `now` says what `run` does, where it does.
fn is_same(now: &TextRun, run: &TextRun) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    now.text == run.text && near(now.bbox.x, run.bbox.x) && near(now.bbox.y, run.bbox.y)
}

fn path_after(
    content: &PageContent,
    item: &PathItem,
    lines: &[(PathItem, Rect)],
    same_base: bool,
) -> Option<u64> {
    if same_base {
        return content.path(item.id).map(|now| now.id.0);
    }
    let moved = lines.iter().find(|(line, _)| line.bbox == item.bbox);
    let bbox = moved.map_or(item.bbox, |(_, bbox)| *bbox);
    only(content.paths.iter().filter(|now| now.bbox == bbox)).map(|now| now.id.0)
}

fn only<T>(mut items: impl Iterator<Item = T>) -> Option<T> {
    let first = items.next()?;
    items.next().is_none().then_some(first)
}

#[cfg(test)]
mod tests;

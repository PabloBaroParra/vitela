//! What a change of the size, the colour, the spacing or the look of texts
//! leaves them as, measured when it is recorded (#958, #967, #970, #972).
//!
//! Where a text ends up follows from its font's widths, which only the page
//! has. So the change is written on a copy of its page as the save will find
//! it, every pending edit replayed first, and the page is read again. An
//! error is one the save would hit, so this is the check of the change too.

use lopdf::{Document as LopdfDoc, ObjectId};
use pdf_document::{
    Arrange, Command, ContentItemId, Document, LineAlign, PageContent, PageId, PathItem, Rect,
    StyledText, TextRun, TextRunLook,
};
use pdf_edit::{EditError, TextChange, TextPlaces};
use pdf_manip::LopdfDocument;

use crate::as_written::AsWritten;
use crate::bridge::ImportedSources;
use crate::content::{is_turned, page_after_pending};
use crate::error::SaveError;

/// `command`, a [`Command::SetTextStyle`], with the boxes its runs end up in.
///
/// Which runs are a text together is told on the page written, whatever the
/// command says: the page shown leaves the text after a retyped run where it
/// was, inside it.
pub(crate) fn with_measured_boxes(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: Command,
) -> Result<Command, SaveError> {
    let Some((page, held, change)) = asked_of(&command) else {
        return Ok(command);
    };
    let page = WrittenPage::open(document, base, sources, page)?;
    let named = page.named(document, base, sources, &held)?;
    let runs = page.runs_at(&named.places);
    // A justified paragraph is filled again in the same step, where it can be.
    // On a turned page nothing is arranged.
    let change = if page.turned {
        change
    } else {
        pdf_edit::kept_justified(&page.probe, page.object, &runs, change)?
    };
    let texts = page.texts(&runs, change)?;
    let lines = named.places.lines.iter();
    let lines = lines.filter_map(|at| Some((page.content.paths.get(*at)?.clone(), *at)));
    let lines = lines.collect();
    page.restyled(&named, texts, change, lines)
}

/// The run a format is given to, how it looks and how it shall.
pub(crate) type Restyle = (TextRun, TextRunLook, TextRunLook);

/// `style`, a [`Command::SetTextStyle`], after `restyles` of its runs, as the
/// one batch that does both ([`Command::is_text_format`]).
///
/// The restyles are written first: a bold face has widths of its own, and the
/// size, the colour and the place of an underline are those of the text it
/// ends up under. The style then names its runs as they leave them.
///
/// Every restyle that comes with one is asked about, those that change
/// nothing too: that run may be pushed along by another's, and the line it
/// has with it.
pub(crate) fn measured_format(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    restyles: &[Restyle],
    style: &Command,
) -> Result<Command, SaveError> {
    let nothing = SaveError::InvalidSaveRequest("a text format names no text");
    let (page, held, asked) = asked_of(style).ok_or(nothing)?;
    let mut page = WrittenPage::open(document, base, sources, page)?;
    let named = page.named(document, base, sources, &held)?;
    let runs = page.runs_at(&named.places);
    // Asked before a word is bold, which may leave its line too long.
    let swaps = restyles
        .iter()
        .any(|(_, from, to)| changes_face(*from, *to));
    let reshapes = swaps || asked.reshapes_letters();
    let is_filled = !page.turned
        && reshapes
        && asked.arrange.is_none()
        && pdf_edit::is_justified(&page.probe, page.object, &runs)?;
    let mut texts = page.texts(&runs, asked)?;
    let before = page.content.clone();

    let mut children = page.restyle(&named, restyles)?;
    let restyled = Named {
        held: page.renamed(&named),
        places: named.places,
    };
    let places = pdf_edit::text_run_places(&page.probe, page.object, &restyled.held)?;
    if places.runs != restyled.places.runs {
        // One like it is there by now.
        return Err(EditError::ItemNotFound(held[0].id).into());
    }
    let mut change = asked;
    if is_filled {
        let filled = TextChange {
            arrange: Some(Arrange {
                align: Some(LineAlign::Justified),
                leading: None,
            }),
            ..asked
        };
        let runs = page.runs_at(&places);
        if let Ok(text) = pdf_edit::arranged_text(&page.probe, page.object, &runs, filled) {
            (texts, change) = (vec![text], filled);
        }
    }
    let lines = lines_kept(&before, &restyled.places, &places);
    children.push(page.restyled(&restyled, texts, change, lines)?);
    Ok(Command::Batch(children))
}

/// The page, the runs and the change of a [`Command::SetTextStyle`].
fn asked_of(command: &Command) -> Option<(PageId, Vec<TextRun>, TextChange)> {
    let Command::SetTextStyle {
        texts,
        family,
        size,
        fill,
        letter_spacing,
        arrange,
        ..
    } = command
    else {
        return None;
    };
    let runs: Vec<TextRun> = texts.iter().flat_map(|text| text.runs()).cloned().collect();
    let change = TextChange {
        family: *family,
        size: *size,
        fill: *fill,
        letter_spacing: *letter_spacing,
        arrange: *arrange,
    };
    Some((runs.first()?.page, runs, change))
}

pub(crate) fn changes_face(from: TextRunLook, to: TextRunLook) -> bool {
    (from.bold, from.italic) != (to.bold, to.italic)
}

/// Runs as the queue names them, and where they are on the page.
struct Named {
    held: Vec<TextRun>,
    places: TextPlaces,
}

/// A copy of a page with the queue written on it.
#[derive(Clone)]
struct WrittenPage {
    page: PageId,
    probe: LopdfDoc,
    object: ObjectId,
    content: PageContent,
    turned: bool,
}

impl WrittenPage {
    fn open(
        document: &Document,
        base: &LopdfDocument,
        sources: ImportedSources<'_, '_>,
        page: PageId,
    ) -> Result<Self, SaveError> {
        let (probe, object) = match page_after_pending(document, base, sources, page)? {
            Some(shown) => shown,
            None => {
                let (written, object) = crate::origin::written_blank_page(document, page)?;
                (written.as_lopdf().clone(), object)
            }
        };
        Ok(Self {
            page,
            content: pdf_edit::read_page_object_content(&probe, object, page)?,
            probe,
            object,
            turned: is_turned(document, page),
        })
    }

    fn read_again(&mut self) -> Result<(), SaveError> {
        self.content = pdf_edit::read_page_object_content(&self.probe, self.object, self.page)?;
        Ok(())
    }

    /// `runs`, as the reader sees them, on this page.
    fn named(
        &self,
        document: &Document,
        base: &LopdfDocument,
        sources: ImportedSources<'_, '_>,
        runs: &[TextRun],
    ) -> Result<Named, SaveError> {
        let as_written = AsWritten::new(
            document,
            base,
            sources,
            self.page,
            (&self.probe, self.object),
            self.content.text_runs.clone(),
        );
        let held = (runs.iter())
            .map(|run| as_written.find(run).ok_or(EditError::ItemNotFound(run.id)))
            .collect::<Result<Vec<TextRun>, _>>()?;
        let places = pdf_edit::text_run_places(&self.probe, self.object, &held)?;
        Ok(Named { held, places })
    }

    /// The runs at `places`, under the ids this page has for them.
    fn runs_at(&self, places: &TextPlaces) -> Vec<TextRun> {
        let runs = places.runs.iter();
        runs.filter_map(|at| self.content.text_runs.get(*at).cloned())
            .collect()
    }

    /// `named` as this page has them by now, under the ids the queue goes by.
    fn renamed(&self, named: &Named) -> Vec<TextRun> {
        let now = self.runs_at(&named.places).into_iter();
        now.zip(&named.held)
            .map(|(now, held)| TextRun { id: held.id, ..now })
            .collect()
    }

    /// `runs` of this page as the texts `change` is given to.
    fn texts(&self, runs: &[TextRun], change: TextChange) -> Result<Vec<StyledText>, SaveError> {
        let all = &self.content.text_runs;
        Ok(match change.arrange {
            Some(_) if self.turned => {
                let refusal = pdf_edit::TextStyleRefusal::NotLevel;
                return Err(EditError::TextStyleRefused(refusal).into());
            }
            Some(_) => vec![pdf_edit::arranged_text(
                &self.probe,
                self.object,
                runs,
                change,
            )?],
            None if change.reshapes_letters() => {
                pdf_edit::sized_texts(&self.probe, self.object, all, runs)?
            }
            None => pdf_edit::styled_texts(all, runs),
        })
    }

    /// Writes `restyles` of `named`, and says how the save is to.
    ///
    /// Last painted first, as any batch of them is
    /// (`record::restyle::in_paint_order`). The lines of a run that another
    /// pushes along are drawn when all have their faces: one drawn before that
    /// stays where its run was. That paints a line the run already had on top
    /// of the page (`checkpoint::PaintOrder`), so no other run is treated so.
    fn restyle(&mut self, named: &Named, restyles: &[Restyle]) -> Result<Vec<Command>, SaveError> {
        let restyles = last_painted_first(named, restyles);
        let pushed = self.pushed(named, &restyles)?;
        let without_lines = |look: TextRunLook| TextRunLook {
            underline: false,
            strike: false,
            ..look
        };
        let faces = restyles.iter().map(|(at, from, to)| {
            let apart = pushed.contains(at);
            (*at, *from, if apart { without_lines(*to) } else { *to })
        });
        let faces = faces.filter(|(_, from, to)| from != to);
        let lines = restyles.iter().filter(|(at, ..)| pushed.contains(at));
        let mut children = Vec::new();
        for (at, from, to) in faces {
            children.push(self.restyle_one(named, at, from, to)?);
        }
        for (at, from, to) in lines.copied() {
            let (from, to) = self.with_lines_come_back_to(named, at, from, to)?;
            children.push(self.restyle_one(named, at, from, to)?);
        }
        Ok(children)
    }

    /// `from` and `to` for the run at `at` in `named`, with the lines that
    /// neither has and it lies over by now: one it was pushed off, and is back
    /// on now that the runs before have their faces. It is the run's again, not
    /// one to take off.
    fn with_lines_come_back_to(
        &self,
        named: &Named,
        at: usize,
        from: TextRunLook,
        to: TextRunLook,
    ) -> Result<(TextRunLook, TextRunLook), SaveError> {
        let run = self.content.text_runs.get(named.places.runs[at]);
        let run = run.ok_or(EditError::ItemNotFound(named.held[at].id))?;
        let now = pdf_edit::text_run_look(&self.probe, self.object, run)?.look;
        let underline = now.underline && !from.underline && !to.underline;
        let strike = now.strike && !from.strike && !to.strike;
        let with = |look: TextRunLook| TextRunLook {
            underline: look.underline || underline,
            strike: look.strike || strike,
            ..look
        };
        Ok((with(from), with(to)))
    }

    /// Restyles the run at `at` in `named`.
    fn restyle_one(
        &mut self,
        named: &Named,
        at: usize,
        from: TextRunLook,
        to: TextRunLook,
    ) -> Result<Command, SaveError> {
        let id = named.held[at].id;
        let now = self.content.text_runs.get(named.places.runs[at]);
        let now = now.cloned().ok_or(EditError::ItemNotFound(id))?;
        let item = TextRun { id, ..now };
        pdf_edit::restyle_text_run(&mut self.probe, self.object, &item, from, to)?;
        self.read_again()?;
        Ok(Command::RestyleTextRun { item, from, to })
    }

    /// Which of `restyles`, in the order they are written in, leave a run with
    /// a line that a later one pushes along: by the place each has in `named`.
    /// Tried on a copy, as only the widths of the faces tell.
    fn pushed(
        &self,
        named: &Named,
        restyles: &[(usize, TextRunLook, TextRunLook)],
    ) -> Result<Vec<usize>, SaveError> {
        if !pushes_lines(restyles.iter().map(|(_, from, to)| (*from, *to))) {
            return Ok(Vec::new());
        }
        let mut tried = self.clone();
        let start = |page: &Self, at: usize| {
            let run = page.content.text_runs.get(named.places.runs[at]);
            run.map(|run| (run.bbox.x, run.bbox.y))
        };
        let mut starts = Vec::new();
        for (at, from, to) in restyles {
            if from != to {
                tried.restyle_one(named, *at, *from, *to)?;
            }
            if to.underline || to.strike {
                starts.push((*at, start(&tried, *at)));
            }
        }
        let stays = |(at, then): &(usize, Option<(f64, f64)>)| match (then, start(&tried, *at)) {
            (Some(then), Some(now)) => {
                (then.0 - now.0).abs() < 1e-6 && (then.1 - now.1).abs() < 1e-6
            }
            _ => false,
        };
        starts.retain(|start| !stays(start));
        Ok(starts.into_iter().map(|(at, _)| at).collect())
    }

    /// The [`Command::SetTextStyle`] that gives `texts`, which `named` are
    /// all the runs of, their `change`: with where it leaves them, and
    /// `lines`, each as the reader has it and its place among the shapes.
    fn restyled(
        mut self,
        named: &Named,
        mut texts: Vec<StyledText>,
        change: TextChange,
        lines: Vec<(PathItem, usize)>,
    ) -> Result<Command, SaveError> {
        let ids: Vec<ContentItemId> = (self.runs_at(&named.places).iter())
            .map(|run| run.id)
            .collect();
        let mut order = Vec::new();
        for run in (texts.iter_mut()).flat_map(|text| text.lines.iter_mut().flatten()) {
            let Some(at) = ids.iter().position(|id| *id == run.id) else {
                continue;
            };
            *run = named.held[at].clone();
            order.push(named.places.runs[at]);
        }
        let runs = texts.iter().flat_map(|text| text.runs());
        pdf_edit::set_text_style(&mut self.probe, self.object, &texts, change)?;
        self.read_again()?;
        let after = &self.content;
        let boxes: Vec<Rect> = (order.iter().zip(runs))
            .map(|(place, run)| after.text_runs.get(*place).map_or(run.bbox, |run| run.bbox))
            .collect();
        // Only what reshapes text can take `Tw` from it.
        let TextChange {
            family,
            size,
            fill,
            letter_spacing,
            arrange,
        } = change;
        let reshapes = change.reshapes_letters() || arrange.is_some();
        let word_spacings = if reshapes {
            let of_page = pdf_edit::word_spacings(&self.probe, self.object)?;
            (order.iter())
                .map(|place| of_page.get(*place).copied().unwrap_or_default())
                .collect()
        } else {
            Vec::new()
        };
        Ok(Command::SetTextStyle {
            texts,
            family,
            size,
            fill,
            letter_spacing,
            arrange,
            boxes,
            word_spacings,
            lines: (lines.into_iter())
                .filter_map(|(line, at)| Some((line, after.paths.get(at)?.bbox)))
                .collect(),
        })
    }
}

/// `restyles`, each with the place its run has in `named`.
fn last_painted_first(
    named: &Named,
    restyles: &[Restyle],
) -> Vec<(usize, TextRunLook, TextRunLook)> {
    let at_place = |(item, from, to): &Restyle| {
        let at = named.held.iter().position(|held| held.id == item.id)?;
        Some((at, *from, *to))
    };
    let mut restyles: Vec<_> = restyles.iter().filter_map(at_place).collect();
    restyles.sort_by_key(|(at, ..)| std::cmp::Reverse(named.places.runs[*at]));
    restyles
}

/// Whether one of `restyles` pushes along a run of `style` with a line, so that
/// the lines have to be drawn again where their runs end up.
///
/// It takes a copy of the page, but only where it could be so.
pub(crate) fn pushes_a_line(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    restyles: &[Restyle],
    style: &Command,
) -> Result<bool, SaveError> {
    if !pushes_lines(restyles.iter().map(|(_, from, to)| (*from, *to))) {
        return Ok(false);
    }
    let Some((page, held, _)) = asked_of(style) else {
        return Ok(false);
    };
    let page = WrittenPage::open(document, base, sources, page)?;
    let named = page.named(document, base, sources, &held)?;
    let pushed = page.pushed(&named, &last_painted_first(&named, restyles))?;
    Ok(!pushed.is_empty())
}

/// Whether, of several runs that go from one look to another, one can push
/// along a line that another has or is given.
fn pushes_lines(looks: impl Iterator<Item = (TextRunLook, TextRunLook)>) -> bool {
    let looks: Vec<_> = looks.collect();
    looks.len() > 1
        && looks.iter().any(|(from, to)| changes_face(*from, *to))
        && looks.iter().any(|(_, to)| to.underline || to.strike)
}

/// The lines some runs had, as `before` has them, that they still have, each
/// with its place among the shapes there are `now`.
fn lines_kept(before: &PageContent, had: &TextPlaces, now: &TextPlaces) -> Vec<(PathItem, usize)> {
    let mut lines: Vec<(usize, usize)> = (had.lines_of.iter().flatten())
        .zip(now.lines_of.iter().flatten())
        .filter_map(|(had, now)| Some(((*had)?, (*now)?)))
        .collect();
    lines.sort_unstable();
    lines.dedup_by_key(|(had, _)| *had);
    let line = |(had, now): (usize, usize)| Some((before.paths.get(had)?.clone(), now));
    lines.into_iter().filter_map(line).collect()
}

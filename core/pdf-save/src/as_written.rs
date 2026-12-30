//! Which run of a page, as the save writes it, one of the page as it is shown
//! is (#958).
//!
//! The two pages differ. A retype pushes the text after it along, which the
//! page shown does not know, and what the queue pastes, or writes in another
//! font, goes by another font name once it is written. An edit that is
//! measured on the page written has to find its runs there, and must not take
//! an equal word next to one for it.
//!
//! Both paint their text in the same order, unless an edit in the queue
//! repaints some of it: then the run is the one with the same text before it
//! ([`Trace`]), wherever it was pushed and whatever font it is in.
//!
//! Where the order tells nothing, a run is looked for together with every
//! shown run it could be mistaken for: each is where it is shown, or as far
//! on as the retypes before it on its line push it. How far is an estimate,
//! so the answer counts only when every one of them has a place, and no other
//! way to pair them up gives this one another.

use lopdf::{Document as LopdfDoc, ObjectId};
use pdf_document::{
    Command, ContentItemId, Document, PageId, Rect, TextRun, WatermarkLayer, WatermarkMark,
};
use pdf_manip::LopdfDocument;

use crate::bridge::ImportedSources;
use crate::checkpoint::{is_a_copy, PaintOrder};

/// How far apart two boxes that are the same one may be read.
const SAME_PLACE: f64 = 1e-3;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < SAME_PLACE
}

fn same_box(a: Rect, b: Rect) -> bool {
    near(a.x, b.x) && near(a.y, b.y) && near(a.width, b.width) && near(a.height, b.height)
}

/// Whether the two are the same but for how far along the line they are.
fn alike(a: &TextRun, b: &TextRun) -> bool {
    let at_the_start = |bbox: Rect| Rect { x: 0.0, ..bbox };
    a.text == b.text
        && a.resource_font_name == b.resource_font_name
        && same_box(at_the_start(a.bbox), at_the_start(b.bbox))
}

/// What there is to tell a run of the page shown by once the queue is
/// written.
#[derive(Debug, Clone)]
pub(crate) struct Trace {
    /// The text painted before it; `None` when the write repaints some, or
    /// may put a watermark there.
    before: Option<String>,
    /// Whether an edit in the queue may have pushed it along its line, and
    /// whether that line runs across the page rather than up or down it.
    pushed: Option<bool>,
    /// How many runs of its line say the same, itself included.
    equals: usize,
}

/// What a [`Trace`] says of a written page.
pub(crate) enum Traced {
    At(TextRun),
    /// It was not pushed, or is like no other: where it is shown will tell.
    WhereShown,
    /// Where it is shown there may be another one like it.
    Unsure,
}

impl Trace {
    pub(crate) fn of(document: &Document, shown: &[TextRun], held: &TextRun) -> Self {
        let at = shown.iter().position(|run| run.id == held.id);
        let at = at.filter(|_| {
            PaintOrder::of(document, held.page).is_kept() && !follows_a_watermark(document, held)
        });
        let pushed = single_edits(document).find_map(|edit| pushes(edit, held));
        Self {
            before: at.map(|at| shown[..at].iter().map(|run| run.text.as_str()).collect()),
            pushed,
            equals: pushed.map_or(0, |across| equals(shown, held, across)),
        }
    }

    /// Which run of `written` it is, under the id it has there.
    pub(crate) fn find(&self, held: &TextRun, written: &[TextRun]) -> Traced {
        match self.start(written) {
            Some(run) if run.text == held.text => return Traced::At(run.clone()),
            // Written in several fonts, from there on.
            Some(run)
                if held.text.starts_with(&run.text)
                    && near(run.bbox.x, held.bbox.x)
                    && near(run.bbox.y, held.bbox.y) =>
            {
                return Traced::WhereShown;
            }
            _ => {}
        }
        match self.pushed {
            Some(across) if self.equals.max(equals(written, held, across)) > 1 => Traced::Unsure,
            _ => Traced::WhereShown,
        }
    }

    /// The run of `written` that starts right after the text before this one.
    fn start<'a>(&self, written: &'a [TextRun]) -> Option<&'a TextRun> {
        let mut before = self.before.as_deref()?;
        for run in written.iter().filter(|run| !run.text.is_empty()) {
            if before.is_empty() {
                return Some(run);
            }
            before = before.strip_prefix(run.text.as_str())?;
        }
        None
    }
}

/// Whether a watermark in the queue may be written before `run`: it is text
/// too, which the page shown does not have. One over the content still comes
/// after all that the file holds.
fn follows_a_watermark(document: &Document, run: &TextRun) -> bool {
    let is_queued = pdf_edit::pending_log_index(run.id).is_some();
    single_edits(document).any(|entry| match entry {
        Command::AddWatermark(watermark) => {
            watermark.pages.contains(&run.page)
                && matches!(watermark.mark, WatermarkMark::Text { .. })
                && (is_queued || watermark.layer == WatermarkLayer::UnderContent)
        }
        _ => false,
    })
}

/// Whether `run` may go up or down the page, as far as its box tells: that of
/// a short word across it, "it", is higher than it is wide too.
fn may_run_down(run: &TextRun) -> bool {
    run.bbox.width < run.bbox.height && run.text.chars().count() > 1
}

fn share_a_line(a: Rect, b: Rect, across: bool) -> bool {
    if across {
        a.y < b.y + b.height && b.y < a.y + a.height
    } else {
        a.x < b.x + b.width && b.x < a.x + a.width
    }
}

/// How many of `runs` say what `held` does on its line.
fn equals(runs: &[TextRun], held: &TextRun, across: bool) -> usize {
    (runs.iter())
        .filter(|run| run.text == held.text && share_a_line(run.bbox, held.bbox, across))
        .count()
}

/// A page the queue is written on, next to the same page as it is shown.
pub(crate) struct AsWritten<'a> {
    document: &'a Document,
    written: Vec<TextRun>,
    shown: Vec<TextRun>,
    /// Where each retyped run started and how much longer the retype made it.
    retypes: Vec<(Rect, f64)>,
    /// Those of `shown` a paste or a repeat in the queue adds. The write gives
    /// their fonts names of their own, so none is there by the one it shows.
    copies: Vec<ContentItemId>,
}

impl<'a> AsWritten<'a> {
    /// `written` are the runs of the page `id`, which is `object` in `page`
    /// with the queue of `document` written.
    pub(crate) fn new(
        document: &'a Document,
        base: &LopdfDocument,
        sources: ImportedSources<'_, '_>,
        id: PageId,
        (page, object): (&LopdfDoc, ObjectId),
        written: Vec<TextRun>,
    ) -> Self {
        let shown = crate::origin::read_pending_page_content_of(document, id, base, sources);
        let measures = pdf_edit::RunMeasures::written(page, object);
        let retypes = retypes(document, id).map(|(at, item, after, inserted)| {
            let before = single_edits(document).take(at);
            let queued = pdf_edit::QueuedSpacing::of(before, item);
            let bbox = if inserted {
                measures.inserted_font_bbox(item, after, queued)
            } else {
                measures.bbox(item, after, queued)
            };
            let bbox = bbox.unwrap_or(item.bbox);
            (item.bbox, bbox.width - item.bbox.width)
        });
        let retypes = retypes.collect();
        let shown = shown.map(|shown| shown.text_runs).unwrap_or_default();
        let copies = (shown.iter().map(|run| run.id))
            .filter(|id| is_a_copy(document, *id))
            .collect();
        Self {
            document,
            written,
            shown,
            retypes,
            copies,
        }
    }

    /// What the order the page is painted in says of `held`.
    pub(crate) fn trace(&self, held: &TextRun) -> Traced {
        Trace::of(self.document, &self.shown, held).find(held, &self.written)
    }

    /// The run `held` is written as, under the id and the font name it has
    /// there: for reading how it looks and measuring a retype of it
    /// (`resized_page`), and not for the queue, which goes by the id shown.
    /// Where the order does not tell, it is the only one that says the same in
    /// its place.
    pub(crate) fn read_as(&self, held: &TextRun) -> Option<TextRun> {
        match self.trace(held) {
            Traced::At(found) => Some(found),
            Traced::Unsure => None,
            Traced::WhereShown => {
                let is_there =
                    |run: &&TextRun| run.text == held.text && same_box(run.bbox, held.bbox);
                let mut there = self.written.iter().filter(is_there);
                there.next().filter(|_| there.next().is_none()).cloned()
            }
        }
    }

    /// The run `held` is written as, under the id the reader has for it,
    /// which the queue goes by. `None` when it is not there as it is shown,
    /// or could be another one.
    pub(crate) fn find(&self, held: &TextRun) -> Option<TextRun> {
        // Unless the one asking has looked its name up already, as a blank
        // page does.
        let as_shown =
            |run: &TextRun| run.id == held.id && run.resource_font_name == held.resource_font_name;
        if self.copies.contains(&held.id) && self.shown.iter().any(as_shown) {
            return None;
        }
        let traced = self.trace(held);
        if let Traced::At(found) = traced {
            // By another name it is not the run an edit of `held` names.
            let same_name = found.resource_font_name == held.resource_font_name;
            return same_name.then_some(TextRun {
                id: held.id,
                ..found
            });
        }
        let places: Vec<&TextRun> = (self.written.iter())
            .filter(|run| alike(run, held))
            .collect();
        let rivals: Vec<&TextRun> = (self.shown.iter())
            .filter(|run| run.id != held.id && !self.copies.contains(&run.id))
            .filter(|run| alike(run, held))
            .collect();
        let of_rivals: Vec<Vec<usize>> = (rivals.iter())
            .map(|run| self.places_of(run, &places))
            .collect();
        let of_held = self.places_of(held, &places);

        // As many as can be are where they should be; what becomes of `held`
        // in every such pairing is what is certain.
        let without = |taken: Option<usize>| pairs(&of_rivals, places.len(), taken);
        let most = of_held
            .iter()
            .map(|place| 1 + without(Some(*place)))
            .chain([without(None)])
            .max()?;
        // One with no place is somewhere all the same, perhaps where this one
        // seems to be.
        let one_is_missing = most <= rivals.len() || without(None) == most;
        let mut certain = (of_held.iter())
            .filter(|place| 1 + without(Some(**place)) == most)
            .map(|place| places[*place]);
        let found = match (certain.next(), certain.next()) {
            _ if one_is_missing && !of_held.is_empty() => return None,
            (Some(only), None) => only,
            // Several in the very place: its id tells it, as for any edit.
            (Some(_), Some(_)) => {
                let here = of_held
                    .iter()
                    .all(|place| same_box(places[*place].bbox, held.bbox));
                return here.then(|| held.clone());
            }
            // Spacing pushes further than the boxes say, so how far is not
            // held to; there is one run it can be, and it is no other's.
            (None, _) => match places[..] {
                [only] if rivals.is_empty() && self.is_pushed(held) => only,
                _ => return None,
            },
        };
        Some(TextRun {
            id: held.id,
            ..found.clone()
        })
    }

    /// Which of `places` `run` could be at.
    fn places_of(&self, run: &TextRun, places: &[&TextRun]) -> Vec<usize> {
        let mut offsets = self.pushes(run);
        offsets.push(0.0);
        (0..places.len())
            .filter(|place| {
                let moved = places[*place].bbox.x - run.bbox.x;
                offsets.iter().any(|offset| near(moved, *offset))
            })
            .collect()
    }

    fn is_pushed(&self, held: &TextRun) -> bool {
        Trace::of(self.document, &self.shown, held).pushed.is_some()
    }

    /// How far the retypes before `run` on its line can have pushed it: the
    /// nearest, or that and the one before it, and so on. Which of them is in
    /// one text with it the page shown does not say.
    fn pushes(&self, run: &TextRun) -> Vec<f64> {
        let on_the_line = |bbox: &Rect| {
            bbox.x < run.bbox.x
                && bbox.y < run.bbox.y + run.bbox.height
                && run.bbox.y < bbox.y + bbox.height
        };
        let mut before: Vec<_> = (self.retypes.iter())
            .filter(|(bbox, _)| on_the_line(bbox))
            .collect();
        before.sort_by(|a, b| b.0.x.total_cmp(&a.0.x));
        let sums = before.iter().scan(0.0, |sum, (_, longer)| {
            *sum += longer;
            Some(*sum)
        });
        sums.collect()
    }
}

/// The edits in the queue, those of a batch one by one.
fn single_edits(document: &Document) -> impl Iterator<Item = &Command> {
    let entries = document.pending_edits.entries().iter();
    entries.flat_map(|entry| match entry {
        Command::Batch(children) => children.as_slice(),
        single => std::slice::from_ref(single),
    })
}

/// Every retype on the page `id` in the queue: how many edits come before it,
/// the run, what it says now, and whether in a font put in for it.
fn retypes(document: &Document, id: PageId) -> impl Iterator<Item = (usize, &TextRun, &str, bool)> {
    (single_edits(document).enumerate())
        .filter_map(|(at, entry)| match entry {
            Command::ReplaceTextRunContent { item, after } => {
                Some((at, item, after.as_str(), false))
            }
            Command::ReplaceTextRunWithInsertedFont { item, after } => {
                Some((at, item, after.as_str(), true))
            }
            _ => None,
        })
        .filter(move |(_, item, ..)| item.page == id)
}

/// The run `edit` makes longer or shorter, if any, which pushes what comes
/// after it on its line. One made bold or italic is written in a face of its
/// own where the page has one.
fn pusher(edit: &Command) -> Option<&TextRun> {
    match edit {
        Command::ReplaceTextRunContent { item, .. }
        | Command::ReplaceTextRunWithInsertedFont { item, .. } => Some(item),
        Command::RestyleTextRun { item, from, to }
            if (from.bold, from.italic) != (to.bold, to.italic) =>
        {
            Some(item)
        }
        _ => None,
    }
}

pub(crate) fn is_pusher(edit: &Command) -> bool {
    pusher(edit).is_some()
}

/// Whether `edit` may push `held` along its line, and whether that line runs
/// across the page.
pub(crate) fn pushes(edit: &Command, held: &TextRun) -> Option<bool> {
    let run = pusher(edit).filter(|run| run.page == held.page && run.id != held.id)?;
    if run.bbox.x < held.bbox.x && share_a_line(run.bbox, held.bbox, true) {
        return Some(true);
    }
    (may_run_down(run) && share_a_line(run.bbox, held.bbox, false)).then_some(false)
}

/// Whether the queue pushes anything on the page `id`: without that every run
/// of the file is where it is shown.
pub(crate) fn has_pushes(document: &Document, id: PageId) -> bool {
    single_edits(document)
        .filter_map(pusher)
        .any(|run| run.page == id)
}

/// How many of `wanted`, each with the places it could take, can have one of
/// `places` to itself, `taken` left out.
fn pairs(wanted: &[Vec<usize>], places: usize, taken: Option<usize>) -> usize {
    let mut holder: Vec<Option<usize>> = vec![None; places];
    let mut count = 0;
    for run in 0..wanted.len() {
        let mut tried = vec![false; places];
        if let Some(taken) = taken {
            tried[taken] = true;
        }
        count += usize::from(settle(run, wanted, &mut holder, &mut tried));
    }
    count
}

/// Gives `run` a place, moving on whoever holds it if they have another.
fn settle(
    run: usize,
    wanted: &[Vec<usize>],
    holder: &mut [Option<usize>],
    tried: &mut [bool],
) -> bool {
    for place in &wanted[run] {
        if std::mem::replace(&mut tried[*place], true) {
            continue;
        }
        let free = match holder[*place] {
            None => true,
            Some(other) => settle(other, wanted, holder, tried),
        };
        if free {
            holder[*place] = Some(run);
            return true;
        }
    }
    false
}

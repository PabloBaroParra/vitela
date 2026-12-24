//! Holds an edit to the word it names when an edit queued before it pushed
//! the text of its line along (#961).
//!
//! A command names a run by what it says and where it is shown, and the page
//! shown leaves the words after a retyped one where they were. The save finds
//! them further on, and an equal word may be where the named one is shown:
//! the edit would go to that one, and no check of the replay would notice.
//! So the run the save would find has to be the one its [`Trace`] says.
//!
//! An edit recorded, or folded into an earlier one, only changes what it and
//! the ones after it find, so those are the ones looked at, and of them only
//! the ones that name a run something before pushes. A page with nothing
//! pushed is not read.

use pdf_document::{Command, Document, EditLog, PageContent, PageId, TextRun};
use pdf_manip::LopdfDocument;

use super::{children, save_first, RecordError};
use crate::as_written::{has_pushes, is_pusher, pushes, Trace, Traced};
use crate::bridge::ImportedSources;
use crate::checkpoint::runs_named;
use crate::content::Replay;
use crate::origin::{blank_page_stand_in, page_backing, PageBacking};

/// Records `command` through `record`, and takes it back when the save would
/// take a pushed run that the queue names for another: writing the queue
/// first is what tells them apart.
pub(super) fn checked<T>(
    document: &mut Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: Command,
    record: impl FnOnce(&mut Document, Command) -> Result<T, RecordError>,
) -> Result<T, RecordError> {
    // One edit alone pushes nothing it names itself; folded into an earlier
    // one, it may come to push what is named after that.
    let alone = children(&command).len() == 1 && document.pending_edits.entries().is_empty();
    let may_push = !alone && children(&command).iter().any(is_pusher)
        || (runs_named(&command).iter()).any(|run| has_pushes(document, run.page));
    if !may_push {
        return record(document, command);
    }
    let before = document.pending_edits.clone();
    let recorded = record(document, command)?;
    if finds_what_it_names(document, base, sources, &before) {
        Ok(recorded)
    } else {
        document.pending_edits = before;
        Err(save_first())
    }
}

/// Whether every pushed run that the queue names, from the first entry that
/// is not as it was `before`, is the one the save finds for it.
fn finds_what_it_names(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    before: &EditLog,
) -> bool {
    let entries = document.pending_edits.entries();
    let as_before = entries.iter().zip(before.entries());
    let from = as_before.take_while(|(now, before)| now == before).count();
    // Each page is taken through the queue once, however many runs are asked
    // about on the way.
    let mut pages: Vec<Page> = Vec::new();
    for (index, entry) in entries.iter().enumerate().skip(from) {
        for (part, child) in children(entry).iter().enumerate() {
            for held in runs_named(child) {
                let pushes_it = |earlier: &Command| pushes(earlier, held).is_some();
                let earlier = children(entry)[..part].iter().rposition(pushes_it);
                let queued = || entries[..index].iter().flat_map(children).any(pushes_it);
                if earlier.is_none() && !queued() {
                    continue;
                }
                let at = pages.iter().position(|page| page.id == held.page);
                let page = if let Some(at) = at {
                    &mut pages[at]
                } else {
                    let Some(page) = Page::open(document, base, sources, held.page) else {
                        return false;
                    };
                    pages.push(page);
                    pages.last_mut().expect("just added")
                };
                // A format names each run as its own parts before it leave it,
                // and not only as those that push it do.
                let until = if entry.is_text_format() {
                    (index, part)
                } else {
                    (index, earlier.map_or(0, |at| at + 1))
                };
                if !page.advance(entries, until) || !page.finds(held) {
                    return false;
                }
            }
        }
    }
    true
}

/// A page with only the start of the queue on it.
struct Page {
    id: PageId,
    /// The model, with the rest of the queue emptied and not taken away: the
    /// ids of what the queue adds count its entries. One that is no edit of
    /// content stays, and changes no page here.
    document: Document,
    /// The page as the file has it, and with that start of the queue written.
    backing: lopdf::Document,
    file: lopdf::Document,
    object: lopdf::ObjectId,
    replay: Replay,
    /// How many entries are written, and how many children of the next one.
    written_to: (usize, usize),
    /// The queue with everything emptied, to put one entry in at a time.
    step: EditLog,
    /// The page as it is shown so far. Each edit is laid over what those
    /// before it left: all of them again for each would measure every text
    /// as often as there are edits.
    shown: PageContent,
    /// The runs of `file`, until more is written.
    written: Option<Vec<TextRun>>,
}

impl Page {
    /// The page `id` with nothing of the queue written. `None` when it cannot
    /// be read.
    fn open(
        document: &Document,
        base: &LopdfDocument,
        sources: ImportedSources<'_, '_>,
        id: PageId,
    ) -> Option<Self> {
        let (backing, object) = match page_backing(document, id, base, sources).ok()? {
            PageBacking::Object { document, object } => (document.as_lopdf().clone(), object),
            PageBacking::Empty => {
                let (stand_in, object) = blank_page_stand_in(document, id).ok()?;
                (stand_in.as_lopdf().clone(), object)
            }
        };
        let mut document = document.clone();
        for index in 0..document.pending_edits.entries().len() {
            let emptied = Command::Batch(Vec::new());
            document.pending_edits.amend(index, emptied);
        }
        Some(Self {
            id,
            step: document.pending_edits.clone(),
            document,
            shown: pdf_edit::read_page_object_content(&backing, object, id).ok()?,
            file: backing.clone(),
            replay: Replay::over(&backing),
            backing,
            object,
            written_to: (0, 0),
            written: None,
        })
    }

    /// Writes the entries before the one at `index`, and the first `parts`
    /// children of that one. Where more of that one is written already it is
    /// left so: it is still before the edit asked about. `false` when the
    /// save could not write them either.
    fn advance(&mut self, entries: &[Command], (index, parts): (usize, usize)) -> bool {
        while self.written_to < (index, parts) {
            let (at, done) = self.written_to;
            let all = children(&entries[at]);
            let until = if at < index { all.len() } else { parts };
            for command in &all[done..until] {
                let written = (self.replay).apply_on(&mut self.file, command, self.id, self.object);
                if written.is_err() {
                    return false;
                }
            }
            let (shown, next) = if at < index {
                (entries[at].clone(), (at + 1, 0))
            } else {
                (Command::Batch(all[..until].into()), (at, until))
            };
            self.show(at, done, &shown);
            self.document.pending_edits.amend(at, shown);
            self.written_to = next;
            self.written = None;
        }
        true
    }

    /// Lays the edits just written over the page shown: the entry at `at`, or
    /// what `part` holds of it, but for its first `done` children.
    fn show(&mut self, at: usize, done: usize, part: &Command) {
        let nothing = || Command::Batch(Vec::new());
        let step = if done == 0 {
            part.clone()
        } else {
            // In their own places, which their ids count.
            let mut parts = vec![nothing(); done];
            parts.extend_from_slice(&children(part)[done..]);
            Command::Batch(parts)
        };
        self.step.amend(at, step);
        let (step, shown) = (&self.step, &mut self.shown);
        pdf_edit::overlay_pending_content(shown, step, self.id, &self.backing, self.object);
        self.step.amend(at, nothing());
    }

    /// Whether the save, looking for `held` here, finds that very run.
    fn finds(&mut self, held: &TextRun) -> bool {
        if self.written.is_none() {
            let written = pdf_edit::read_page_object_content(&self.file, self.object, self.id);
            self.written = written.ok().map(|page| page.text_runs);
        }
        let Some(written) = &self.written else {
            return false;
        };
        let Some(found) = pdf_edit::run_named(written, held) else {
            return false;
        };
        let shown = &self.shown.text_runs;
        match Trace::of(&self.document, shown, held).find(held, written) {
            Traced::At(run) => run.id == found.id,
            Traced::WhereShown => true,
            Traced::Unsure => are_where_shown(held, shown, written),
        }
    }
}

/// Whether all that say what `held` does are where they are shown, and so not
/// pushed after all: cells of a table, say, each a text of its own.
fn are_where_shown(held: &TextRun, shown: &[TextRun], written: &[TextRun]) -> bool {
    let places = |runs: &[TextRun]| {
        let same = runs.iter().filter(|run| run.text == held.text);
        let mut places: Vec<(f64, f64)> = same.map(|run| (run.bbox.x, run.bbox.y)).collect();
        places.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        places
    };
    let (shown, written) = (places(shown), places(written));
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    shown.len() == written.len()
        && (shown.iter().zip(&written)).all(|(a, b)| near(a.0, b.0) && near(a.1, b.1))
}

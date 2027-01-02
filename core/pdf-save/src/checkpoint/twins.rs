//! Two items alike in one place: a copy laid exactly over the thing it was
//! copied from, or over the page's own of the same name (#951).
//!
//! A command names an item by what it is and where, and a save finds it by
//! that. For a copy still in the queue that names the wrong thing: its
//! picture goes by the name it has in the clip, which on this page may be
//! another picture's, and the write gives it a name of its own. So an edit
//! of one is not tried where something else answers to its description
//! ([`names_a_twin`]), and once the queue is written the copy is told from
//! its twin by which of them is painted first ([`Twins`]): a paste is
//! painted after what was there, in the queue and in the file. Where an edit
//! in the queue changes that order there is no telling ([`PaintOrder`]).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use pdf_document::{
    Command, ContentItemId, Document, EditLog, ImageItem, ImageSource, PageContent, PageId, Rect,
    Restack, TextRun, WatermarkLayer, WatermarkMark,
};
use pdf_manip::LopdfDocument;

use super::{near, same_size, targets, Item, Target};
use crate::as_written::{Trace, Traced};
use crate::bridge::ImportedSources;
use crate::content::content_page;
use crate::origin::{
    is_blank_page, read_page_content_of, read_pending_page_content_of, run_lines_of,
};

/// How far apart two boxes the save could take for one may be. Wider than
/// what it allows itself, so that rounding hides no twin.
const SAME_PLACE: f64 = 1e-3;

/// Which of the items alike in one place each target of a command is.
#[derive(Default)]
pub(super) struct Twins {
    ranks: Vec<(Item, Rank)>,
    /// What tells each run named, which an edit in the queue may have pushed
    /// onto the place of one like it.
    runs: Vec<(TextRun, Trace)>,
}

/// The place of an item among those it could be taken for, in paint order.
#[derive(Clone, Copy)]
struct Rank {
    nth: usize,
    of: usize,
    /// Whether the write paints them in the order they are shown in
    /// ([`PaintOrder`]).
    kept: bool,
}

/// What to do about an item with twins once the queue is written.
pub(super) enum Told {
    /// It had none.
    Alone,
    As(Item),
    /// There is no saying which it is.
    Unknown,
    /// Nor is it to be looked for where it was: that may be another run.
    Pushed,
}

impl Twins {
    /// The twins of what `command` names, on its pages as `shown` reads
    /// them before the queue in `document` is written.
    pub(super) fn of(
        command: &Command,
        document: &Document,
        mut shown: impl FnMut(PageId) -> Option<PageContent>,
    ) -> Self {
        let mut twins = Self::default();
        for target in targets(command) {
            let (item, page) = (target.item(), target.page());
            let Some(content) = shown(page) else { continue };
            // One held from before it was moved is out of date, and is not to
            // be found by its number.
            let is_there = |shown: &TextRun| shown.id == item.id() && near(shown.bbox, item.bbox());
            let there = content.text_runs.iter().any(is_there);
            if let (Item::Run(run), true) = (&item, there) {
                let trace = Trace::of(document, &content.text_runs, run);
                twins.runs.push((run.clone(), trace));
            }
            let alike = alike(&item, &content);
            let nth = alike.iter().position(|other| other.id() == item.id());
            if let Some(nth) = nth.filter(|_| alike.len() > 1) {
                let of = alike.len();
                let kept = PaintOrder::of(document, page).tells(&item);
                twins.ranks.push((item, Rank { nth, of, kept }));
            }
        }
        twins
    }

    /// Which item of `written` `held` is, if it had twins before.
    pub(super) fn tell(&self, held: &Item, written: Option<&PageContent>) -> Told {
        if let (Item::Run(held), Some(written)) = (held, written) {
            let trace = self.runs.iter().find(|(run, _)| run == held);
            match trace.map(|(_, trace)| trace.find(held, &written.text_runs)) {
                Some(Traced::At(run)) => return Told::As(Item::Run(run)),
                Some(Traced::Unsure) => return Told::Pushed,
                Some(Traced::WhereShown) | None => {}
            }
        }
        let Some((_, rank)) = self.ranks.iter().find(|(item, _)| item == held) else {
            return Told::Alone;
        };
        let mut alike = written.map_or_else(Vec::new, |written| alike(held, written));
        if rank.kept && alike.len() == rank.of {
            Told::As(alike.swap_remove(rank.nth))
        } else {
            Told::Unknown
        }
    }
}

/// What `content` paints that `held` could be, its name aside, in paint
/// order.
fn alike(held: &Item, content: &PageContent) -> Vec<Item> {
    let there = |bbox: Rect, held: Rect| near(bbox, held) && same_size(bbox, held);
    match held {
        Item::Run(held) => (content.text_runs.iter())
            .filter(|run| run.text == held.text && there(run.bbox, held.bbox))
            .cloned()
            .map(Item::Run)
            .collect(),
        Item::Image(held) => (content.images.iter())
            .filter(|image| there(image.bbox, held.bbox))
            .cloned()
            .map(Item::Image)
            .collect(),
        Item::Path(held) => (content.paths.iter())
            .filter(|path| path.paint == held.paint && there(path.bbox, held.bbox))
            .cloned()
            .map(Item::Path)
            .collect(),
    }
}

/// Whether `command` names an item the save would take another for, or
/// might: only once the queue is written can it be told from its twin.
///
/// Either a copy a paste or a repeat still in the queue put there, when
/// something on the page answers to its description — as the page is shown,
/// or as the file has it, which is what an edit is checked against. Or an
/// item of the file with a twin, when nothing but their numbers tells them
/// apart, and an edit in the queue gave the items new ones. A name tells
/// no picture from its twin: each may be cropped, faint or clipped its own way,
/// have something between it and the other, or be in a form that means another
/// picture by it.
pub(crate) fn names_a_twin(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: &Command,
) -> bool {
    let lines = Lines::new(document, base, sources);
    // Moving on a run that was moved takes the place of the first move, or is
    // not recorded.
    let moved_on = |item: &Item| {
        let moves = |command: &Command| {
            matches!((command, item), (Command::MoveTextRun { item: run, .. }, Item::Run(item))
                if run.id == item.id && run.page == item.page)
        };
        flat(std::slice::from_ref(command)).any(moves)
            && flat(document.pending_edits.entries()).any(moves)
    };
    Lookalikes::new(document, base, sources).any(command, |item, sure| {
        is_a_copy(document, item.id())
            || !moved_on(item)
                && flat(document.pending_edits.entries())
                    .any(|entry| renumbers(entry, item) && (!sure || lines.go_with(entry, item)))
    })
}

/// Whether `entry`, put in the queue at `index` for the one there or as its
/// last, would leave an edit after it to find a twin of what it names: one of
/// its own, or one queued since, which counts the page's items as they were
/// without it. Two runs it names both are not told apart: a block of equal
/// lines moved by the space between them would be refused.
pub(crate) fn turns_later_edits_to_a_twin(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    index: usize,
    entry: &Command,
) -> bool {
    let own: Vec<&Command> = flat(std::slice::from_ref(entry)).collect();
    let since = document.pending_edits.entries().get(index + 1..);
    let queue = own.iter().copied().chain(flat(since.unwrap_or_default()));
    let lines = Lines::new(document, base, sources);
    let mut lookalikes = Lookalikes::new(document, base, sources);
    // What `entry` moves may land where a later edit looks for its own.
    lookalikes.with = Some((index, entry));
    let named: HashSet<(PageId, ContentItemId)> = (own.iter().copied())
        .flat_map(targets)
        .filter(|target| matches!(target, Target::Run(_)))
        .map(|target| (target.page(), target.item().id()))
        .collect();
    queue.enumerate().any(|(at, later)| {
        let before = &own[..at.min(own.len())];
        lookalikes.beside = if at < own.len() {
            named.clone()
        } else {
            HashSet::new()
        };
        lookalikes.any(later, |item, sure| {
            before
                .iter()
                .any(|earlier| renumbers(earlier, item) && (!sure || lines.go_with(earlier, item)))
        })
    })
}

/// `entry` with the runs it moves, and those it removes, named last painted
/// first, each kind in the places it has in the entry: then none is numbered
/// anew before its turn.
pub(crate) fn last_painted_first(entry: Command) -> Command {
    let Command::Batch(mut children) = entry else {
        return entry;
    };
    let run = |command: &Command, moves: bool| match command {
        Command::MoveTextRun { item, .. } if moves => Some(item.id),
        Command::RemoveTextRun(item) if !moves => Some(item.id),
        _ => None,
    };
    for moves in [true, false] {
        let at: Vec<usize> = (0..children.len())
            .filter(|at| run(&children[*at], moves).is_some())
            .collect();
        let mut named: Vec<Command> = at.iter().map(|at| children[*at].clone()).collect();
        named.sort_by_key(|command| std::cmp::Reverse(run(command, moves)));
        for (at, command) in at.into_iter().zip(named) {
            children[at] = command;
        }
    }
    Command::Batch(children)
}

/// Which runs of the file have a line under or through them, which is a
/// shape and goes with its run.
struct Lines<'a, 's, 'b> {
    document: &'a Document,
    base: &'a LopdfDocument,
    sources: ImportedSources<'s, 'b>,
    /// Of each page asked about; `None` for one that does not read.
    pages: RefCell<HashMap<PageId, Option<HashSet<ContentItemId>>>>,
}

impl<'a, 's, 'b> Lines<'a, 's, 'b> {
    fn new(
        document: &'a Document,
        base: &'a LopdfDocument,
        sources: ImportedSources<'s, 'b>,
    ) -> Self {
        Self {
            document,
            base,
            sources,
            pages: RefCell::default(),
        }
    }

    /// Whether `entry`, which [`renumbers`] the shape `item` if the run it
    /// removes has a line, does. Reads the page, once, so it is asked last.
    fn go_with(&self, entry: &Command, item: &Item) -> bool {
        let (Command::RemoveTextRun(run), Item::Path(_)) = (entry, item) else {
            return true;
        };
        let mut pages = self.pages.borrow_mut();
        let lined = pages.entry(run.page).or_insert_with(|| {
            #[cfg(test)]
            tests::READS.with(|reads| reads.set(reads.get() + 1));
            let read = run_lines_of(self.document, run.page, self.base, self.sources);
            read.ok()
                .map(|lines| lines.into_iter().map(|(run, _)| run).collect())
        });
        // Where the page does not read there is no saying.
        (lined.as_ref()).is_none_or(|lined| lined.contains(&run.id))
    }
}

/// The pages of a session, each as the file has it and as it is shown, read
/// when first asked about.
struct Lookalikes<'a, 's, 'b> {
    document: &'a Document,
    base: &'a LopdfDocument,
    sources: ImportedSources<'s, 'b>,
    /// An entry about to be put in the queue, at this index: the pages are
    /// read as it will show them too.
    with: Option<(usize, &'a Command)>,
    /// Runs that are not taken for the twin of another.
    beside: HashSet<(PageId, ContentItemId)>,
    pages: HashMap<PageId, Vec<PageContent>>,
}

impl<'a, 's, 'b> Lookalikes<'a, 's, 'b> {
    fn new(
        document: &'a Document,
        base: &'a LopdfDocument,
        sources: ImportedSources<'s, 'b>,
    ) -> Self {
        Self {
            document,
            base,
            sources,
            with: None,
            beside: HashSet::new(),
            pages: HashMap::new(),
        }
    }

    /// Whether `command` names an item `in_doubt` that the save could take
    /// another for. It is asked twice of one that has a twin, and only has to
    /// be sure the second time.
    fn any(&mut self, command: &Command, in_doubt: impl Fn(&Item, bool) -> bool) -> bool {
        targets(command).into_iter().any(|target| {
            let (item, page) = (target.item(), target.page());
            // A blank page holds each edit to its own replay.
            if !in_doubt(&item, false) || is_blank_page(self.document, page) {
                return false;
            }
            let (document, base, sources) = (self.document, self.base, self.sources);
            let with = self.with;
            let beside = &self.beside;
            let contents = self.pages.entry(page).or_insert_with(|| {
                let file = read_page_content_of(document, page, base, sources);
                let shown = read_pending_page_content_of(document, page, base, sources);
                let after = with.and_then(|(index, entry)| {
                    let mut after = document.clone();
                    let amended = after.pending_edits.amend(index, entry.clone());
                    amended
                        .then(|| read_pending_page_content_of(&after, page, base, sources).ok())?
                });
                file.into_iter().chain(shown).chain(after).collect()
            });
            // The write gives a copy names of its own, so one is not taken
            // for a named item of the file.
            let copied = |id| is_a_copy(document, id);
            let told_by_name =
                |other: &Item| !is_nameless(&item) && !copied(item.id()) && copied(other.id());
            let is_beside = |other: &Item| {
                matches!(other, Item::Run(run) if beside.contains(&(run.page, run.id)))
            };
            (contents.iter())
                .flat_map(|content| alike(&item, content))
                .any(|other| {
                    other.id() != item.id() && taken_for(&other, &item) && !told_by_name(&other)
                        && !is_beside(&other)
                })
                && in_doubt(&item, true)
        })
    }
}

/// Whether `live`, the queue as it stands, adds an item by the very id and
/// description of `held`.
pub(super) fn adds(live: &EditLog, held: &Item) -> bool {
    let index = pdf_edit::pending_log_index(held.id());
    let Some((index, entry)) = index.and_then(|index| Some((index, live.entries().get(index)?)))
    else {
        return false;
    };
    // By place and not by size: an inserted line is measured when shown.
    let page = held.page();
    let same = |part: usize, on: PageId, bbox: Rect| {
        pdf_edit::pending_item_id(index, part) == held.id() && on == page && near(bbox, held.bbox())
    };
    if let Some((clip, to)) = entry.pasted_on(page) {
        let pasted = pdf_edit::pasted_content(clip, to, page).unwrap_or_default();
        // The order a paste's items are numbered in.
        let (runs, images) = (pasted.text_runs.len(), pasted.images.len());
        return match held {
            Item::Run(held) => (pasted.text_runs.iter().enumerate())
                .any(|(at, run)| same(at, page, run.bbox) && run.text == held.text),
            Item::Image(_) => (pasted.images.iter().enumerate())
                .any(|(at, image)| same(runs + at, page, image.bbox)),
            Item::Path(_) => (pasted.paths.iter().enumerate())
                .any(|(at, path)| same(runs + images + at, page, path.bbox)),
        };
    }
    let children = match entry {
        Command::Batch(children) => children.as_slice(),
        single => std::slice::from_ref(single),
    };
    (children.iter().enumerate()).any(|(part, child)| match (child, held) {
        (
            Command::InsertTextRun(item)
            | Command::InsertTextRunLike { item, .. }
            | Command::InsertPaintedText { item, .. },
            Item::Run(held),
        ) => same(part, item.page, item.bbox) && item.text == held.text,
        (Command::InsertImage { item, .. }, Item::Image(_)) => same(part, item.page, item.bbox),
        _ => false,
    })
}

/// Whether `id` is that of an item a paste or a repeat in the queue adds.
pub(crate) fn is_a_copy(document: &Document, id: ContentItemId) -> bool {
    pdf_edit::pending_log_index(id)
        .and_then(|index| document.pending_edits.entries().get(index))
        .is_some_and(|entry| {
            matches!(
                entry,
                Command::PasteContent { .. } | Command::RepeatContent { .. }
            )
        })
}

/// Whether the save, looking for `held` on the page `content` is read from,
/// would find several.
pub(super) fn is_ambiguous(held: &Item, content: &PageContent) -> bool {
    let alike = alike(held, content);
    alike.iter().filter(|other| taken_for(other, held)).count() > 1
}

/// Whether the save, looking for `held`, would take `other`, which is
/// [`alike`].
fn taken_for(other: &Item, held: &Item) -> bool {
    let named_alike = match (other, held) {
        (Item::Run(other), Item::Run(held)) => other.resource_font_name == held.resource_font_name,
        (Item::Image(other), Item::Image(held)) => other.source == held.source,
        _ => true,
    };
    let (a, b) = (other.bbox(), held.bbox());
    named_alike
        && [a.x - b.x, a.y - b.y, a.width - b.width, a.height - b.height]
            .iter()
            .all(|apart| apart.abs() < SAME_PLACE)
}

fn is_nameless(item: &Item) -> bool {
    match item {
        Item::Run(_) => false,
        Item::Image(image) => image.source == ImageSource::Inline,
        Item::Path(_) => true,
    }
}

/// Whether `entry` gives `item`, when it is one of the file that may have
/// nothing but its number to it, another: it takes one before it off the
/// page, puts one there, or paints the page in another order. Of a word taken
/// away it says so for every shape: see [`Lines::go_with`].
fn renumbers(entry: &Command, item: &Item) -> bool {
    let page = item.page();
    if pdf_edit::pending_log_index(item.id()).is_some() {
        return false;
    }
    match (entry, item) {
        (Command::RemovePath(gone), Item::Path(item)) => gone.page == page && gone.id.0 < item.id.0,
        (Command::RemoveTextRun(run), Item::Run(item)) => run.page == page && run.id.0 < item.id.0,
        // Painted last from then on; and one retyped may be written as
        // several.
        (
            Command::MoveTextRun { item: run, .. }
            | Command::ReplaceTextRunContent { item: run, .. }
            | Command::ReplaceTextRunWithInsertedFont { item: run, .. },
            Item::Run(item),
        ) => {
            let itself = matches!(entry, Command::MoveTextRun { .. }) && run.id == item.id;
            run.page == page && (run.id.0 < item.id.0 || itself)
        }
        // The line under or through a run is a shape, and goes with it.
        (Command::RemoveTextRun(run), Item::Path(_)) => run.page == page,
        (
            Command::RestyleTextRun {
                item: run,
                from,
                to,
            },
            Item::Path(_),
        ) => run.page == page && (from.underline && !to.underline || from.strike && !to.strike),
        // A replaced one keeps its place.
        (Command::RemoveImage { item: gone, .. }, Item::Image(item)) => {
            gone.page == page && gone.id.0 < item.id.0
        }
        (Command::AddWatermark(watermark), Item::Image(_)) => {
            watermark.layer == WatermarkLayer::UnderContent
                && matches!(watermark.mark, WatermarkMark::Image { .. })
                && watermark.pages.contains(&page)
        }
        // Pictures are numbered among pictures, so only one that goes past
        // this one, or this one itself, changes its number.
        (Command::RestackContent { images, to, .. }, Item::Image(item)) => {
            let passes = |moved: &ImageItem| match to {
                Restack::Forward | Restack::ToFront => moved.id.0 <= item.id.0,
                Restack::Backward | Restack::ToBack => moved.id.0 >= item.id.0,
            };
            restacks(entry, page) && images.iter().any(passes)
        }
        _ => restacks(entry, page),
    }
}

/// Whether a page is written in the order it is shown in, which is what tells
/// items alike in one place. By default nothing is known of it.
///
/// Of the edits in the queue, these paint what was already on the page
/// somewhere else in its order, while the page is shown in the one it had:
///
/// - `RestackContent`: any item of the page, so none is told.
/// - `MoveTextRun` (a moved block or selection is a batch of them): the run is
///   painted again after everything else (`bring_run_to_front` in
///   `pdf-edit`), so none is told where one was moved to. So are its background
///   colour and then its lines, which are shapes: [`renumbers`] does not count
///   that yet, nor a background that goes when its run is deleted.
/// - `RestyleTextRun` that takes a line off a run and one that gives it back,
///   as for a run that bold pushes along (`measured_text`): the line is painted
///   again after everything else, so no shape is told.
///
/// The rest rewrite an item where it is: moves and resizes of images and
/// shapes, `CropImage`, `TransformContent`, `SetTextStyle` with the lines of its runs,
/// retypes, other restyles, a replaced image. What
/// inserts, pastes, repeats, watermarks and new underlines add with
/// `append_to_content` is new to the page, not moved. **An edit that comes to
/// repaint what is there with `append_to_content` or `prepend_to_content`
/// belongs in this list.**
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PaintOrder {
    /// Where runs were moved to; `None` when nothing is known.
    moved_onto: Option<Vec<Rect>>,
    /// Whether the line of a run was drawn anew.
    redraws_lines: bool,
}

impl PaintOrder {
    /// What the queue of `document` leaves of the order of `page`.
    pub fn of(document: &Document, page: PageId) -> Self {
        let queue = || flat(document.pending_edits.entries());
        let moved_onto = || {
            let moved = queue().filter_map(|entry| match entry {
                Command::MoveTextRun { item, to } if item.page == page => Some(*to),
                _ => None,
            });
            moved.collect()
        };
        Self {
            moved_onto: (!queue().any(|entry| restacks(entry, page))).then(moved_onto),
            redraws_lines: redraws_lines(queue(), page),
        }
    }

    /// Whether it tells images from their twins.
    pub(super) fn tells_images(&self) -> bool {
        self.moved_onto.is_some()
    }

    /// Whether it tells shapes from theirs.
    pub(super) fn tells_paths(&self) -> bool {
        self.moved_onto.is_some() && !self.redraws_lines
    }

    /// Whether it tells a run that starts where `bbox` does from its twins.
    pub(super) fn tells_run(&self, bbox: Rect) -> bool {
        let moved_onto = self.moved_onto.as_ref();
        moved_onto.is_some_and(|onto| !onto.iter().any(|to| near(*to, bbox)))
    }

    /// Whether all the text is painted in the order it is shown in.
    pub(crate) fn is_kept(&self) -> bool {
        self.moved_onto.as_ref().is_some_and(Vec::is_empty)
    }

    fn tells(&self, item: &Item) -> bool {
        match item {
            Item::Run(run) => self.tells_run(run.bbox),
            Item::Image(_) => self.tells_images(),
            Item::Path(_) => self.tells_paths(),
        }
    }
}

fn restacks(entry: &Command, page: PageId) -> bool {
    matches!(entry, Command::RestackContent { .. }) && content_page(entry) == Some(page)
}

/// Whether one of `queue` takes the line of a run on `page` off and a later
/// one draws it again.
fn redraws_lines<'a>(queue: impl Iterator<Item = &'a Command>, page: PageId) -> bool {
    let mut off = HashSet::new();
    for entry in queue {
        let Command::RestyleTextRun { item, from, to } = entry else {
            continue;
        };
        if item.page != page {
            continue;
        }
        for (strike, from, to) in [
            (false, from.underline, to.underline),
            (true, from.strike, to.strike),
        ] {
            if from && !to {
                off.insert((item.id, strike));
            } else if to && off.contains(&(item.id, strike)) {
                return true;
            }
        }
    }
    false
}

/// `entries`, with the edits of a batch one by one.
fn flat(entries: &[Command]) -> impl Iterator<Item = &Command> {
    entries.iter().flat_map(|entry| match entry {
        Command::Batch(children) => children.as_slice(),
        single => std::slice::from_ref(single),
    })
}

impl Target<'_> {
    fn item(&self) -> Item {
        match self {
            Target::Run(run) => Item::Run((*run).clone()),
            Target::Image(image) => Item::Image((*image).clone()),
            Target::Path(path) => Item::Path((*path).clone()),
        }
    }
}

#[cfg(test)]
#[path = "twins_tests.rs"]
mod tests;

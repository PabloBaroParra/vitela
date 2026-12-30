//! In-memory checkpoints: the "save and reopen" a reader used to do by hand,
//! done by the core when an edit needs it.
//!
//! Every queued page-content edit is checked against `base`, the file as it
//! was opened. An item an earlier queued edit changed is therefore not there
//! to be found: a retyped run moved, a moved run retyped, a pending insertion
//! deleted. Each of those was refused with "save and reopen first", and after
//! the reader did that the edit worked, because the save had become the new
//! base.
//!
//! A checkpoint is that save, kept in memory. The queued edits are written
//! into new bytes, the bytes are parsed into the new `base`, and the queue
//! starts empty. The refused edit is then retried against the new base, with
//! its target **rebound** to the item the new parse holds: the item a shell
//! sends is the one [`crate::read_pending_page_content_of`] overlaid on the
//! old base, whose box is partly an estimate and whose id may be synthetic.
//!
//! **Undo walks through a checkpoint.** The old base's bytes and its queue
//! are kept. An undo that finds the queue empty steps back to them and undoes
//! the last queued edit there, so the reader sees one step at a time, exactly
//! as without the checkpoint. A redo that runs out steps forward again, but
//! only to the state it left: any other edit in between drops that future, as
//! a fresh edit always drops the redo stack.
//!
//! **A parked base keeps its bytes, not its parse.** A parse costs about
//! three times its bytes in memory (some 5.8 MB against 1.8 MB on a
//! 1600-page file), and the history is never capped, so a base behind or
//! ahead of the live one keeps only the bytes it was parsed from. Undo or
//! redo parses them again when it steps back into that base, and the shell
//! rebuilds its base from that parse
//! ([`CheckpointSession::checkpointed_base`]). Where the parse fails, the
//! step does not happen: undo or redo returns `false` and the session and
//! both stacks stay as they were. No password is needed: only an
//! unencrypted session may checkpoint ([`may_checkpoint`]), and every base
//! parked after that is one a checkpoint wrote, unencrypted too. A base whose
//! bytes the shell cannot lend ([`CheckpointSession::original_bytes`] is
//! `None`) is kept whole instead; [`may_checkpoint`] already rules such a
//! session out.
//!
//! **What may checkpoint.** Only a session whose queue holds page-content
//! edits and nothing else, on an unencrypted, unsigned file opened from bytes,
//! with no imported PDFs, whose pages are still the file's own pages in the
//! file's own order. Those are the sessions where the model holds no state a
//! rewrite could renumber from under it. Anything else keeps today's refusal,
//! which still tells the reader to save first. The checks after the rewrite
//! (pages and form fields read back identically) are the same rule enforced,
//! not assumed.
//!
//! This used to live in `pdf-ffi`, where only the shells behind the FFI could
//! reach it. A shell owns its session however it likes — the FFI keeps the
//! parse and the bytes as two fields, the GTK shell keeps them behind `Arc`s
//! with a password beside them — so the core works on it through
//! [`CheckpointSession`] and stores whatever the shell calls a base.

mod follow;
mod split;
mod twins;

use std::collections::HashMap;

use pdf_document::{
    Command, ContentClip, Document, EditLog, ImageItem, PageContent, PageId, PathItem, Rect,
    StyledText, TextRun, TextRunLook, TransformItem,
};
use pdf_edit::Selection;
use pdf_manip::LopdfDocument;

use crate::bridge::{document_from_lopdf, populate_document, ImportedSources};
use crate::clipboard::{copy_from, copy_selection_content, has_edited_member};
use crate::origin::{
    is_blank_page, read_page_content_of, read_pending_page_content_of, written_blank_page,
};
use crate::record::RecordError;
use crate::security::SaveIntent;
use crate::strategy::{save_document, SaveInput, SignatureAcknowledgement};

pub use twins::PaintOrder;
pub(crate) use twins::{is_a_copy, last_painted_first, names_a_twin, turns_later_edits_to_a_twin};
use twins::{Told, Twins};

pub use follow::{
    follow_items, follow_selection, trace_items, trace_selection, Followed, FollowedItems, Ranks,
};

/// What the core needs of a shell's editing session to checkpoint it.
///
/// `Base` is whatever the shell keeps as one base: at least the parse and the
/// bytes it came from. The core never looks inside one; it asks the shell to
/// build one ([`Self::checkpointed_base`]) and to swap one in
/// ([`Self::replace_base`]).
pub trait CheckpointSession {
    type Base;

    fn document(&self) -> &Document;
    fn document_mut(&mut self) -> &mut Document;
    /// The parse every queued page-content edit is checked against.
    fn base(&self) -> &LopdfDocument;
    /// The bytes [`Self::base`] was parsed from; `None` for a document
    /// created in memory with nothing yet saved.
    fn original_bytes(&self) -> Option<&[u8]>;
    /// Whether a password was typed to open this session's file.
    fn has_password(&self) -> bool;
    /// Whether this session holds any imported PDF. One that does may not
    /// checkpoint, even after an undo took the imported pages back out: a
    /// redo would put them back.
    fn has_imported_sources(&self) -> bool;
    fn checkpoints(&self) -> &Checkpoints<Self::Base>;
    fn checkpoints_mut(&mut self) -> &mut Checkpoints<Self::Base>;
    /// The base a checkpoint wrote, from its parse and its bytes. Whatever
    /// else the shell keeps with a base is carried over from the live one.
    fn checkpointed_base(&self, base: LopdfDocument, bytes: Vec<u8>) -> Self::Base;
    /// Makes `base` the live one, handing back the one it replaced.
    fn replace_base(&mut self, base: Self::Base) -> Self::Base;
}

/// One step back: the base an edit queue was recorded against, and that
/// queue.
struct Checkpoint<B> {
    base: Parked<B>,
    log: EditLog,
    /// For a step forward only: the queue the session must still hold for
    /// the step to be the one it left. See [`redo`].
    resume_log: Option<EditLog>,
    /// For a checkpoint just taken only: the aliases it replaced, put back
    /// if the retried edit fails after all.
    aliases: Vec<(Item, Item)>,
}

/// A base kept behind or ahead of the live one.
enum Parked<B> {
    /// The base as the shell keeps it, parse included: only where the shell
    /// had no bytes to lend for it.
    Base(B),
    /// Only the bytes the base was parsed from, parsed again when undo or
    /// redo steps back into it.
    Bytes(Vec<u8>),
}

impl<B> Parked<B> {
    /// `base`, parked as `bytes` when there are any.
    fn lean(base: B, bytes: Option<Vec<u8>>) -> Self {
        match bytes {
            Some(bytes) => Parked::Bytes(bytes),
            None => Parked::Base(base),
        }
    }
}

/// The checkpoints behind and ahead of a session's live state. A shell keeps
/// one beside its base, and starts a fresh one whenever it opens a file.
pub struct Checkpoints<B> {
    behind: Vec<Checkpoint<B>>,
    ahead: Vec<Checkpoint<B>>,
    /// Bumped whenever the base is swapped, so a shell knows that every item
    /// it read before is stale. See [`Checkpoints::generation`].
    generation: u64,
    /// What the last checkpoint rebound, as `(held, rebound)`. A shell may go
    /// on sending the item it held — the Windows editor resends the run it
    /// opened over at every pause in the typing — and that item names the
    /// old base. Mapped here, it reaches the edit the checkpoint queued and
    /// folds into it, instead of becoming a second edit of the same item,
    /// which no save could replay. Valid only against the base the
    /// checkpoint produced, so every other swap of the base clears it.
    aliases: Vec<(Item, Item)>,
}

impl<B> Default for Checkpoints<B> {
    fn default() -> Self {
        Self {
            behind: Vec::new(),
            ahead: Vec::new(),
            generation: 0,
            aliases: Vec::new(),
        }
    }
}

impl<B> Checkpoints<B> {
    /// Changes whenever a checkpoint is taken, or undo or redo steps across
    /// one. Every content item read before the change is stale: re-read the
    /// pages before building another content edit from them.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Whether `live`, the session's queue, or a checkpoint behind it has
    /// anything to undo.
    pub fn can_undo(&self, live: &EditLog) -> bool {
        live.can_undo() || !self.behind.is_empty()
    }

    /// Whether `live`, the session's queue, or the checkpoint ahead of it
    /// has anything to redo.
    pub fn can_redo(&self, live: &EditLog) -> bool {
        live.can_redo() || self.can_step_forward(live)
    }

    /// Whether `live`, the session's queue, or a queue kept behind or ahead
    /// of it pastes content from an encrypted PDF. A checkpoint writes the
    /// paste into a plain base, so the queue kept behind is what still says
    /// so.
    fn holds_encrypted_paste(&self, live: &EditLog) -> bool {
        live.holds_encrypted_paste()
            || self
                .behind
                .iter()
                .chain(&self.ahead)
                .any(|checkpoint| checkpoint.log.holds_encrypted_paste())
    }

    /// The queue as the last checkpoint wrote it into the live base: what
    /// was pending on the base behind. After a checkpoint, or a redo across
    /// one, this is the queue the session just left.
    pub fn log_behind(&self) -> Option<&EditLog> {
        self.behind.last().map(|behind| &behind.log)
    }

    /// The queue on the base ahead, the one an undo across a checkpoint
    /// just left.
    pub fn log_ahead(&self) -> Option<&EditLog> {
        self.ahead.last().map(|ahead| &ahead.log)
    }

    /// The command [`undo`] would undo, read without stepping — in the queue
    /// behind the last checkpoint when `live` has nothing to undo.
    pub fn peek_undo<'a>(&'a self, live: &'a EditLog) -> Option<&'a Command> {
        if live.can_undo() {
            return live.peek_undo();
        }
        self.behind.last().and_then(|behind| behind.log.peek_undo())
    }

    /// The command [`redo`] would redo, read without stepping.
    pub fn peek_redo<'a>(&'a self, live: &'a EditLog) -> Option<&'a Command> {
        if live.can_redo() {
            return live.peek_redo();
        }
        if !self.can_step_forward(live) {
            return None;
        }
        self.ahead.last().and_then(|ahead| ahead.log.peek_redo())
    }

    /// Whether the checkpoint ahead is the one the session stepped back from,
    /// with nothing done since: `live` is still the queue it left.
    fn can_step_forward(&self, live: &EditLog) -> bool {
        self.ahead
            .last()
            .is_some_and(|ahead| ahead.resume_log.as_ref() == Some(live))
    }

    /// `command` with every item the last checkpoint rebound replaced by
    /// what it was rebound to. See [`Checkpoints::aliases`].
    ///
    /// An item `live`, the session's queue, adds itself is left alone: laid
    /// where one was before the checkpoint, it goes by the same description,
    /// synthetic id and all, and is another.
    pub fn dealias(&self, live: &EditLog, command: Command) -> Command {
        if self.aliases.is_empty() {
            return command;
        }
        map_targets(command, &mut |item| {
            self.aliases
                .iter()
                .find(|(held, _)| *held == item && !twins::adds(live, held))
                .map_or(item, |(_, rebound)| rebound.clone())
        })
    }
}

/// One page-content item, whatever its kind.
#[derive(Clone, PartialEq)]
enum Item {
    Run(TextRun),
    Image(ImageItem),
    Path(PathItem),
}

impl Item {
    fn id(&self) -> pdf_document::ContentItemId {
        match self {
            Item::Run(item) => item.id,
            Item::Image(item) => item.id,
            Item::Path(item) => item.id,
        }
    }

    fn page(&self) -> PageId {
        match self {
            Item::Run(item) => item.page,
            Item::Image(item) => item.page,
            Item::Path(item) => item.page,
        }
    }

    fn bbox(&self) -> Rect {
        match self {
            Item::Run(item) => item.bbox,
            Item::Image(item) => item.bbox,
            Item::Path(item) => item.bbox,
        }
    }

    fn with_id(self, id: pdf_document::ContentItemId) -> Self {
        match self {
            Item::Run(item) => Item::Run(TextRun { id, ..item }),
            Item::Image(item) => Item::Image(ImageItem { id, ..item }),
            Item::Path(item) => Item::Path(PathItem { id, ..item }),
        }
    }

    /// Whether `content` holds this very item.
    fn is_on(&self, content: &PageContent) -> bool {
        match self {
            Item::Run(item) => content.text_runs.contains(item),
            Item::Image(item) => content.images.contains(item),
            Item::Path(item) => content.paths.contains(item),
        }
    }
}

/// How far a rebound item may sit from the item the caller held. A retyped
/// run's overlaid box keeps its origin but estimates its width, and a moved
/// item lands where the move put it, so the origin is what identifies it.
const REBIND_TOLERANCE: f64 = 2.0;

/// Records `command` through `apply`, checkpointing once when `apply` refuses
/// it and the session may take one.
///
/// The command is dealiased first ([`Checkpoints::dealias`]) and tried as it
/// stands: a checkpoint costs a rewrite, and most edits never need one.
/// `apply` is the recording path for this kind of edit — a single edit's or a
/// batch's — and must leave the session untouched when it refuses.
pub fn record<S: CheckpointSession, E>(
    session: &mut S,
    command: Command,
    mut apply: impl FnMut(&mut S, Command) -> Result<(), E>,
) -> Result<(), E> {
    let live = &session.document().pending_edits;
    let command = session.checkpoints().dealias(live, command);
    match apply(session, command.clone()) {
        Ok(()) => Ok(()),
        Err(refusal) => retry_after_checkpoint(session, command, refusal, apply),
    }
}

/// Retries `command` through `apply` after a checkpoint, when the session may
/// take one. `apply` is the same recording path that just refused it.
///
/// Returns `refusal` and leaves the session exactly as it was when the
/// session may not checkpoint, or when the edit fails against the new base
/// too.
pub fn retry_after_checkpoint<S: CheckpointSession, E>(
    session: &mut S,
    command: Command,
    refusal: E,
    mut apply: impl FnMut(&mut S, Command) -> Result<(), E>,
) -> Result<(), E> {
    if !may_checkpoint(session) || !targets_are_current(session, &command) {
        return Err(refusal);
    }
    let twins = shown_twins(session, &command);
    let Some(replaced) = take_checkpoint(session) else {
        return Err(refusal);
    };
    let applied = rebind_against(session.document(), session.base(), &twins, command)
        .and_then(|(rebound, aliases)| apply(session, rebound).ok().map(|()| aliases));
    match applied {
        Some(aliases) => {
            let Replaced {
                base,
                bytes,
                mut log,
                aliases: _,
            } = replaced;
            // The retried edit is a fresh edit, so what the old queue could
            // still redo is no longer a future of this session.
            log.discard_redo();
            let checkpoints = session.checkpoints_mut();
            checkpoints.behind.push(Checkpoint {
                base: Parked::lean(base, bytes),
                log,
                resume_log: None,
                aliases: Vec::new(),
            });
            checkpoints.ahead.clear();
            checkpoints.aliases = aliases;
            checkpoints.generation += 1;
            Ok(())
        }
        None => {
            // The replaced base is still whole: put it back as it was, with
            // no parse to redo.
            swap_in(session, replaced.base, replaced.log);
            session.checkpoints_mut().aliases = replaced.aliases;
            Err(refusal)
        }
    }
}

/// Records `command` through `apply` after a checkpoint taken first, without
/// trying it against the current base at all — for an edit the current base
/// would accept but no save could replay ([`edits_a_replaced_inline_image`]).
///
/// Where no checkpoint may be taken, `refusal` comes back and nothing
/// changes. Where one was taken and `apply` still failed against the new
/// base, that failure is what comes back — an undecodable picture, say — not
/// `refusal`.
pub fn record_after_checkpoint<S: CheckpointSession, E>(
    session: &mut S,
    command: Command,
    refusal: E,
    mut apply: impl FnMut(&mut S, Command) -> Result<(), E>,
) -> Result<(), E> {
    let live = &session.document().pending_edits;
    let command = session.checkpoints().dealias(live, command);
    // `retry_after_checkpoint` hands back `refusal` whatever went wrong;
    // `apply` only runs once the checkpoint is taken, so its own error is the
    // one worth reporting.
    let mut failure = None;
    retry_after_checkpoint(session, command, (), |session, command| {
        apply(session, command).map_err(|error| failure = Some(error))
    })
    .map_err(|()| failure.take().unwrap_or(refusal))
}

/// Whether `command` moves, resizes, crops, mirrors, removes or replaces an inline
/// (`BI … EI`) image that a queued replacement already names.
///
/// The base still holds such an image as it was, so it accepts the edit —
/// but the queued replacement writes it as an XObject
/// (`pdf_edit::replace_inline_image_source`), and a save replaying a later
/// command that names the inline image finds nothing there, failing the
/// whole save. Written into a new base first, the image is the XObject and
/// the edit finds it: record such an edit with [`record_after_checkpoint`].
///
/// Keyed on the queued replacement rather than on any queued edit: a move or
/// resize keeps the image inline, and an edit after one folds into it.
/// Decided on the target as [`record`] would try it — dealiased: the queued
/// replacement names the image the last checkpoint rebound, and a caller may
/// still hold the one from before it.
pub fn edits_a_replaced_inline_image<S: CheckpointSession>(session: &S, command: &Command) -> bool {
    match command {
        Command::MoveImage { item, .. }
        | Command::ResizeImage { item, .. }
        | Command::CropImage { item, .. }
        | Command::RemoveImage { item, .. }
        | Command::ReplaceImageSource { item, .. } => is_a_replaced_inline_image(session, item),
        Command::TransformContent { items, .. } => items.iter().any(|item| match item {
            TransformItem::Image(item) => is_a_replaced_inline_image(session, item),
            TransformItem::Path(_) => false,
        }),
        _ => false,
    }
}

fn is_a_replaced_inline_image<S: CheckpointSession>(session: &S, target: &ImageItem) -> bool {
    let live = &session.document().pending_edits;
    let named = Command::RemoveImage {
        item: target.clone(),
        source: None,
    };
    let target = match session.checkpoints().dealias(live, named) {
        Command::RemoveImage { item, .. } => item,
        _ => unreachable!("dealiasing keeps the command's kind"),
    };
    session
        .document()
        .pending_edits
        .entries()
        .iter()
        .any(|queued| {
            matches!(queued,
                Command::ReplaceImageSource { item, .. }
                    if item.source == pdf_document::ImageSource::Inline
                        && item.id == target.id
                        && item.page == target.page)
        })
}

/// Copies `selection` into a clip, as [`copy_selection_content`] does —
/// except that a member with an unsaved edit is copied as it reads now, when
/// the session may checkpoint, rather than refused.
///
/// The queue is written into a new base in memory, exactly as a checkpoint
/// would write it, and the members are rebound to the items that base holds
/// and copied from it. Nothing is swapped in: a copy is not an edit, so the
/// session, its undo history and every item a shell holds stay as they were.
/// A cut's removal that follows records like any other edit, checkpointing
/// on its own if it needs to.
///
/// A blank page the session inserted never checkpoints — its insertion is
/// not a content edit — so what was queued on it is copied from the page the
/// save will write instead ([`crate::origin::written_blank_page`]), its
/// members rebound the same way.
///
/// Where the session may not checkpoint, or a member cannot be told apart in
/// the written base, the refusal stands.
///
/// The clip says whether the session holds encrypted content at all
/// ([`holds_encrypted_content`]), not whether these members came from it:
/// once written into a base, pasted content is like any other on the page.
pub fn copy_selection<S: CheckpointSession>(
    session: &S,
    sources: ImportedSources<'_, '_>,
    selection: &Selection,
) -> Result<ContentClip, RecordError> {
    let mut copied = copy_selection_content(session.document(), session.base(), sources, selection);
    if copied.is_err() && has_edited_member(session.document(), selection) {
        copied = copy_from_written_queue(session, selection)
            .or_else(|| copy_from_written_blank_page(session, selection))
            .unwrap_or(copied);
    }
    copied.map(|clip| ContentClip {
        from_encrypted: holds_encrypted_content(
            session.document(),
            session.base(),
            sources,
            session.checkpoints(),
            session.has_password(),
        ),
        ..clip
    })
}

/// Whether any part of a session came from an encrypted PDF, so its bytes
/// must not be written anywhere the user never chose (crash recovery).
///
/// Any trace counts: a security context on the model (which includes the
/// "opens without a prompt but restricts" kind), a password typed to open the
/// file, a base decrypted on load, an imported PDF that was, or a paste of
/// content copied from a session that held any of these — undone ones
/// included, while a redo can bring them back.
///
/// Takes the session's parts rather than a [`CheckpointSession`], for a
/// caller that cannot lend them mutably.
pub fn holds_encrypted_content<B>(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    checkpoints: &Checkpoints<B>,
    has_password: bool,
) -> bool {
    document.security.is_some()
        || has_password
        || base.as_lopdf().encryption_state.is_some()
        || sources.any_encrypted()
        || checkpoints.holds_encrypted_paste(&document.pending_edits)
}

/// [`copy_selection`]'s copy of edited members from the queue written in
/// memory; `None` when that cannot be done and the refusal stands.
fn copy_from_written_queue<S: CheckpointSession>(
    session: &S,
    selection: &Selection,
) -> Option<Result<ContentClip, RecordError>> {
    // The members as the removal that would name them, so they are checked
    // and rebound exactly as a refused edit of them is.
    let held = pdf_edit::remove_selection(selection)?;
    if !may_checkpoint(session) || !targets_are_current(session, &held) {
        return None;
    }
    let twins = shown_twins(session, &held);
    let (base, _) = write_queue(session)?;
    let (rebound, _) = rebind_against(session.document(), &base, &twins, held)?;
    let members = written_members(&rebound, page_reader(session.document(), &base))?;
    // `may_checkpoint` ruled out imported PDFs.
    Some(copy_from(
        session.document(),
        &base,
        ImportedSources::none(),
        &members,
        false,
    ))
}

/// [`copy_selection`]'s copy of members on a blank page the session
/// inserted, from the page the save will write; `None` when `selection` is
/// not on such a page, or cannot be told apart there, and the refusal stands.
fn copy_from_written_blank_page<S: CheckpointSession>(
    session: &S,
    selection: &Selection,
) -> Option<Result<ContentClip, RecordError>> {
    if !selection.is_on_one_page() {
        return None;
    }
    let held = pdf_edit::remove_selection(selection)?;
    let page = targets(&held).first().map(Target::page)?;
    if !is_blank_page(session.document(), page) || !targets_are_current(session, &held) {
        return None;
    }
    let (written, object) = written_blank_page(session.document(), page).ok()?;
    let rebound = rebind_on_written_page(page, written.as_lopdf(), object, held)?;
    let members = written_members(
        &rebound,
        written_page_reader(page, written.as_lopdf(), object),
    )?;
    Some(
        pdf_edit::copy_selection(written.as_lopdf(), object, &members)
            .map_err(|error| RecordError::Invalid(error.into())),
    )
}

/// `command`, every target of which is on the blank page `page`, rebound to
/// the items `written` — that page as the save will write it
/// ([`crate::origin::written_blank_page`]) — holds; `None` when any target
/// cannot be told apart there.
///
/// What a caller holds is the page as [`read_pending_page_content_of`]
/// overlays it: synthetic ids, and the names the pending edits carry rather
/// than the ones the save gives (a paste's resources are renamed). Rebound,
/// the command names what the save's replay will find on the page.
pub(crate) fn rebind_on_written_page(
    page: PageId,
    written: &lopdf::Document,
    object: lopdf::ObjectId,
    command: Command,
) -> Option<Command> {
    let twins = Twins::default();
    let (rebound, _) = rebind_with(command, &twins, written_page_reader(page, written, object))?;
    written_members(&rebound, written_page_reader(page, written, object))?;
    Some(rebound)
}

/// `command`, every target of which is on the blank page `page`, with each
/// target rebound to the item `written` holds for it — but keeping the id
/// the caller held; `None` when any target cannot be told apart there.
///
/// For an edit recorded on a blank page
/// (`crate::record::record_content_command`): the save resolves an item by
/// what it paints and where, which the rebinding corrects — a pasted
/// resource's `/VClip{n}` name, an inline image a replacement wrote as an
/// XObject — while the pending read overlays the edit onto the item with the
/// id it names, which is the caller's (often synthetic) one.
pub(crate) fn rebind_for_replay(
    page: PageId,
    written: &lopdf::Document,
    object: lopdf::ObjectId,
    command: Command,
) -> Option<Command> {
    let mut content = written_page_reader(page, written, object);
    let mut found = true;
    let rebound = map_targets(command, &mut |held| {
        let id = held.id();
        let rebound = rebind_item(held, &mut content);
        found &= content(page).is_some_and(|page| rebound.is_on(&page));
        rebound.with_id(id)
    });
    found.then_some(rebound)
}

/// Reads `page` — and only `page` — from `written`, the page a save writes
/// for it.
fn written_page_reader<'a>(
    page: PageId,
    written: &'a lopdf::Document,
    object: lopdf::ObjectId,
) -> impl FnMut(PageId) -> Option<PageContent> + 'a {
    let mut read: Option<Option<PageContent>> = None;
    move |wanted: PageId| {
        if wanted != page {
            return None;
        }
        read.get_or_insert_with(|| pdf_edit::read_page_object_content(written, object, page).ok())
            .clone()
    }
}

/// Reads each page from `base` through its origin, once.
fn page_reader<'a>(
    document: &'a Document,
    base: &'a LopdfDocument,
) -> impl FnMut(PageId) -> Option<PageContent> + 'a {
    let mut pages: HashMap<PageId, Option<PageContent>> = HashMap::new();
    move |page: PageId| -> Option<PageContent> {
        pages
            .entry(page)
            .or_insert_with(|| {
                read_page_content_of(document, page, base, ImportedSources::none()).ok()
            })
            .clone()
    }
}

/// The selection `removal` names, when every item it names is one `content`
/// reads as it is. A target [`rebind_against`] could not tell apart is still the
/// held one, which the page does not hold.
fn written_members(
    removal: &Command,
    mut content: impl FnMut(PageId) -> Option<PageContent>,
) -> Option<Selection> {
    let mut members = Selection::default();
    for target in targets(removal) {
        match target {
            Target::Run(run) => {
                content(run.page)?.text_runs.contains(run).then_some(())?;
                members.runs.push(run.clone());
            }
            Target::Image(image) => {
                content(image.page)?.images.contains(image).then_some(())?;
                members.images.push(image.clone());
            }
            Target::Path(path) => {
                content(path.page)?.paths.contains(path).then_some(())?;
                members.paths.push(path.clone());
            }
        }
    }
    Some(members)
}

/// Whether the session has anything to undo, a checkpoint behind included.
pub fn can_undo<S: CheckpointSession>(session: &S) -> bool {
    session
        .checkpoints()
        .can_undo(&session.document().pending_edits)
}

/// Whether the session has anything to redo, a checkpoint ahead included.
pub fn can_redo<S: CheckpointSession>(session: &S) -> bool {
    session
        .checkpoints()
        .can_redo(&session.document().pending_edits)
}

/// Undoes the last edit, stepping back across a checkpoint when the live
/// queue is empty. Returns whether anything was undone.
pub fn undo<S: CheckpointSession>(session: &mut S) -> bool {
    if session.document().pending_edits.can_undo() {
        return step_log(session.document_mut(), EditLog::undo);
    }
    let Some(behind) = session.checkpoints_mut().behind.pop() else {
        return false;
    };
    let (base, log) = match unpark(session, behind) {
        Ok(unparked) => unparked,
        Err(behind) => {
            session.checkpoints_mut().behind.push(*behind);
            return false;
        }
    };
    let resume_log = log.clone();
    let current = park(session, base, log);
    let checkpoints = session.checkpoints_mut();
    checkpoints.generation += 1;
    checkpoints.ahead.push(Checkpoint {
        resume_log: Some(resume_log),
        ..current
    });
    step_log(session.document_mut(), EditLog::undo)
}

/// Redoes the last undone edit, stepping forward across a checkpoint when
/// the live queue has nothing to redo and nothing was done since the step
/// back. Returns whether anything was redone.
pub fn redo<S: CheckpointSession>(session: &mut S) -> bool {
    if session.document().pending_edits.can_redo() {
        return step_log(session.document_mut(), EditLog::redo);
    }
    if !session
        .checkpoints()
        .can_step_forward(&session.document().pending_edits)
    {
        session.checkpoints_mut().ahead.clear();
        return false;
    }
    let ahead = session
        .checkpoints_mut()
        .ahead
        .pop()
        .expect("checked above");
    let (base, log) = match unpark(session, ahead) {
        Ok(unparked) => unparked,
        Err(ahead) => {
            session.checkpoints_mut().ahead.push(*ahead);
            return false;
        }
    };
    let current = park(session, base, log);
    let checkpoints = session.checkpoints_mut();
    checkpoints.generation += 1;
    checkpoints.behind.push(current);
    step_log(session.document_mut(), EditLog::redo)
}

/// Whether a page-content edit refused because its item already has an
/// unsaved edit would instead be written into a new in-memory base and
/// retried. `false` means the old rule holds: save and reopen first.
pub fn may_checkpoint<S: CheckpointSession>(session: &S) -> bool {
    can_checkpoint(
        session.document(),
        session.base(),
        session.original_bytes().is_some(),
        session.has_imported_sources(),
    )
}

/// [`may_checkpoint`] for a caller holding the session's parts rather than a
/// [`CheckpointSession`]: whether `document`, queued against `base`, may be
/// written into a new base. `has_original_bytes` and `has_imported_sources`
/// are [`CheckpointSession::original_bytes`] being `Some` and
/// [`CheckpointSession::has_imported_sources`].
pub fn can_checkpoint(
    document: &Document,
    base: &LopdfDocument,
    has_original_bytes: bool,
    has_imported_sources: bool,
) -> bool {
    let entries = document.pending_edits.entries();
    has_original_bytes
        && document.security.is_none()
        && base.as_lopdf().encryption_state.is_none()
        && !has_imported_sources
        && !entries.is_empty()
        && entries.iter().all(Command::is_content_edit)
        && !pdf_manip::document_has_signatures(base)
        && populate_document(base).is_ok_and(|pages| pages == document.pages)
}

/// What a checkpoint just taken replaced, whole until the retried edit
/// lands: put back as it is when it does not, parked when it does.
struct Replaced<B> {
    base: B,
    /// The replaced base's bytes, read before the swap.
    bytes: Option<Vec<u8>>,
    log: EditLog,
    aliases: Vec<(Item, Item)>,
}

/// Writes the queue into a new base and empties the queue, handing back
/// what it replaced. `None` when the rewrite fails or does not read back as
/// the same pages and form fields; the session is then left as it was.
fn take_checkpoint<S: CheckpointSession>(session: &mut S) -> Option<Replaced<S::Base>> {
    let (base, bytes) = write_queue(session)?;
    let replaced_bytes = session.original_bytes().map(<[u8]>::to_vec);
    let base = session.checkpointed_base(base, bytes);
    let (base, log, aliases) = swap_in(session, base, EditLog::new());
    Some(Replaced {
        base,
        bytes: replaced_bytes,
        log,
        aliases,
    })
}

/// The queue written into a new base: its parse and its bytes. `None` when
/// the rewrite fails or does not read back as the same pages, form fields
/// and lifted comments. The session is left as it was.
fn write_queue<S: CheckpointSession>(session: &S) -> Option<(LopdfDocument, Vec<u8>)> {
    // `may_checkpoint` already ruled out imported PDFs, so there are none to
    // hand the save.
    let bytes = save_document(SaveInput {
        document: session.document(),
        base: session.base(),
        original_bytes: session.original_bytes(),
        intent: SaveIntent::Default,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: ImportedSources::none(),
    })
    .ok()?;
    let (base, _) = pdf_manip::open_document_from_bytes(&bytes, None).ok()?;
    let reread = document_from_lopdf(&base, None).ok()?;
    let document = session.document();
    // The comments lifted from the file name their objects in the base: the
    // new base must hold them as the same objects, or the model would name
    // objects it does not have (`crate::file_comments`).
    if reread.pages != document.pages
        || reread.form_fields != document.form_fields
        || reread.file_annotations != document.file_annotations
    {
        return None;
    }
    Some((base, bytes))
}

/// Makes `base` and `log` the live base and queue, handing back the ones
/// they replaced and the aliases, which no longer apply.
fn swap_in<S: CheckpointSession>(
    session: &mut S,
    base: S::Base,
    log: EditLog,
) -> (S::Base, EditLog, Vec<(Item, Item)>) {
    let base = session.replace_base(base);
    let log = std::mem::replace(&mut session.document_mut().pending_edits, log);
    let aliases = std::mem::take(&mut session.checkpoints_mut().aliases);
    (base, log, aliases)
}

/// [`swap_in`], parking what it replaced: as the live base's bytes, read
/// before the swap, rather than its parse.
fn park<S: CheckpointSession>(session: &mut S, base: S::Base, log: EditLog) -> Checkpoint<S::Base> {
    let bytes = session.original_bytes().map(<[u8]>::to_vec);
    let (replaced, log, aliases) = swap_in(session, base, log);
    Checkpoint {
        base: Parked::lean(replaced, bytes),
        log,
        resume_log: None,
        aliases,
    }
}

/// What [`unpark`] hands back: the shell base and its queue, or the
/// checkpoint as it was.
type Unparked<B> = Result<(B, EditLog), Box<Checkpoint<B>>>;

/// The shell base `checkpoint` parked — parsed again from its bytes when
/// that is all it kept — and its queue. `checkpoint` back, as it was, when
/// the bytes no longer parse.
///
/// No password: only an unencrypted session ever parks a base (see the
/// module docs).
fn unpark<S: CheckpointSession>(session: &S, checkpoint: Checkpoint<S::Base>) -> Unparked<S::Base> {
    let Checkpoint {
        base,
        log,
        resume_log,
        aliases,
    } = checkpoint;
    let base = match base {
        Parked::Base(base) => base,
        Parked::Bytes(bytes) => match pdf_manip::open_document_from_bytes(&bytes, None) {
            Ok((parse, _)) => session.checkpointed_base(parse, bytes),
            Err(_) => {
                return Err(Box::new(Checkpoint {
                    base: Parked::Bytes(bytes),
                    log,
                    resume_log,
                    aliases,
                }))
            }
        },
    };
    Ok((base, log))
}

/// Whether every item `command` targets is one the page shows right now, as
/// [`read_pending_page_content_of`] hands it out.
///
/// Rebinding finds an item by what it shows and where, which cannot tell a
/// stale snapshot from the live item that took its place: an undone
/// insertion and the next insertion, typed at the same spot, look the same.
/// The id and font a shell read are what still tell them apart, so they are
/// checked here, before the queue that defines them is written away.
fn targets_are_current<S: CheckpointSession>(session: &S, command: &Command) -> bool {
    let mut pages: HashMap<PageId, Option<PageContent>> = HashMap::new();
    let mut current = |page: PageId| -> Option<PageContent> {
        pages
            .entry(page)
            .or_insert_with(|| {
                read_pending_page_content_of(
                    session.document(),
                    page,
                    session.base(),
                    ImportedSources::none(),
                )
                .ok()
            })
            .clone()
    };
    targets(command).into_iter().all(|target| match target {
        Target::Run(held) => current(held.page).is_some_and(|page| {
            page.text_runs.iter().any(|run| {
                run.id == held.id
                    && run.text == held.text
                    && run.resource_font_name == held.resource_font_name
            })
        }),
        Target::Image(held) => current(held.page).is_some_and(|page| {
            page.images
                .iter()
                .any(|image| image.id == held.id && image.source == held.source)
        }),
        Target::Path(held) => current(held.page).is_some_and(|page| {
            page.paths
                .iter()
                .any(|path| path.id == held.id && path.paint == held.paint)
        }),
    })
}

/// The twins of what `command` names, on the page as it is shown now.
fn shown_twins<S: CheckpointSession>(session: &S, command: &Command) -> Twins {
    Twins::of(command, session.document(), |page| {
        let sources = ImportedSources::none();
        read_pending_page_content_of(session.document(), page, session.base(), sources).ok()
    })
}

/// `command` with every target replaced by the item `base` holds for it, and
/// what was rebound as `(held, rebound)`. A run the checkpoint wrote as
/// several runs is edited as all of them (see [`split`]). A target that
/// cannot be told apart is left as it was, and the edit then fails
/// validation instead of landing on the wrong item. `None` where it might
/// not fail: a pending item left as it was goes by the name of its twin.
///
/// Looks are changed for the lines their runs lost on the way
/// ([`asking_for_no_lost_line`]), before a run becomes several: only the first
/// of them is where its line would be.
fn rebind_against(
    document: &Document,
    base: &LopdfDocument,
    twins: &Twins,
    command: Command,
) -> Option<(Command, Vec<(Item, Item)>)> {
    let mut content = page_reader(document, base);
    let (command, mut aliases) = rebind_targets(command, twins, &mut content)?;
    let command = asking_for_no_lost_line(command, document, base, &mut content);
    let command = split::spread_split_runs(command, &mut content, &mut aliases);
    Some((command, aliases))
}

/// `command` with each look in it asking for an underline or strike only where
/// it is new, or the run has it on `base`.
///
/// It says how the run looked before the queue was written. A wider word before
/// it may have pushed the run off its line since, and a look that keeps the line
/// would have the save draw another, with the first still on the page.
///
/// A run written as several is on no page under its name, which may be that of
/// another run by now: the first of them, where the run starts, tells for all.
fn asking_for_no_lost_line(
    command: Command,
    document: &Document,
    base: &LopdfDocument,
    content: &mut impl FnMut(PageId) -> Option<PageContent>,
) -> Command {
    match command {
        Command::Batch(children) => Command::Batch(
            (children.into_iter())
                .map(|child| asking_for_no_lost_line(child, document, base, content))
                .collect(),
        ),
        Command::RestyleTextRun { item, from, to } => {
            let runs = content(item.page).map_or(Vec::new(), |page| page.text_runs);
            let first = split::split_line(&runs, &item).map(|line| line[0].clone());
            let Some(written) = first.or_else(|| runs.contains(&item).then(|| item.clone())) else {
                return Command::RestyleTextRun { item, from, to };
            };
            let sources = ImportedSources::none();
            let now = crate::origin::text_run_look_of(document, base, sources, &written);
            let now = now.ok().flatten().map_or(from, |now| now.look);
            let lost_underline = from.underline && to.underline && !now.underline;
            let lost_strike = from.strike && to.strike && !now.strike;
            let without = |look: TextRunLook| TextRunLook {
                underline: look.underline && !lost_underline,
                strike: look.strike && !lost_strike,
                ..look
            };
            Command::RestyleTextRun {
                item,
                from: without(from),
                to: without(to),
            }
        }
        other => other,
    }
}

/// [`rebind_against`] the pages `content` reads, with the looks as they are:
/// `command` is what the queue already holds, or is made for that very page.
fn rebind_with(
    command: Command,
    twins: &Twins,
    mut content: impl FnMut(PageId) -> Option<PageContent>,
) -> Option<(Command, Vec<(Item, Item)>)> {
    let (command, mut aliases) = rebind_targets(command, twins, &mut content)?;
    let command = split::spread_split_runs(command, &mut content, &mut aliases);
    Some((command, aliases))
}

/// `command` naming its items as the pages `content` reads have them, a run
/// written as several still as the one it was.
fn rebind_targets(
    command: Command,
    twins: &Twins,
    content: &mut impl FnMut(PageId) -> Option<PageContent>,
) -> Option<(Command, Vec<(Item, Item)>)> {
    let mut aliases = Vec::new();
    let mut lost = false;
    let command = map_targets(command, &mut |held| {
        let rebound = match twins.tell(&held, content(held.page()).as_ref()) {
            Told::As(item) => item,
            Told::Alone => rebind_item(held.clone(), content),
            Told::Pushed => {
                lost = true;
                held.clone()
            }
            Told::Unknown => {
                // One of the file keeps its name, which may still tell it.
                lost |= pdf_edit::pending_log_index(held.id()).is_some()
                    || content(held.page()).is_some_and(|page| twins::is_ambiguous(&held, &page));
                rebind_item(held.clone(), content)
            }
        };
        if rebound != held {
            aliases.push((held, rebound.clone()));
        }
        rebound
    });
    (!lost).then_some((command, aliases))
}

/// The item the live base holds for `held`, found by what it shows and
/// where; `held` itself when there is not exactly one.
fn rebind_item(held: Item, content: &mut impl FnMut(PageId) -> Option<PageContent>) -> Item {
    let found = match &held {
        Item::Run(item) => content(item.page).and_then(|page| {
            nearest(
                &page.text_runs,
                item,
                |run| run.text == item.text,
                |run| run.bbox,
            )
            .map(Item::Run)
        }),
        Item::Image(item) => content(item.page).and_then(|page| {
            // An image a pending edit added is named by what that edit holds
            // — a paste by its clip's resource — and the write renames it
            // (`/VClip{n}`). Such an image is found by its box instead.
            // An inline image has no name at all, and a queued replacement
            // writes it as a new XObject: it too is found by its box.
            //
            // Only when nothing at its origin still has its source: an image
            // the write left as it was is that one, not a same-size
            // neighbour that would make the two ambiguous.
            let by_box = pdf_edit::pending_log_index(item.id).is_some()
                || item.source == pdf_document::ImageSource::Inline;
            // Found by its box, it must also keep its size: a different-size
            // image with its source at its origin is a neighbour, not it.
            let same_source = |image: &ImageItem| {
                image.source == item.source && (!by_box || same_size(image.bbox, item.bbox))
            };
            let exact = page
                .images
                .iter()
                .any(|image| same_source(image) && near(image.bbox, item.bbox));
            if exact || !by_box {
                nearest(&page.images, item, same_source, |image| image.bbox)
            } else {
                nearest(
                    &page.images,
                    item,
                    |image| same_size(image.bbox, item.bbox),
                    |image| image.bbox,
                )
            }
            .map(Item::Image)
        }),
        Item::Path(item) => content(item.page).and_then(|page| {
            let same = |path: &PathItem| path.paint == item.paint;
            // The rules of a table meet at its corners, so several of one
            // paint can start at one point: then the size tells them apart.
            let same_box = |path: &PathItem| same(path) && same_size(path.bbox, item.bbox);
            nearest(&page.paths, item, same, |path| path.bbox)
                .or_else(|| nearest(&page.paths, item, same_box, |path| path.bbox))
                .map(Item::Path)
        }),
    };
    found.unwrap_or(held)
}

/// `command` with every item it targets passed through `map`. A move of a
/// text run keeps its displacement from wherever the run is mapped to.
fn map_targets(command: Command, map: &mut dyn FnMut(Item) -> Item) -> Command {
    match command {
        Command::ReplaceTextRunContent { item, after } => Command::ReplaceTextRunContent {
            item: run(item, map),
            after,
        },
        Command::ReplaceTextRunWithInsertedFont { item, after } => {
            Command::ReplaceTextRunWithInsertedFont {
                item: run(item, map),
                after,
            }
        }
        Command::RemoveTextRun(item) => Command::RemoveTextRun(run(item, map)),
        Command::RestyleTextRun { item, from, to } => Command::RestyleTextRun {
            item: run(item, map),
            from,
            to,
        },
        Command::MoveTextRun { item, to } => {
            let held = item.bbox;
            let item = run(item, map);
            // A move is a displacement: keep it, from wherever the run
            // really starts.
            let to = Rect {
                x: to.x + item.bbox.x - held.x,
                y: to.y + item.bbox.y - held.y,
                width: item.bbox.width,
                height: item.bbox.height,
            };
            Command::MoveTextRun { item, to }
        }
        // The new line keeps its offset from the run it is styled after.
        Command::InsertTextRunLike { item, template } => {
            let held = template.bbox;
            let template = run(template, map);
            let bbox = Rect {
                x: item.bbox.x + template.bbox.x - held.x,
                y: item.bbox.y + template.bbox.y - held.y,
                ..item.bbox
            };
            Command::InsertTextRunLike {
                item: TextRun { bbox, ..item },
                template,
            }
        }
        Command::RemoveImage { item, source } => Command::RemoveImage {
            item: image(item, map),
            source,
        },
        Command::MoveImage { item, to } => Command::MoveImage {
            item: image(item, map),
            to,
        },
        Command::ResizeImage { item, to } => Command::ResizeImage {
            item: image(item, map),
            to,
        },
        Command::CropImage { item, crop } => Command::CropImage {
            item: image(item, map),
            crop,
        },
        Command::ReplaceImageSource { item, after } => Command::ReplaceImageSource {
            item: image(item, map),
            after,
        },
        Command::MovePath { item, to } => Command::MovePath {
            item: path(item, map),
            to,
        },
        Command::ResizePath { item, to } => Command::ResizePath {
            item: path(item, map),
            to,
        },
        Command::RemovePath(item) => Command::RemovePath(path(item, map)),
        Command::RestackContent {
            runs,
            images,
            paths,
            to,
        } => Command::RestackContent {
            runs: runs.into_iter().map(|item| run(item, map)).collect(),
            images: images.into_iter().map(|item| image(item, map)).collect(),
            paths: paths.into_iter().map(|item| path(item, map)).collect(),
            to,
        },
        // The matrix is of the page, which a checkpoint leaves where it was.
        Command::TransformContent { items, by } => Command::TransformContent {
            items: items
                .into_iter()
                .map(|item| match item {
                    TransformItem::Image(item) => TransformItem::Image(image(item, map)),
                    TransformItem::Path(item) => TransformItem::Path(path(item, map)),
                })
                .collect(),
            by,
        },
        Command::SetTextStyle {
            texts,
            family,
            size,
            fill,
            letter_spacing,
            arrange,
            boxes,
            word_spacings,
            lines,
        } => Command::SetTextStyle {
            texts: texts
                .into_iter()
                .map(|text| StyledText {
                    lines: (text.lines.into_iter())
                        .map(|line| line.into_iter().map(|item| run(item, map)).collect())
                        .collect(),
                    ..text
                })
                .collect(),
            family,
            size,
            fill,
            letter_spacing,
            arrange,
            boxes,
            word_spacings,
            lines,
        },
        Command::Batch(children) => Command::Batch(
            children
                .into_iter()
                .map(|child| map_targets(child, map))
                .collect(),
        ),
        other => {
            debug_assert!(!other.names_items(), "no targets for {other:?}");
            other
        }
    }
}

fn run(item: TextRun, map: &mut dyn FnMut(Item) -> Item) -> TextRun {
    match map(Item::Run(item.clone())) {
        Item::Run(mapped) => mapped,
        _ => item,
    }
}

fn image(item: ImageItem, map: &mut dyn FnMut(Item) -> Item) -> ImageItem {
    match map(Item::Image(item.clone())) {
        Item::Image(mapped) => mapped,
        _ => item,
    }
}

fn path(item: PathItem, map: &mut dyn FnMut(Item) -> Item) -> PathItem {
    match map(Item::Path(item.clone())) {
        Item::Path(mapped) => mapped,
        _ => item,
    }
}

enum Target<'a> {
    Run(&'a TextRun),
    Image(&'a ImageItem),
    Path(&'a PathItem),
}

impl Target<'_> {
    fn page(&self) -> PageId {
        match self {
            Target::Run(item) => item.page,
            Target::Image(item) => item.page,
            Target::Path(item) => item.page,
        }
    }
}

/// Every item `command` names. Empty for an edit that names none (an
/// insertion, a paste, a watermark), which has nothing to go stale.
fn targets(command: &Command) -> Vec<Target<'_>> {
    match command {
        Command::ReplaceTextRunContent { item, .. }
        | Command::ReplaceTextRunWithInsertedFont { item, .. }
        | Command::RemoveTextRun(item)
        | Command::MoveTextRun { item, .. }
        | Command::RestyleTextRun { item, .. } => vec![Target::Run(item)],
        // The run it is styled after; the run it adds is not in any base yet.
        Command::InsertTextRunLike { template, .. } => vec![Target::Run(template)],
        Command::RemoveImage { item, .. }
        | Command::MoveImage { item, .. }
        | Command::ResizeImage { item, .. }
        | Command::CropImage { item, .. }
        | Command::ReplaceImageSource { item, .. } => vec![Target::Image(item)],
        Command::MovePath { item, .. }
        | Command::ResizePath { item, .. }
        | Command::RemovePath(item) => vec![Target::Path(item)],
        Command::RestackContent {
            runs,
            images,
            paths,
            ..
        } => runs
            .iter()
            .map(Target::Run)
            .chain(images.iter().map(Target::Image))
            .chain(paths.iter().map(Target::Path))
            .collect(),
        Command::TransformContent { items, .. } => items
            .iter()
            .map(|item| match item {
                TransformItem::Image(item) => Target::Image(item),
                TransformItem::Path(item) => Target::Path(item),
            })
            .collect(),
        Command::SetTextStyle { texts, .. } => {
            let runs = texts.iter().flat_map(|text| text.runs());
            runs.map(Target::Run).collect()
        }
        Command::Batch(children) => children.iter().flat_map(targets).collect(),
        other => {
            debug_assert!(!other.names_items(), "no targets for {other:?}");
            Vec::new()
        }
    }
}

/// The runs among what `command` names.
pub(crate) fn runs_named(command: &Command) -> Vec<&TextRun> {
    let runs = targets(command)
        .into_iter()
        .filter_map(|target| match target {
            Target::Run(run) => Some(run),
            Target::Image(_) | Target::Path(_) => None,
        });
    runs.collect()
}

/// The one candidate `same` accepts whose origin is within
/// [`REBIND_TOLERANCE`] of `held`'s. `None` when there is none, or more than
/// one: two lookalikes at one spot are a guess this refuses to make.
fn nearest<T: Clone>(
    candidates: &[T],
    held: &T,
    same: impl Fn(&T) -> bool,
    bbox: impl Fn(&T) -> Rect,
) -> Option<T> {
    let origin = bbox(held);
    let mut close = candidates
        .iter()
        .filter(|candidate| same(candidate) && near(bbox(candidate), origin));
    match (close.next(), close.next()) {
        (Some(only), None) => Some(only.clone()),
        _ => None,
    }
}

/// Whether `rect` starts at `origin`, within [`REBIND_TOLERANCE`].
fn near(rect: Rect, origin: Rect) -> bool {
    (rect.x - origin.x).abs() <= REBIND_TOLERANCE && (rect.y - origin.y).abs() <= REBIND_TOLERANCE
}

/// Whether two boxes have the same size, within [`REBIND_TOLERANCE`].
fn same_size(a: Rect, b: Rect) -> bool {
    (a.width - b.width).abs() <= REBIND_TOLERANCE && (a.height - b.height).abs() <= REBIND_TOLERANCE
}

fn step_log(document: &mut Document, step: fn(&mut EditLog, &mut Document) -> bool) -> bool {
    let mut log = std::mem::take(&mut document.pending_edits);
    let stepped = step(&mut log, document);
    document.pending_edits = log;
    stepped
}

#[cfg(test)]
mod parked_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_document::ImageSource;

    /// An inline image a queued replacement wrote as an XObject is rebound
    /// to that XObject, found by its box: it has no name to follow.
    #[test]
    fn an_inline_image_is_rebound_to_the_xobject_its_replacement_wrote() {
        let mut fixture = gen_fixtures::content_edit::build_inline_image_page_document();
        let mut bytes = Vec::new();
        fixture.save_to(&mut bytes).expect("the fixture serializes");
        let (base, _) = pdf_manip::open_document_from_bytes(&bytes, None).expect("it opens");
        let mut document = document_from_lopdf(&base, None).expect("it reads");
        let inline = read_page_content_of(&document, PageId(0), &base, ImportedSources::none())
            .expect("the page reads")
            .images
            .remove(0);
        assert_eq!(inline.source, ImageSource::Inline);
        let replace = |item: ImageItem| Command::ReplaceImageSource {
            item,
            after: gen_fixtures::content_edit::replacement_image_png_bytes(),
        };
        crate::record_content_command(
            &mut document,
            &base,
            ImportedSources::none(),
            replace(inline.clone()),
        )
        .expect("the replacement records");
        let written = save_document(SaveInput {
            document: &document,
            base: &base,
            original_bytes: Some(&bytes),
            intent: SaveIntent::Default,
            signatures: SignatureAcknowledgement::Unacknowledged,
            imported_sources: ImportedSources::none(),
        })
        .expect("the queue writes");
        let (written, _) = pdf_manip::open_document_from_bytes(&written, None).expect("reopens");
        let reread = document_from_lopdf(&written, None).expect("it reads");

        let (rebound, aliases) = rebind_against(
            &reread,
            &written,
            &Twins::default(),
            replace(inline.clone()),
        )
        .expect("told apart");

        let Command::ReplaceImageSource { item, .. } = rebound else {
            unreachable!("rebinding keeps the command's kind");
        };
        assert!(matches!(item.source, ImageSource::Resource(_)), "{item:?}");
        assert_eq!(item.bbox, inline.bbox);
        assert_eq!(aliases.len(), 1);
    }

    /// A page painting an image XObject and then an inline (`BI … EI`) image
    /// of the same size at the same origin, (100, 600), 100x100 points.
    fn inline_image_over_a_same_size_xobject() -> LopdfDocument {
        xobject_then_inline_image(100)
    }

    /// A 100x100 image XObject at (100, 600), then an inline image `side`
    /// points square at the same origin.
    fn xobject_then_inline_image(side: u32) -> LopdfDocument {
        use lopdf::{dictionary, Object, Stream};

        let mut fixture = lopdf::Document::with_version("1.5");
        let pages_id = fixture.new_object_id();
        let xobject_id = fixture.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "Width" => 2,
                "Height" => 2, "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8,
            },
            vec![0, 255, 255, 0],
        ));
        let resources_id = fixture.add_object(dictionary! {
            "XObject" => dictionary! { "Im0" => xobject_id },
        });
        let mut content = b"q 100 0 0 100 100 600 cm /Im0 Do Q\n".to_vec();
        content.extend_from_slice(
            format!("q {side} 0 0 {side} 100 600 cm BI /W 2 /H 2 /CS /G /BPC 8 ID ").as_bytes(),
        );
        content.extend_from_slice(&[0, 255, 255, 0]);
        content.extend_from_slice(b" EI Q\n");
        let content_id = fixture.add_object(Stream::new(dictionary! {}, content));
        let page_id = fixture.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        });
        fixture.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1,
            }),
        );
        let catalog_id =
            fixture.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        fixture.trailer.set("Root", catalog_id);
        let mut bytes = Vec::new();
        fixture.save_to(&mut bytes).expect("the fixture serializes");
        pdf_manip::open_document_from_bytes(&bytes, None)
            .expect("it opens")
            .0
    }

    /// An inline image that is still inline after a rewrite is rebound to
    /// itself, even with a same-size XObject at the same origin: an exact
    /// source match outranks one found by its box, so the two are not
    /// ambiguous and the edit is not refused.
    #[test]
    fn an_inline_image_beside_a_same_size_xobject_is_rebound_to_itself() {
        let base = inline_image_over_a_same_size_xobject();
        let document = document_from_lopdf(&base, None).expect("it reads");
        let images = read_page_content_of(&document, PageId(0), &base, ImportedSources::none())
            .expect("the page reads")
            .images;
        assert_eq!(images.len(), 2, "{images:?}");
        assert!(matches!(images[0].source, ImageSource::Resource(_)));
        let inline = images[1].clone();
        assert_eq!(inline.source, ImageSource::Inline);
        assert!(same_size(images[0].bbox, inline.bbox));
        // What a caller held before the rewrite renumbered the page.
        let held = ImageItem {
            id: pdf_document::ContentItemId(inline.id.0 + 7),
            ..inline.clone()
        };

        let (rebound, aliases) = rebind_against(
            &document,
            &base,
            &Twins::default(),
            Command::MoveImage {
                item: held.clone(),
                to: held.bbox,
            },
        )
        .expect("told apart");

        let Command::MoveImage { item, .. } = rebound else {
            unreachable!("rebinding keeps the command's kind");
        };
        assert_eq!(item, inline);
        assert_eq!(aliases.len(), 1);
    }

    /// A held inline image that a rewrite turned into an XObject is not
    /// rebound to a different-size inline image that starts at its origin.
    #[test]
    fn an_inline_image_is_not_rebound_to_a_different_size_inline_neighbour() {
        let base = xobject_then_inline_image(50);
        let document = document_from_lopdf(&base, None).expect("it reads");
        let images = read_page_content_of(&document, PageId(0), &base, ImportedSources::none())
            .expect("the page reads")
            .images;
        assert_eq!(images.len(), 2, "{images:?}");
        let other = images[1].clone();
        assert_eq!(other.source, ImageSource::Inline);
        assert!(!same_size(images[0].bbox, other.bbox));
        // The held inline image was 100x100; only its XObject is left.
        let held = ImageItem {
            id: pdf_document::ContentItemId(other.id.0 + 7),
            source: ImageSource::Inline,
            ..images[0].clone()
        };

        let (rebound, _) = rebind_against(
            &document,
            &base,
            &Twins::default(),
            Command::MoveImage {
                item: held.clone(),
                to: held.bbox,
            },
        )
        .expect("told apart");

        let Command::MoveImage { item, .. } = rebound else {
            unreachable!("rebinding keeps the command's kind");
        };
        assert_ne!(item, other);
    }
}

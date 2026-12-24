//! The check at the queue: an edit that names a locked item is not recorded.
//!
//! `content_edit::command` asks here before it records anything, and so does
//! `content_edit::image` for the one edit it queues itself, a first
//! replacement of a picture. The controls are greyed and the commands say no
//! on their own; this is what holds if one of them does not.

use pdf_document::{Command, PageId, Restack, TransformItem};
use pdf_edit::Selection;

use super::{is_locked, keys_on, refusal, LINE_LOCKED};
use crate::app::content_edit::tracked::{Key, Kind};
use crate::app::i18n::tr;
use crate::app::state::DocumentSession;

/// Why `command` may not be recorded, when an item it changes is locked.
pub(crate) fn command_refusal(session: &DocumentSession, command: &Command) -> Option<String> {
    if !session.content_tracked.has_locks() {
        return None;
    }
    let mut changed = Selection::default();
    targets(command, &mut changed);
    // An item held from before a checkpoint is named as the live base has
    // it. Asked of the items alone: a command may carry a picture's bytes.
    let named = Command::RestackContent {
        runs: changed.runs,
        images: changed.images,
        paths: changed.paths,
        to: Restack::ToFront,
    };
    let mut changed = Selection::default();
    let named = match session.document_model.as_ref() {
        Some(document) => (session.content_checkpoints).dealias(&document.pending_edits, named),
        None => named,
    };
    targets(&named, &mut changed);
    refusal(session, &changed).or_else(|| line_refusal(session, command))
}

/// Why `command` may not be recorded, when it would draw a locked underline
/// or strikethrough again, or take it off, because that goes with a run it
/// names. Only a page with a locked shape is asked which: that reads it.
fn line_refusal(session: &DocumentSession, command: &Command) -> Option<String> {
    let page = content_page_of(command)?;
    let is_shape = |(kind, _): &Key| *kind == Kind::Path;
    if !keys_on(session, page).iter().any(is_shape) {
        return None;
    }
    let document = session.document_model.as_ref()?;
    let base = &session.save_backing.as_ref()?.base;
    let sources: Vec<_> = (session.imported_sources.iter())
        .map(|source| (source.id, &source.document))
        .collect();
    let sources = pdf_save::ImportedSources::new(&sources);
    let live = &document.pending_edits;
    let command = session.content_checkpoints.dealias(live, command.clone());
    let lines = pdf_save::lines_redrawn_by(document, base, sources, &command);
    let locked = lines.into_iter().any(|line| {
        let line = Selection {
            paths: vec![line],
            ..Selection::default()
        };
        is_locked(session, &line)
    });
    locked.then(|| tr(LINE_LOCKED))
}

/// The page of the first run `command` names, which is that of them all.
fn content_page_of(command: &Command) -> Option<PageId> {
    let mut changed = Selection::default();
    targets(command, &mut changed);
    changed.runs.first().map(|run| run.page)
}

/// Adds the items on a page that `command` changes: every command the core
/// has that names one.
fn targets(command: &Command, changed: &mut Selection) {
    match command {
        Command::ReplaceTextRunContent { item, .. }
        | Command::ReplaceTextRunWithInsertedFont { item, .. }
        | Command::RemoveTextRun(item)
        | Command::MoveTextRun { item, .. }
        | Command::RestyleTextRun { item, .. } => changed.runs.push(item.clone()),
        // A line added to a paragraph changes the paragraph.
        Command::InsertTextRunLike { template, .. } => changed.runs.push(template.clone()),
        Command::RemoveImage { item, .. }
        | Command::MoveImage { item, .. }
        | Command::ResizeImage { item, .. }
        | Command::CropImage { item, .. }
        | Command::ReplaceImageSource { item, .. } => changed.images.push(item.clone()),
        Command::MovePath { item, .. }
        | Command::ResizePath { item, .. }
        | Command::RemovePath(item)
        | Command::RestorePath(item) => changed.paths.push(item.clone()),
        Command::RestackContent {
            runs,
            images,
            paths,
            ..
        } => {
            changed.runs.extend_from_slice(runs);
            changed.images.extend_from_slice(images);
            changed.paths.extend_from_slice(paths);
        }
        Command::TransformContent { items, .. } => {
            for item in items {
                match item {
                    TransformItem::Image(item) => changed.images.push(item.clone()),
                    TransformItem::Path(item) => changed.paths.push(item.clone()),
                }
            }
        }
        Command::SetTextStyle { texts, .. } => {
            let runs = texts.iter().flat_map(|text| text.runs());
            changed.runs.extend(runs.cloned());
        }
        Command::Batch(commands) => {
            for command in commands {
                targets(command, changed);
            }
        }
        // New content, annotations, and what is done to a page or a document
        // as a whole.
        other => debug_assert!(!other.names_items(), "no targets for {other:?}"),
    }
}

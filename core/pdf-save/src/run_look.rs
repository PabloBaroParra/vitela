//! How a text run looks *now* — what a shell's bold / italic / underline
//! toggles show before the reader presses one.
//!
//! The file says how a run is painted ([`crate::text_run_look_of`]); the
//! pending queue may already hold a restyle of it that no save has written.
//! The toggles have to show that queued look, and whether a style can come
//! off depends on who put it there: one this session added folds back out of
//! the queue, one the file had needs the file's answer.

use pdf_document::{Command, Document, PageId, TextRun, TextRunLook};
use pdf_edit::RunLook;
use pdf_manip::LopdfDocument;

use crate::bridge::ImportedSources;
use crate::error::SaveError;
use crate::origin::{is_given_a_family, on_pending_page, text_run_look_of};
use crate::record::{targets, Target};

/// How `run` looks with every pending edit in place: its last queued
/// restyle (on its own or inside a batch) over the file's look, without an
/// underline or strike that was moved or deleted as the shape it is.
///
/// A run only a pending edit holds — an insertion, a paste — is in no file
/// yet: it reads plain, with every style removable. `None` when the run's
/// page has no content, or its look cannot be read at all.
pub fn pending_text_run_look_of(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    run: &TextRun,
) -> Result<Option<RunLook>, SaveError> {
    let file = match text_run_look_of(document, base, sources, run) {
        Ok(Some(file)) => file,
        // A pending run is not in the file, so reading it there fails or
        // finds nothing; that is expected, not an error.
        Ok(None) | Err(_) if pdf_edit::pending_log_index(run.id).is_some() => RunLook {
            look: TextRunLook::default(),
            can_remove_bold: true,
            can_remove_italic: true,
        },
        Ok(None) => return Ok(None),
        Err(error) => return Err(error),
    };
    // One in another family was read with the queue written, restyles and all,
    // unless that page did not tell which it is.
    let restyle = queued_restyle(document, run)
        .filter(|(_, to)| !is_given_a_family(document, run) || file.look != *to);
    let mut now = match restyle {
        // A style this session put on comes off by folding the restyle
        // back; one the file had needs the file's answer.
        Some((from, to)) => RunLook {
            look: to,
            can_remove_bold: !from.bold || file.can_remove_bold,
            can_remove_italic: !from.italic || file.can_remove_italic,
        },
        None => file,
    };
    // Otherwise its lines go where the run does.
    if pdf_edit::pending_log_index(run.id).is_none() && edits_a_shape(document, run.page) {
        let look = on_pending_page(document, run.page, base, sources, |mut page| {
            page.look_with_lines(run, now.look)
        })?;
        now.look = look.unwrap_or(now.look);
    }
    Ok(Some(now))
}

/// Whether the queue edits a shape of `page` on its own.
pub(crate) fn edits_a_shape(document: &Document, page: PageId) -> bool {
    let entries = document.pending_edits.entries().iter();
    let mut entries = entries.flat_map(|entry| match entry {
        Command::Batch(children) => children.as_slice(),
        single => std::slice::from_ref(single),
    });
    // A text style takes the lines of its runs along.
    entries.any(|entry| {
        !matches!(entry, Command::SetTextStyle { .. })
            && (targets(entry).iter())
                .any(|target| matches!(target, Target::Path(_, at) if *at == page))
    })
}

/// The look before and after the last restyle queued for `run`.
fn queued_restyle(document: &Document, run: &TextRun) -> Option<(TextRunLook, TextRunLook)> {
    document
        .pending_edits
        .entries()
        .iter()
        .rev()
        .flat_map(|entry| match entry {
            Command::Batch(children) => children.iter().rev().collect::<Vec<_>>(),
            single => vec![single],
        })
        .find_map(|command| match command {
            Command::RestyleTextRun { item, from, to }
                if item.id == run.id && item.page == run.page =>
            {
                Some((*from, *to))
            }
            _ => None,
        })
}

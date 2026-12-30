//! The format of one text given to another (#972): the bold, italic,
//! underline and strike of its runs and then their size, colour and letter
//! spacing, as one undo step.
//!
//! It is one entry of the queue, a batch of the restyles and a text style
//! after them ([`Command::is_text_format`]), and all of it is checked and
//! measured before any is recorded. Like a text style on its own
//! ([`super::transform`]) it says what to do from where the text is, so it is
//! never folded, and an edit of its runs goes after it.

use pdf_document::{Command, Document};
use pdf_manip::LopdfDocument;

use super::{
    append, blank_page, must_be_written_first, pushed, record_content_batch,
    record_content_command, save_first, targets, transform, RecordError,
};
use crate::bridge::ImportedSources;
use crate::content::validate_content_command_after_pending;
use crate::measured_text::{measured_format, pushes_a_line, Restyle};

/// Records `command`, a batch of a [`Command::RestyleTextRun`] for each run
/// that is given a look and a [`Command::SetTextStyle`] that names all the
/// runs, each as the reader sees them, as one step. Any other command is
/// recorded as it always is.
///
/// A part that changes nothing is left out, and one that is left alone is
/// recorded as it would be without the other; with nothing to change nothing
/// is recorded. All or nothing: a part that is refused leaves the queue as it
/// was.
pub fn record_text_format(
    document: &mut Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: Command,
) -> Result<(), RecordError> {
    let (restyles, style) = match parts(&command) {
        Some(parts) => parts,
        None if matches!(command, Command::Batch(_)) => {
            return record_content_batch(document, base, sources, command)
        }
        None => return record_content_command(document, base, sources, command),
    };
    let restyled: Vec<Command> = (restyles.iter())
        .filter(|(_, from, to)| from != to)
        .map(|(item, from, to)| Command::RestyleTextRun {
            item: item.clone(),
            from: *from,
            to: *to,
        })
        .collect();
    // One that cannot be asked about is refused below, with the reason.
    let pushes_lines = || {
        !matches!(
            pushes_a_line(document, base, sources, &restyles, &style),
            Ok(false)
        )
    };
    match (&restyled[..], changes_anything(&style)) {
        ([], false) => return Ok(()),
        ([], true) => return record_content_command(document, base, sources, style),
        // Lines that others push along need the text style, which draws them
        // where the runs are, though it asks for nothing.
        ([one], false) if !pushes_lines() => {
            return record_content_command(document, base, sources, one.clone())
        }
        (_, false) if !pushes_lines() => {
            return record_content_batch(document, base, sources, Command::Batch(restyled))
        }
        _ => {}
    }
    if must_be_written_first(document, base, sources, &command) {
        return Err(save_first());
    }
    blank_page::record(document, command, |document, command| {
        pushed::checked(document, base, sources, command, |document, command| {
            append_measured(document, base, sources, command)
        })
    })
}

fn append_measured(
    document: &mut Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    command: Command,
) -> Result<(), RecordError> {
    let Some((restyles, style)) = parts(&command) else {
        return record_content_batch(document, base, sources, command);
    };
    let measured = measured_format(document, base, sources, &restyles, &style);
    let checked = measured.and_then(|measured| {
        validate_content_command_after_pending(document, base, sources, &measured)?;
        Ok(measured)
    });
    match checked {
        Ok(measured) => append(document, measured),
        Err(error) => {
            let wanted = targets(&style);
            Err(transform::refused(document, &command, &wanted, error))
        }
    }
}

/// The restyles of `command` and its text style, when that is what it is.
pub(super) fn parts(command: &Command) -> Option<(Vec<Restyle>, Command)> {
    let Command::Batch(children) = command else {
        return None;
    };
    let (style, restyles) = children.split_last()?;
    if !matches!(style, Command::SetTextStyle { .. }) {
        return None;
    }
    let restyles = restyles.iter().map(|child| match child {
        Command::RestyleTextRun { item, from, to } => Some((item.clone(), *from, *to)),
        _ => None,
    });
    Some((restyles.collect::<Option<_>>()?, style.clone()))
}

pub(super) fn changes_anything(style: &Command) -> bool {
    matches!(
        style,
        Command::SetTextStyle { family, size, fill, letter_spacing, arrange, .. }
            if family.is_some()
                || size.is_some()
                || fill.is_some()
                || letter_spacing.is_some()
                || arrange.is_some()
    )
}

//! Bring forward, Send backward, Bring to front and Send to back for content
//! already on a page: what each would do to a selection, and doing it. The
//! Linux shell's `content_edit/restack` over the same core.
//!
//! Every rule is the core's:
//!
//! - **What is offered** is `pdf_save::restack_offer_of`, asked of the page as
//!   the reader sees it, pending edits and all: a direction that would change
//!   nothing, or an item that cannot be painted elsewhere, comes with its
//!   `pdf_edit::RestackRefusal`.
//! - **The change** is one `Command::RestackContent`, through
//!   `pdf_save::record_restack` and this session's checkpoints: one undo
//!   step, the items keeping their order among themselves.
//!
//! The items are told again after it by the ids the recorded command names
//! them by: a page read with a restack pending keeps the order, and the
//! ids, it had, and a checkpoint taken for it named them anew. Their place
//! would not do: things that overlap are what gets restacked.

use pdf_document::{Command, Restack};
use pdf_edit::{RestackOffer, RestackRefusal};
use pdf_save::{ImportedSources, RecordError};

use super::{ContentMembers, DocumentModel};
use crate::error::{EngineError, ErrorKind};

impl DocumentModel {
    /// What each of [`Restack::ALL`] would do to `members` of page
    /// `page_index`, every pending edit included. `None` when that cannot be
    /// told without recording it: [`Self::restack_content`] decides then.
    ///
    /// Refused with `TextExtractionDenied`, `PageIndexOutOfBounds`, or
    /// `UnsupportedOperation` for no members or an id the page does not hold
    /// now.
    pub fn restack_offer(
        &self,
        page_index: u32,
        members: &ContentMembers,
    ) -> Result<Option<RestackOffer>, EngineError> {
        self.ensure_text_extraction_allowed()?;
        let selection = self.selection_of(page_index, members)?;
        let sources = self.imported.pairs();
        Ok(pdf_save::restack_offer_of(
            &self.document,
            &self.base,
            ImportedSources::new(&sources),
            &selection,
        ))
    }

    /// Sends `members` of page `page_index` `to` another place in what the
    /// page paints over what, as one undo step, and answers what they are
    /// called after it, each kind in the order given.
    ///
    /// Refused, in this order: `EditNotPermitted` (or `UnsupportedOperation`
    /// for an encryption the rewrite could not keep) when the document's
    /// content cannot be edited; `TextExtractionDenied` when it cannot be
    /// read; `PageIndexOutOfBounds`; `UnsupportedOperation` for no members or
    /// an id the page does not hold now; `RestackRefused` as
    /// [`Self::restack_offer`] says beforehand; `SaveFirst` when only a save
    /// would tell an item with an unsaved edit from another.
    pub fn restack_content(
        &mut self,
        page_index: u32,
        members: &ContentMembers,
        to: Restack,
    ) -> Result<ContentMembers, EngineError> {
        pdf_save::ensure_content_editing(self.document.security.as_ref())?;
        self.ensure_text_extraction_allowed()?;
        let selection = self.selection_of(page_index, members)?;
        let command = Command::RestackContent {
            runs: selection.runs,
            images: selection.images,
            paths: selection.paths,
            to,
        };
        let shows = pdf_save::shows_in_session_preview(&command);
        let paints_in_place = command.is_content_edit();
        self.track_content_step(shows, paints_in_place, |model| {
            // What the core says of the restack itself, also when only the
            // try after a checkpoint got that far.
            let mut refused = None;
            pdf_save::checkpoint::record(model, command, |model, command| {
                let sources = model.imported.pairs();
                let sources = ImportedSources::new(&sources);
                pdf_save::record_restack(&mut model.document, &model.base, sources, command)
                    .inspect_err(|error| {
                        refused = pdf_save::restack_refusal(error).or(refused);
                    })
            })
            .map_err(|error| refusal(error, refused))
        })?;
        Ok(self.restacked().unwrap_or_else(|| members.clone()))
    }

    /// The items the restack just recorded names.
    fn restacked(&self) -> Option<ContentMembers> {
        let entry = self.document.pending_edits.entries().last()?;
        let Command::RestackContent {
            runs,
            images,
            paths,
            ..
        } = entry
        else {
            return None;
        };
        Some(ContentMembers {
            runs: runs.iter().map(|item| item.id.0).collect(),
            images: images.iter().map(|item| item.id.0).collect(),
            paths: paths.iter().map(|item| item.id.0).collect(),
        })
    }
}

fn refusal(error: RecordError, refused: Option<RestackRefusal>) -> EngineError {
    match (refused, error) {
        (Some(refused), _) => {
            EngineError::new(ErrorKind::RestackRefused(refused), refused.to_string())
        }
        (None, error @ RecordError::SaveFirst) => {
            EngineError::new(ErrorKind::SaveFirst, error.to_string())
        }
        (None, error) => error.into(),
    }
}

/// The word JavaScript knows a direction by.
pub fn restack_from_name(name: &str) -> Result<Restack, EngineError> {
    match name {
        "forward" => Ok(Restack::Forward),
        "backward" => Ok(Restack::Backward),
        "toFront" => Ok(Restack::ToFront),
        "toBack" => Ok(Restack::ToBack),
        other => Err(EngineError::new(
            ErrorKind::UnsupportedOperation,
            format!("there is no order called {other}"),
        )),
    }
}

#[cfg(test)]
mod tests;

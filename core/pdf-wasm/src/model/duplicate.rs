//! "Duplicate page": a copy of a run of pages right after it, as one undo
//! step.
//!
//! The route is the Linux shell's (`organize/shown_page.rs`). The model has
//! no copy command, and a save writes a page of the opened file once, so a
//! copy is an *imported* page: `ImportPages` of the same page out of a copy
//! of this very document, registered like the PDFs of Add PDFs
//! ([`copies`]). While nothing on any page is unsaved, a page of an added
//! PDF is imported again from that PDF, and a blank page is another blank
//! page; with something unsaved, they too come from the copy.
//!
//! **Unsaved edits.** Edits drawn on a page wait in the queue under the
//! original's id, so a copy taken from the file as opened would come without
//! them, and Linux asks for a save first. Here the copy is taken from what
//! that save would write: the session's own `save_document`, kept in memory
//! and parsed again. It is the bytes the reader would get, so a copy holds
//! what saving, reopening and duplicating would have given.
//!
//! The one session that cannot is a protected one
//! ([`ErrorKind::UnsavedPageEdits`]): its save is encrypted, and parsing it
//! back would need the passwords, which this model does not keep (the core's
//! own in-memory saves, `pdf_save::checkpoint`, leave those sessions out for
//! the same reason). A save alone does not help there, since it leaves the
//! queue as it is: the saved file has to be opened.
//!
//! **What a copy cannot have.** The graft refuses a page with a signature,
//! an XFA form or layers; asked here, before anything is recorded. What it
//! only leaves behind is reported ([`CopyNote`]), for the shell to say.

use pdf_document::{BlockSource, Command, Page, PageId, PageOrigin, Rotation};
use pdf_manip::{GraftWarning, LopdfDocument, ManipError};
use pdf_save::EditClass;

use super::DocumentModel;
use crate::error::{EngineError, ErrorKind};

mod copies;

pub(super) use copies::Copies;

/// Something the copies do not have exactly as the originals do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyNote {
    /// A link to another page does nothing in the copy, also when that page
    /// was duplicated with it: a save copies the pages in one by one.
    Links,
    /// The page's accessibility tags stay with the original.
    Tags,
    /// The form fields are fields of their own, renamed: two of one name
    /// would share a single value.
    Fields,
}

impl CopyNote {
    /// The word JavaScript knows it by.
    pub fn name(self) -> &'static str {
        match self {
            CopyNote::Links => "links",
            CopyNote::Tags => "tags",
            CopyNote::Fields => "fields",
        }
    }
}

impl DocumentModel {
    /// Puts a copy of the `count` pages starting at `from` right after them,
    /// in their order, as ONE undoable edit, and answers what the copies do
    /// not have, each once. Nothing is recorded when any step refuses.
    ///
    /// Refused as every page edit is (`pdf_save::check_edit`, asked first),
    /// then with `PageIndexOutOfBounds`, `UnsavedPageEdits` (a protected
    /// document with unsaved edits on its pages), and
    /// `UnsupportedOperation` for a page that cannot be copied.
    pub fn duplicate_pages(&mut self, from: u32, count: u32) -> Result<Vec<CopyNote>, EngineError> {
        // What `EditClass::of` says of the `ImportPages` built below.
        let class = EditClass {
            document_assembly: true,
            page_structure: true,
            ..EditClass::default()
        };
        pdf_save::check_edit(self.document.security.as_ref(), class)?;
        let end = from.saturating_add(count);
        let run = self
            .document
            .pages
            .get(from as usize..end as usize)
            .ok_or_else(|| EngineError::page_out_of_bounds(end.saturating_sub(1)))?
            .to_vec();
        if run.is_empty() {
            return Err(unsupported("there is no page to duplicate"));
        }

        let places = self.places_to_copy_from(&run)?;
        let notes = self.copy_notes(&run, &places, from)?;
        let origins = self.origins_of_copies(&run, &places)?;
        let turns = self.turns_shown(&run);
        let first = self
            .document
            .allocate_page_ids(run.len())
            .ok_or_else(|| unsupported("this document cannot hold any more pages"))?;
        let pages = run
            .into_iter()
            .zip(origins)
            .zip(turns)
            .zip(first.0..)
            .map(|(((page, origin), rotation), id)| Page {
                id: PageId(id),
                origin,
                rotation,
                ..page
            })
            .collect();
        self.record(Command::ImportPages {
            index: end as usize,
            pages,
        })?;
        self.forget_unused_copies();
        Ok(notes)
    }

    /// Where the copy of each page of `run` is taken from: `Some` position
    /// in the latest copy of this document, made here when one is needed,
    /// or `None` for a page that shows just what its origin holds.
    fn places_to_copy_from(&mut self, run: &[Page]) -> Result<Vec<Option<u32>>, EngineError> {
        let edits = self.unsaved_page_edits();
        if !edits.is_empty() && self.document.security.is_some() {
            return Err(EngineError::new(
                ErrorKind::UnsavedPageEdits,
                "this document is protected: save it and open the saved file, so the copy has \
                 its unsaved edits",
            ));
        }
        self.drop_a_stale_copy(&edits);
        let taken: Vec<&Page> = run
            .iter()
            .filter(|page| !self.shows_its_origin(page, edits.is_empty()))
            .collect();
        if taken.is_empty() {
            return Ok(vec![None; run.len()]);
        }
        let copy = self.copy_holding(&taken, edits)?;
        run.iter()
            .map(|page| {
                if !taken.iter().any(|taken| taken.id == page.id) {
                    return Ok(None);
                }
                // Never left to its origin: that would be a second copy of a
                // page a save writes once.
                copy.index_of(page.id)
                    .map(Some)
                    .ok_or_else(|| unsupported("the page could not be copied"))
            })
            .collect()
    }

    /// The origin each copy is imported by.
    fn origins_of_copies(
        &mut self,
        run: &[Page],
        places: &[Option<u32>],
    ) -> Result<Vec<PageOrigin>, EngineError> {
        run.iter()
            .zip(places)
            .map(|(page, place)| {
                Ok(match *place {
                    Some(page_index) => PageOrigin::Imported {
                        source: self.copy_source_for(BlockSource::from(page.origin))?,
                        page_index,
                    },
                    None => page.origin,
                })
            })
            .collect()
    }

    /// The turn each page of `run` is shown at. The model's own, except for a
    /// page of the opened file turned by its page tree alone: the model reads
    /// that one as upright, and a copy, which brings along what the page
    /// inherits, says it itself (`pdf_save::saved_rotation`).
    fn turns_shown(&self, run: &[Page]) -> Vec<Rotation> {
        let base_pages = self.base.as_lopdf().get_pages();
        run.iter()
            .map(|page| match page.origin {
                PageOrigin::Base { page_index } => {
                    base_pages
                        .get(&(page_index + 1))
                        .map_or(page.rotation, |&object| {
                            let degrees =
                                pdf_save::saved_rotation(&self.base, object, page.rotation, false);
                            Rotation::None.rotated_by(degrees as i32)
                        })
                }
                _ => page.rotation,
            })
            .collect()
    }

    /// The queued edits drawn on a page (content, annotations, form fields,
    /// watermarks), as Linux's `holds_unsaved_page_edits` tells them from
    /// those of the page list and the document's properties.
    fn unsaved_page_edits(&self) -> Vec<Command> {
        self.document
            .pending_edits
            .entries()
            .iter()
            .filter(|entry| {
                !entry.is_document_assembly_edit()
                    && !matches!(entry, Command::SetDocumentInfo { .. })
            })
            .cloned()
            .collect()
    }

    /// Asks the graft about each page a copy is taken from, `run` starting
    /// at position `from`: its refusal, or what it leaves behind.
    fn copy_notes(
        &self,
        run: &[Page],
        places: &[Option<u32>],
        from: u32,
    ) -> Result<Vec<CopyNote>, EngineError> {
        let mut notes = Vec::new();
        for ((page, place), position) in run.iter().zip(places).zip(from..) {
            let Some((document, page_index)) = self.copied_from(page, *place)? else {
                continue;
            };
            // One page at a time, as the save grafts them.
            let report = pdf_manip::graft_report(document, &[page_index as usize])
                .map_err(|error| cannot_copy(position, error))?;
            for warning in report.warnings() {
                match warning {
                    GraftWarning::LinkTargetNotImported { .. }
                    | GraftWarning::NamedDestinationDropped { .. } => {
                        note(&mut notes, CopyNote::Links)
                    }
                    GraftWarning::TaggedStructureNotImported { .. } => {
                        note(&mut notes, CopyNote::Tags)
                    }
                    // The bookmarks still point at the originals, and a
                    // signature elsewhere in the file is what the save asks
                    // about.
                    _ => {}
                }
            }
            if has_form_fields(document, page_index) {
                note(&mut notes, CopyNote::Fields);
            }
        }
        Ok(notes)
    }

    /// The PDF, and the page of it, that `page`'s copy is imported from;
    /// `None` for a blank page.
    fn copied_from(
        &self,
        page: &Page,
        place: Option<u32>,
    ) -> Result<Option<(&LopdfDocument, u32)>, EngineError> {
        if let Some(page_index) = place {
            return Ok(self.latest_copy().map(|document| (document, page_index)));
        }
        let PageOrigin::Imported { source, page_index } = page.origin else {
            return Ok(None);
        };
        self.imported
            .pairs()
            .into_iter()
            .find(|(id, _)| *id == source)
            .map(|(_, document)| Some((document, page_index)))
            .ok_or_else(|| unsupported("the PDF this page came from is gone"))
    }
}

fn note(notes: &mut Vec<CopyNote>, found: CopyNote) {
    if !notes.contains(&found) {
        notes.push(found);
    }
}

fn has_form_fields(document: &LopdfDocument, page_index: u32) -> bool {
    let document = document.as_lopdf();
    document
        .get_pages()
        .get(&(page_index + 1))
        .and_then(|page| document.get_page_annotations(*page).ok())
        .is_some_and(|annotations| {
            annotations.iter().any(|annotation| {
                annotation
                    .get(b"Subtype")
                    .and_then(|subtype| subtype.as_name())
                    .is_ok_and(|subtype| subtype == b"Widget")
            })
        })
}

/// The graft's refusal of the page at `position`, said of a copy (its own
/// words are about importing, and count pages from zero).
fn cannot_copy(position: u32, error: ManipError) -> EngineError {
    let page = position + 1;
    match error {
        ManipError::SourceHasSignature(_) => unsupported(format!(
            "page {page} carries a digital signature, which a copy of the page could not keep"
        )),
        ManipError::SourceHasXfaForm(_) => unsupported(format!(
            "page {page} belongs to an XFA form, which cannot be copied"
        )),
        ManipError::SourceHasOptionalContent(_) => {
            unsupported(format!("page {page} has layers, which cannot be copied"))
        }
        ManipError::SourceHasFormFields(_) => unsupported(format!(
            "page {page} has a form field that cannot be copied"
        )),
        other => other.into(),
    }
}

fn unsupported(message: impl Into<String>) -> EngineError {
    EngineError::new(ErrorKind::UnsupportedOperation, message)
}

#[cfg(test)]
mod tests;

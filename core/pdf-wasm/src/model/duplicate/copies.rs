//! The copies of this document that duplicated pages are taken from: which
//! one holds the pages as they are now, under which source ids it is
//! registered, and which of them nothing needs any more.
//!
//! One parsed copy serves every duplicate until something on a page changes.
//! It is registered once per PDF its pages were first from, so that a copy of
//! an added PDF's page and one of the opened document's stay two blocks, each
//! under its own name ([`Copies::original_of`]).

use std::sync::Arc;

use pdf_document::{BlockSource, Command, ImportedDocumentId, Page, PageId};
use pdf_manip::{LopdfDocument, OpenCredentials};

use super::{unsupported, DocumentModel};
use crate::error::EngineError;

/// Every copy of this document its pages were duplicated from.
#[derive(Default)]
pub(in crate::model) struct Copies {
    /// The PDF each registered copy's pages were first from.
    originals: Vec<(ImportedDocumentId, BlockSource)>,
    /// The copy made last, reused while it shows the pages as they are.
    latest: Option<Snapshot>,
}

/// This document as it was at one moment, parsed.
pub(super) struct Snapshot {
    /// The base it was taken over (`DocumentModel::content_base_generation`).
    generation: u64,
    /// The unsaved page edits it holds.
    edits: Vec<Command>,
    /// The page at each of its positions.
    order: Vec<PageId>,
    document: Arc<LopdfDocument>,
    /// The ids it is registered under, by the PDF the pages are from.
    ids: Vec<(BlockSource, ImportedDocumentId)>,
}

impl Snapshot {
    pub(super) fn index_of(&self, page: PageId) -> Option<u32> {
        let index = self.order.iter().position(|id| *id == page)?;
        u32::try_from(index).ok()
    }
}

impl Copies {
    /// The PDF a block's pages are from: `source` itself, or what it is a
    /// copy of.
    pub(in crate::model) fn original_of(&self, source: BlockSource) -> BlockSource {
        match source {
            BlockSource::Imported(id) => self
                .originals
                .iter()
                .find(|(copy, _)| *copy == id)
                .map_or(source, |(_, original)| *original),
            BlockSource::Base | BlockSource::Blank => source,
        }
    }

    /// Whether pages of `source` are as the latest copy holds them.
    fn is_latest(&self, source: ImportedDocumentId) -> bool {
        self.latest
            .as_ref()
            .is_some_and(|latest| latest.ids.iter().any(|(_, id)| *id == source))
    }
}

impl DocumentModel {
    /// Whether `page` shows just what its origin holds, so a copy can name
    /// the same origin: an added or blank page while nothing on any page is
    /// unsaved, or a page out of the latest copy. Asked after
    /// [`Self::drop_a_stale_copy`].
    pub(super) fn shows_its_origin(&self, page: &Page, all_saved: bool) -> bool {
        match BlockSource::from(page.origin) {
            // A save writes a page of the opened file only once.
            BlockSource::Base => false,
            BlockSource::Blank => all_saved,
            BlockSource::Imported(source) => all_saved || self.copies.is_latest(source),
        }
    }

    /// Lets go of the latest copy when something on a page changed since it
    /// was made.
    pub(super) fn drop_a_stale_copy(&mut self, edits: &[Command]) {
        let generation = self.content_base_generation();
        self.copies
            .latest
            .take_if(|latest| latest.generation != generation || latest.edits != edits);
    }

    /// The copy of this document that holds every page of `taken` as it is
    /// now, made when the latest does not.
    pub(super) fn copy_holding(
        &mut self,
        taken: &[&Page],
        edits: Vec<Command>,
    ) -> Result<&Snapshot, EngineError> {
        let holds = |latest: &Snapshot| taken.iter().all(|page| latest.index_of(page.id).is_some());
        let latest = match self.copies.latest.take().filter(holds) {
            Some(latest) => latest,
            None => self.copy_of_this_document(edits)?,
        };
        Ok(self.copies.latest.insert(latest))
    }

    pub(super) fn latest_copy(&self) -> Option<&LopdfDocument> {
        self.copies
            .latest
            .as_ref()
            .map(|latest| latest.document.as_ref())
    }

    /// This document as a source to copy from: the opened file itself while
    /// `edits` is empty, and what a save would write now otherwise.
    fn copy_of_this_document(&self, edits: Vec<Command>) -> Result<Snapshot, EngineError> {
        let (document, order) = if edits.is_empty() {
            // The opened file's pages are numbered as they stand in it
            // (`pdf_save::document_from_lopdf`).
            let pages = u32::try_from(self.base.page_count())
                .map_err(|_| unsupported("this document has too many pages"))?;
            (self.base.clone(), (0..pages).map(PageId).collect())
        } else {
            // Not a file the reader keeps, so nothing to warn about: the
            // real save still asks before it breaks a signature.
            let bytes = self.save_to_bytes(true)?;
            let (document, _) = pdf_manip::open_document_with_credentials_from_bytes(
                &bytes,
                &OpenCredentials::NoPassword,
            )?;
            let order = self.document.pages.iter().map(|page| page.id).collect();
            (document, order)
        };
        Ok(Snapshot {
            generation: self.content_base_generation(),
            edits,
            order,
            document: Arc::new(document),
            ids: Vec::new(),
        })
    }

    /// The id to import a page that is from `origin` by, out of the latest
    /// copy, which is registered under it the first time.
    pub(super) fn copy_source_for(
        &mut self,
        origin: BlockSource,
    ) -> Result<ImportedDocumentId, EngineError> {
        let original = self.copies.original_of(origin);
        let latest = self
            .copies
            .latest
            .as_mut()
            .ok_or_else(|| unsupported("the page could not be copied"))?;
        if let Some((_, id)) = latest.ids.iter().find(|(from, _)| *from == original) {
            return Ok(*id);
        }
        let id = self.imported.register_own_pages(latest.document.clone())?;
        latest.ids.push((original, id));
        self.copies.originals.push((id, original));
        Ok(id)
    }

    /// Lets go of every copy but the latest that no page and no undo or redo
    /// step names, so edits and duplicates taken back do not pile up whole
    /// copies of the document. A queue parked ahead of a checkpoint may name
    /// one too: while there is one, everything is kept.
    pub(super) fn forget_unused_copies(&mut self) {
        if self.checkpoints.log_ahead().is_some() {
            return;
        }
        let unused: Vec<_> = self
            .copies
            .originals
            .iter()
            .map(|(id, _)| *id)
            .filter(|&id| {
                !self.copies.is_latest(id)
                    && !self.document.pending_edits.names_imported_source(id)
                    && !self
                        .document
                        .pages
                        .iter()
                        .any(|page| BlockSource::from(page.origin) == BlockSource::Imported(id))
            })
            .collect();
        for id in &unused {
            self.imported.forget(*id);
        }
        self.copies.originals.retain(|(id, _)| !unused.contains(id));
    }
}

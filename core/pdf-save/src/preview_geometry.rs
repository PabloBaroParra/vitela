//! Every page's drawn geometry for a reopened preview, without loading every
//! page.
//!
//! A shell that reopens [`crate::save_preview`]'s bytes needs each page's
//! size and turn before it can lay the pages out. pdfium reports a page's
//! turn only for a *loaded* page, and loading one parses its content stream:
//! on a 1600-page document that is most of every preview refresh, paid after
//! each retyped run. The sizes alone come without a load
//! (`PdfiumRenderer::page_sizes`), and the model the bytes were written from
//! already records how each page is turned — so [`preview_page_geometry`]
//! reads the sizes and takes the turns from the model.
//!
//! Only where the model's turn is certainly the one pdfium will report,
//! though ([`preview_page_turns`]). The model reads a page's own `/Rotate`
//! as an integer and keeps it only when it is a whole quarter turn; pdfium
//! also inherits one from the page tree, resolves an indirect one, reads a
//! real number and truncates any other value to a quarter turn. Every page
//! where those could differ is loaded and read from pdfium, exactly as
//! before, so the result is always what `PdfiumRenderer::page_geometry`
//! would have returned.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;

use lopdf::{Object, ObjectId};
use pdf_document::{Document, ImportedDocumentId, PageOrigin, Rotation};
use pdf_manip::LopdfDocument;
use pdf_render::{
    DocumentHandle, PageGeometry, PageRotation, PdfiumRenderer, Priority, RenderError,
};

use crate::bridge::ImportedSources;

/// The turn pdfium will report for each page of the bytes
/// [`crate::save_preview`] writes for `document`, in model order — `None`
/// for a page whose turn the model cannot vouch for, which must be read from
/// pdfium instead.
///
/// The model's turn is the one pdfium reports when the page's `/Rotate`, as
/// the save writes it, is a direct integer that is a whole quarter turn, or
/// absent with nothing above the page to inherit one from:
///
/// - **No `/Rotate` anywhere in the base's page tree above a page.** One
///   there reaches every page under it that does not override it — base
///   pages the model reads as upright, and pages a save inserts or grafts
///   under that node. Any such entry gives up on the whole document.
/// - **A base page's own `/Rotate`** is absent or a direct integer multiple
///   of 90. A turn made in the session is written as the old value plus the
///   model's delta, so it stays a quarter turn the model agrees with.
/// - **An imported page** satisfies the same in its source, and its source
///   has no `/Rotate` above it either (a graft copies an inherited one onto
///   the page).
/// - **A blank page** is written with no `/Rotate` and then turned to the
///   model's value.
pub fn preview_page_turns(
    document: &Document,
    base: &LopdfDocument,
    imported_sources: ImportedSources<'_, '_>,
) -> Vec<Option<PageRotation>> {
    let base = base.as_lopdf();
    let base_pages = base.get_pages();
    if tree_may_turn_pages(base, &base_pages) {
        return vec![None; document.pages.len()];
    }
    let mut sources = SourcePages::default();
    document
        .pages
        .iter()
        .map(|page| {
            let vouched = match page.origin {
                PageOrigin::Base { page_index } => base_pages
                    .get(&(page_index + 1))
                    .is_some_and(|&page_id| own_turn_is_plain(base, page_id)),
                PageOrigin::Imported { source, page_index } => {
                    sources.vouches_for(imported_sources, source, page_index)
                }
                PageOrigin::Blank => true,
            };
            vouched.then_some(page_rotation(page.rotation))
        })
        .collect()
}

/// Every page's geometry in the pdfium document `handle` — the reopened
/// bytes [`crate::save_preview`] wrote for `document` from `base` and
/// `imported_sources` — identical to what `renderer.page_geometry` returns,
/// but loading only the pages whose turn the model cannot vouch for (see
/// [`preview_page_turns`]).
///
/// The sizes come from `page_sizes`, which reports them already turned, the
/// way `page_geometry` does. The pages left to pdfium are read in one job per
/// contiguous run, all queued before the first is waited on. When the model
/// can vouch for no page, or pdfium does not hold the model's page count,
/// this is `page_geometry` itself.
///
/// # Errors
///
/// What `page_sizes` or `page_geometry` would return — an unknown document,
/// or a page pdfium could not load among the pages it had to load.
pub fn preview_page_geometry(
    renderer: &PdfiumRenderer,
    handle: DocumentHandle,
    document: &Document,
    base: &LopdfDocument,
    imported_sources: ImportedSources<'_, '_>,
    priority: Priority,
) -> Result<Vec<PageGeometry>, RenderError> {
    let read_every_page = || renderer.page_geometry(handle, priority).wait();
    let turns = preview_page_turns(document, base, imported_sources);
    if turns.iter().all(Option::is_none) {
        return read_every_page();
    }
    let sizes = renderer.page_sizes(handle, priority).wait()?;
    if sizes.len() != turns.len() {
        // Not the model's pages: nothing to pair the turns with. The caller
        // refuses a reopen like this on its own page count.
        return read_every_page();
    }
    let mut geometry: Vec<Option<PageGeometry>> = sizes
        .into_iter()
        .zip(&turns)
        .map(|((width_pt, height_pt), turn)| {
            turn.map(|rotation| PageGeometry {
                width_pt,
                height_pt,
                rotation,
            })
        })
        .collect();
    let reads: Vec<_> = unvouched_runs(&turns)
        .into_iter()
        .map(|pages| {
            let job = renderer.page_geometry_pages(handle, pages.clone(), priority);
            (pages, job)
        })
        .collect();
    let mut reads = reads.into_iter();
    while let Some((pages, job)) = reads.next() {
        let answer = job.wait().and_then(|answered| {
            for (page_index, page) in pages.zip(answered) {
                geometry[page_index as usize] = Some(page?);
            }
            Ok(())
        });
        if let Err(error) = answer {
            // Dropping a job does not stop it: cancel the reads still queued
            // so they do not keep loading pages at this priority.
            for (_, job) in reads {
                job.cancel();
            }
            return Err(error);
        }
    }
    match geometry.into_iter().collect::<Option<Vec<_>>>() {
        Some(geometry) => Ok(geometry),
        // pdfium answered for fewer pages than it counted — let the read
        // that loads them all say what is wrong.
        None => read_every_page(),
    }
}

/// The contiguous runs of page indices in `turns` that hold `None`.
fn unvouched_runs(turns: &[Option<PageRotation>]) -> Vec<Range<u32>> {
    let mut runs: Vec<Range<u32>> = Vec::new();
    for (page_index, turn) in (0u32..).zip(turns) {
        if turn.is_some() {
            continue;
        }
        match runs.last_mut() {
            Some(run) if run.end == page_index => run.end += 1,
            _ => runs.push(page_index..page_index + 1),
        }
    }
    runs
}

/// Whether a `/Rotate` above any page of `document` — on a node of the page
/// tree, where pdfium would inherit it — could turn a page, or a page a save
/// puts under one of those nodes. Walks every page's `/Parent` chain and the
/// catalog's root; a chain this cannot follow counts as one that could.
fn tree_may_turn_pages(document: &lopdf::Document, pages: &BTreeMap<u32, ObjectId>) -> bool {
    let root = document
        .catalog()
        .ok()
        .and_then(|catalog| catalog.get(b"Pages").ok())
        .and_then(|pages| pages.as_reference().ok());
    let Some(root) = root else {
        return true;
    };
    let mut checked = HashSet::new();
    if node_turns(document, root) {
        return true;
    }
    checked.insert(root);
    pages
        .values()
        .any(|&page_id| ancestors_may_turn(document, page_id, &mut checked))
}

/// Whether anything up `page_id`'s `/Parent` chain carries a `/Rotate`,
/// skipping the nodes in `checked` (each already found to carry none) and
/// adding the ones this finds clean.
fn ancestors_may_turn(
    document: &lopdf::Document,
    page_id: ObjectId,
    checked: &mut HashSet<ObjectId>,
) -> bool {
    let mut current = page_id;
    loop {
        let Ok(dict) = document.get_dictionary(current) else {
            return true;
        };
        let parent = match dict.get(b"Parent") {
            Err(_) => return false,
            Ok(Object::Reference(parent)) => *parent,
            // A direct or malformed `/Parent` that pdfium may still read.
            Ok(_) => return true,
        };
        if !checked.insert(parent) {
            return false;
        }
        if node_turns(document, parent) {
            return true;
        }
        current = parent;
    }
}

/// Whether the page-tree node `node_id` carries a `/Rotate`, or cannot be
/// read to tell.
fn node_turns(document: &lopdf::Document, node_id: ObjectId) -> bool {
    document
        .get_dictionary(node_id)
        .map_or(true, |node| node.has(b"Rotate"))
}

/// Whether page `page_id`'s own `/Rotate` is one pdfium and the model read
/// alike: absent, or a direct integer multiple of 90 (pdfium normalizes
/// `-90` and `450` the way `Rotation::rotated_by` does).
fn own_turn_is_plain(document: &lopdf::Document, page_id: ObjectId) -> bool {
    let Ok(page) = document.get_dictionary(page_id) else {
        return false;
    };
    match page.get(b"Rotate") {
        Err(_) => true,
        Ok(Object::Integer(degrees)) => degrees % 90 == 0 && i32::try_from(*degrees).is_ok(),
        Ok(_) => false,
    }
}

/// Each imported source's page list and whether its page tree carries a
/// `/Rotate`, read once per source.
#[derive(Default)]
struct SourcePages {
    sources: HashMap<ImportedDocumentId, Option<BTreeMap<u32, ObjectId>>>,
}

impl SourcePages {
    /// Whether the model's turn for page `page_index` of `source` is the
    /// one its grafted copy will carry.
    fn vouches_for(
        &mut self,
        imported_sources: ImportedSources<'_, '_>,
        source: ImportedDocumentId,
        page_index: u32,
    ) -> bool {
        let Some(document) = imported_sources.get(source).map(LopdfDocument::as_lopdf) else {
            return false;
        };
        let pages = self.sources.entry(source).or_insert_with(|| {
            let pages = document.get_pages();
            (!tree_may_turn_pages(document, &pages)).then_some(pages)
        });
        pages
            .as_ref()
            .and_then(|pages| pages.get(&(page_index + 1)))
            .is_some_and(|&page_id| own_turn_is_plain(document, page_id))
    }
}

fn page_rotation(rotation: Rotation) -> PageRotation {
    match rotation {
        Rotation::None => PageRotation::None,
        Rotation::Clockwise90 => PageRotation::Clockwise90,
        Rotation::Clockwise180 => PageRotation::Clockwise180,
        Rotation::Clockwise270 => PageRotation::Clockwise270,
    }
}

#[cfg(test)]
mod tests {
    use super::unvouched_runs;
    use pdf_render::PageRotation;

    #[test]
    fn the_pages_left_to_pdfium_are_read_in_contiguous_runs() {
        let known = Some(PageRotation::None);

        assert_eq!(
            unvouched_runs(&[None, None, known, None, known, known, None]),
            [0..2, 3..4, 6..7]
        );
        assert!(unvouched_runs(&[known, known]).is_empty());
    }
}

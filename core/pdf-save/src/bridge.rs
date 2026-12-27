//! Bridge between `pdf_document::Document` and `pdf_manip::LopdfDocument`
//! (T-032a — mandatory verify-checkpoint gate, see `verify-report` obs 2268
//! CRITICAL finding).
//!
//! Before this module existed, **no conversion existed in either direction**
//! between the pure in-memory `Document` model (the one `EditLog`/undo-redo
//! operate on) and the real lopdf-backed document `pdf-manip` reads/writes.
//! Concretely: `pdf_manip::open_document` returned a `LopdfDocument`, never a
//! populated `Document`; and `Command::RotatePage`/`InsertPage`/`RemovePage`
//! only mutated `Document.pages` in memory, with no path back to the real
//! lopdf object graph. This module closes that gap with two halves:
//!
//! - **Population-on-open** ([`populate_document`] / [`document_from_lopdf`]):
//!   given a just-opened (or just-created) `LopdfDocument`, build a `Document`
//!   whose `pages` reflect the real page count, size, orientation, and
//!   `/Rotate` value — not an empty/default `Document`.
//! - **Replay-on-save** ([`replay_page_ops`], plus [`has_structural_page_changes`]
//!   and [`rotation_changes`] for the incremental-writer's narrower needs):
//!   given the *original* populated pages (re-derived by calling
//!   [`populate_document`] again on the base document — population is a pure
//!   function, so no extra state needs to be threaded through the caller) and
//!   the document's *current* `pages` (after `EditLog` commands have been
//!   applied in memory), reconcile the two into a real `LopdfDocument` by
//!   replaying the net effect via `pdf-manip`'s existing, already-tested
//!   rotate/delete/insert functions.
//!
//! ## Replay mechanism: final-state reconciliation, not command-by-command replay
//!
//! `EditLog` entries are **not** replayed one-by-one against the lopdf
//! document. Instead, replay operates on `Document.pages`' current
//! (fully-reduced) state, diffed against the original population. This is a
//! deliberate design decision (documented here per the verify-report's
//! SUGGESTION to record the replay mechanism explicitly):
//!
//! - `Document.pages` already **is** the fully-reduced state after every
//!   `RotatePage`/`InsertPage`/`RemovePage` command has been applied via
//!   `EditLog::apply` — nobody needs to replay undone history, only the
//!   current state matters for a save.
//! - Command-by-command replay would additionally require tracking how each
//!   command's `PageId`-relative position maps onto shifting lopdf page
//!   numbers as earlier commands in the same batch are replayed — final-state
//!   diffing sidesteps that entirely by operating once, at save time, on the
//!   before/after page lists.
//! - The diff algorithm: (1) delete removed pages in one `delete_pages` call
//!   (page numbers relative to the *original* document, matching
//!   `pdf-manip`'s own contract); (2) reorder survivors via `reorder_pages`
//!   when their relative order in `current` differs from the base order
//!   (deletion preserves base order, so this is the only step that can move
//!   survivors); (3) apply rotation deltas to surviving pages using their
//!   post-reorder page numbers (resolved through stable `ObjectId`s, so the
//!   lookup is order-independent); (4) walk the *current* page list
//!   left-to-right, inserting any page absent from the original set at its
//!   position in that walk. Because step 2 leaves survivors in exactly
//!   `current`'s relative order, a single left-to-right greedy insert
//!   reconstructs the exact target order — the standard list-merge property
//!   (kept elements' relative order is invariant; new elements are threaded
//!   in at their target position).
//!
//! ## Structural vs. non-structural changes, and the two save paths
//!
//! Per `design.md`'s Save Pipeline, the **incremental-update writer** is only
//! valid for non-structural changes (annotations, page rotation — a single
//! dict-field mutation) — it cannot express page insertion/removal/reorder,
//! which change the page tree's `/Kids`/`/Count` and are exactly the
//! "structural ops" `design.md` reserves for the **full-rewrite writer**.
//! [`has_structural_page_changes`] is the single predicate [`crate::strategy`]
//! uses to pick between them; [`rotation_changes`] is the narrower helper the
//! incremental writer uses when no structural change is present.

use std::collections::{HashMap, HashSet};

use lopdf::{Object, ObjectId};
use pdf_document::{
    Document, ImportedDocumentId, Orientation, Page, PageId, PageOrigin, PageSize, Rotation,
};
use pdf_manip::LopdfDocument;

use crate::error::SaveError;

/// The imported PDFs a save is allowed to materialize pages from.
///
/// A page whose origin is [`PageOrigin::Imported`] names its source by
/// [`ImportedDocumentId`] and nothing else — `pdf_document` is a pure model
/// with no I/O dependencies, so it cannot hold the bytes those pages actually
/// come from. Something has to carry them across the boundary at save time,
/// and this is it: the session that imported a PDF keeps it, and hands it back
/// here when the document is written.
///
/// Empty ([`ImportedSources::none`]) is the right answer for every save of a
/// document that never imported anything, which is most of them — a save that
/// meets an imported page with no matching source is refused rather than
/// guessed at, before a single object is written.
///
/// A slice rather than a map: a document has a handful of imported sources,
/// not thousands, and a borrowed slice lets a caller build one on the stack
/// without owning a collection just to describe "none".
///
/// Two lifetimes, not one: `'s` is how long the slice itself lives, `'d` how
/// long the documents it points at do. They are genuinely independent — a
/// caller commonly builds the slice as a local from state it borrows for far
/// longer — and conflating them would shorten every resolved document to the
/// life of a temporary registry, forcing callers to keep scaffolding alive
/// around a reference that never needed it.
#[derive(Debug, Clone, Copy, Default)]
pub struct ImportedSources<'s, 'd> {
    sources: &'s [(ImportedDocumentId, &'d LopdfDocument)],
}

impl<'s, 'd> ImportedSources<'s, 'd> {
    /// The registry for a save with no imported pages to materialize.
    pub fn none() -> Self {
        Self::default()
    }

    /// A registry over `sources`. Construction does not reject a repeated
    /// id — [`replay_page_ops`] does, before grafting a single page, so a
    /// duplicate is a save-time error rather than [`get`](Self::get) silently
    /// resolving the second source under the first source's id.
    pub fn new(sources: &'s [(ImportedDocumentId, &'d LopdfDocument)]) -> Self {
        Self { sources }
    }

    /// The document `id` names, or `None` when this save was not given it.
    pub fn get(&self, id: ImportedDocumentId) -> Option<&'d LopdfDocument> {
        self.sources
            .iter()
            .find(|(source, _)| *source == id)
            .map(|(_, document)| *document)
    }

    /// Every source as lent, in order.
    pub(crate) fn pairs(&self) -> &'s [(ImportedDocumentId, &'d LopdfDocument)] {
        self.sources
    }

    /// Whether any imported PDF was decrypted on load.
    pub(crate) fn any_encrypted(&self) -> bool {
        self.sources
            .iter()
            .any(|(_, document)| document.as_lopdf().encryption_state.is_some())
    }

    /// Whether the same [`ImportedDocumentId`] names more than one entry.
    fn has_duplicate_ids(&self) -> bool {
        let mut seen = HashSet::new();
        !self.sources.iter().all(|(id, _)| seen.insert(*id))
    }
}

/// Numeric clockwise degrees for a `Rotation` value. `Rotation` is not
/// `#[non_exhaustive]` (unlike most of `pdf_document`'s enums), so this match
/// is safe to keep exhaustive.
pub(crate) fn rotation_degrees(rotation: Rotation) -> i32 {
    match rotation {
        Rotation::None => 0,
        Rotation::Clockwise90 => 90,
        Rotation::Clockwise180 => 180,
        Rotation::Clockwise270 => 270,
    }
}

fn number(object: &Object) -> Result<f64, SaveError> {
    match object {
        Object::Integer(i) => Ok(*i as f64),
        Object::Real(r) => Ok(*r as f64),
        _ => Err(SaveError::InvalidSaveRequest(
            "MediaBox entry is not a number",
        )),
    }
}

/// Resolves `object_id`'s effective `/MediaBox`, walking up `/Parent` when
/// the page itself doesn't set one (inherited page-tree attribute, PDF
/// 32000-1:2008 §7.7.3.4). Falls back to US Letter if truly unresolvable —
/// a defensive default, not expected to trigger on well-formed PDFs.
fn media_box_dimensions(
    doc: &lopdf::Document,
    object_id: ObjectId,
) -> Result<(f64, f64), SaveError> {
    let mut current_id = object_id;
    for _ in 0..32 {
        let dict = doc.get_dictionary(current_id)?;
        if let Ok(array) = dict.get(b"MediaBox").and_then(|o| o.as_array()) {
            if array.len() == 4 {
                let x0 = number(&array[0])?;
                let y0 = number(&array[1])?;
                let x1 = number(&array[2])?;
                let y1 = number(&array[3])?;
                return Ok(((x1 - x0).abs(), (y1 - y0).abs()));
            }
        }
        match dict.get(b"Parent").and_then(|o| o.as_reference()) {
            Ok(parent_id) => current_id = parent_id,
            Err(_) => break,
        }
    }
    Ok(PageSize::Letter.dimensions_pt())
}

fn close(a: f64, b: f64) -> bool {
    const TOLERANCE_PT: f64 = 1.0;
    (a - b).abs() <= TOLERANCE_PT
}

/// Maps raw point dimensions back onto a named `PageSize` preset when they
/// match a standard size (within a 1pt tolerance for float round-trip noise),
/// else falls back to `Custom`.
fn page_size_from_dimensions(width: f64, height: f64) -> PageSize {
    let (a4_w, a4_h) = PageSize::A4.dimensions_pt();
    let (letter_w, letter_h) = PageSize::Letter.dimensions_pt();

    if close(width, a4_w) && close(height, a4_h) {
        PageSize::A4
    } else if close(width, letter_w) && close(height, letter_h) {
        PageSize::Letter
    } else if close(width, a4_h) && close(height, a4_w) {
        PageSize::A4
    } else if close(width, letter_h) && close(height, letter_w) {
        PageSize::Letter
    } else {
        PageSize::Custom {
            width_pt: width,
            height_pt: height,
        }
    }
}

/// Population-on-open: builds the `Vec<Page>` for a `pdf_document::Document`
/// from a real `LopdfDocument`'s actual pages (size/orientation/rotation),
/// assigning each page a `PageId` equal to its 0-indexed position in lopdf's
/// own page-number order. This assignment is a load-bearing convention: the
/// rest of this module (and `replay_page_ops`) depends on `PageId`s from a
/// fresh population always matching that same 0-indexed order.
pub fn populate_document(lopdf: &LopdfDocument) -> Result<Vec<Page>, SaveError> {
    let raw = lopdf.as_lopdf();
    let pages_map = raw.get_pages();

    pages_map
        .values()
        .enumerate()
        .map(|(index, &object_id)| {
            let (width, height) = media_box_dimensions(raw, object_id)?;
            let orientation = if width > height {
                Orientation::Landscape
            } else {
                Orientation::Portrait
            };
            let size = page_size_from_dimensions(width, height);
            let rotate_degrees = raw
                .get_dictionary(object_id)?
                .get(b"Rotate")
                .and_then(|o| o.as_i64())
                .unwrap_or(0) as i32;
            let rotation = Rotation::None.rotated_by(rotate_degrees);

            Ok(Page::base(
                PageId(index as u32),
                index as u32,
                size,
                orientation,
                rotation,
            ))
        })
        .collect()
}

/// Builds a fully populated `Document` from a just-opened (or just-created)
/// `LopdfDocument` — the population-on-open half of T-032a. `pending_edits`
/// and `audit_log` start empty. `annotations` starts with the file's
/// comment threads, lifted so they can be edited (`crate::file_comments`);
/// every other existing `/Annots` entry stays opaque to the editing model and
/// is preserved by [`page_annotation_objects`] when new annotations are
/// saved.
pub fn document_from_lopdf(
    lopdf: &LopdfDocument,
    security: Option<pdf_document::SecurityContext>,
) -> Result<Document, SaveError> {
    let mut form_fields = pdf_document::FormFieldSet::new();
    for field in pdf_form::read_form_fields(lopdf.as_lopdf()) {
        form_fields.insert(field);
    }

    // `with_pages`, not a struct literal: this is where a document is born,
    // and the one moment its page-id counter can be seeded correctly —
    // `populate_document` hands out `PageId(0..n)` and nothing has been
    // deleted yet, so "highest id in the model" and "highest id ever minted"
    // are the same number here and nowhere later.
    let mut document = Document::with_pages(populate_document(lopdf)?);
    document.form_fields = form_fields;
    document.security = security;
    // The file's comment threads, editable from here on (comments panel
    // spec §5.2); see `crate::file_comments`.
    crate::file_comments::lift(lopdf, &mut document);
    Ok(document)
}

/// Builds model pages for every page in an imported PDF, preserving the
/// source document and source-page identity while numbering them from
/// `first_page_id` upwards.
///
/// `first_page_id` must come from the document the pages are destined for —
/// `Document::allocate_page_ids` when the caller holds it, or
/// `Document::next_page_id` when it does not (a shell that opens source PDFs
/// on a worker thread), in which case applying the resulting
/// `Command::ImportPages` is what spends the run. Never a number the caller
/// derived from the pages it can see: a deleted page's id is still owned by
/// the base PDF, and reusing it makes the session unsaveable.
///
/// A page the source's page tree turns carries that turn here, unlike a base
/// page ([`populate_document`] reads only a page's own `/Rotate`): the graft
/// writes what a page inherits onto the page, and the replay then turns it to
/// what the model says, so a model that said "upright" would undo it.
pub fn imported_pages_from_lopdf(
    lopdf: &LopdfDocument,
    source: ImportedDocumentId,
    first_page_id: PageId,
) -> Result<Vec<Page>, SaveError> {
    let raw = lopdf.as_lopdf();
    populate_document(lopdf)?
        .into_iter()
        .zip(raw.get_pages().into_values())
        .enumerate()
        .map(|(index, (page, object_id))| {
            let offset = u32::try_from(index)
                .map_err(|_| SaveError::InvalidSaveRequest("imported PDF has too many pages"))?;
            let id = first_page_id
                .0
                .checked_add(offset)
                .ok_or(SaveError::InvalidSaveRequest("page id space is exhausted"))?;
            let rotation = if raw.get_dictionary(object_id)?.has(b"Rotate") {
                page.rotation
            } else {
                Rotation::None.rotated_by(pdf_edit::page_rotation(raw, object_id) as i32)
            };
            Ok(Page::imported(
                PageId(id),
                source,
                index as u32,
                page.size,
                page.orientation,
                rotation,
            ))
        })
        .collect()
}

/// Reads a page's text runs and images, on demand (T-157).
///
/// Deliberately **not** part of [`document_from_lopdf`]. Population-on-open
/// walks every page dictionary already; interpreting every page's content
/// stream on top of that would be paid by every session, and most sessions
/// never open content-edit mode at all (Batch 21 decision 2). So `Document`
/// gains no `page_content` field and this is a separate call a shell makes
/// when the user actually asks for it.
///
/// The ids in the result are positions in a parse of *these* bytes. After a
/// save the document has been rewritten, so a shell must read again rather
/// than reuse them — which is the same save-reopen-rerender cycle content
/// editing needs anyway (decision 6).
pub fn read_page_content(
    lopdf: &LopdfDocument,
    page: PageId,
) -> Result<pdf_document::PageContent, SaveError> {
    pdf_edit::read_page_content(lopdf.as_lopdf(), page).map_err(Into::into)
}

/// Returns every page's existing `/Annots` array entries without attempting to
/// model their subtype. Retaining the raw objects lets a save append new
/// annotations without deleting annotations created by another PDF editor.
///
/// `page_objects` is the identity map for the document being read — the one
/// [`replay_page_ops`] hands back for a materialized document, or
/// [`page_object_ids`] for a base that no page op has touched. It is a
/// parameter rather than a positional walk because an imported page's
/// `PageId` was never a position in anything: reading the base and keying by
/// index leaves an imported page with no entry, and a save that then adds an
/// annotation to it would overwrite the `/Annots` the graft brought along
/// instead of appending to it.
///
/// A malformed `/Annots` entry is rejected rather than replaced, because
/// preserving document data takes precedence over making a best-effort save.
pub fn page_annotation_objects(
    lopdf: &LopdfDocument,
    page_objects: &HashMap<PageId, ObjectId>,
) -> Result<HashMap<PageId, Vec<Object>>, SaveError> {
    collect_page_annotation_objects(lopdf, page_objects, false)
}

/// [`page_annotation_objects`] for a preview, which never failed over a
/// page's `/Annots`: a page whose `/Annots` is not an array is left out —
/// and so is never rewritten — instead of failing the whole snapshot. A real
/// save keeps refusing it.
pub(crate) fn preview_page_annotation_objects(
    lopdf: &LopdfDocument,
    page_objects: &HashMap<PageId, ObjectId>,
) -> Result<HashMap<PageId, Vec<Object>>, SaveError> {
    collect_page_annotation_objects(lopdf, page_objects, true)
}

fn collect_page_annotation_objects(
    lopdf: &LopdfDocument,
    page_objects: &HashMap<PageId, ObjectId>,
    skip_malformed: bool,
) -> Result<HashMap<PageId, Vec<Object>>, SaveError> {
    let raw = lopdf.as_lopdf();
    let mut annotations = HashMap::new();

    for (&page_id, &object_id) in page_objects {
        let page = raw.get_dictionary(object_id)?;
        let Ok(annots) = page.get(b"Annots") else {
            continue;
        };
        let entries = match resolve_object(raw, annots).map(Object::as_array) {
            Ok(Ok(entries)) => entries,
            _ if skip_malformed => continue,
            Ok(Err(_)) => {
                return Err(SaveError::InvalidSaveRequest(
                    "page /Annots entry is not an array",
                ))
            }
            Err(error) => return Err(error),
        };
        annotations.insert(page_id, entries.clone());
    }

    Ok(annotations)
}

fn resolve_object<'a>(
    document: &'a lopdf::Document,
    object: &'a Object,
) -> Result<&'a Object, SaveError> {
    let mut current = object;
    for _ in 0..32 {
        match current {
            Object::Reference(id) => current = document.get_object(*id)?,
            _ => return Ok(current),
        }
    }
    Err(SaveError::InvalidSaveRequest(
        "page /Annots reference chain is too deep",
    ))
}

/// `true` if `current` differs from `original` in page count, page identity,
/// or page order — i.e. an `InsertPage`/`RemovePage` (or a future reorder
/// command) is present, which only the full-rewrite writer can express.
/// `false` means at most rotation changed, which the incremental writer can
/// handle via [`rotation_changes`].
pub fn has_structural_page_changes(original: &[Page], current: &[Page]) -> bool {
    if original.len() != current.len() {
        return true;
    }
    original
        .iter()
        .map(|page| (page.id, page.origin))
        .ne(current.iter().map(|page| (page.id, page.origin)))
}

/// For a non-structural edit set (see [`has_structural_page_changes`]),
/// returns every page whose rotation changed, as `(PageId, target rotation)`
/// pairs — used by the incremental writer, which mutates each surviving
/// page's `/Rotate` in place rather than reconciling the whole page tree.
pub fn rotation_changes(original: &[Page], current: &[Page]) -> Vec<(PageId, Rotation)> {
    current
        .iter()
        .filter_map(|current_page| {
            let original_page = original.iter().find(|p| p.id == current_page.id)?;
            if original_page.rotation != current_page.rotation {
                Some((current_page.id, current_page.rotation))
            } else {
                None
            }
        })
        .collect()
}

/// Replay-on-save (structural path): reconciles `base` (the `LopdfDocument`
/// `original` was populated from) against `current` — the document's
/// present-day `pages` after `EditLog` commands were applied — by replaying
/// deletions, then survivor reorders, then rotations, then insertions via
/// `pdf-manip`'s existing functions. See module docs for the algorithm and
/// why this diffs final-state rather than replaying individual commands.
///
/// Used by the full-rewrite writer (T-033); the incremental writer (T-032)
/// only reaches this when [`has_structural_page_changes`] is `true`, in which
/// case `crate::strategy` selects full-rewrite instead of calling this from
/// the incremental path at all.
pub fn replay_page_ops(
    base: &LopdfDocument,
    original: &[Page],
    current: &[Page],
    sources: ImportedSources<'_, '_>,
) -> Result<ReplayOutcome, SaveError> {
    let base_pages = base.as_lopdf().get_pages();
    if original.len() != base_pages.len() {
        return Err(SaveError::InvalidSaveRequest(
            "original_pages does not match base document's page count — \
             populate_document(base) must be re-derived immediately before replay",
        ));
    }
    // Checked up front, not when a lookup is reached: a duplicate id would
    // otherwise let `sources.get` silently resolve a later source's pages
    // under an earlier source's id instead of failing loudly.
    if sources.has_duplicate_ids() {
        return Err(SaveError::InvalidSaveRequest(
            "imported sources registry names the same source twice",
        ));
    }
    // Checked up front, not when the insertion is reached: a save that
    // cannot materialize one of its pages must write nothing at all rather
    // than stop halfway with the earlier pages already grafted in.
    if current.iter().any(|page| {
        matches!(page.origin, PageOrigin::Imported { source, .. } if sources.get(source).is_none())
    }) {
        return Err(SaveError::InvalidSaveRequest(
            "imported page names a source this save was not given",
        ));
    }
    let original_origins: HashMap<PageId, PageOrigin> =
        original.iter().map(|page| (page.id, page.origin)).collect();
    if current.iter().any(|page| {
        original_origins
            .get(&page.id)
            .is_some_and(|origin| *origin != page.origin)
    }) {
        return Err(SaveError::InvalidSaveRequest(
            "page origin changed for an existing PageId",
        ));
    }

    // Step 1: deletions (single batched call, page numbers relative to `base`).
    let current_ids: HashSet<PageId> = current.iter().map(|p| p.id).collect();
    let removed_numbers: Vec<u32> = base_pages
        .keys()
        .copied()
        .filter(|&page_number| !current_ids.contains(&PageId(page_number - 1)))
        .collect();

    let mut working = if removed_numbers.is_empty() {
        base.clone()
    } else {
        pdf_manip::delete_pages(base, &removed_numbers)?
    };
    let mut graft_warnings = Vec::new();

    // Every survivor's page number in `working`, keyed by the id
    // `populate_document` gave it (0-indexed by base page number).
    //
    // Counted, never looked up by object id: `pdf_manip::delete_pages` calls
    // `renumber_objects`, so once a page has been removed a base `ObjectId`
    // names nothing in `working` at all. What survives a deletion is the
    // *order* — the kept pages stay in base order — so a survivor's
    // post-deletion page number is its 1-based position among the base pages
    // that were kept. Resolving these through `base`'s object ids instead
    // silently found nothing after a deletion, which skipped both the reorder
    // and the rotations below.
    let post_deletion_numbers: HashMap<PageId, u32> = base_pages
        .keys()
        .map(|&page_number| PageId(page_number - 1))
        .filter(|id| current_ids.contains(id))
        .enumerate()
        .map(|(index, id)| (id, index as u32 + 1))
        .collect();

    // Step 2: reorder survivors to match their relative order in `current`.
    // Deletion preserves base order, and the insertion walk below relies on
    // survivors already occupying `current`'s relative order — without this
    // step, a pure reorder would silently never reach the lopdf document.
    let survivor_target_order: Vec<u32> = current
        .iter()
        .filter_map(|page| post_deletion_numbers.get(&page.id))
        .copied()
        .collect();
    if survivor_target_order
        .windows(2)
        .any(|pair| pair[0] > pair[1])
    {
        working = pdf_manip::reorder_pages(&working, &survivor_target_order)?;
    }

    // Step 3: rotations on survivors, using post-reorder page numbers.
    //
    // After step 2 `working` holds exactly the survivors, in `current`'s
    // order — whether it reordered them or found them already in it — so a
    // survivor's page number is its 1-based position among the pages of
    // `current` that came from the base.
    let mut survivor_number = 0;
    for current_page in current {
        if !post_deletion_numbers.contains_key(&current_page.id) {
            continue; // brand-new page, handled in step 4
        }
        survivor_number += 1;
        let original_page = original
            .iter()
            .find(|p| p.id == current_page.id)
            .expect("a kept page's id must be present in `original`");
        if original_page.rotation != current_page.rotation {
            let delta =
                rotation_degrees(current_page.rotation) - rotation_degrees(original_page.rotation);
            working = pdf_manip::rotate_page(&working, survivor_number, delta)?;
        }
    }

    // Step 4: insertions — walk `current` left-to-right; survivors already
    // occupy the right relative order in `working` (step 2 guarantees it), so
    // inserting each new page at its walk index reconstructs the exact target
    // order.
    for (position, current_page) in current.iter().enumerate() {
        if post_deletion_numbers.contains_key(&current_page.id) {
            continue; // survivor, already placed
        }
        match current_page.origin {
            PageOrigin::Blank => {
                working = pdf_manip::insert_blank_page(
                    &working,
                    position,
                    current_page.size,
                    current_page.orientation,
                )?;
            }
            PageOrigin::Imported { source, page_index } => {
                let document = sources
                    .get(source)
                    .expect("the guard above refused every source this save was not given");
                let outcome =
                    pdf_manip::graft_pages(&working, position, document, &[page_index as usize])?;
                graft_warnings.extend(outcome.report.warnings().iter().cloned());
                working = outcome.document;
            }
            PageOrigin::Base { .. } => {
                return Err(SaveError::InvalidSaveRequest(
                    "base page has no matching page in the opened document",
                ));
            }
        }
        // `rotate_page` applies a *delta*, and a grafted page arrives with the
        // source's own `/Rotate` already on it (a blank one arrives at zero).
        // The model's rotation is absolute, so close the gap rather than add
        // to it — adding would turn an imported page that was already at 90
        // and is modelled at 90 into 180.
        let delta = rotation_degrees(current_page.rotation)
            - page_rotation_degrees(&working, (position + 1) as u32);
        if delta != 0 {
            working = pdf_manip::rotate_page(&working, (position + 1) as u32, delta)?;
        }
    }

    // Resolved here, where the invariant it rests on is established: every
    // step above rebuilt `working` so that its page order is exactly
    // `current`'s. A caller re-deriving the map later would be trusting that
    // same invariant from a distance, with no way to tell whether the
    // document it holds is the one replay produced.
    let page_objects = page_object_ids(&working, current)?;

    Ok(ReplayOutcome {
        document: working,
        page_objects,
        graft_warnings,
    })
}

/// What a materialized save has to hand back: the rebuilt document, and the
/// map from every model `PageId` to the page object that now carries it.
///
/// The map is not a convenience. After replay a `PageId` and a position have
/// nothing to do with each other — a deleted page shifts everything after it,
/// an imported one arrives with an id past every base page's — so annotations,
/// content edits and form widgets can only find their page through this.
#[derive(Debug, Clone)]
pub struct ReplayOutcome {
    /// The document as the model describes it: deletions, reorders,
    /// rotations and insertions all applied.
    pub document: LopdfDocument,
    /// `PageId` to the page object in [`Self::document`].
    pub page_objects: HashMap<PageId, ObjectId>,
    /// Consequences discovered only while grafting against the destination,
    /// notably form-field name collisions.
    pub graft_warnings: Vec<pdf_manip::GraftWarning>,
}

/// The `/Rotate` a 1-indexed page currently carries, or `0` when it has none
/// and nothing in its `/Parent` chain supplies one.
///
/// Only ever compared against a model rotation, so an unreadable page reports
/// zero rather than failing the whole save: the worst outcome is a rotation
/// applied as if from square, which is what the old blank-page-only path did
/// unconditionally.
fn page_rotation_degrees(document: &LopdfDocument, page_number: u32) -> i32 {
    let lopdf = document.as_lopdf();
    lopdf
        .get_pages()
        .get(&page_number)
        .and_then(|&page_id| lopdf.get_dictionary(page_id).ok())
        .and_then(|dict| dict.get(b"Rotate").ok())
        .and_then(|value| value.as_i64().ok())
        .map(|degrees| (degrees as i32).rem_euclid(360))
        .unwrap_or(0)
}

/// Maps `pages`' stable ids to the corresponding page objects in `lopdf`.
///
/// The caller supplies the current model order because a full rewrite may have
/// reordered or inserted pages; using the lopdf page index as the model id
/// would otherwise attach annotations to the wrong page.
pub fn page_object_ids(
    lopdf: &LopdfDocument,
    pages: &[Page],
) -> Result<HashMap<PageId, ObjectId>, SaveError> {
    let objects: Vec<ObjectId> = lopdf.as_lopdf().get_pages().into_values().collect();
    if objects.len() != pages.len() {
        return Err(SaveError::InvalidSaveRequest(
            "current pages do not match the saved PDF page count",
        ));
    }

    Ok(pages
        .iter()
        .zip(objects)
        .map(|(page, object_id)| (page.id, object_id))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests here assert on the rebuilt document; the identity map
    /// `replay_page_ops` returns alongside it has its own tests below.
    fn replay(
        base: &LopdfDocument,
        original: &[Page],
        current: &[Page],
        sources: ImportedSources<'_, '_>,
    ) -> Result<LopdfDocument, SaveError> {
        replay_page_ops(base, original, current, sources).map(|outcome| outcome.document)
    }

    fn labeled_pdf(labels: &[&str]) -> lopdf::Document {
        use lopdf::content::{Content, Operation};
        use lopdf::{dictionary, Stream};

        let mut doc = lopdf::Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let mut kid_ids = Vec::with_capacity(labels.len());
        for label in labels {
            let content = Content {
                operations: vec![Operation::new("Tj", vec![Object::string_literal(*label)])],
            };
            let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "Contents" => content_id,
                "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            });
            kid_ids.push(page_id);
        }
        let pages = dictionary! {
            "Type" => "Pages",
            "Kids" => kid_ids.iter().map(|&id| Object::Reference(id)).collect::<Vec<_>>(),
            "Count" => kid_ids.len() as i64,
        };
        doc.objects.insert(pages_id, Object::Dictionary(pages));
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        doc.trailer.set("Root", catalog_id);
        doc
    }

    fn label_of(doc: &LopdfDocument, page_number: u32) -> String {
        let page_id = *doc.as_lopdf().get_pages().get(&page_number).unwrap();
        let content = doc.as_lopdf().get_and_decode_page_content(page_id).unwrap();
        let op = &content.operations[0];
        match &op.operands[0] {
            Object::String(bytes, _) => String::from_utf8_lossy(bytes).to_string(),
            _ => panic!("expected string operand"),
        }
    }

    #[test]
    fn populate_document_assigns_sequential_zero_indexed_ids() {
        let lopdf = LopdfDocument::from_lopdf(labeled_pdf(&["P1", "P2", "P3"]));
        let pages = populate_document(&lopdf).expect("populate should succeed");
        assert_eq!(pages.len(), 3);
        assert_eq!(pages[0].id, PageId(0));
        assert_eq!(pages[1].id, PageId(1));
        assert_eq!(pages[2].id, PageId(2));
    }

    #[test]
    fn populate_document_records_base_page_indexes() {
        let lopdf = LopdfDocument::from_lopdf(labeled_pdf(&["P1", "P2"]));

        let pages = populate_document(&lopdf).expect("populate should succeed");

        assert_eq!(pages[0].origin, PageOrigin::Base { page_index: 0 });
        assert_eq!(pages[1].origin, PageOrigin::Base { page_index: 1 });
    }

    #[test]
    fn populate_document_reads_real_media_box_and_orientation() {
        let lopdf = LopdfDocument::from_lopdf(labeled_pdf(&["only"]));
        let pages = populate_document(&lopdf).expect("populate should succeed");
        assert_eq!(pages[0].size, PageSize::Letter);
        assert_eq!(pages[0].orientation, Orientation::Portrait);
        assert_eq!(pages[0].rotation, Rotation::None);
    }

    #[test]
    fn populate_document_reads_existing_rotate_entry() {
        let mut doc = labeled_pdf(&["only"]);
        let page_id = *doc.get_pages().get(&1).unwrap();
        doc.get_dictionary_mut(page_id).unwrap().set("Rotate", 90);
        let lopdf = LopdfDocument::from_lopdf(doc);

        let pages = populate_document(&lopdf).expect("populate should succeed");
        assert_eq!(pages[0].rotation, Rotation::Clockwise90);
    }

    #[test]
    fn document_from_lopdf_starts_with_empty_annotations_and_edit_log() {
        let lopdf = LopdfDocument::from_lopdf(labeled_pdf(&["P1"]));
        let document = document_from_lopdf(&lopdf, None).expect("bridge should succeed");
        assert_eq!(document.pages.len(), 1);
        assert!(document.annotations.is_empty());
        assert!(!document.pending_edits.can_undo());
        assert!(document.security.is_none());
    }

    #[test]
    fn imported_pages_keep_layout_and_receive_sequential_session_ids() {
        let mut raw = labeled_pdf(&["P1", "P2"]);
        let second = *raw.get_pages().get(&2).unwrap();
        raw.get_dictionary_mut(second).unwrap().set("Rotate", 90);
        let source = LopdfDocument::from_lopdf(raw);

        let pages = imported_pages_from_lopdf(&source, ImportedDocumentId(9), PageId(40))
            .expect("imported model pages should build");

        assert_eq!(
            pages.iter().map(|page| page.id).collect::<Vec<_>>(),
            vec![PageId(40), PageId(41)]
        );
        assert_eq!(
            pages.iter().map(|page| page.origin).collect::<Vec<_>>(),
            vec![
                PageOrigin::Imported {
                    source: ImportedDocumentId(9),
                    page_index: 0
                },
                PageOrigin::Imported {
                    source: ImportedDocumentId(9),
                    page_index: 1
                },
            ]
        );
        assert_eq!(pages[1].rotation, Rotation::Clockwise90);
    }

    /// Pages whose `/Rotate` stands on the page tree's root, the first with
    /// one of its own.
    fn turned_by_its_page_tree() -> LopdfDocument {
        let mut raw = labeled_pdf(&["P1", "P2"]);
        let first = raw.get_pages()[&1];
        let root = raw
            .get_dictionary(first)
            .and_then(|page| page.get(b"Parent"))
            .and_then(|parent| parent.as_reference())
            .unwrap();
        raw.get_dictionary_mut(root).unwrap().set("Rotate", 90);
        raw.get_dictionary_mut(first).unwrap().set("Rotate", 180);
        LopdfDocument::from_lopdf(raw)
    }

    #[test]
    fn an_imported_page_keeps_the_turn_it_inherits() {
        let source = turned_by_its_page_tree();
        let id = ImportedDocumentId(1);
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["base"]));
        let original = populate_document(&base).unwrap();
        let mut current = original.clone();
        current.extend(imported_pages_from_lopdf(&source, id, PageId(1)).unwrap());
        assert_eq!(current[1].rotation, Rotation::Clockwise180);
        assert_eq!(current[2].rotation, Rotation::Clockwise90);
        // Turned once more in the session, over what it inherits.
        let mut turned = current[2].clone();
        turned.id = PageId(3);
        turned.rotation = turned.rotation.rotated_by(90);
        current.push(turned);

        let sources = [(id, &source)];
        let saved =
            replay_page_ops(&base, &original, &current, ImportedSources::new(&sources)).unwrap();

        let saved = saved.document.as_lopdf();
        let turns: Vec<_> = saved
            .get_pages()
            .into_values()
            .map(|page| pdf_edit::page_rotation(saved, page))
            .collect();
        assert_eq!(turns, [0, 180, 90, 180]);
    }

    #[test]
    fn has_structural_page_changes_false_for_rotation_only() {
        let original = vec![Page::blank(PageId(0), PageSize::A4, Orientation::Portrait)];
        let mut current = original.clone();
        current[0].rotation = Rotation::Clockwise90;
        assert!(!has_structural_page_changes(&original, &current));
    }

    #[test]
    fn has_structural_page_changes_true_on_count_change() {
        let original = vec![Page::blank(PageId(0), PageSize::A4, Orientation::Portrait)];
        let current = vec![
            Page::blank(PageId(0), PageSize::A4, Orientation::Portrait),
            Page::blank(PageId(1), PageSize::A4, Orientation::Portrait),
        ];
        assert!(has_structural_page_changes(&original, &current));
    }

    #[test]
    fn has_structural_page_changes_true_on_reorder() {
        let original = vec![
            Page::blank(PageId(0), PageSize::A4, Orientation::Portrait),
            Page::blank(PageId(1), PageSize::A4, Orientation::Portrait),
        ];
        let current = vec![original[1].clone(), original[0].clone()];
        assert!(has_structural_page_changes(&original, &current));
    }

    #[test]
    fn has_structural_page_changes_true_when_origin_changes() {
        let original = vec![Page::base(
            PageId(0),
            0,
            PageSize::A4,
            Orientation::Portrait,
            Rotation::None,
        )];
        let current = vec![Page::imported(
            PageId(0),
            pdf_document::ImportedDocumentId(4),
            0,
            PageSize::A4,
            Orientation::Portrait,
            Rotation::None,
        )];

        assert!(has_structural_page_changes(&original, &current));
    }

    #[test]
    fn rotation_changes_reports_only_changed_pages() {
        let original = vec![
            Page::blank(PageId(0), PageSize::A4, Orientation::Portrait),
            Page::blank(PageId(1), PageSize::A4, Orientation::Portrait),
        ];
        let mut current = original.clone();
        current[1].rotation = Rotation::Clockwise180;

        let changes = rotation_changes(&original, &current);
        assert_eq!(changes, vec![(PageId(1), Rotation::Clockwise180)]);
    }

    #[test]
    fn replay_page_ops_deletes_a_page() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1", "P2", "P3"]));
        let original = populate_document(&base).unwrap();
        let current: Vec<Page> = original
            .iter()
            .filter(|p| p.id != PageId(1))
            .cloned()
            .collect();

        let result = replay(&base, &original, &current, ImportedSources::none())
            .expect("replay should succeed");
        assert_eq!(result.as_lopdf().get_pages().len(), 2);
        assert_eq!(label_of(&result, 1), "P1");
        assert_eq!(label_of(&result, 2), "P3");
    }

    #[test]
    fn replay_page_ops_rotates_a_surviving_page() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1", "P2"]));
        let original = populate_document(&base).unwrap();
        let mut current = original.clone();
        current[1].rotation = Rotation::Clockwise90;

        let result = replay(&base, &original, &current, ImportedSources::none())
            .expect("replay should succeed");
        let page_id = *result.as_lopdf().get_pages().get(&2).unwrap();
        let rotate = result
            .as_lopdf()
            .get_dictionary(page_id)
            .unwrap()
            .get(b"Rotate")
            .and_then(|o| o.as_i64())
            .unwrap_or(0);
        assert_eq!(rotate, 90);
    }

    #[test]
    fn replay_page_ops_inserts_a_new_page_at_position() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1", "P2"]));
        let original = populate_document(&base).unwrap();
        let mut current = original.clone();
        current.insert(
            1,
            Page::blank(PageId(99), PageSize::A4, Orientation::Portrait),
        );

        let result = replay(&base, &original, &current, ImportedSources::none())
            .expect("replay should succeed");
        assert_eq!(result.as_lopdf().get_pages().len(), 3);
        assert_eq!(label_of(&result, 1), "P1");
        assert_eq!(label_of(&result, 3), "P2");
    }

    /// An imported page carries only an id for its source, so a save that was
    /// not handed that source cannot write the page at all. Refusing is the
    /// point: the alternative a naive implementation reaches for — dropping
    /// through to a blank page — loses the user's content silently.
    #[test]
    fn replay_page_ops_refuses_an_imported_page_whose_source_was_not_given() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1"]));
        let original = populate_document(&base).unwrap();
        let mut current = original.clone();
        current.push(Page::imported(
            PageId(77),
            pdf_document::ImportedDocumentId(4),
            0,
            PageSize::A4,
            Orientation::Portrait,
            Rotation::None,
        ));

        let error = replay(&base, &original, &current, ImportedSources::none()).unwrap_err();

        assert_eq!(
            error.to_string(),
            "invalid save request: imported page names a source this save was not given"
        );
    }

    #[test]
    fn replay_page_ops_grafts_an_imported_page_from_the_source_it_names() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1", "P2"]));
        let source = LopdfDocument::from_lopdf(labeled_pdf(&["S1", "S2"]));
        let original = populate_document(&base).unwrap();
        let mut current = original.clone();
        current.insert(
            1,
            Page::imported(
                PageId(77),
                pdf_document::ImportedDocumentId(4),
                1,
                PageSize::A4,
                Orientation::Portrait,
                Rotation::None,
            ),
        );
        let sources = [(pdf_document::ImportedDocumentId(4), &source)];

        let result = replay(&base, &original, &current, ImportedSources::new(&sources))
            .expect("replay should succeed");

        assert_eq!(result.as_lopdf().get_pages().len(), 3);
        assert_eq!(label_of(&result, 1), "P1");
        assert_eq!(label_of(&result, 2), "S2");
        assert_eq!(label_of(&result, 3), "P2");
    }

    /// Two different source documents registered under the same
    /// `ImportedDocumentId` must be refused rather than letting `get`
    /// silently resolve every lookup to the first one.
    #[test]
    fn replay_page_ops_rejects_a_source_registry_with_a_duplicate_id() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1"]));
        let first_source = LopdfDocument::from_lopdf(labeled_pdf(&["S1"]));
        let second_source = LopdfDocument::from_lopdf(labeled_pdf(&["T1"]));
        let original = populate_document(&base).unwrap();
        let mut current = original.clone();
        current.push(Page::imported(
            PageId(1),
            pdf_document::ImportedDocumentId(4),
            0,
            PageSize::A4,
            Orientation::Portrait,
            Rotation::None,
        ));
        let sources = [
            (pdf_document::ImportedDocumentId(4), &first_source),
            (pdf_document::ImportedDocumentId(4), &second_source),
        ];

        let error = replay(&base, &original, &current, ImportedSources::new(&sources)).unwrap_err();

        assert_eq!(
            error.to_string(),
            "invalid save request: imported sources registry names the same source twice"
        );
    }

    #[test]
    fn replay_page_ops_rejects_blank_origin_reusing_a_base_page_id() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1"]));
        let original = populate_document(&base).unwrap();
        let current = vec![Page::blank(
            PageId(0),
            PageSize::Letter,
            Orientation::Portrait,
        )];

        let error = replay(&base, &original, &current, ImportedSources::none()).unwrap_err();

        assert_eq!(
            error.to_string(),
            "invalid save request: page origin changed for an existing PageId"
        );
    }

    #[test]
    fn replay_page_ops_rejects_changed_base_index_for_an_existing_page_id() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1"]));
        let original = populate_document(&base).unwrap();
        let current = vec![Page::base(
            PageId(0),
            7,
            PageSize::Letter,
            Orientation::Portrait,
            Rotation::None,
        )];

        let error = replay(&base, &original, &current, ImportedSources::none()).unwrap_err();

        assert_eq!(
            error.to_string(),
            "invalid save request: page origin changed for an existing PageId"
        );
    }

    /// The contract the page-id allocator has to honour, stated from this
    /// side because this is where breaking it is detected.
    ///
    /// Deleting pages and then importing is an ordinary gesture, and the
    /// obvious allocator — one past the highest id still in the model —
    /// hands the imported page an id the *base* has not given up. `original`
    /// is re-derived from that base on every save, so the reused id arrives
    /// here as `Base { page_index }` on one side and `Imported { .. }` on the
    /// other, and the save is refused for ever. An id past the base's page
    /// count is what makes the same edit replay cleanly.
    ///
    /// `pdf_document::Document`'s own counter is what keeps this true — no
    /// shell picks a page id any more — and `Document::allocate_page_ids`
    /// carries the rest of the reasoning; `organize::tests::add_pdfs` pins
    /// the shell's half of the same gesture.
    #[test]
    fn replay_page_ops_grafts_an_import_whose_id_is_past_the_deleted_pages() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1", "P2", "P3"]));
        let original = populate_document(&base).unwrap();
        let source = LopdfDocument::from_lopdf(labeled_pdf(&["S1"]));

        // The user deleted pages 2 and 3, leaving PageId(0) alone.
        let mut current: Vec<Page> = original
            .iter()
            .filter(|page| page.id == PageId(0))
            .cloned()
            .collect();
        // Past every id the base owns — three pages, so 3 — and NOT one past
        // the highest id left in `current`, which is the 1 the base still
        // holds for "P2". That is exactly what the model's own allocator
        // hands out, so ask it rather than restate the number.
        let first = pdf_document::Document::with_pages(original.clone())
            .allocate_page_id()
            .expect("a three-page document has ids to spare");
        current.extend(imported_pages_from_lopdf(&source, ImportedDocumentId(0), first).unwrap());

        let registry = [(ImportedDocumentId(0), &source)];
        let written = replay(&base, &original, &current, ImportedSources::new(&registry))
            .expect("an import past the base's ids must graft after a delete");

        assert_eq!(
            written.as_lopdf().get_pages().len(),
            2,
            "the surviving base page plus the imported one"
        );
    }

    /// The same edit with the id the naive allocator would have picked: the
    /// refusal the user actually saw, pinned so the shell-side fix cannot be
    /// reverted without something going red.
    #[test]
    fn replay_page_ops_rejects_an_import_that_reuses_a_deleted_page_s_id() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1", "P2", "P3"]));
        let original = populate_document(&base).unwrap();
        let source = LopdfDocument::from_lopdf(labeled_pdf(&["S1"]));

        let mut current: Vec<Page> = original
            .iter()
            .filter(|page| page.id == PageId(0))
            .cloned()
            .collect();
        // One past the highest id left in the model — and one the base still
        // owns, because "P2" was deleted from the model and not from the base.
        current
            .extend(imported_pages_from_lopdf(&source, ImportedDocumentId(0), PageId(1)).unwrap());

        let registry = [(ImportedDocumentId(0), &source)];
        let error =
            replay(&base, &original, &current, ImportedSources::new(&registry)).unwrap_err();

        assert_eq!(
            error.to_string(),
            "invalid save request: page origin changed for an existing PageId"
        );
    }

    #[test]
    fn replay_page_ops_handles_delete_and_insert_together() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1", "P2", "P3"]));
        let original = populate_document(&base).unwrap();
        let mut current: Vec<Page> = original
            .iter()
            .filter(|p| p.id != PageId(0))
            .cloned()
            .collect();
        current.push(Page::blank(
            PageId(100),
            PageSize::A4,
            Orientation::Portrait,
        ));

        let result = replay(&base, &original, &current, ImportedSources::none())
            .expect("replay should succeed");
        assert_eq!(result.as_lopdf().get_pages().len(), 3);
        assert_eq!(label_of(&result, 1), "P2");
        assert_eq!(label_of(&result, 2), "P3");
    }

    /// A deletion renumbers every object `pdf_manip::delete_pages` keeps, so
    /// nothing about a survivor can be looked up by the object id it had in
    /// `base` afterwards. Reordering in the same save is where that bites:
    /// resolve survivors the wrong way and the reorder is silently skipped,
    /// writing the surviving pages in base order instead of the user's.
    #[test]
    fn replay_page_ops_reorders_survivors_of_a_deletion() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1", "P2", "P3"]));
        let original = populate_document(&base).unwrap();
        let current = vec![original[2].clone(), original[1].clone()];

        let result = replay(&base, &original, &current, ImportedSources::none())
            .expect("replay should succeed");

        assert_eq!(result.as_lopdf().get_pages().len(), 2);
        assert_eq!(label_of(&result, 1), "P3");
        assert_eq!(label_of(&result, 2), "P2");
    }

    /// Same root cause as the reorder above, on the other step that has to
    /// name a survivor's page number: a rotation asked for in a save that
    /// also deletes must still land on the rotated page.
    #[test]
    fn replay_page_ops_rotates_a_survivor_of_a_deletion() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1", "P2", "P3"]));
        let original = populate_document(&base).unwrap();
        let mut current = vec![original[0].clone(), original[2].clone()];
        current[1].rotation = Rotation::Clockwise90;

        let result = replay(&base, &original, &current, ImportedSources::none())
            .expect("replay should succeed");

        assert_eq!(label_of(&result, 2), "P3");
        let rotated = *result.as_lopdf().get_pages().get(&2).unwrap();
        let rotate = result
            .as_lopdf()
            .get_dictionary(rotated)
            .unwrap()
            .get(b"Rotate")
            .and_then(|value| value.as_i64())
            .unwrap_or(0);
        assert_eq!(rotate, 90);
    }

    /// The three steps in one save: the survivors keep the order the model
    /// gives them, and the imported page lands between them.
    #[test]
    fn replay_page_ops_deletes_reorders_and_grafts_in_one_save() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1", "P2", "P3"]));
        let source = LopdfDocument::from_lopdf(labeled_pdf(&["S1", "S2"]));
        let original = populate_document(&base).unwrap();
        let current = vec![
            original[2].clone(),
            Page::imported(
                PageId(900),
                ImportedDocumentId(1),
                1,
                PageSize::Letter,
                Orientation::Portrait,
                Rotation::None,
            ),
            original[1].clone(),
        ];
        let sources = [(ImportedDocumentId(1), &source)];

        let result = replay(&base, &original, &current, ImportedSources::new(&sources))
            .expect("replay should succeed");

        assert_eq!(result.as_lopdf().get_pages().len(), 3);
        assert_eq!(label_of(&result, 1), "P3");
        assert_eq!(label_of(&result, 2), "S2");
        assert_eq!(label_of(&result, 3), "P2");
    }

    #[test]
    fn replay_page_ops_applies_pure_reorder_of_survivors() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1", "P2", "P3"]));
        let original = populate_document(&base).unwrap();
        let current = vec![
            original[1].clone(),
            original[2].clone(),
            original[0].clone(),
        ];

        let result = replay(&base, &original, &current, ImportedSources::none())
            .expect("replay should succeed");
        assert_eq!(result.as_lopdf().get_pages().len(), 3);
        assert_eq!(label_of(&result, 1), "P2");
        assert_eq!(label_of(&result, 2), "P3");
        assert_eq!(label_of(&result, 3), "P1");
    }

    #[test]
    fn replay_page_ops_reorders_survivors_and_inserts_new_page() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1", "P2"]));
        let original = populate_document(&base).unwrap();
        let current = vec![
            Page::blank(PageId(99), PageSize::A4, Orientation::Portrait),
            original[1].clone(),
            original[0].clone(),
        ];

        let result = replay(&base, &original, &current, ImportedSources::none())
            .expect("replay should succeed");
        assert_eq!(result.as_lopdf().get_pages().len(), 3);
        assert_eq!(label_of(&result, 2), "P2");
        assert_eq!(label_of(&result, 3), "P1");
    }

    #[test]
    fn replay_page_ops_rotates_correct_page_after_reorder() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1", "P2"]));
        let original = populate_document(&base).unwrap();
        let mut current = vec![original[1].clone(), original[0].clone()];
        current[1].rotation = Rotation::Clockwise90; // rotate P1, now last

        let result = replay(&base, &original, &current, ImportedSources::none())
            .expect("replay should succeed");
        assert_eq!(label_of(&result, 1), "P2");
        assert_eq!(label_of(&result, 2), "P1");
        let rotated_id = *result.as_lopdf().get_pages().get(&2).unwrap();
        let rotate = result
            .as_lopdf()
            .get_dictionary(rotated_id)
            .unwrap()
            .get(b"Rotate")
            .and_then(|o| o.as_i64())
            .unwrap_or(0);
        assert_eq!(rotate, 90);
    }

    #[test]
    fn replay_page_ops_noop_when_nothing_changed() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1", "P2"]));
        let original = populate_document(&base).unwrap();

        let result = replay(&base, &original, &original, ImportedSources::none())
            .expect("replay should succeed");
        assert_eq!(result.as_lopdf().get_pages().len(), 2);
        assert_eq!(label_of(&result, 1), "P1");
        assert_eq!(label_of(&result, 2), "P2");
    }

    #[test]
    fn page_object_ids_maps_every_page() {
        let lopdf = LopdfDocument::from_lopdf(labeled_pdf(&["P1", "P2"]));
        let pages = populate_document(&lopdf).unwrap();
        let map = page_object_ids(&lopdf, &pages).unwrap();
        assert_eq!(map.len(), 2);
        assert!(map.contains_key(&PageId(0)));
        assert!(map.contains_key(&PageId(1)));
    }

    #[test]
    fn page_object_ids_uses_stable_ids_after_reorder() {
        let lopdf = LopdfDocument::from_lopdf(labeled_pdf(&["P1", "P2"]));
        let original = populate_document(&lopdf).unwrap();
        let reordered = vec![original[1].clone(), original[0].clone()];
        let rewritten = replay(&lopdf, &original, &reordered, ImportedSources::none()).unwrap();

        let map = page_object_ids(&rewritten, &reordered).unwrap();
        let first_object = *rewritten.as_lopdf().get_pages().get(&1).unwrap();
        assert_eq!(map[&original[1].id], first_object);
    }

    #[test]
    fn page_annotation_objects_resolves_an_indirect_annots_array() {
        use lopdf::dictionary;

        let mut raw = labeled_pdf(&["P1"]);
        let page_id = *raw.get_pages().get(&1).unwrap();
        let annotation_id = raw.add_object(dictionary! {
            "Type" => "Annot",
            "Subtype" => "Text",
            "Contents" => "preserve me",
        });
        let annots_id = raw.add_object(Object::Array(vec![Object::Reference(annotation_id)]));
        raw.get_dictionary_mut(page_id)
            .unwrap()
            .set("Annots", Object::Reference(annots_id));

        let lopdf = LopdfDocument::from_lopdf(raw);
        let pages = populate_document(&lopdf).unwrap();
        let page_objects = page_object_ids(&lopdf, &pages).unwrap();

        let annotations = page_annotation_objects(&lopdf, &page_objects).unwrap();
        assert_eq!(
            annotations[&PageId(0)],
            vec![Object::Reference(annotation_id)]
        );
    }

    #[test]
    fn replay_page_ops_maps_an_imported_page_to_the_object_it_became() {
        let base = LopdfDocument::from_lopdf(labeled_pdf(&["P1"]));
        let original = populate_document(&base).unwrap();
        let source = LopdfDocument::from_lopdf(labeled_pdf(&["S1"]));
        let mut current = original.clone();
        current.insert(
            0,
            Page::imported(
                PageId(900),
                ImportedDocumentId(1),
                0,
                PageSize::Letter,
                Orientation::Portrait,
                Rotation::None,
            ),
        );
        let sources = [(ImportedDocumentId(1), &source)];

        let outcome =
            replay_page_ops(&base, &original, &current, ImportedSources::new(&sources)).unwrap();

        let pages = outcome.document.as_lopdf().get_pages();
        assert_eq!(outcome.page_objects.len(), 2);
        assert_eq!(outcome.page_objects[&PageId(900)], pages[&1]);
        assert_eq!(outcome.page_objects[&PageId(0)], pages[&2]);
    }
}

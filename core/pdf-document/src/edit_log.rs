//! EditLog: undoable document-content commands (T-012).
//!
//! Per design.md "Pending edits — EditLog with command/inverse pairs": each
//! `Command` carries (or can derive) its own inverse at apply time — e.g.
//! `RemoveAnnotation` stores the removed `Annotation` value itself, so undo
//! never needs to reconstruct destroyed data.
//!
//! `EditLog` is exclusively undoable *document content* edits. Security/
//! consent events (e.g. explicit protection strip) live in the separate,
//! non-undoable `AuditLog` (T-013) — see that module's docs.

use std::collections::HashSet;

use crate::annotation::{Annotation, AnnotationId, AnnotationSet, Rect};
use crate::content::{
    Affine, Arrange, ContentClip, ImageCrop, ImageItem, PathItem, Restack, StyledText, TextPaint,
    TextRun, TextRunLook, TransformItem,
};
use crate::document::PageId;
use crate::document::{Document, ImportedDocumentId, Orientation, Page, PageOrigin, PageSize};
use crate::form::{FieldValue, FontFamily, FormField, FormFieldId, FormFieldKind, TextStyle};
use crate::metadata::DocumentInfo;
use crate::watermark::Watermark;

/// `rect`, placed inside `from`, carried to the same place inside `to`:
/// moved with it and scaled by how much each side grew. A side of `from`
/// with no length can only be moved along, not scaled.
fn refit(rect: Rect, from: Rect, to: Rect) -> Rect {
    let scale = |to: f64, from: f64| if from > 0.0 { to / from } else { 1.0 };
    let (sx, sy) = (scale(to.width, from.width), scale(to.height, from.height));
    Rect {
        x: to.x + (rect.x - from.x) * sx,
        y: to.y + (rect.y - from.y) * sy,
        width: rect.width * sx,
        height: rect.height * sy,
    }
}

fn page_ids_are_unique<'a>(pages: impl IntoIterator<Item = &'a Page>) -> bool {
    let mut ids = HashSet::new();
    pages.into_iter().all(|page| ids.insert(page.id))
}

/// A single undoable document-content edit.
///
/// `#[non_exhaustive]`: signature-related commands (e.g. an "apply drawn
/// signature stamp" or future incremental-signing hook) are on the roadmap
/// (see scope-change decision) — keeping this non-exhaustive now means those
/// variants can be added later without a breaking change to this crate's
/// public API, at zero cost today.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Command {
    AddAnnotation(Annotation),
    /// Carries the removed `Annotation` value itself — captured at the
    /// moment the command is recorded, since it no longer exists in the
    /// `AnnotationSet` after this command is applied.
    RemoveAnnotation(Annotation),
    /// Replaces an annotation while retaining its previous value so the edit
    /// remains reversible. Used for move, resize, and restyle operations,
    /// which all keep the annotation's id — `before.id` and `after.id` are
    /// expected to match, and the annotation keeps its position in the set.
    ReplaceAnnotation {
        before: Annotation,
        after: Annotation,
    },
    /// Removes several annotations as **one** undoable step — a comment
    /// thread with its replies and review states, or many threads at once —
    /// each paired with the position it held, ascending, so the inverse
    /// ([`Command::RestoreAnnotations`]) puts every one back in its own slot
    /// rather than appending them (see [`AnnotationSet::take_page`] for why
    /// position matters). Build it with [`Command::remove_annotations`].
    ///
    /// A variant of its own rather than a [`Command::Batch`] of
    /// `RemoveAnnotation`s: a batch only holds inert page-content edits, and
    /// a single removal's undo appends, which would reorder the set.
    RemoveAnnotations(Vec<(usize, Annotation)>),
    /// The inverse of [`Command::RemoveAnnotations`].
    RestoreAnnotations(Vec<(usize, Annotation)>),
    /// Restacks one annotation: takes it from position `from` in the
    /// document's [`AnnotationSet`] — whose order is paint order, and which
    /// `pdf-save` writes as each page's `/Annots` — and puts it at `to`.
    /// Build it with `pdf_annotate::restack_annotation`, which picks `to`.
    ///
    /// `id` is the annotation expected at `from`; apply refuses a command
    /// whose `from` holds another one, so a stale restack can never move a
    /// neighbour. The inverse is the same move with the two swapped.
    RestackAnnotation {
        id: AnnotationId,
        from: usize,
        to: usize,
    },
    RotatePage {
        page: PageId,
        delta_degrees: i32,
    },
    /// Turns every page named by `pages` by the same delta as one undoable
    /// step — the block twin of [`Command::RotatePage`], recorded when the
    /// Organize "Documents" view turns a whole document block.
    ///
    /// Addressed by identity and not by `index`/`count` like its
    /// [`Command::MovePages`] and [`Command::RemovePages`] neighbours,
    /// because the two answer different questions. A move or a removal *is*
    /// about positions — the run it names has to be contiguous, and where it
    /// starts is the edit. A rotation is about the pages themselves: nothing
    /// moves, so the only thing the command has to survive is a later reorder
    /// of the very pages it turned, which a position would not.
    ///
    /// Unlike `RotatePage`, this one refuses itself (see [`Command::apply`]):
    /// an empty list, a repeated id, or an id the document does not hold all
    /// return `false` before anything is turned, so a partially-applied
    /// block rotation cannot reach the undo stack.
    RotatePages {
        pages: Vec<PageId>,
        delta_degrees: i32,
    },
    /// Carries the `Page` value being inserted (needed to apply and, on
    /// redo, to re-apply).
    /// Inserts `page` at `index`, together with the annotations and form
    /// fields that belong on it.
    ///
    /// Both payloads are empty for an ordinary blank insert — use
    /// [`Command::insert_blank_page`] for that. They carry values only when
    /// this command is the inverse of a [`Command::RemovePage`], which is what
    /// makes undoing a page deletion restore the page *and* what was drawn
    /// on it as one step. Each entry names the position it held in
    /// `Document.annotations` / `Document.form_fields`, because those sets
    /// are ordered (see `AnnotationSet::take_page`).
    InsertPage {
        index: usize,
        page: Page,
        annotations: Vec<(usize, Annotation)>,
        form_fields: Vec<(usize, FormField)>,
    },
    /// Inserts every selected page from one or more imported PDFs as one
    /// undoable edit. Source boundaries remain encoded in each page's
    /// [`crate::PageOrigin`], so one command can represent a multi-file picker
    /// without splitting the user's import into several history entries.
    ImportPages {
        index: usize,
        pages: Vec<Page>,
    },
    /// Removes the page at `index` together with everything anchored to it.
    ///
    /// Carries the removed `Page` value itself — captured at the moment the
    /// command is recorded (mirrors `RemoveAnnotation`) — and, for the same
    /// reason, the annotations and form fields that sat on that page.
    ///
    /// Leaving those behind is not a cosmetic loose end: an annotation or a
    /// new form field whose `page` is absent from `Document.pages` makes the
    /// **whole document unsaveable**, because `pdf_save::annotations::attach_with_lifted`
    /// and `pdf_save::write_form_fields` refuse the save outright rather than
    /// write a reference to a page that is not there. A user who highlighted
    /// a page and then deleted it would be unable to save until they undid
    /// the deletion.
    ///
    /// Build it with [`Command::remove_page`] rather than by hand: capturing
    /// the page but not what sits on it is precisely the bug these fields
    /// exist to prevent.
    RemovePage {
        index: usize,
        page: Page,
        annotations: Vec<(usize, Annotation)>,
        form_fields: Vec<(usize, FormField)>,
    },
    /// Removes a previously imported batch while retaining every page for redo.
    RemoveImportedPages {
        index: usize,
        pages: Vec<Page>,
    },
    /// Removes the `pages.len()` contiguous pages starting at `index`,
    /// retaining them and everything anchored to them so one undo restores
    /// the whole run — the block twin of [`Command::RemovePage`], recorded
    /// when the Organize "Documents" view deletes a whole document block.
    ///
    /// Distinct from [`Command::RemoveImportedPages`], which exists only as
    /// `ImportPages`' inverse: that one addresses a batch the user imported,
    /// carries no annotations, and cannot express deleting a run of base
    /// pages. A block is derived from the *current* page order
    /// (`blocks::derive_blocks`) and may be any slice of it.
    ///
    /// Build it with [`Command::remove_pages`] rather than by hand, for the
    /// same reason [`Command::RemovePage`] has a builder: capturing the pages
    /// but not what sits on them is the bug the extra fields exist to prevent.
    RemovePages {
        index: usize,
        pages: Vec<Page>,
        annotations: Vec<(usize, Annotation)>,
        form_fields: Vec<(usize, FormField)>,
    },
    /// Puts a removed run back where it was, with everything anchored to it.
    ///
    /// Exists only as [`Command::RemovePages`]' inverse — a caller adding
    /// genuinely new pages in one step wants `ImportPages`, which is what the
    /// import path already records.
    InsertPages {
        index: usize,
        pages: Vec<Page>,
        annotations: Vec<(usize, Annotation)>,
        form_fields: Vec<(usize, FormField)>,
    },
    /// Moves the page at `from` to `to` (`Vec` positions, not `PageId`s —
    /// matches `InsertPage`/`RemovePage`'s addressing). Carries no `Page`
    /// value: unlike `RemovePage`, a move destroys nothing, so the inverse
    /// only needs to swap `from`/`to`. One command per page drag-and-drop
    /// gesture in the Organize screen.
    MovePage {
        from: usize,
        to: usize,
    },
    /// Moves `count` contiguous pages starting at `from` so that the first
    /// moved page finishes at `to`. `from` addresses the current order; `to`
    /// is the range's starting position after the move. That makes the inverse
    /// the same command with `from` and `to` swapped. The moved pages retain
    /// their exact internal order.
    MovePages {
        from: usize,
        count: usize,
        to: usize,
    },

    // --- Page content (Batch 21) --------------------------------------
    //
    // These edit what lives *inside* a page's content stream. They
    // differ from every command above in one structural way: the model does
    // not hold page content (batch decision 2 — it is parsed lazily by
    // `pdf-edit`), so `apply` has nothing to mutate and is inert. The log
    // entry IS the edit; `pdf-save` replays these against the file during
    // the full rewrite that any content change forces (decision 5).
    //
    // Each carries the parsed item it targets, which doubles as the "before"
    // value wherever the item already holds the field being changed — the
    // page comes from `item.page`, the previous text from `item.text`, the
    // previous geometry from `item.bbox`. Restating those alongside the item
    // would create a second source of truth that can disagree with it.
    /// Replaces the text shown by an existing run, keeping its font, size
    /// and position — `item.text` is the value being replaced.
    ///
    /// Recording this command does not mean the edit is possible: whether
    /// `after` can be encoded in the run's font is `pdf-edit`'s call at
    /// write time, and an unrepresentable character is rejected there before
    /// the stream is touched (decision 3).
    ReplaceTextRunContent {
        item: TextRun,
        after: String,
    },
    /// Replaces a composite-font run with text painted in a compatible
    /// standard font. This is one command rather than a removal followed by
    /// an insertion so validation, undo and repeated typing stay atomic.
    ReplaceTextRunWithInsertedFont {
        item: TextRun,
        after: String,
    },
    /// Adds a run as real page content — appended to the content stream with
    /// its font registered in `/Resources`, not stamped as an annotation.
    InsertTextRun(TextRun),
    /// Adds a run painted the way `template` — a run already on the page —
    /// is painted: its font resource, size, colour, character spacing,
    /// horizontal scale and transform, shifted so the run lands at
    /// `item.bbox`'s origin. `item.text` is what it shows; `item`'s font
    /// fields repeat the template's.
    ///
    /// This is how a retyped paragraph grows a line that looks like the
    /// lines around it, where [`Command::InsertTextRun`] would paint plain
    /// black text. The template is resolved when the command is written, so
    /// a [`Command::Batch`] has to place this before any child that changes
    /// the template run. Undone by removing `item`, like any insertion.
    InsertTextRunLike {
        item: TextRun,
        template: TextRun,
    },
    /// Adds a run painted with a look taken off text on the page when the
    /// reader started typing (#974): `item` is what it says and the box it
    /// takes, `paint` all it is written with.
    ///
    /// Unlike [`Command::InsertTextRunLike`] it names no other run. That text
    /// may be edited, moved or deleted afterwards, and this stays as it was.
    /// Undone by removing `item`.
    InsertPaintedText {
        item: TextRun,
        paint: TextPaint,
    },
    /// Carries the removed run itself, so undo never has to re-parse a
    /// stream that no longer contains it (mirrors `RemoveAnnotation`).
    RemoveTextRun(TextRun),
    /// Repositions an existing run — `item.bbox` is where it was, `to` is
    /// where it goes. Applied by rewriting the text matrix that placed it,
    /// then restoring the text state the following operators expect, so
    /// nothing but this run moves.
    ///
    /// Only `to`'s origin is meaningful. A run's width and height come from
    /// its font and its text, which is the structural difference from
    /// `MoveImage`: an image is painted into whatever rectangle its matrix
    /// names, so for images a move and a resize are the same rewrite told
    /// apart by intent, while a text run has no resize at all.
    MoveTextRun {
        item: TextRun,
        to: Rect,
    },
    /// Turns an existing run's bold, italic, underline or strikethrough on
    /// or off — `from` is how it looked when the toggle was pressed, `to` how
    /// it should look. The text, size and position stay.
    ///
    /// Like a retype, recording it does not mean it can be written: whether
    /// the page holds a bold or italic sibling of the run's font, and whether
    /// a natively bold run can be made regular at all, is `pdf-edit`'s call
    /// at write time (`pdf_edit::restyle_text_run`).
    RestyleTextRun {
        item: TextRun,
        from: TextRunLook,
        to: TextRunLook,
    },
    /// Adds an image to the page.
    ///
    /// `source` carries the encoded image (PNG/JPEG) when this brings a
    /// genuinely new picture — the bytes have to travel with the command
    /// because `ImageItem` deliberately does not hold them and the writer
    /// has nothing else to build the XObject from. It is `None` when the
    /// page's resources already contain the image and only the paint
    /// operation is being added back, which is what undoing a removal does.
    InsertImage {
        item: ImageItem,
        source: Option<Vec<u8>>,
    },
    /// Removes an image's paint operation, keeping whatever its inverse
    /// would need to put it back.
    ///
    /// Removing does not delete the XObject, so `source` is normally `None`;
    /// it is `Some` only when this inverts an insertion that brought its own
    /// bytes, so that redoing the insertion still has them.
    RemoveImage {
        item: ImageItem,
        source: Option<Vec<u8>>,
    },
    /// Repositions an existing image — `item.bbox` is where it was, `to` is
    /// where it goes. Applied by rewriting the `cm` matrix preceding the
    /// item's `Do`.
    MoveImage {
        item: ImageItem,
        to: Rect,
    },
    /// Rescales an existing image. Structurally identical to `MoveImage`
    /// (both rewrite the same `cm`) and kept separate for intent: a resize
    /// comes from a handle drag and changes width/height, a move does not.
    ResizeImage {
        item: ImageItem,
        to: Rect,
    },
    /// Hides what `crop` says of an image, and shows the rest of it where it
    /// is. Nothing of the picture leaves the file: cropping is not redaction.
    ///
    /// `crop` is of the whole picture and not of what an earlier crop left,
    /// so one takes the place of another and [`ImageCrop::NONE`] shows it all
    /// again. Still, it is never folded into a queued edit: each is a step of
    /// its own, and `item` is named where the ones before it left it.
    CropImage {
        item: ImageItem,
        crop: ImageCrop,
    },
    /// Swaps the bytes behind an existing image for `after`, an encoded
    /// PNG or JPEG file, keeping its place on the page.
    ///
    /// There is no `before`. Like every page-content edit this one is inert
    /// on the model: the queued entry *is* the edit, so undo drops it from
    /// the queue and the file's own image — whatever it is encoded as — is
    /// what the next save writes, byte for byte. Undo across an in-memory
    /// checkpoint steps back to the base the replacement was queued against,
    /// which still holds the original. A re-encoded copy of the old picture
    /// would only ever be a lossier version of what is already there.
    ReplaceImageSource {
        item: ImageItem,
        after: Vec<u8>,
    },
    /// Repositions an existing vector path (B25 P1) — `item.bbox` is where
    /// it was, `to` is where it goes. Only `to`'s origin is read.
    ///
    /// Applied by rewriting the path's own coordinates, not by prefixing a
    /// `cm`: a translation would draw the same thing either way, but keeping
    /// one mechanism for move and resize means a moved-then-resized table
    /// border goes through one rewrite, not two that have to agree.
    MovePath {
        item: PathItem,
        to: Rect,
    },
    /// Reshapes an existing path so its box becomes `to`. The coordinates
    /// are rewritten, so the **line width does not change** — a table frame
    /// stretched to twice its width keeps a hairline border (decided by the
    /// user 2026-10-28), which a scaling `cm` would have thickened.
    ResizePath {
        item: PathItem,
        to: Rect,
    },
    /// Removes a path's construction and painting operators.
    RemovePath(PathItem),
    /// The inverse of [`Command::RemovePath`], and nothing else — the same
    /// standing [`Command::RemoveWatermark`] has.
    ///
    /// Undo never writes it: it pops the removal out of the log, and a
    /// removal that is not in the log is never written. A `PathItem` does not
    /// carry the operators that drew it, so there is nothing to put back with,
    /// and `pdf-save` refuses a recorded one rather than guess.
    RestorePath(PathItem),
    /// Writes copied content onto `page` (B25 P4, T-209): the clipboard's
    /// operators, their resources imported under names the page does not
    /// use yet, shifted so the clip's box lands on `to`.
    ///
    /// Only `to`'s origin is read — a paste moves content, it never scales
    /// it. One command however many items the clip holds, so a paste is one
    /// undo step. Inert on the model like its neighbours, but it refuses
    /// itself on apply when `page` is not in the document: unlike an item
    /// edit, it does not name something a parse found there.
    PasteContent {
        page: PageId,
        clip: ContentClip,
        to: Rect,
    },
    /// The inverse of [`Command::PasteContent`], and nothing else — the
    /// standing of [`Command::RestorePath`]. Undo pops the paste out of the
    /// log instead, so `pdf-save` refuses a recorded one.
    RemovePastedContent {
        page: PageId,
        clip: ContentClip,
        to: Rect,
    },
    /// Writes the same clip on every page `places` names, each at its own
    /// box, as one undo step (#951). `clip` is stored once here and its fonts
    /// and pictures once in the file, however many pages it goes on.
    ///
    /// The boxes are per page because pages do not share an origin: the same
    /// spot of two pages can be different numbers. Refuses itself on apply,
    /// the [`Command::PasteContent`] standing, unless every page is in the
    /// document and named once.
    RepeatContent {
        clip: ContentClip,
        places: Vec<(PageId, Rect)>,
    },
    /// The inverse of [`Command::RepeatContent`], and nothing else — the
    /// standing of [`Command::RemovePastedContent`].
    RemoveRepeatedContent {
        clip: ContentClip,
        places: Vec<(PageId, Rect)>,
    },
    /// Changes where items of one page stack (Bring forward / Send backward
    /// / Bring to front / Send to back): their operators are taken out of the
    /// page's content and painted again, each with the state it was painted
    /// under, at the place in the page's paint order `to` names. Nothing
    /// moves on the page and nothing else is repainted.
    ///
    /// One command however many items it names, so a multi-selection
    /// restacks as one undo step and keeps its own order. Every member names
    /// one page. Inert on the model like its neighbours; `pdf-edit` decides at
    /// write time where the items go (`pdf_edit::restack_selection`), against
    /// the page as the replay finds it, and refuses what it cannot move
    /// without changing how the page looks.
    ///
    /// Its own inverse, never written as one: undo pops it out of the queue,
    /// the [`Command::ReplaceImageSource`] standing.
    RestackContent {
        runs: Vec<TextRun>,
        images: Vec<ImageItem>,
        paths: Vec<PathItem>,
        to: Restack,
    },
    /// Takes images and shapes of one page through the matrix `by`, a
    /// transform of **page space**: mirrored about a line now, turned about a
    /// point later. A line keeps its width and a picture its bytes.
    ///
    /// One command for all of them, as [`Command::RestackContent`] is, and not
    /// one per item in a [`Command::Batch`]: every item is found where it
    /// stood before any of them moved. Two equal shapes mirrored about their
    /// middle change places, so found one after the other the second would be
    /// looked for where there are now two of it.
    ///
    /// The items keep the snapshots they were read with; what box each ends
    /// up in is worked out from its geometry (`pdf_edit::pending`), and can be
    /// the one it had. That is still an edit.
    TransformContent {
        items: Vec<TransformItem>,
        by: Affine,
    },
    /// Gives texts of one page a font family, a size, a colour, a letter
    /// spacing, or another arrangement of their lines. Everything else about
    /// them stays: letters, bold, italic, and which word is on which line.
    ///
    /// `size` is in points as the reader sees it, whatever matrices the text
    /// is drawn under. The first baseline of each text stays, and so does the
    /// edge [`StyledText::anchor`] names, unless `arrange` names another;
    /// `fill` is RGB in `0.0..=1.0`.
    ///
    /// One command for all of them for [`Command::TransformContent`]'s
    /// reason: every run is found where it stood before any of them changed.
    /// It says what to do from where the runs are, so it is never folded into
    /// another edit either.
    SetTextStyle {
        /// Grouped by `pdf_save` when it records the command; until then
        /// each run may stand alone.
        texts: Vec<StyledText>,
        /// The standard font its letters are written in, in the weight and
        /// slant each run has.
        family: Option<FontFamily>,
        size: Option<f64>,
        fill: Option<[f64; 3]>,
        /// What is added after every letter, in points as the reader sees
        /// them (#970): less than nothing draws them together, and zero is
        /// the font's own spacing.
        letter_spacing: Option<f64>,
        /// Which edge the lines go to and how far apart they are (#967). For
        /// one whole paragraph, which `pdf_save` sees to when it records it.
        arrange: Option<Arrange>,
        /// The box each run ends up in, in the order of [`StyledText::runs`]:
        /// it follows from the font's widths, which only the page has.
        /// `pdf_save` measures it when it records the command, whatever was
        /// put here; writing the page does not read it.
        boxes: Vec<Rect>,
        /// What `Tw` adds to each space of those runs after it, in points of
        /// the page: a line that was justified by it can lose it. Measured
        /// with `boxes`.
        word_spacings: Vec<f64>,
        /// Their underlines, strikes and backgrounds, each as the page has it
        /// and the box it ends up in. Measured with `boxes`.
        lines: Vec<(PathItem, Rect)>,
    },
    /// Stamps the same text on every page the watermark names, as one undo
    /// step. Inert on the model like its neighbours — `pdf-edit` writes it
    /// into each page's content during the save rewrite — but unlike them it
    /// refuses itself (see [`Command::apply`]): it names pages and a look
    /// rather than an item parsed out of a stream, so the model *can* tell a
    /// stamp that could never be drawn, and it says so before the log
    /// records one.
    AddWatermark(Watermark),
    /// The inverse of [`Command::AddWatermark`], and nothing else.
    ///
    /// Undo never needs to touch the file: it pops the stamp out of the log,
    /// and a stamp that is not in the log is never written. So this variant
    /// exists to give `AddWatermark` the inverse every command must have,
    /// not as an edit a shell can record — `pdf-save` refuses to write one,
    /// because a watermark already in the file is not something this version
    /// can find again.
    RemoveWatermark(Watermark),
    /// Several page-content edits recorded as **one undo step** (B25 T-207):
    /// a text block moved or deleted as a unit, and later a multi-selection
    /// (T-208) or a header removed from every page (T-211).
    ///
    /// One generic command rather than a `MoveTextRuns`, a `RemoveImages`
    /// and so on, so that a selection mixing text, images and paths needs no
    /// new variant (decided by the user 2026-10-29). Children run in order on
    /// apply and save; the inverse is the children's inverses in reverse.
    ///
    /// Only edits of page content may be children, and never another batch
    /// or a watermark — see [`Command::is_batchable`]. Page, form and
    /// annotation commands mutate the model, and a batch of those would need
    /// a rollback on partial failure that inert content edits never do.
    Batch(Vec<Command>),

    // --- Form fields (Batch 20) -----------------------------------------
    //
    // Unlike the page-content commands above, `Document` DOES hold form
    // field state (`form_fields: FormFieldSet`), so these have a real
    // `apply`/inverse pair against the model, same shape as the annotation
    // commands. They carry full inverse data from day one (unlike the B5
    // gap `ReplaceAnnotation` closed later) because there is no earlier
    // batch to catch up on here.
    /// Carries the field itself, so undo (`RemoveFormField`) never needs to
    /// reconstruct it (mirrors `AddAnnotation`/`RemoveAnnotation`).
    AddFormField(FormField),
    RemoveFormField(FormField),
    /// Repositions an existing field. `from`/`to` name only the rect, not
    /// the whole field, because `MoveFormField`/`ResizeFormField` share this
    /// shape while meaning different user intents (drag vs. handle-resize) —
    /// same reasoning as `MoveImage`/`ResizeImage`.
    MoveFormField {
        id: FormFieldId,
        from: Rect,
        to: Rect,
    },
    ResizeFormField {
        id: FormFieldId,
        from: Rect,
        to: Rect,
    },
    RestyleFormField {
        id: FormFieldId,
        from: TextStyle,
        to: TextStyle,
    },
    /// Sets the field's current value (what the user typed/checked/chose).
    /// `pdf-form::ops` (T-134) validates `to` against the field's kind
    /// before this command is ever recorded — `apply` here trusts it.
    SetFieldValue {
        id: FormFieldId,
        from: FieldValue,
        to: FieldValue,
    },
    /// Renames a field's `/T`. `pdf-form::ops::rename_field` validates `to`
    /// (non-empty, unique within the set) before this is ever recorded —
    /// `apply` here trusts it, same posture as `SetFieldValue`.
    RenameFormField {
        id: FormFieldId,
        from: String,
        to: String,
    },

    // --- Document metadata (Batch 22) -----------------------------------
    //
    // Like the page-content commands above, `Document` does not hold a
    // `DocumentInfo` — it is read lazily from the file (T-169), not mirrored
    // into the model (same batch-22 decision 2 rationale content editing
    // used for B21). `apply` is therefore inert here too; the log entry is
    // the whole record, and `pdf-save` (T-170) replays it into `/Info` at
    // write time.
    /// Edits the `/Info` dictionary as a whole rather than per-field
    /// (batch decision 5) — the dict is small and edited from a single
    /// panel, so undo restores the panel's entire prior state in one step
    /// rather than letting eight granular commands get interleaved with
    /// other edits.
    SetDocumentInfo {
        before: DocumentInfo,
        after: DocumentInfo,
    },
}

/// [`Command::is_text_format`] of the children of a batch, or of one turned
/// round to undo it.
fn is_text_format(children: &[Command]) -> bool {
    let (style, restyles) = match children {
        [restyles @ .., style @ Command::SetTextStyle { .. }]
        | [style @ Command::SetTextStyle { .. }, restyles @ ..] => (style, restyles),
        _ => return false,
    };
    let Command::SetTextStyle { texts, .. } = style else {
        return false;
    };
    let is_named = |command: &Command| {
        let mut runs = texts.iter().flat_map(StyledText::runs);
        matches!(command, Command::RestyleTextRun { item, .. }
            if runs.any(|run| run.id == item.id && run.page == item.page))
    };
    !restyles.is_empty() && restyles.iter().all(is_named) && is_sound_text_style(style)
}

/// Whether `style`, a [`Command::SetTextStyle`], names runs of one page and
/// asks for nothing that could not be written.
fn is_sound_text_style(style: &Command) -> bool {
    let Command::SetTextStyle {
        texts,
        size,
        fill,
        letter_spacing,
        arrange,
        ..
    } = style
    else {
        return false;
    };
    let mut runs = texts.iter().flat_map(StyledText::runs);
    let Some(first) = runs.next() else {
        return false;
    };
    let sized = size.is_none_or(|size| size.is_finite() && size > 0.0);
    let filled = fill
        .iter()
        .flatten()
        .all(|channel| (0.0..=1.0).contains(channel));
    let arranged = arrange.is_none_or(|arrange| {
        let apart = |leading: f64| leading.is_finite() && leading > 0.0;
        arrange != Arrange::default() && arrange.leading.is_none_or(apart)
    });
    let spaced = letter_spacing.is_none_or(f64::is_finite);
    arranged && spaced && sized && filled && runs.all(|run| run.page == first.page)
}

/// Whether `style`, a [`Command::SetTextStyle`], asks for anything.
fn changes_text(style: &Command) -> bool {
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

impl Command {
    /// Whether this command edits page content (the twelve "Page content
    /// (Batch 21)" variants above) rather than an annotation or a page
    /// operation.
    ///
    /// A shell that reacts differently to undoing/redoing a content edit
    /// versus an annotation edit (T-163: only a content edit forces a
    /// save→reopen→re-render cycle, because only a content edit changes what
    /// pdfium actually renders) needs to classify the command *before*
    /// stepping the log — `EditLog::peek_undo`/`peek_redo` exist for exactly
    /// that, so the caller can decide first and act once.
    /// An insert of one new blank page at `index`, wearing an id minted by
    /// `document` — the ordinary blank-page insert, and the only place the
    /// model gains a page that is not a copy of one it already had.
    ///
    /// `None` when the `PageId` space is exhausted. An `index` past the end
    /// is *not* refused here: [`Command::apply`] rejects it, which is where
    /// every other range check on this command lives, and a caller that
    /// wants to name the bad index in an error should check it before
    /// calling rather than have two validators disagree.
    ///
    /// Takes `&mut Document` and no id, because a caller that could pass an
    /// id would eventually pass the wrong one: "one past the highest id in
    /// the model" is the obvious allocator and it is correct only until the
    /// first delete. See [`Document::allocate_page_ids`] for what that costs.
    ///
    /// The payload-carrying form of this command exists only as
    /// [`Command::remove_page`]'s inverse, so a caller that is genuinely
    /// inserting a *new* page never has to spell out two empty vectors.
    pub fn insert_blank_page(
        document: &mut Document,
        index: usize,
        size: PageSize,
        orientation: Orientation,
    ) -> Option<Command> {
        let id = document.allocate_page_id()?;
        Some(Command::InsertPage {
            index,
            page: Page::blank(id, size, orientation),
            annotations: Vec::new(),
            form_fields: Vec::new(),
        })
    }

    /// A removal of the page at `index` in `document`, capturing that page
    /// and everything anchored to it so undo can restore all of it in one
    /// step.
    ///
    /// `None` when `index` is past the end — the caller still owns the error
    /// message, since only it knows how the index was chosen.
    ///
    /// This is the only correct way to build a [`Command::RemovePage`]:
    /// reading the annotations and form fields must happen against the same
    /// document state the removal is recorded against, and doing it here is
    /// what keeps every shell from having to remember that a page owns more
    /// than its own content.
    pub fn remove_page(document: &Document, index: usize) -> Option<Command> {
        let page = document.pages.get(index)?.clone();
        // Read, not taken: `apply` is what mutates the document, and it may
        // never run (a command can be rejected). Cloning the whole set just
        // to call `take_page` on the copy would do the same work twice.
        let annotations = document
            .annotations
            .iter()
            .enumerate()
            .filter(|(_, annotation)| annotation.page == page.id)
            .map(|(at, annotation)| (at, annotation.clone()))
            .collect();
        let form_fields = document
            .form_fields
            .iter()
            .enumerate()
            .filter(|(_, field)| field.page == page.id)
            .map(|(at, field)| (at, field.clone()))
            .collect();
        Some(Command::RemovePage {
            index,
            page,
            annotations,
            form_fields,
        })
    }

    /// A removal of the `count` contiguous pages starting at `index`,
    /// capturing all of them and everything anchored to any of them so one
    /// undo restores the whole run.
    ///
    /// `None` when the range does not fit the document or is empty — an empty
    /// removal would be a history step that changes nothing, which is worse
    /// than a refusal the caller can report.
    ///
    /// The captured `(position, value)` pairs are collected in ascending
    /// position across the *whole* run, which is what lets
    /// [`AnnotationSet::restore`] put them back one by one at the positions
    /// they came from.
    pub fn remove_pages(document: &Document, index: usize, count: usize) -> Option<Command> {
        let end = index.checked_add(count)?;
        let pages = document.pages.get(index..end)?.to_vec();
        if pages.is_empty() {
            return None;
        }
        let removed: Vec<PageId> = pages.iter().map(|page| page.id).collect();
        let annotations = document
            .annotations
            .iter()
            .enumerate()
            .filter(|(_, annotation)| removed.contains(&annotation.page))
            .map(|(at, annotation)| (at, annotation.clone()))
            .collect();
        let form_fields = document
            .form_fields
            .iter()
            .enumerate()
            .filter(|(_, field)| removed.contains(&field.page))
            .map(|(at, field)| (at, field.clone()))
            .collect();
        Some(Command::RemovePages {
            index,
            pages,
            annotations,
            form_fields,
        })
    }

    /// A removal of the annotations named by `ids` as one step, capturing
    /// each with its position so undo restores them in place.
    ///
    /// `None` when `ids` is empty or names an annotation `annotations` does
    /// not hold — a removal of nothing, or of something already gone, is a
    /// caller that computed its group wrong.
    pub fn remove_annotations(
        annotations: &AnnotationSet,
        ids: &[AnnotationId],
    ) -> Option<Command> {
        if ids.is_empty() || !ids.iter().all(|id| annotations.get(*id).is_some()) {
            return None;
        }
        let removed = annotations
            .iter()
            .enumerate()
            .filter(|(_, annotation)| ids.contains(&annotation.id))
            .map(|(at, annotation)| (at, annotation.clone()))
            .collect();
        Some(Command::RemoveAnnotations(removed))
    }

    pub fn is_content_edit(&self) -> bool {
        matches!(
            self,
            Command::ReplaceTextRunContent { .. }
                | Command::ReplaceTextRunWithInsertedFont { .. }
                | Command::InsertTextRun(_)
                | Command::InsertTextRunLike { .. }
                | Command::InsertPaintedText { .. }
                | Command::RemoveTextRun(_)
                | Command::MoveTextRun { .. }
                | Command::RestyleTextRun { .. }
                | Command::InsertImage { .. }
                | Command::RemoveImage { .. }
                | Command::MoveImage { .. }
                | Command::ResizeImage { .. }
                | Command::CropImage { .. }
                | Command::ReplaceImageSource { .. }
                | Command::MovePath { .. }
                | Command::ResizePath { .. }
                | Command::RemovePath(_)
                | Command::RestorePath(_)
                | Command::PasteContent { .. }
                | Command::RemovePastedContent { .. }
                | Command::RepeatContent { .. }
                | Command::RemoveRepeatedContent { .. }
                | Command::RestackContent { .. }
                | Command::TransformContent { .. }
                | Command::SetTextStyle { .. }
                | Command::AddWatermark(_)
                | Command::RemoveWatermark(_)
                | Command::Batch(_)
        )
    }

    /// Whether this command changes items that are on a page already, which it
    /// names by a snapshot. `RestorePath`, which only undoes, does not count.
    ///
    /// Every command is listed, with no arm for the rest: whoever adds one has
    /// to say here, and the walks over the items of a command in other crates,
    /// which cannot be made to list them all, hold themselves to it.
    pub fn names_items(&self) -> bool {
        match self {
            Command::ReplaceTextRunContent { .. }
            | Command::ReplaceTextRunWithInsertedFont { .. }
            | Command::InsertTextRunLike { .. }
            | Command::RemoveTextRun(_)
            | Command::MoveTextRun { .. }
            | Command::RestyleTextRun { .. }
            | Command::RemoveImage { .. }
            | Command::MoveImage { .. }
            | Command::ResizeImage { .. }
            | Command::CropImage { .. }
            | Command::ReplaceImageSource { .. }
            | Command::MovePath { .. }
            | Command::ResizePath { .. }
            | Command::RemovePath(_)
            | Command::RestackContent { .. }
            | Command::TransformContent { .. }
            | Command::SetTextStyle { .. } => true,
            Command::Batch(children) => children.iter().any(Command::names_items),
            Command::AddAnnotation(_)
            | Command::RemoveAnnotation(_)
            | Command::ReplaceAnnotation { .. }
            | Command::RemoveAnnotations(_)
            | Command::RestoreAnnotations(_)
            | Command::RestackAnnotation { .. }
            | Command::RotatePage { .. }
            | Command::RotatePages { .. }
            | Command::InsertPage { .. }
            | Command::ImportPages { .. }
            | Command::RemovePage { .. }
            | Command::RemoveImportedPages { .. }
            | Command::RemovePages { .. }
            | Command::InsertPages { .. }
            | Command::MovePage { .. }
            | Command::MovePages { .. }
            | Command::InsertTextRun(_)
            | Command::InsertPaintedText { .. }
            | Command::InsertImage { .. }
            | Command::RestorePath(_)
            | Command::PasteContent { .. }
            | Command::RemovePastedContent { .. }
            | Command::RepeatContent { .. }
            | Command::RemoveRepeatedContent { .. }
            | Command::AddWatermark(_)
            | Command::RemoveWatermark(_)
            | Command::AddFormField(_)
            | Command::RemoveFormField(_)
            | Command::MoveFormField { .. }
            | Command::ResizeFormField { .. }
            | Command::RestyleFormField { .. }
            | Command::SetFieldValue { .. }
            | Command::RenameFormField { .. }
            | Command::SetDocumentInfo { .. } => false,
        }
    }

    /// Whether this command holds a page of the imported PDF `source`.
    ///
    /// Every command is listed, as in [`Self::names_items`]: one that holds
    /// pages and does not say so here would let a session drop a PDF that an
    /// undo still needs.
    pub fn names_imported_source(&self, source: ImportedDocumentId) -> bool {
        let pages = match self {
            Command::InsertPage { page, .. } | Command::RemovePage { page, .. } => {
                std::slice::from_ref(page)
            }
            Command::ImportPages { pages, .. }
            | Command::RemoveImportedPages { pages, .. }
            | Command::RemovePages { pages, .. }
            | Command::InsertPages { pages, .. } => pages,
            Command::Batch(children) => {
                return children
                    .iter()
                    .any(|child| child.names_imported_source(source))
            }
            Command::ReplaceTextRunContent { .. }
            | Command::ReplaceTextRunWithInsertedFont { .. }
            | Command::InsertTextRunLike { .. }
            | Command::RemoveTextRun(_)
            | Command::MoveTextRun { .. }
            | Command::RestyleTextRun { .. }
            | Command::RemoveImage { .. }
            | Command::MoveImage { .. }
            | Command::ResizeImage { .. }
            | Command::CropImage { .. }
            | Command::ReplaceImageSource { .. }
            | Command::MovePath { .. }
            | Command::ResizePath { .. }
            | Command::RemovePath(_)
            | Command::RestackContent { .. }
            | Command::TransformContent { .. }
            | Command::SetTextStyle { .. }
            | Command::AddAnnotation(_)
            | Command::RemoveAnnotation(_)
            | Command::ReplaceAnnotation { .. }
            | Command::RemoveAnnotations(_)
            | Command::RestoreAnnotations(_)
            | Command::RestackAnnotation { .. }
            | Command::RotatePage { .. }
            | Command::RotatePages { .. }
            | Command::MovePage { .. }
            | Command::MovePages { .. }
            | Command::InsertTextRun(_)
            | Command::InsertPaintedText { .. }
            | Command::InsertImage { .. }
            | Command::RestorePath(_)
            | Command::PasteContent { .. }
            | Command::RemovePastedContent { .. }
            | Command::RepeatContent { .. }
            | Command::RemoveRepeatedContent { .. }
            | Command::AddWatermark(_)
            | Command::RemoveWatermark(_)
            | Command::AddFormField(_)
            | Command::RemoveFormField(_)
            | Command::MoveFormField { .. }
            | Command::ResizeFormField { .. }
            | Command::RestyleFormField { .. }
            | Command::SetFieldValue { .. }
            | Command::RenameFormField { .. }
            | Command::SetDocumentInfo { .. } => return false,
        };
        pages.iter().any(|page| {
            matches!(page.origin, PageOrigin::Imported { source: held, .. } if held == source)
        })
    }

    /// Whether `self` may be a child of a [`Command::Batch`]: an edit of one
    /// page-content item, which is inert on the model, so a batch of them
    /// applies and undoes without ever having half-happened.
    ///
    /// Watermarks are left out because they name pages, not an item, and
    /// refuse themselves on apply; a nested batch because nothing needs one.
    /// A paste, on one page or repeated on many, likewise names pages and
    /// refuses itself, and is already one step however much it writes. A
    /// restack and a text style name several items in one step already; for the
    /// one batch a style may be in see [`Self::is_text_format`]. A crop
    /// is of one image, and nothing crops several at once.
    pub fn is_batchable(&self) -> bool {
        self.is_content_edit()
            && !matches!(
                self,
                Command::AddWatermark(_)
                    | Command::RemoveWatermark(_)
                    | Command::PasteContent { .. }
                    | Command::RemovePastedContent { .. }
                    | Command::RepeatContent { .. }
                    | Command::RemoveRepeatedContent { .. }
                    | Command::RestackContent { .. }
                    | Command::SetTextStyle { .. }
                    | Command::CropImage { .. }
                    | Command::Batch(_)
            )
    }

    /// Whether `self` gives texts the format of another (#972): the bold,
    /// italic, underline and strike of their runs, then their size, colour and
    /// letter spacing, as one step.
    ///
    /// The only [`Command::Batch`] a text style may be in. The style names its
    /// runs as the restyles leave them, so it comes last, and names every run
    /// they do. It may change nothing itself: it still says where they end up.
    pub fn is_text_format(&self) -> bool {
        matches!(self, Command::Batch(children) if is_text_format(children))
    }

    /// The clip this command writes on `page` and the box it goes to: a
    /// paste there, or a repeat that names the page.
    pub fn pasted_on(&self, page: PageId) -> Option<(&ContentClip, Rect)> {
        match self {
            Command::PasteContent {
                page: target,
                clip,
                to,
            } => (*target == page).then_some((clip, *to)),
            Command::RepeatContent { clip, places } => places
                .iter()
                .find(|(target, _)| *target == page)
                .map(|(_, to)| (clip, *to)),
            _ => None,
        }
    }

    /// Whether this command pastes content copied from an encrypted PDF. See
    /// [`ContentClip::from_encrypted`].
    fn holds_encrypted_paste(&self) -> bool {
        match self {
            Command::PasteContent { clip, .. } | Command::RepeatContent { clip, .. } => {
                clip.from_encrypted
            }
            Command::Batch(commands) => commands.iter().any(Command::holds_encrypted_paste),
            _ => false,
        }
    }

    /// Whether this command changes the membership or order of document pages.
    pub fn is_page_structure_edit(&self) -> bool {
        matches!(
            self,
            Command::InsertPage { .. }
                | Command::ImportPages { .. }
                | Command::RemovePage { .. }
                | Command::RemoveImportedPages { .. }
                | Command::RemovePages { .. }
                | Command::InsertPages { .. }
                | Command::MovePage { .. }
                | Command::MovePages { .. }
        )
    }

    /// Whether this command needs the PDF document-assembly permission
    /// (`/P` bit 11 — see `pdf_manip::document_assembly_is_allowed`).
    ///
    /// Wider than [`Self::is_page_structure_edit`] by exactly the two
    /// rotations: `RotatePage` and `RotatePages` change neither the
    /// membership nor the order of the pages, so neither is a page-structure
    /// edit, but PDF 1.7 table 22 defines the assembly permission as "insert,
    /// **rotate**, or delete pages" — the two questions genuinely have
    /// different answers and are kept as separate predicates rather than one
    /// widened to cover both.
    pub fn is_document_assembly_edit(&self) -> bool {
        self.is_page_structure_edit()
            || matches!(
                self,
                Command::RotatePage { .. } | Command::RotatePages { .. }
            )
    }

    /// Whether this command adds, removes or replaces an annotation in the
    /// session's [`crate::AnnotationSet`].
    ///
    /// The positive half of what the annotate permission (`/P` bit 6)
    /// covers. The other half is [`Self::is_form_field_edit`]: bit 6 is the
    /// floor for every form command, filling one in included — a union the
    /// gate (`pdf_save::EditClass::of`) makes, so neither predicate has to
    /// claim the other's variants.
    ///
    /// Written as an exhaustive `match` with no wildcard on purpose: the
    /// gate grants the annotate bit from this positive list, so a new
    /// variant must not compile until someone decides whether it is an
    /// annotation edit.
    pub fn is_annotation_edit(&self) -> bool {
        match self {
            Command::AddAnnotation(_)
            | Command::RemoveAnnotation(_)
            | Command::ReplaceAnnotation { .. }
            | Command::RemoveAnnotations(_)
            | Command::RestoreAnnotations(_)
            | Command::RestackAnnotation { .. } => true,
            Command::RotatePage { .. }
            | Command::RotatePages { .. }
            | Command::InsertPage { .. }
            | Command::ImportPages { .. }
            | Command::RemovePage { .. }
            | Command::RemoveImportedPages { .. }
            | Command::RemovePages { .. }
            | Command::InsertPages { .. }
            | Command::MovePage { .. }
            | Command::MovePages { .. }
            | Command::ReplaceTextRunContent { .. }
            | Command::ReplaceTextRunWithInsertedFont { .. }
            | Command::InsertTextRun { .. }
            | Command::InsertTextRunLike { .. }
            | Command::InsertPaintedText { .. }
            | Command::RemoveTextRun { .. }
            | Command::MoveTextRun { .. }
            | Command::RestyleTextRun { .. }
            | Command::InsertImage { .. }
            | Command::RemoveImage { .. }
            | Command::MoveImage { .. }
            | Command::ResizeImage { .. }
            | Command::CropImage { .. }
            | Command::ReplaceImageSource { .. }
            | Command::MovePath { .. }
            | Command::ResizePath { .. }
            | Command::RemovePath { .. }
            | Command::RestorePath { .. }
            | Command::PasteContent { .. }
            | Command::RemovePastedContent { .. }
            | Command::RepeatContent { .. }
            | Command::RemoveRepeatedContent { .. }
            | Command::RestackContent { .. }
            | Command::TransformContent { .. }
            | Command::SetTextStyle { .. }
            | Command::AddWatermark { .. }
            | Command::RemoveWatermark { .. }
            | Command::Batch { .. }
            | Command::AddFormField { .. }
            | Command::RemoveFormField { .. }
            | Command::MoveFormField { .. }
            | Command::ResizeFormField { .. }
            | Command::RestyleFormField { .. }
            | Command::SetFieldValue { .. }
            | Command::RenameFormField { .. }
            | Command::SetDocumentInfo { .. } => false,
        }
    }

    /// Whether this command edits a form field — its existence, its geometry,
    /// its appearance, its name, or the value filled into it.
    ///
    /// The form-field twin of [`Self::is_content_edit`], and it exists for the
    /// same reason: a shell has to know, *before* stepping the log, whether
    /// the command about to move is one whose result pdfium renders rather
    /// than one the shell can draw for itself.
    ///
    /// A field is a `/Widget` annotation, and pdfium rasterizes those out of
    /// the file (`FPDF_ANNOT`) exactly as it rasterizes page content. So a
    /// shell that lets pdfium own how a field looks — the only way to get the
    /// real `/AP`, the real font, the real comb and multiline layout — has to
    /// put every one of these through the same save→reopen→re-render cycle a
    /// content edit takes, or the canvas keeps showing the field as it was.
    ///
    /// Deliberately *not* grouped with `is_content_edit`: the two have the
    /// same consequence today but different meanings, and a caller that wants
    /// to treat them differently (a cheaper refresh for one, a different
    /// status message) should not have to take them apart again.
    pub fn is_form_field_edit(&self) -> bool {
        matches!(
            self,
            Command::AddFormField(_)
                | Command::RemoveFormField(_)
                | Command::MoveFormField { .. }
                | Command::ResizeFormField { .. }
                | Command::RestyleFormField { .. }
                | Command::SetFieldValue { .. }
                | Command::RenameFormField { .. }
        )
    }

    /// Applies this command's forward action to `document`.
    ///
    /// Returns `false` without mutating when the command cannot address the
    /// document it is given: a page index out of range, an empty imported
    /// batch, duplicate page identities, or a retained removal batch the
    /// document no longer matches.
    ///
    /// Every page command checks its own indices rather than letting `Vec`
    /// panic on them. The indices are the one part of a command that a
    /// caller supplies outright — `EditLog` itself only ever replays a
    /// command against the state it was recorded from — so a shell that
    /// miscomputes one must get a rejection it can report, not an abort. It
    /// matters most across the FFI boundary, where a panic cannot be caught
    /// on the other side and takes the user's unsaved document with it.
    ///
    /// The single-page removals bounds-check rather than comparing against
    /// the `Page` they carry (as `RemoveImportedPages` does). `RotatePage`
    /// mutates a `Page` in place, so a carried snapshot is not reliably
    /// equal to the live page at that index, and rejecting on that would
    /// refuse removals that are perfectly valid.
    pub fn apply(&self, document: &mut Document) -> bool {
        match self {
            Command::AddAnnotation(annotation) => {
                document.annotations.insert(annotation.clone());
            }
            Command::RemoveAnnotation(annotation) => {
                document.annotations.remove(annotation.id);
            }
            Command::ReplaceAnnotation { before, after } => {
                // In place, not remove-then-insert: the latter would move the
                // annotation to the end of the set on every move/resize/
                // restyle, changing paint order and leaving undo unable to put
                // it back. The fallback covers the degenerate case where the
                // id did change, so an edit is never silently dropped.
                if document.annotations.replace(after.clone()).is_none() {
                    document.annotations.remove(before.id);
                    document.annotations.insert(after.clone());
                }
            }
            // All or nothing: a group with one member already gone (or, on
            // restore, already back) is a log that no longer matches the
            // set, and half-applying it would leave the thread split.
            Command::RemoveAnnotations(removed) => {
                let ids: Vec<AnnotationId> = removed.iter().map(|(_, a)| a.id).collect();
                if ids.is_empty() || !ids.iter().all(|id| document.annotations.get(*id).is_some()) {
                    return false;
                }
                document.annotations.take(&ids);
            }
            Command::RestoreAnnotations(removed) => {
                if removed.is_empty()
                    || removed
                        .iter()
                        .any(|(_, a)| document.annotations.get(a.id).is_some())
                {
                    return false;
                }
                document.annotations.restore(removed.clone());
            }
            Command::RestackAnnotation { id, from, to } => {
                if document.annotations.iter().nth(*from).map(|a| a.id) != Some(*id)
                    || !document.annotations.move_to(*from, *to)
                {
                    return false;
                }
            }
            Command::RotatePage {
                page,
                delta_degrees,
            } => {
                if let Some(p) = document.pages.iter_mut().find(|p| p.id == *page) {
                    p.rotation = p.rotation.rotated_by(*delta_degrees);
                }
            }
            Command::RotatePages {
                pages,
                delta_degrees,
            } => {
                // Checked in full before a single page is turned, unlike the
                // single-page variant above, which cannot report a missing id
                // at all and leaves that to its caller. A block command has a
                // failure the single one does not: turning the first three
                // pages of a run and then meeting an id the document no
                // longer holds would leave the document half-rotated *and*
                // the caller told nothing happened.
                //
                // Repeats are rejected rather than deduplicated: a list with
                // the same page in it twice is a caller that computed its
                // block wrong, and turning that page a half-turn while its
                // neighbours take a quarter is never what was meant.
                let mut named = HashSet::new();
                if pages.is_empty() || !pages.iter().all(|page| named.insert(*page)) {
                    return false;
                }
                if !pages
                    .iter()
                    .all(|page| document.pages.iter().any(|held| held.id == *page))
                {
                    return false;
                }
                for page in document
                    .pages
                    .iter_mut()
                    .filter(|page| named.contains(&page.id))
                {
                    page.rotation = page.rotation.rotated_by(*delta_degrees);
                }
            }
            Command::InsertPage {
                index,
                page,
                annotations,
                form_fields,
            } => {
                // `>` not `>=`: inserting at `len` appends, which is valid.
                if *index > document.pages.len()
                    || !page_ids_are_unique(document.pages.iter().chain(std::iter::once(page)))
                {
                    return false;
                }
                document.pages.insert(*index, page.clone());
                // Spends the id whether this command minted it or merely
                // carries one back (a `RemovePage` inverse), which is a
                // no-op in the second case — the counter is already past it.
                document.claim_page_ids(std::iter::once(page));
                // After the page, never before: these name a page id that
                // has to be in the document for the result to be saveable at
                // all, which is the whole reason they travel with it.
                document.annotations.restore(annotations.clone());
                document.form_fields.restore(form_fields.clone());
            }
            Command::ImportPages { index, pages } => {
                if pages.is_empty()
                    || *index > document.pages.len()
                    || !page_ids_are_unique(document.pages.iter().chain(pages))
                {
                    return false;
                }
                document.pages.splice(*index..*index, pages.clone());
                // The import itself was built off the document — possibly on
                // a worker thread, from a cursor read before the pages
                // existed. Claiming here is what makes the counter right
                // without the caller having to count what it minted.
                document.claim_page_ids(pages.iter());
            }
            Command::RemovePage { index, .. } => {
                if *index >= document.pages.len() {
                    return false;
                }
                let removed = document.pages.remove(*index);
                // Keyed off the page actually removed rather than the one
                // this command carries: `index` is what addresses the
                // document, and the carried copy exists for the inverse.
                // A linear log replays in order, so what comes out here is
                // exactly what `Command::remove_page` captured.
                document.annotations.take_page(removed.id);
                document.form_fields.take_page(removed.id);
            }
            Command::RemoveImportedPages { index, pages } => {
                let Some(end) = index.checked_add(pages.len()) else {
                    return false;
                };
                if pages.is_empty() || document.pages.get(*index..end) != Some(pages.as_slice()) {
                    return false;
                }
                document.pages.drain(*index..end);
            }
            Command::RemovePages { index, pages, .. } => {
                let Some(end) = index.checked_add(pages.len()) else {
                    return false;
                };
                if pages.is_empty() || end > document.pages.len() {
                    return false;
                }
                // Keyed off the pages actually removed rather than the ones
                // this command carries, for the same reason `RemovePage` is:
                // `index` is what addresses the document, and the carried
                // copies exist for the inverse.
                for removed in document.pages.drain(*index..end).collect::<Vec<_>>() {
                    document.annotations.take_page(removed.id);
                    document.form_fields.take_page(removed.id);
                }
            }
            Command::InsertPages {
                index,
                pages,
                annotations,
                form_fields,
            } => {
                if pages.is_empty()
                    || *index > document.pages.len()
                    || !page_ids_are_unique(document.pages.iter().chain(pages))
                {
                    return false;
                }
                document.pages.splice(*index..*index, pages.clone());
                // A no-op in practice — this command only ever restores pages
                // the document already minted — but the counter must never be
                // behind a page that is in the document, whatever put it there.
                document.claim_page_ids(pages.iter());
                // After the pages, never before — see `InsertPage`.
                document.annotations.restore(annotations.clone());
                document.form_fields.restore(form_fields.clone());
            }
            Command::MovePage { from, to } => {
                // Both bounds are `len - 1`: a move re-inserts into a vector
                // one shorter than the one `to` was chosen against.
                if *from >= document.pages.len() || *to >= document.pages.len() {
                    return false;
                }
                let page = document.pages.remove(*from);
                document.pages.insert(*to, page);
            }
            Command::MovePages { from, count, to } => {
                let len = document.pages.len();
                let Some(source_end) = from.checked_add(*count) else {
                    return false;
                };
                if *count == 0 || source_end > len || *to > len - *count || from == to {
                    return false;
                }

                if from < to {
                    document.pages[*from..*to + *count].rotate_left(*count);
                } else {
                    document.pages[*to..source_end].rotate_right(*count);
                }
            }
            // Inert by design, not by omission: the model carries no page
            // content to mutate (see the variants' docs above). Recording
            // the command in the log is the entire forward action; the file
            // is changed by `pdf-edit` during the save rewrite.
            Command::ReplaceTextRunContent { .. }
            | Command::ReplaceTextRunWithInsertedFont { .. }
            | Command::InsertTextRun(_)
            | Command::InsertTextRunLike { .. }
            | Command::InsertPaintedText { .. }
            | Command::RemoveTextRun(_)
            | Command::MoveTextRun { .. }
            | Command::RestyleTextRun { .. }
            | Command::InsertImage { .. }
            | Command::RemoveImage { .. }
            | Command::MoveImage { .. }
            | Command::ResizeImage { .. }
            | Command::ReplaceImageSource { .. }
            | Command::MovePath { .. }
            | Command::ResizePath { .. }
            | Command::RemovePath(_)
            | Command::RestorePath(_) => {}
            // Inert too; refused when no page could be painted with it.
            Command::CropImage { crop, .. } => {
                if !crop.is_valid() {
                    return false;
                }
            }
            // Inert too; one that names nothing, or items of two pages, is
            // refused before the log can record it.
            Command::RestackContent {
                runs,
                images,
                paths,
                ..
            } => {
                let mut pages = runs
                    .iter()
                    .map(|run| run.page)
                    .chain(images.iter().map(|image| image.page))
                    .chain(paths.iter().map(|path| path.page));
                let Some(first) = pages.next() else {
                    return false;
                };
                if !pages.all(|page| page == first) {
                    return false;
                }
            }
            // Inert too; refused when it names nothing or items of two pages,
            // or when its matrix could not be drawn through.
            Command::TransformContent { items, by } => {
                let Some(first) = items.first() else {
                    return false;
                };
                if !by.is_invertible() || !items.iter().all(|item| item.page() == first.page()) {
                    return false;
                }
            }
            // Inert too; refused when it names nothing, runs of two pages, or
            // no change that could be written.
            Command::SetTextStyle { .. } => {
                if !is_sound_text_style(self) || !changes_text(self) {
                    return false;
                }
            }
            // Inert like its children; refusing a malformed batch is the
            // whole forward action, so an empty or mixed one is never logged.
            Command::Batch(children) => {
                let batchable = !children.is_empty() && children.iter().all(Command::is_batchable);
                if !batchable && !is_text_format(children) {
                    return false;
                }
            }
            // Inert too; a paste onto a page the document does not hold, or
            // to nowhere, is refused before the log can record it.
            Command::PasteContent { page, clip, to }
            | Command::RemovePastedContent { page, clip, to } => {
                let finite = [to.x, to.y, clip.bbox.x, clip.bbox.y]
                    .iter()
                    .all(|value| value.is_finite());
                if !finite || clip.pdf.is_empty() || document.render_index(*page).is_none() {
                    return false;
                }
            }
            // As a paste, for every page at once. The known pages are put in
            // a set: "all other pages" of a long document names hundreds.
            Command::RepeatContent { clip, places }
            | Command::RemoveRepeatedContent { clip, places } => {
                let finite = |rect: &Rect| rect.x.is_finite() && rect.y.is_finite();
                if places.is_empty() || clip.pdf.is_empty() || !finite(&clip.bbox) {
                    return false;
                }
                let mut free: HashSet<PageId> = document.pages.iter().map(|page| page.id).collect();
                if !places
                    .iter()
                    .all(|(page, to)| finite(to) && free.remove(page))
                {
                    return false;
                }
            }
            // Still inert — the check is the whole of the forward action.
            Command::AddWatermark(watermark) | Command::RemoveWatermark(watermark) => {
                if !watermark.can_apply_to(document) {
                    return false;
                }
            }
            Command::AddFormField(field) => {
                document.form_fields.insert(field.clone());
            }
            Command::RemoveFormField(field) => {
                document.form_fields.remove(field.id);
            }
            Command::MoveFormField { id, from, to } | Command::ResizeFormField { id, from, to } => {
                if let Some(field) = document.form_fields.get_mut(*id) {
                    field.rect = *to;
                    // A radio group's buttons are widgets with boxes of their
                    // own: each keeps its place inside the group, or the
                    // group would move without them. The inverse maps `to`
                    // back onto `from`, so undo puts them back.
                    if let FormFieldKind::RadioGroup { options } = &mut field.kind {
                        for option in options {
                            option.rect = refit(option.rect, *from, *to);
                        }
                    }
                }
            }
            Command::RestyleFormField { id, to, .. } => {
                if let Some(field) = document.form_fields.get_mut(*id) {
                    field.style = *to;
                }
            }
            Command::SetFieldValue { id, to, .. } => {
                if let Some(field) = document.form_fields.get_mut(*id) {
                    field.value = to.clone();
                }
            }
            Command::RenameFormField { id, to, .. } => {
                if let Some(field) = document.form_fields.get_mut(*id) {
                    field.name = to.clone();
                }
            }
            // Inert for the same reason as the page-content variants above:
            // the model carries no `DocumentInfo` to mutate. `pdf-save`
            // applies `after` to `/Info` during the write.
            Command::SetDocumentInfo { .. } => {}
        }
        true
    }

    /// Computes the inverse command — applying it undoes `self`.
    ///
    /// `ReplaceImageSource` is its own inverse: like every page-content
    /// command it is inert on the model, and undo works by popping it off
    /// the queue, so no "put the old picture back" command is ever written.
    pub fn inverse(&self) -> Command {
        match self {
            Command::AddAnnotation(annotation) => Command::RemoveAnnotation(annotation.clone()),
            Command::RemoveAnnotation(annotation) => Command::AddAnnotation(annotation.clone()),
            Command::ReplaceAnnotation { before, after } => Command::ReplaceAnnotation {
                before: after.clone(),
                after: before.clone(),
            },
            Command::RemoveAnnotations(removed) => Command::RestoreAnnotations(removed.clone()),
            Command::RestoreAnnotations(removed) => Command::RemoveAnnotations(removed.clone()),
            Command::RestackAnnotation { id, from, to } => Command::RestackAnnotation {
                id: *id,
                from: *to,
                to: *from,
            },
            Command::RotatePage {
                page,
                delta_degrees,
            } => Command::RotatePage {
                page: *page,
                delta_degrees: -delta_degrees,
            },
            Command::RotatePages {
                pages,
                delta_degrees,
            } => Command::RotatePages {
                pages: pages.clone(),
                delta_degrees: -delta_degrees,
            },
            Command::InsertPage {
                index,
                page,
                annotations,
                form_fields,
            } => Command::RemovePage {
                index: *index,
                page: page.clone(),
                annotations: annotations.clone(),
                form_fields: form_fields.clone(),
            },
            Command::ImportPages { index, pages } => Command::RemoveImportedPages {
                index: *index,
                pages: pages.clone(),
            },
            Command::RemovePage {
                index,
                page,
                annotations,
                form_fields,
            } => Command::InsertPage {
                index: *index,
                page: page.clone(),
                annotations: annotations.clone(),
                form_fields: form_fields.clone(),
            },
            Command::RemoveImportedPages { index, pages } => Command::ImportPages {
                index: *index,
                pages: pages.clone(),
            },
            Command::RemovePages {
                index,
                pages,
                annotations,
                form_fields,
            } => Command::InsertPages {
                index: *index,
                pages: pages.clone(),
                annotations: annotations.clone(),
                form_fields: form_fields.clone(),
            },
            Command::InsertPages {
                index,
                pages,
                annotations,
                form_fields,
            } => Command::RemovePages {
                index: *index,
                pages: pages.clone(),
                annotations: annotations.clone(),
                form_fields: form_fields.clone(),
            },
            Command::MovePage { from, to } => Command::MovePage {
                from: *to,
                to: *from,
            },
            Command::MovePages { from, count, to } => Command::MovePages {
                from: *to,
                count: *count,
                to: *from,
            },
            // The item snapshot doubles as the "before" value, so undoing a
            // content edit means re-targeting the same item with the two
            // values swapped — the same shape `ReplaceAnnotation` uses.
            Command::ReplaceTextRunContent { item, after } => {
                let mut replaced = item.clone();
                replaced.text = after.clone();
                Command::ReplaceTextRunContent {
                    item: replaced,
                    after: item.text.clone(),
                }
            }
            Command::ReplaceTextRunWithInsertedFont { item, after } => {
                let mut replaced = item.clone();
                replaced.text = after.clone();
                Command::ReplaceTextRunWithInsertedFont {
                    item: replaced,
                    after: item.text.clone(),
                }
            }
            Command::InsertTextRun(run) => Command::RemoveTextRun(run.clone()),
            Command::InsertTextRunLike { item, .. } | Command::InsertPaintedText { item, .. } => {
                Command::RemoveTextRun(item.clone())
            }
            Command::RemoveTextRun(run) => Command::InsertTextRun(run.clone()),
            // The same swap `MoveImage` makes, and for the same reason: the
            // item snapshot carries the box it came from, so undoing is
            // re-targeting the run where this command left it and sending it
            // back. Only the origin is read, so the untouched width/height
            // ride along unchanged.
            Command::MoveTextRun { item, to } => {
                let mut moved = item.clone();
                moved.bbox = Rect {
                    x: to.x,
                    y: to.y,
                    ..item.bbox
                };
                Command::MoveTextRun {
                    item: moved,
                    to: item.bbox,
                }
            }
            // The same run, the looks swapped. Undo pops the entry rather
            // than writing this, so the run snapshot is never re-resolved.
            Command::RestyleTextRun { item, from, to } => Command::RestyleTextRun {
                item: item.clone(),
                from: *to,
                to: *from,
            },
            Command::InsertImage { item, source } => Command::RemoveImage {
                item: item.clone(),
                source: source.clone(),
            },
            Command::RemoveImage { item, source } => Command::InsertImage {
                item: item.clone(),
                source: source.clone(),
            },
            Command::MoveImage { item, to } => {
                let mut moved = item.clone();
                moved.bbox = *to;
                Command::MoveImage {
                    item: moved,
                    to: item.bbox,
                }
            }
            Command::ResizeImage { item, to } => {
                let mut resized = item.clone();
                resized.bbox = *to;
                Command::ResizeImage {
                    item: resized,
                    to: item.bbox,
                }
            }
            // Its own inverse, and never written as one: undo pops the
            // replacement out of the queue instead, which leaves the file's
            // original image in place. See the variant's doc.
            Command::ReplaceImageSource { .. } => self.clone(),
            // Nor does it say what was hidden before.
            Command::CropImage { .. } => self.clone(),
            // The same standing: inert, and popped out of the queue on undo.
            Command::RestackContent { .. } => self.clone(),
            // The same standing. Its items' boxes after it are not known
            // here, so the matrix that would take them back names nothing.
            Command::TransformContent { .. } => self.clone(),
            // Nor are the sizes and colours the runs had.
            Command::SetTextStyle { .. } => self.clone(),
            // Only the origin of `to` is read, so the untouched size rides
            // along — the same swap `MoveTextRun` makes.
            Command::MovePath { item, to } => {
                let mut moved = item.clone();
                moved.bbox = Rect {
                    x: to.x,
                    y: to.y,
                    ..item.bbox
                };
                Command::MovePath {
                    item: moved,
                    to: item.bbox,
                }
            }
            Command::ResizePath { item, to } => {
                let mut resized = item.clone();
                resized.bbox = *to;
                Command::ResizePath {
                    item: resized,
                    to: item.bbox,
                }
            }
            Command::RemovePath(path) => Command::RestorePath(path.clone()),
            Command::Batch(children) => {
                Command::Batch(children.iter().rev().map(Command::inverse).collect())
            }
            Command::RestorePath(path) => Command::RemovePath(path.clone()),
            Command::PasteContent { page, clip, to } => Command::RemovePastedContent {
                page: *page,
                clip: clip.clone(),
                to: *to,
            },
            Command::RemovePastedContent { page, clip, to } => Command::PasteContent {
                page: *page,
                clip: clip.clone(),
                to: *to,
            },
            Command::RepeatContent { clip, places } => Command::RemoveRepeatedContent {
                clip: clip.clone(),
                places: places.clone(),
            },
            Command::RemoveRepeatedContent { clip, places } => Command::RepeatContent {
                clip: clip.clone(),
                places: places.clone(),
            },
            Command::AddWatermark(watermark) => Command::RemoveWatermark(watermark.clone()),
            Command::RemoveWatermark(watermark) => Command::AddWatermark(watermark.clone()),
            Command::AddFormField(field) => Command::RemoveFormField(field.clone()),
            Command::RemoveFormField(field) => Command::AddFormField(field.clone()),
            Command::MoveFormField { id, from, to } => Command::MoveFormField {
                id: *id,
                from: *to,
                to: *from,
            },
            Command::ResizeFormField { id, from, to } => Command::ResizeFormField {
                id: *id,
                from: *to,
                to: *from,
            },
            Command::RestyleFormField { id, from, to } => Command::RestyleFormField {
                id: *id,
                from: *to,
                to: *from,
            },
            Command::SetFieldValue { id, from, to } => Command::SetFieldValue {
                id: *id,
                from: to.clone(),
                to: from.clone(),
            },
            Command::RenameFormField { id, from, to } => Command::RenameFormField {
                id: *id,
                from: to.clone(),
                to: from.clone(),
            },
            Command::SetDocumentInfo { before, after } => Command::SetDocumentInfo {
                before: after.clone(),
                after: before.clone(),
            },
        }
    }
}

/// The undoable command log for a `Document`. Recording a new command via
/// `apply` clears the redo stack (standard undo/redo semantics — a fresh
/// edit invalidates any previously-undone future).
///
/// [`Self::entries`] holds one command per edited item — what a save
/// replays. The undo history is kept beside it, one step per edit the reader
/// made: an [`Self::amend_step`] folds a further edit of an item into its
/// entry and is still a step of its own, so Undo takes back a resize without
/// the move before it; a plain [`Self::amend`] folds into the step that
/// queued the entry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EditLog {
    entries: Vec<Command>,
    steps: Vec<Step>,
    redo_stack: Vec<Redo>,
}

/// One undoable step of an [`EditLog`], newest last.
#[derive(Debug, Clone, PartialEq)]
enum Step {
    /// The last entry was pushed by `apply` or `redo`.
    Applied,
    /// The entry at `index` was amended; `previous` is what it held before.
    Amended {
        index: usize,
        previous: Box<Command>,
    },
}

/// One undone step, waiting to be redone.
#[derive(Debug, Clone, PartialEq)]
enum Redo {
    Applied(Command),
    /// The entry at `index` held `next` before the amendment was undone.
    Amended {
        index: usize,
        next: Command,
    },
}

impl EditLog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies `command` to `document` and records it as undoable.
    /// Returns `false` when the command is rejected without mutation.
    pub fn apply(&mut self, document: &mut Document, command: Command) -> bool {
        if !command.apply(document) {
            return false;
        }
        self.entries.push(command);
        self.steps.push(Step::Applied);
        self.redo_stack.clear();
        true
    }

    /// Undoes the most recent step, if any: a command by applying its
    /// inverse to `document`, an amendment by putting back the entry it
    /// replaced — page-content commands are inert on `apply`, so there is
    /// nothing else to unwind. Returns `true` if a step was undone.
    pub fn undo(&mut self, document: &mut Document) -> bool {
        match self.steps.pop() {
            Some(Step::Applied) => {
                let command = self.entries.pop().expect("an applied step has its entry");
                if !command.inverse().apply(document) {
                    self.entries.push(command);
                    self.steps.push(Step::Applied);
                    return false;
                }
                self.redo_stack.push(Redo::Applied(command));
                true
            }
            Some(Step::Amended { index, previous }) => {
                let next = std::mem::replace(&mut self.entries[index], *previous);
                self.redo_stack.push(Redo::Amended { index, next });
                true
            }
            None => false,
        }
    }

    /// Re-applies the most recently undone step, if any. Returns `true` if
    /// a step was redone.
    pub fn redo(&mut self, document: &mut Document) -> bool {
        match self.redo_stack.pop() {
            Some(Redo::Applied(command)) => {
                if !command.apply(document) {
                    self.redo_stack.push(Redo::Applied(command));
                    return false;
                }
                self.entries.push(command);
                self.steps.push(Step::Applied);
                true
            }
            Some(Redo::Amended { index, next }) => {
                let previous = Box::new(std::mem::replace(&mut self.entries[index], next));
                self.steps.push(Step::Amended { index, previous });
                true
            }
            None => false,
        }
    }

    /// Replaces the page-content command at `index` with `command`, folding a
    /// further edit of the same item into the entry already describing it
    /// instead of queueing a second one. Returns `false` — changing nothing —
    /// when `index` is out of range or either command is not a page-content
    /// edit.
    ///
    /// **Why a second entry is not an option.** `pdf-save` replays queued
    /// content commands in order against a document it mutates as it goes,
    /// re-resolving each one's `item` by content and geometry against that
    /// progressively-edited state (`pdf-edit`'s own "the item is what
    /// identifies the target, not its id"). A second command still carrying
    /// the *pre-first-edit* snapshot — which is all a shell has, there being
    /// no re-parse between the two edits — would resolve against nothing and
    /// take the whole save down with it. Amending keeps exactly one command
    /// per item, still keyed to the untouched original.
    ///
    /// **Why amending in place is safe here and nowhere else.** The nine
    /// page-content variants are inert on `apply` (see their own docs): the
    /// log entry *is* the edit, so there is no applied effect on the model to
    /// unwind before swapping it. Every other variant has already mutated the
    /// document, and replacing its entry would leave the log describing a
    /// past the model never had. Hence the `is_content_edit` guard on both
    /// sides.
    ///
    /// The redo stack is cleared, exactly as [`Self::apply`] does — an
    /// amendment is a fresh edit, and a fresh edit invalidates any
    /// previously-undone future. Undo granularity is the deliberate cost:
    /// successive edits of one item coalesce into a single undo step whose
    /// inverse restores the value the item had before *any* of them, since
    /// `item` never stops being the original snapshot. [`Self::amend_step`]
    /// is the same fold kept as a step of its own.
    pub fn amend(&mut self, index: usize, command: Command) -> bool {
        self.replace_entry(index, command).is_some()
    }

    /// [`Self::amend`], recorded as an undo step of its own: undoing it puts
    /// back the entry it replaced, so a move and then a resize of one image
    /// are taken back one at a time. The queue still holds one command per
    /// item, which is all a save replays.
    pub fn amend_step(&mut self, index: usize, command: Command) -> bool {
        let Some(previous) = self.replace_entry(index, command) else {
            return false;
        };
        self.steps.push(Step::Amended {
            index,
            previous: Box::new(previous),
        });
        true
    }

    fn replace_entry(&mut self, index: usize, command: Command) -> Option<Command> {
        let existing = self.entries.get_mut(index)?;
        if !existing.is_content_edit() || !command.is_content_edit() {
            return None;
        }
        let previous = std::mem::replace(existing, command);
        self.redo_stack.clear();
        Some(previous)
    }

    /// Drops every undone command, as a fresh edit would — for a caller that
    /// records that edit somewhere other than this log.
    pub fn discard_redo(&mut self) {
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.steps.is_empty()
    }

    /// How many steps [`Self::undo`] could take back now. It grows by one
    /// with every `apply`, `redo` and [`Self::amend_step`] — the last leaves
    /// [`Self::entries`] as long as it was — and not with a plain
    /// [`Self::amend`], which folds into a step already there. A caller that
    /// keeps something per step beside the log (a preview's marks) keys on
    /// this, not on the queue's length.
    pub fn undo_depth(&self) -> usize {
        self.steps.len()
    }

    /// How many undo steps, newest first, reach back to the one that queued
    /// entry `index`, that step included — what a plain [`Self::amend`] of
    /// the entry changes the state of. `None` without such an entry.
    pub fn steps_since_entry(&self, index: usize) -> Option<usize> {
        let position = self
            .steps
            .iter()
            .enumerate()
            .filter(|(_, step)| matches!(step, Step::Applied))
            .nth(index)?
            .0;
        Some(self.steps.len() - position)
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn entries(&self) -> &[Command] {
        &self.entries
    }

    /// Whether any recorded paste holds content from an encrypted PDF.
    /// Undone ones count while a redo can still bring them back.
    pub fn holds_encrypted_paste(&self) -> bool {
        self.recorded().any(Command::holds_encrypted_paste)
    }

    /// Whether any recorded command holds a page of the imported PDF
    /// `source`, undone ones included: while one does, an undo or a redo can
    /// put that page back, so the PDF must be kept.
    pub fn names_imported_source(&self, source: ImportedDocumentId) -> bool {
        self.recorded()
            .any(|command| command.names_imported_source(source))
    }

    /// Every command this log still holds: the queue, what a redo can bring
    /// back, and what undoing an amendment would.
    fn recorded(&self) -> impl Iterator<Item = &Command> {
        self.entries
            .iter()
            .chain(self.redo_stack.iter().map(|redo| match redo {
                Redo::Applied(command) | Redo::Amended { next: command, .. } => command,
            }))
            .chain(self.steps.iter().filter_map(|step| match step {
                Step::Amended { previous, .. } => Some(previous.as_ref()),
                Step::Applied => None,
            }))
    }

    /// The command a call to [`Self::undo`] would step right now, without
    /// stepping it — `None` if there is nothing to undo.
    ///
    /// Read-only: does not pop `entries` or touch `redo_stack`. A caller that
    /// needs to react differently depending on *what kind* of command is
    /// about to move (T-163: content edits force a re-render, annotation
    /// edits do not) has to know that before calling `undo`, since `undo`
    /// only reports whether a step happened, not what it was.
    pub fn peek_undo(&self) -> Option<&Command> {
        match self.steps.last()? {
            Step::Applied => self.entries.last(),
            Step::Amended { index, .. } => self.entries.get(*index),
        }
    }

    /// The command a call to [`Self::redo`] would step right now, without
    /// stepping it — `None` if there is nothing to redo. The redo twin of
    /// [`Self::peek_undo`].
    pub fn peek_redo(&self) -> Option<&Command> {
        match self.redo_stack.last()? {
            Redo::Applied(command) | Redo::Amended { next: command, .. } => Some(command),
        }
    }
}

#[cfg(test)]
mod repeat_tests;
#[cfg(test)]
#[path = "edit_log/text_style_tests.rs"]
mod text_style_tests;

#[cfg(test)]
mod restyle_tests;

#[cfg(test)]
mod source_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotation::{AnnotationId, AnnotationKind, Color};
    use crate::content::ImageSource;
    use crate::content::{ContentItemId, FontKind};
    use crate::document::{ImportedDocumentId, Orientation, PageSize, Rotation};
    use crate::form::{FontFamily, FormFieldKind};

    fn sample_annotation(id: u64, page: PageId) -> Annotation {
        Annotation {
            id: AnnotationId(id),
            page,
            kind: AnnotationKind::Highlight {
                comment: None,
                opacity: crate::annotation::Opacity::OPAQUE,
                rect: Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 10.0,
                    height: 10.0,
                },
                color: Color { r: 255, g: 0, b: 0 },
            },
        }
    }

    fn imported_page(id: u32, source_page: u32) -> Page {
        imported_page_from(id, 7, source_page)
    }

    fn imported_page_from(id: u32, source: u64, source_page: u32) -> Page {
        Page::imported(
            PageId(id),
            ImportedDocumentId(source),
            source_page,
            PageSize::A4,
            Orientation::Portrait,
            Rotation::None,
        )
    }

    /// A `RemovePage` for a page carrying nothing — for the cases that only
    /// exercise index validation or command classification, where reaching
    /// for [`Command::remove_page`] would mean building a document just to
    /// read two empty vectors out of it.
    /// An `InsertPage` wearing an id this test chose, which
    /// [`Command::insert_blank_page`] deliberately does not let production
    /// code do — a test that pins `apply`'s own validation (a duplicate id,
    /// an out-of-range index) has to be able to build the bad command.
    fn a_blank_insert(index: usize, page: Page) -> Command {
        Command::InsertPage {
            index,
            page,
            annotations: Vec::new(),
            form_fields: Vec::new(),
        }
    }

    fn a_remove_page(index: usize, page: Page) -> Command {
        Command::RemovePage {
            index,
            page,
            annotations: Vec::new(),
            form_fields: Vec::new(),
        }
    }

    fn document_with_pages(ids: &[u32]) -> Document {
        Document::with_pages(
            ids.iter()
                .map(|id| Page::blank(PageId(*id), PageSize::A4, Orientation::Portrait))
                .collect(),
        )
    }

    /// The document is the only thing that knows which ids are spent, so the
    /// commands that put pages into it are what keep that true — including
    /// for pages minted somewhere the document could not be held, which is
    /// how a shell builds an import on a worker thread.
    #[test]
    fn applying_an_import_claims_the_ids_it_carries() {
        let mut document = document_with_pages(&[0]);

        assert!(Command::ImportPages {
            index: 1,
            pages: vec![imported_page(40, 0), imported_page(41, 1)],
        }
        .apply(&mut document));

        assert_eq!(document.allocate_page_id(), Some(PageId(42)));
    }

    #[test]
    fn applying_an_insert_claims_the_id_it_carries() {
        let mut document = Document::blank();
        let command =
            Command::insert_blank_page(&mut document, 0, PageSize::A4, Orientation::Portrait)
                .expect("a blank document has ids to spare");

        assert!(command.apply(&mut document));

        assert_eq!(document.allocate_page_id(), Some(PageId(1)));
    }

    #[test]
    fn insert_blank_page_takes_its_id_from_the_document() {
        let mut document = document_with_pages(&[0, 1, 2]);
        document.pages.truncate(1);

        let command =
            Command::insert_blank_page(&mut document, 1, PageSize::A4, Orientation::Portrait)
                .expect("a document with two spent ids has more");

        let Command::InsertPage { page, .. } = &command else {
            panic!("insert_blank_page must build an InsertPage");
        };
        assert_eq!(
            page.id,
            PageId(3),
            "not PageId(1), which the base PDF still owns"
        );
    }

    #[test]
    fn insert_blank_page_is_refused_when_the_page_id_space_is_exhausted() {
        let mut document = Document::with_pages(vec![Page::blank(
            PageId(u32::MAX),
            PageSize::A4,
            Orientation::Portrait,
        )]);

        assert!(
            Command::insert_blank_page(&mut document, 1, PageSize::A4, Orientation::Portrait)
                .is_none()
        );
    }

    /// Undo is not a refund. The base PDF a save replays against still owns
    /// the id, so re-minting it makes every later save refuse the document.
    #[test]
    fn undoing_an_insert_does_not_return_its_id_to_the_pool() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        let command =
            Command::insert_blank_page(&mut document, 0, PageSize::A4, Orientation::Portrait)
                .expect("a blank document has ids to spare");
        log.apply(&mut document, command);

        assert!(log.undo(&mut document));

        assert!(document.pages.is_empty());
        assert_eq!(document.allocate_page_id(), Some(PageId(1)));
    }

    fn page_ids(document: &Document) -> Vec<PageId> {
        document.pages.iter().map(|page| page.id).collect()
    }

    fn rotations(document: &Document) -> Vec<Rotation> {
        document.pages.iter().map(|page| page.rotation).collect()
    }

    #[test]
    fn undo_redo_round_trip_add_annotation() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        let annotation = sample_annotation(1, PageId(0));

        log.apply(&mut document, Command::AddAnnotation(annotation.clone()));
        assert_eq!(document.annotations.len(), 1);
        assert!(log.can_undo());
        assert!(!log.can_redo());

        let undone = log.undo(&mut document);
        assert!(undone);
        assert!(document.annotations.is_empty());
        assert!(!log.can_undo());
        assert!(log.can_redo());

        let redone = log.redo(&mut document);
        assert!(redone);
        assert_eq!(document.annotations.len(), 1);
        assert_eq!(document.annotations.get(AnnotationId(1)), Some(&annotation));
    }

    #[test]
    fn discard_redo_drops_the_undone_commands_and_keeps_the_applied_ones() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        log.apply(
            &mut document,
            Command::AddAnnotation(sample_annotation(1, PageId(0))),
        );
        log.apply(
            &mut document,
            Command::AddAnnotation(sample_annotation(2, PageId(0))),
        );
        assert!(log.undo(&mut document));

        log.discard_redo();

        assert!(!log.can_redo());
        assert_eq!(log.entries().len(), 1);
        assert_eq!(document.annotations.len(), 1);
    }

    #[test]
    fn undo_restores_removed_annotation_via_stored_inverse_data() {
        let mut document = Document::blank();
        let annotation = sample_annotation(7, PageId(0));
        document.annotations.insert(annotation.clone());

        let mut log = EditLog::new();
        log.apply(&mut document, Command::RemoveAnnotation(annotation.clone()));
        assert!(document.annotations.is_empty());

        log.undo(&mut document);
        assert_eq!(document.annotations.len(), 1);
        assert_eq!(document.annotations.get(AnnotationId(7)), Some(&annotation));
    }

    #[test]
    fn undo_restores_annotation_before_an_edit() {
        let mut document = Document::blank();
        let before = sample_annotation(8, PageId(0));
        let mut after = before.clone();
        if let AnnotationKind::Highlight { rect, .. } = &mut after.kind {
            rect.x = 42.0;
        }
        document.annotations.insert(before.clone());
        let mut log = EditLog::new();

        log.apply(
            &mut document,
            Command::ReplaceAnnotation {
                before: before.clone(),
                after: after.clone(),
            },
        );
        assert_eq!(document.annotations.get(before.id), Some(&after));

        log.undo(&mut document);
        assert_eq!(document.annotations.get(before.id), Some(&before));

        log.redo(&mut document);
        assert_eq!(document.annotations.get(before.id), Some(&after));
    }

    /// An edit must not reorder the set: `AnnotationSet` guarantees ordering
    /// for deterministic save output, and the shells paint in set order.
    #[test]
    fn an_edit_and_its_undo_both_keep_the_annotation_in_place() {
        let mut document = Document::blank();
        let before = sample_annotation(8, PageId(0));
        let mut after = before.clone();
        if let AnnotationKind::Highlight { rect, .. } = &mut after.kind {
            rect.x = 42.0;
        }
        document.annotations.insert(sample_annotation(7, PageId(0)));
        document.annotations.insert(before.clone());
        document.annotations.insert(sample_annotation(9, PageId(0)));
        let order: Vec<_> = document.annotations.iter().map(|a| a.id).collect();
        let mut log = EditLog::new();

        log.apply(
            &mut document,
            Command::ReplaceAnnotation {
                before: before.clone(),
                after,
            },
        );
        assert_eq!(
            document
                .annotations
                .iter()
                .map(|a| a.id)
                .collect::<Vec<_>>(),
            order,
            "applying an edit must not move the annotation"
        );

        log.undo(&mut document);
        assert_eq!(
            document
                .annotations
                .iter()
                .map(|a| a.id)
                .collect::<Vec<_>>(),
            order,
            "undoing an edit must not move the annotation either"
        );
    }

    #[test]
    fn the_inverse_of_an_edit_swaps_its_before_and_after() {
        let before = sample_annotation(8, PageId(0));
        let mut after = before.clone();
        if let AnnotationKind::Highlight { rect, .. } = &mut after.kind {
            rect.x = 42.0;
        }

        let inverse = Command::ReplaceAnnotation {
            before: before.clone(),
            after: after.clone(),
        }
        .inverse();

        assert_eq!(
            inverse,
            Command::ReplaceAnnotation {
                before: after,
                after: before,
            }
        );
    }

    #[test]
    fn undo_redo_round_trip_rotate_page() {
        use crate::document::Rotation;

        let mut document = Document::blank();
        document
            .pages
            .push(Page::blank(PageId(0), PageSize::A4, Orientation::Portrait));

        let mut log = EditLog::new();
        log.apply(
            &mut document,
            Command::RotatePage {
                page: PageId(0),
                delta_degrees: 90,
            },
        );
        assert_eq!(document.pages[0].rotation, Rotation::Clockwise90);

        log.undo(&mut document);
        assert_eq!(document.pages[0].rotation, Rotation::None);

        log.redo(&mut document);
        assert_eq!(document.pages[0].rotation, Rotation::Clockwise90);
    }

    #[test]
    fn undo_restores_removed_page_at_original_index() {
        let mut document = Document::blank();
        let page0 = Page::blank(PageId(0), PageSize::A4, Orientation::Portrait);
        let page1 = Page::blank(PageId(1), PageSize::Letter, Orientation::Portrait);
        document.pages.push(page0);
        document.pages.push(page1.clone());

        let mut log = EditLog::new();
        let removal = Command::remove_page(&document, 1).expect("page 1 exists");
        log.apply(&mut document, removal);
        assert_eq!(document.pages.len(), 1);

        log.undo(&mut document);
        assert_eq!(document.pages.len(), 2);
        assert_eq!(document.pages[1], page1);
    }

    /// A page removal that leaves annotations behind does not merely look
    /// untidy: `pdf_save::annotations::attach_with_lifted` refuses to save a document
    /// whose annotation names a page that is not in it, so the orphan makes
    /// the *whole document* unsaveable until the delete is undone.
    #[test]
    fn removing_a_page_takes_its_annotations_and_form_fields_with_it() {
        let mut document = document_with_pages(&[0, 1]);
        document.annotations.insert(sample_annotation(1, PageId(0)));
        document.annotations.insert(sample_annotation(2, PageId(1)));
        let mut field = sample_form_field(9);
        field.page = PageId(1);
        document.form_fields.insert(field);

        let removal = Command::remove_page(&document, 1).expect("page 1 exists");
        assert!(removal.apply(&mut document));

        assert_eq!(
            document
                .annotations
                .iter()
                .map(|a| a.id)
                .collect::<Vec<_>>(),
            vec![AnnotationId(1)],
            "only the annotation on the surviving page should remain"
        );
        assert!(document.form_fields.is_empty());
    }

    #[test]
    fn undoing_a_page_removal_restores_the_page_and_everything_on_it() {
        let mut document = document_with_pages(&[0, 1]);
        document.annotations.insert(sample_annotation(1, PageId(1)));
        document.annotations.insert(sample_annotation(2, PageId(0)));
        document.annotations.insert(sample_annotation(3, PageId(1)));
        let mut field = sample_form_field(9);
        field.page = PageId(1);
        document.form_fields.insert(field);
        let before = document.clone();

        let mut log = EditLog::new();
        let removal = Command::remove_page(&document, 1).expect("page 1 exists");
        assert!(log.apply(&mut document, removal));
        log.undo(&mut document);

        assert_eq!(
            document, before,
            "removing a page and undoing it must be an identity, ordering included"
        );
    }

    #[test]
    fn redoing_a_page_removal_takes_the_annotations_away_again() {
        let mut document = document_with_pages(&[0, 1]);
        document.annotations.insert(sample_annotation(1, PageId(1)));

        let mut log = EditLog::new();
        let removal = Command::remove_page(&document, 1).expect("page 1 exists");
        assert!(log.apply(&mut document, removal));
        log.undo(&mut document);
        log.redo(&mut document);

        assert_eq!(document.pages.len(), 1);
        assert!(document.annotations.is_empty());
    }

    #[test]
    fn remove_page_past_the_end_builds_no_command() {
        let document = document_with_pages(&[0]);
        assert!(Command::remove_page(&document, 1).is_none());
    }

    #[test]
    fn remove_pages_captures_everything_anchored_to_the_whole_run() {
        let mut document = document_with_pages(&[0, 1, 2, 3]);
        document.annotations.insert(sample_annotation(1, PageId(0)));
        document.annotations.insert(sample_annotation(2, PageId(1)));
        document.annotations.insert(sample_annotation(3, PageId(2)));
        let mut field = sample_form_field(9);
        field.page = PageId(2);
        document.form_fields.insert(field);

        let Some(Command::RemovePages {
            index,
            pages,
            annotations,
            form_fields,
        }) = Command::remove_pages(&document, 1, 2)
        else {
            panic!("pages 1 and 2 exist");
        };

        assert_eq!(index, 1);
        assert_eq!(
            pages.iter().map(|page| page.id).collect::<Vec<_>>(),
            vec![PageId(1), PageId(2)]
        );
        assert_eq!(
            annotations
                .iter()
                .map(|(_, annotation)| annotation.id)
                .collect::<Vec<_>>(),
            vec![AnnotationId(2), AnnotationId(3)],
            "both pages of the run contribute, the page outside it does not"
        );
        assert_eq!(form_fields.len(), 1);
    }

    #[test]
    fn removing_a_run_and_undoing_it_is_an_identity() {
        let mut document = document_with_pages(&[0, 1, 2, 3]);
        document.annotations.insert(sample_annotation(1, PageId(3)));
        document.annotations.insert(sample_annotation(2, PageId(1)));
        document.annotations.insert(sample_annotation(3, PageId(2)));
        let mut field = sample_form_field(9);
        field.page = PageId(2);
        document.form_fields.insert(field);
        let before = document.clone();

        let mut log = EditLog::new();
        let removal = Command::remove_pages(&document, 1, 2).expect("pages 1 and 2 exist");
        assert!(log.apply(&mut document, removal));
        assert_eq!(page_ids(&document), vec![PageId(0), PageId(3)]);
        assert_eq!(document.annotations.len(), 1);

        assert!(log.undo(&mut document), "one step undoes the whole run");
        assert_eq!(
            document, before,
            "removing a run and undoing it must be an identity, ordering included"
        );
    }

    #[test]
    fn redoing_a_run_removal_takes_the_run_away_again_in_one_step() {
        let mut document = document_with_pages(&[0, 1, 2]);
        document.annotations.insert(sample_annotation(1, PageId(1)));

        let mut log = EditLog::new();
        let removal = Command::remove_pages(&document, 0, 2).expect("pages 0 and 1 exist");
        assert!(log.apply(&mut document, removal));
        log.undo(&mut document);

        assert!(log.redo(&mut document), "one step redoes the whole run");
        assert_eq!(page_ids(&document), vec![PageId(2)]);
        assert!(document.annotations.is_empty());
    }

    #[test]
    fn a_run_that_does_not_fit_the_document_builds_no_command() {
        let document = document_with_pages(&[0, 1]);

        assert!(Command::remove_pages(&document, 1, 2).is_none(), "past end");
        assert!(Command::remove_pages(&document, 2, 1).is_none(), "at end");
        assert!(Command::remove_pages(&document, 0, 0).is_none(), "empty");
    }

    #[test]
    fn an_out_of_range_run_removal_is_rejected_before_mutating() {
        let mut document = document_with_pages(&[0, 1]);
        let before = document.clone();
        let mut log = EditLog::new();

        let applied = log.apply(
            &mut document,
            Command::RemovePages {
                index: 1,
                pages: vec![
                    Page::blank(PageId(1), PageSize::A4, Orientation::Portrait),
                    Page::blank(PageId(2), PageSize::A4, Orientation::Portrait),
                ],
                annotations: Vec::new(),
                form_fields: Vec::new(),
            },
        );

        assert!(!applied);
        assert_eq!(document, before);
        assert!(!log.can_undo());
    }

    #[test]
    fn restoring_a_run_rejects_page_ids_the_document_already_holds() {
        let mut document = document_with_pages(&[0, 1]);
        let before = document.clone();
        let mut log = EditLog::new();

        let applied = log.apply(
            &mut document,
            Command::InsertPages {
                index: 0,
                pages: vec![Page::blank(PageId(1), PageSize::A4, Orientation::Portrait)],
                annotations: Vec::new(),
                form_fields: Vec::new(),
            },
        );

        assert!(!applied);
        assert_eq!(document, before);
    }

    #[test]
    fn remove_pages_is_a_page_structure_edit() {
        assert!(Command::RemovePages {
            index: 0,
            pages: vec![Page::blank(PageId(0), PageSize::A4, Orientation::Portrait)],
            annotations: Vec::new(),
            form_fields: Vec::new(),
        }
        .is_page_structure_edit());
    }

    #[test]
    fn an_ordinary_blank_insert_carries_nothing_to_restore() {
        let mut document = Document::blank();
        assert!(matches!(
            Command::insert_blank_page(&mut document, 0, PageSize::A4, Orientation::Portrait)
                .expect("a blank document has ids to spare"),
            Command::InsertPage {
                ref annotations,
                ref form_fields,
                ..
            } if annotations.is_empty() && form_fields.is_empty()
        ));
    }

    #[test]
    fn import_pages_inserts_the_whole_batch_in_source_order() {
        let mut document = Document::blank();
        document
            .pages
            .push(Page::blank(PageId(0), PageSize::A4, Orientation::Portrait));
        let pages = vec![imported_page(10, 2), imported_page(11, 0)];
        let mut log = EditLog::new();

        log.apply(
            &mut document,
            Command::ImportPages {
                index: 1,
                pages: pages.clone(),
            },
        );

        assert_eq!(&document.pages[1..], pages);
    }

    #[test]
    fn import_pages_from_multiple_sources_is_one_history_step() {
        let base = Page::blank(PageId(0), PageSize::A4, Orientation::Portrait);
        let pages = vec![
            imported_page_from(10, 7, 0),
            imported_page_from(11, 7, 1),
            imported_page_from(12, 8, 0),
        ];
        let mut document = Document::with_pages(vec![base.clone()]);
        let mut log = EditLog::new();

        assert!(log.apply(
            &mut document,
            Command::ImportPages {
                index: 1,
                pages: pages.clone(),
            },
        ));
        assert_eq!(&document.pages[1..], pages);
        assert!(log.undo(&mut document));
        assert_eq!(document.pages, vec![base]);
        assert!(!log.undo(&mut document));
        assert!(log.redo(&mut document));
        assert_eq!(&document.pages[1..], pages);
    }

    #[test]
    fn import_pages_rejects_an_id_already_in_the_document() {
        let original = document_with_pages(&[0, 1]);
        let mut document = original.clone();
        let command = Command::ImportPages {
            index: 2,
            pages: vec![imported_page(1, 0)],
        };

        assert!(!command.apply(&mut document));
        assert_eq!(document, original);
    }

    #[test]
    fn import_pages_rejects_duplicate_ids_within_the_batch() {
        let mut document = document_with_pages(&[0]);
        let command = Command::ImportPages {
            index: 1,
            pages: vec![imported_page(10, 0), imported_page(10, 1)],
        };

        assert!(!command.apply(&mut document));
        assert_eq!(page_ids(&document), vec![PageId(0)]);
    }

    #[test]
    fn undo_removes_an_imported_batch_in_one_step() {
        let base = Page::blank(PageId(0), PageSize::A4, Orientation::Portrait);
        let mut document = Document::with_pages(vec![base.clone()]);
        let mut log = EditLog::new();
        log.apply(
            &mut document,
            Command::ImportPages {
                index: 1,
                pages: vec![imported_page(10, 0), imported_page(11, 1)],
            },
        );

        assert!(log.undo(&mut document));
        assert_eq!(document.pages, vec![base]);
        assert!(!log.undo(&mut document));
    }

    #[test]
    fn redo_restores_an_imported_batch_in_one_step() {
        let mut document = Document::blank();
        let pages = vec![imported_page(10, 0), imported_page(11, 1)];
        let mut log = EditLog::new();
        log.apply(
            &mut document,
            Command::ImportPages {
                index: 0,
                pages: pages.clone(),
            },
        );
        log.undo(&mut document);

        assert!(log.redo(&mut document));
        assert_eq!(document.pages, pages);
        assert!(!log.redo(&mut document));
    }

    #[test]
    fn import_pages_inverse_retains_the_batch_for_redo() {
        let pages = vec![imported_page(10, 0), imported_page(11, 1)];
        let command = Command::ImportPages {
            index: 3,
            pages: pages.clone(),
        };

        assert_eq!(
            command.inverse(),
            Command::RemoveImportedPages { index: 3, pages }
        );
    }

    #[test]
    fn import_commands_are_page_structure_edits() {
        assert!(Command::ImportPages {
            index: 0,
            pages: vec![imported_page(10, 0)],
        }
        .is_page_structure_edit());
        assert!(Command::RemoveImportedPages {
            index: 0,
            pages: vec![imported_page(10, 0)],
        }
        .is_page_structure_edit());
    }

    #[test]
    fn an_empty_import_changes_neither_history_nor_redo() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        log.apply(
            &mut document,
            a_blank_insert(
                0,
                Page::blank(PageId(0), PageSize::A4, Orientation::Portrait),
            ),
        );
        log.undo(&mut document);

        log.apply(
            &mut document,
            Command::ImportPages {
                index: 0,
                pages: Vec::new(),
            },
        );

        assert!(!log.can_undo());
        assert!(log.can_redo());
    }

    #[test]
    fn removing_a_mismatched_imported_batch_is_rejected_before_mutating() {
        let original = vec![imported_page(10, 0), imported_page(11, 1)];
        let mut document = Document::with_pages(original.clone());
        let command = Command::RemoveImportedPages {
            index: 0,
            pages: vec![imported_page(12, 0), imported_page(13, 1)],
        };

        let applied = command.apply(&mut document);

        assert!(!applied);
        assert_eq!(document.pages, original);
    }

    #[test]
    fn an_out_of_range_import_is_rejected_without_losing_redo() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        log.apply(
            &mut document,
            a_blank_insert(
                0,
                Page::blank(PageId(0), PageSize::A4, Orientation::Portrait),
            ),
        );
        log.undo(&mut document);

        let applied = log.apply(
            &mut document,
            Command::ImportPages {
                index: 1,
                pages: vec![imported_page(10, 0)],
            },
        );

        assert!(!applied);
        assert!(document.pages.is_empty());
        assert!(log.can_redo());
    }

    #[test]
    fn an_out_of_range_insert_page_is_rejected_without_panicking() {
        let mut document = Document::blank();
        let command = a_blank_insert(
            9,
            Page::blank(PageId(0), PageSize::A4, Orientation::Portrait),
        );

        assert!(!command.apply(&mut document));
        assert!(document.pages.is_empty());
    }

    #[test]
    fn insert_page_rejects_an_id_already_in_the_document() {
        let mut document = document_with_pages(&[0, 1]);
        let command = a_blank_insert(
            2,
            Page::blank(PageId(1), PageSize::A4, Orientation::Portrait),
        );

        assert!(!command.apply(&mut document));
        assert_eq!(page_ids(&document), vec![PageId(0), PageId(1)]);
    }

    #[test]
    fn inserting_one_past_the_last_page_appends_rather_than_being_rejected() {
        let mut document = Document::blank();
        document
            .pages
            .push(Page::blank(PageId(0), PageSize::A4, Orientation::Portrait));
        let appended = Page::blank(PageId(1), PageSize::A4, Orientation::Portrait);

        let applied = a_blank_insert(1, appended.clone()).apply(&mut document);

        assert!(applied);
        assert_eq!(document.pages[1], appended);
    }

    #[test]
    fn an_out_of_range_remove_page_is_rejected_without_panicking() {
        let page = Page::blank(PageId(0), PageSize::A4, Orientation::Portrait);
        let mut document = Document::with_pages(vec![page.clone()]);

        let applied = a_remove_page(5, page).apply(&mut document);

        assert!(!applied);
        assert_eq!(document.pages.len(), 1);
    }

    #[test]
    fn an_out_of_range_move_page_is_rejected_without_panicking() {
        let original = vec![
            Page::blank(PageId(0), PageSize::A4, Orientation::Portrait),
            Page::blank(PageId(1), PageSize::A4, Orientation::Portrait),
        ];
        let mut document = Document::with_pages(original.clone());

        // `to` past the end is the half a naive bounds check misses: `from`
        // is removed first, so an unchecked `insert` would panic on a vector
        // that had already lost a page.
        assert!(!Command::MovePage { from: 0, to: 7 }.apply(&mut document));
        assert!(!Command::MovePage { from: 7, to: 0 }.apply(&mut document));
        assert_eq!(document.pages, original);
    }

    #[test]
    fn undo_redo_round_trip_move_page() {
        let mut document = Document::blank();
        let page0 = Page::blank(PageId(0), PageSize::A4, Orientation::Portrait);
        let page1 = Page::blank(PageId(1), PageSize::A4, Orientation::Portrait);
        let page2 = Page::blank(PageId(2), PageSize::A4, Orientation::Portrait);
        document.pages.push(page0);
        document.pages.push(page1);
        document.pages.push(page2);

        let mut log = EditLog::new();
        log.apply(&mut document, Command::MovePage { from: 0, to: 2 });
        assert_eq!(
            document.pages.iter().map(|p| p.id).collect::<Vec<_>>(),
            vec![PageId(1), PageId(2), PageId(0)]
        );

        log.undo(&mut document);
        assert_eq!(
            document.pages.iter().map(|p| p.id).collect::<Vec<_>>(),
            vec![PageId(0), PageId(1), PageId(2)]
        );

        log.redo(&mut document);
        assert_eq!(
            document.pages.iter().map(|p| p.id).collect::<Vec<_>>(),
            vec![PageId(1), PageId(2), PageId(0)]
        );
    }

    #[test]
    fn move_pages_moves_a_contiguous_range_right_without_reordering_it() {
        let mut document = document_with_pages(&[0, 1, 2, 3, 4, 5]);

        let applied = Command::MovePages {
            from: 1,
            count: 2,
            to: 3,
        }
        .apply(&mut document);

        assert!(applied);
        assert_eq!(
            page_ids(&document),
            [
                PageId(0),
                PageId(3),
                PageId(4),
                PageId(1),
                PageId(2),
                PageId(5)
            ]
        );
    }

    #[test]
    fn move_pages_can_move_a_contiguous_range_from_the_end_to_the_start() {
        let mut document = document_with_pages(&[0, 1, 2, 3, 4]);

        let applied = Command::MovePages {
            from: 3,
            count: 2,
            to: 0,
        }
        .apply(&mut document);

        assert!(applied);
        assert_eq!(
            page_ids(&document),
            [PageId(3), PageId(4), PageId(0), PageId(1), PageId(2)]
        );
    }

    #[test]
    fn move_pages_can_append_a_contiguous_range() {
        let mut document = document_with_pages(&[0, 1, 2, 3, 4]);

        let applied = Command::MovePages {
            from: 0,
            count: 2,
            to: 3,
        }
        .apply(&mut document);

        assert!(applied);
        assert_eq!(
            page_ids(&document),
            [PageId(2), PageId(3), PageId(4), PageId(0), PageId(1)]
        );
    }

    #[test]
    fn move_pages_is_one_undo_and_redo_step() {
        let mut document = document_with_pages(&[0, 1, 2, 3, 4]);
        let command = Command::MovePages {
            from: 1,
            count: 2,
            to: 3,
        };
        let mut log = EditLog::new();

        assert!(log.apply(&mut document, command.clone()));
        assert!(log.undo(&mut document));
        assert_eq!(
            page_ids(&document),
            [PageId(0), PageId(1), PageId(2), PageId(3), PageId(4)]
        );
        assert!(!log.undo(&mut document));
        assert!(log.redo(&mut document));
        assert_eq!(
            page_ids(&document),
            [PageId(0), PageId(3), PageId(4), PageId(1), PageId(2)]
        );
        assert_eq!(log.entries(), &[command]);
    }

    #[test]
    fn invalid_move_pages_commands_are_rejected_before_mutating() {
        let commands = [
            Command::MovePages {
                from: 1,
                count: 0,
                to: 0,
            },
            Command::MovePages {
                from: usize::MAX,
                count: 2,
                to: 0,
            },
            Command::MovePages {
                from: 4,
                count: 2,
                to: 0,
            },
            Command::MovePages {
                from: 0,
                count: 2,
                to: 4,
            },
            Command::MovePages {
                from: 1,
                count: 2,
                to: 1,
            },
        ];

        for command in commands {
            let original = document_with_pages(&[0, 1, 2, 3, 4]);
            let mut document = original.clone();

            assert!(!command.apply(&mut document), "{command:?} was accepted");
            assert_eq!(document, original, "{command:?} mutated the document");
        }
    }

    #[test]
    fn rejected_move_pages_preserves_undo_and_redo_history() {
        let mut document = document_with_pages(&[0, 1, 2]);
        let mut log = EditLog::new();
        assert!(log.apply(&mut document, Command::MovePage { from: 0, to: 2 }));
        assert!(log.undo(&mut document));

        let applied = log.apply(
            &mut document,
            Command::MovePages {
                from: 0,
                count: 1,
                to: 0,
            },
        );

        assert!(!applied);
        assert!(!log.can_undo());
        assert!(log.can_redo());
    }

    #[test]
    fn move_pages_inverse_swaps_the_range_positions() {
        let command = Command::MovePages {
            from: 1,
            count: 2,
            to: 4,
        };

        assert_eq!(
            command.inverse(),
            Command::MovePages {
                from: 4,
                count: 2,
                to: 1,
            }
        );
    }

    #[test]
    fn move_pages_is_a_page_structure_edit() {
        assert!(Command::MovePages {
            from: 0,
            count: 1,
            to: 1,
        }
        .is_page_structure_edit());
    }

    /// Rotation is the one command the two predicates disagree about, and
    /// the disagreement is the point: it reorders nothing, yet the PDF
    /// assembly permission names it explicitly.
    #[test]
    fn rotating_a_page_needs_assembly_permission_but_is_not_a_structure_edit() {
        let rotate = Command::RotatePage {
            page: PageId(0),
            delta_degrees: 90,
        };

        assert!(rotate.is_document_assembly_edit());
        assert!(!rotate.is_page_structure_edit());
    }

    /// The block twin classifies exactly like the single one: still not a
    /// structure edit, still assembly. Stated separately because the shell
    /// reads these two predicates to choose a *writer* — a `RotatePages`
    /// misfiled as structural would put a whole-file rewrite behind a turn
    /// and refuse it on a document only the incremental writer can save.
    #[test]
    fn rotating_a_block_needs_assembly_permission_but_is_not_a_structure_edit() {
        let rotate = Command::RotatePages {
            pages: vec![PageId(0), PageId(1)],
            delta_degrees: 90,
        };

        assert!(rotate.is_document_assembly_edit());
        assert!(!rotate.is_page_structure_edit());
    }

    #[test]
    fn rotate_pages_turns_every_named_page_and_leaves_the_rest_alone() {
        let mut document = document_with_pages(&[0, 1, 2, 3]);

        let applied = Command::RotatePages {
            pages: vec![PageId(1), PageId(2)],
            delta_degrees: 90,
        }
        .apply(&mut document);

        assert!(applied);
        assert_eq!(
            rotations(&document),
            [
                Rotation::None,
                Rotation::Clockwise90,
                Rotation::Clockwise90,
                Rotation::None
            ]
        );
    }

    /// One command, one step: the whole point of the variant existing beside
    /// `RotatePage`. A run of per-page rotations would cost the user one undo
    /// press per page of the block they turned with a single click.
    #[test]
    fn rotate_pages_is_one_undo_and_redo_step() {
        let mut document = document_with_pages(&[0, 1, 2]);
        let command = Command::RotatePages {
            pages: vec![PageId(0), PageId(1)],
            delta_degrees: -90,
        };
        let mut log = EditLog::new();

        assert!(log.apply(&mut document, command));
        assert_eq!(
            rotations(&document),
            [
                Rotation::Clockwise270,
                Rotation::Clockwise270,
                Rotation::None
            ]
        );

        assert!(log.undo(&mut document));
        assert_eq!(rotations(&document), [Rotation::None; 3]);

        assert!(log.redo(&mut document));
        assert_eq!(
            rotations(&document),
            [
                Rotation::Clockwise270,
                Rotation::Clockwise270,
                Rotation::None
            ]
        );
    }

    /// All or nothing, and the contrast with `RotatePage` is deliberate: that
    /// one accepts an id the document does not hold and turns nothing, which
    /// is why its callers have to validate for it. This one answers for
    /// itself, and must not half-apply on the way to saying no.
    #[test]
    fn rotate_pages_refuses_an_empty_list_a_repeat_or_a_page_that_is_not_there() {
        let mut document = document_with_pages(&[0, 1, 2]);

        for pages in [
            Vec::new(),
            vec![PageId(0), PageId(0)],
            vec![PageId(0), PageId(99)],
        ] {
            let applied = Command::RotatePages {
                pages,
                delta_degrees: 90,
            }
            .apply(&mut document);

            assert!(!applied);
            assert_eq!(
                rotations(&document),
                [Rotation::None; 3],
                "a refused block rotation must not turn the pages it did reach"
            );
        }
    }

    #[test]
    fn rotate_pages_inverts_to_the_same_pages_the_other_way() {
        let command = Command::RotatePages {
            pages: vec![PageId(2), PageId(3)],
            delta_degrees: 90,
        };

        assert_eq!(
            command.inverse(),
            Command::RotatePages {
                pages: vec![PageId(2), PageId(3)],
                delta_degrees: -90,
            }
        );
    }

    #[test]
    fn every_page_structure_edit_needs_assembly_permission() {
        for command in [
            a_blank_insert(
                0,
                Page::blank(PageId(0), PageSize::A4, Orientation::Portrait),
            ),
            a_remove_page(
                0,
                Page::blank(PageId(0), PageSize::A4, Orientation::Portrait),
            ),
            Command::MovePage { from: 0, to: 1 },
            Command::MovePages {
                from: 0,
                count: 1,
                to: 1,
            },
            Command::ImportPages {
                index: 0,
                pages: vec![imported_page(10, 0)],
            },
            Command::RemoveImportedPages {
                index: 0,
                pages: vec![imported_page(10, 0)],
            },
            Command::RemovePages {
                index: 0,
                pages: vec![imported_page(10, 0)],
                annotations: Vec::new(),
                form_fields: Vec::new(),
            },
            Command::InsertPages {
                index: 0,
                pages: vec![imported_page(10, 0)],
                annotations: Vec::new(),
                form_fields: Vec::new(),
            },
        ] {
            assert!(command.is_document_assembly_edit(), "{command:?}");
        }
    }

    /// An annotation or content edit must not be dragged through the
    /// assembly gate: a document may forbid assembly and still permit both.
    #[test]
    fn an_edit_that_leaves_the_page_list_alone_needs_no_assembly_permission() {
        assert!(
            !Command::AddAnnotation(sample_annotation(1, PageId(0))).is_document_assembly_edit()
        );
        assert!(!Command::RemoveFormField(sample_form_field(1)).is_document_assembly_edit());
    }

    #[test]
    fn new_command_after_undo_clears_redo_stack() {
        let mut document = Document::blank();
        let mut log = EditLog::new();

        log.apply(
            &mut document,
            Command::AddAnnotation(sample_annotation(1, PageId(0))),
        );
        log.undo(&mut document);
        assert!(log.can_redo());

        log.apply(
            &mut document,
            Command::AddAnnotation(sample_annotation(2, PageId(0))),
        );
        assert!(!log.can_redo());
    }

    #[test]
    fn undo_on_empty_log_returns_false() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        assert!(!log.undo(&mut document));
        assert!(!log.redo(&mut document));
    }

    // --- Page-content commands (B21, T-150) -------------------------------

    fn sample_rect(x: f64, y: f64) -> Rect {
        Rect {
            x,
            y,
            width: 100.0,
            height: 12.0,
        }
    }

    fn sample_text_run() -> TextRun {
        TextRun {
            id: ContentItemId(1),
            page: PageId(0),
            bbox: sample_rect(72.0, 700.0),
            resource_font_name: "F1".to_string(),
            font_kind: FontKind::Standard14,
            text: "before".to_string(),
        }
    }

    fn sample_image() -> ImageItem {
        ImageItem {
            id: ContentItemId(1),
            page: PageId(0),
            bbox: sample_rect(72.0, 400.0),
            source: ImageSource::Resource("Im1".to_string()),
        }
    }

    fn sample_paint() -> TextPaint {
        let upright = Affine {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: 0.0,
            f: 0.0,
        };
        TextPaint {
            state: b"1 0 0 rg".to_vec(),
            font_size: 9.0,
            text_matrix: upright,
            ctm: upright,
            standard_font: None,
        }
    }

    /// Every page-content command, one of each variant, for the properties
    /// that must hold across all of them.
    fn all_content_commands() -> Vec<Command> {
        vec![
            Command::ReplaceTextRunContent {
                item: sample_text_run(),
                after: "after".to_string(),
            },
            Command::ReplaceTextRunWithInsertedFont {
                item: sample_text_run(),
                after: "after".to_string(),
            },
            Command::InsertTextRun(sample_text_run()),
            Command::InsertTextRunLike {
                item: sample_text_run(),
                template: sample_text_run(),
            },
            Command::InsertPaintedText {
                item: sample_text_run(),
                paint: sample_paint(),
            },
            Command::RemoveTextRun(sample_text_run()),
            Command::MoveTextRun {
                item: sample_text_run(),
                to: sample_rect(300.0, 200.0),
            },
            Command::InsertImage {
                item: sample_image(),
                source: Some(vec![0x89, b'P']),
            },
            Command::RemoveImage {
                item: sample_image(),
                source: None,
            },
            Command::MoveImage {
                item: sample_image(),
                to: sample_rect(200.0, 400.0),
            },
            Command::ResizeImage {
                item: sample_image(),
                to: sample_rect(72.0, 400.0),
            },
            Command::CropImage {
                item: sample_image(),
                crop: ImageCrop::NONE,
            },
            Command::ReplaceImageSource {
                item: sample_image(),
                after: vec![0xff, 0xd8],
            },
            Command::TransformContent {
                items: vec![TransformItem::Image(sample_image())],
                by: Affine::mirror_x(50.0),
            },
            Command::AddWatermark(sample_watermark()),
            Command::RemoveWatermark(sample_watermark()),
            Command::PasteContent {
                page: PageId(0),
                clip: sample_clip(),
                to: sample_rect(10.0, 20.0),
            },
            Command::RemovePastedContent {
                page: PageId(0),
                clip: sample_clip(),
                to: sample_rect(10.0, 20.0),
            },
            Command::RepeatContent {
                clip: sample_clip(),
                places: vec![(PageId(0), sample_rect(10.0, 20.0))],
            },
            Command::RemoveRepeatedContent {
                clip: sample_clip(),
                places: vec![(PageId(0), sample_rect(10.0, 20.0))],
            },
        ]
    }

    fn sample_clip() -> ContentClip {
        ContentClip {
            pdf: b"%PDF-1.7".to_vec(),
            bbox: sample_rect(0.0, 0.0),
            from_encrypted: false,
        }
    }

    fn sample_watermark() -> Watermark {
        Watermark::diagonal(vec![PageId(0)], "DRAFT")
    }

    fn one_page_document() -> Document {
        let mut document = Document::blank();
        document
            .pages
            .push(Page::blank(PageId(0), PageSize::A4, Orientation::Portrait));
        document
    }

    /// Batch decision 2: page content is never mirrored into `Document`, so
    /// these commands have no in-model state to mutate — the rewrite happens
    /// in `pdf-edit` at save time. Applying one must therefore be inert on
    /// the model, and the log entry is the whole record of the edit.
    #[test]
    fn applying_a_content_command_leaves_the_document_model_untouched() {
        for command in all_content_commands() {
            let mut document = Document::blank();
            document
                .pages
                .push(Page::blank(PageId(0), PageSize::A4, Orientation::Portrait));
            document.annotations.insert(sample_annotation(1, PageId(0)));
            let untouched = document.clone();

            let mut log = EditLog::new();
            log.apply(&mut document, command.clone());

            assert_eq!(
                document, untouched,
                "{command:?} must not mutate the pure document model"
            );
            assert_eq!(
                log.entries(),
                &[command],
                "but it must still be recorded for pdf-save to route"
            );
        }
    }

    /// The bar B20 set for forms and B5 missed for annotations: a complete
    /// inverse from day one for every variant, not a subset.
    ///
    /// One exception: a styled insertion's inverse is a plain removal, and a
    /// removal's inverse is a plain insertion — the template is how the run
    /// looks, which a removal has no field to carry back. `EditLog::redo`
    /// replays the stored command, never a double inverse, so nothing loses
    /// the style.
    #[test]
    fn every_content_command_is_its_own_inverses_inverse() {
        for command in all_content_commands().into_iter().filter(|command| {
            !matches!(
                command,
                Command::InsertTextRunLike { .. } | Command::InsertPaintedText { .. }
            )
        }) {
            assert_eq!(
                command.inverse().inverse(),
                command,
                "{command:?} does not survive a round trip through its inverse"
            );
        }
    }

    #[test]
    fn content_commands_round_trip_through_undo_and_redo() {
        for command in all_content_commands() {
            let mut document = one_page_document();
            let mut log = EditLog::new();

            log.apply(&mut document, command.clone());
            assert!(log.can_undo());

            assert!(log.undo(&mut document));
            assert!(log.entries().is_empty(), "{command:?} was not undone");
            assert!(log.can_redo());

            assert!(log.redo(&mut document));
            assert_eq!(log.entries(), &[command]);
        }
    }

    /// A watermark is the one content edit the model can check: what it
    /// names is pages and a look, not an item parsed out of a stream. So a
    /// stamp that could never be drawn is refused before it reaches the log,
    /// the way `RotatePages` refuses a page list it cannot address.
    #[test]
    fn a_watermark_the_document_cannot_hold_is_refused_and_not_recorded() {
        let mut document = one_page_document();
        let untouched = document.clone();
        let mut log = EditLog::new();

        for watermark in [
            Watermark::diagonal(vec![PageId(3)], "DRAFT"),
            Watermark::diagonal(vec![PageId(0)], ""),
        ] {
            assert!(!log.apply(&mut document, Command::AddWatermark(watermark)));
        }

        assert!(log.entries().is_empty());
        assert_eq!(document, untouched);
    }

    #[test]
    fn the_inverse_of_adding_a_watermark_removes_the_same_watermark() {
        let watermark = sample_watermark();

        assert_eq!(
            Command::AddWatermark(watermark.clone()).inverse(),
            Command::RemoveWatermark(watermark)
        );
    }

    /// `item` carries the run as parsed, so `item.text` *is* the before
    /// value — the inverse swaps the two rather than storing a third copy of
    /// the same string.
    #[test]
    fn the_inverse_of_a_text_replacement_swaps_the_run_text() {
        let inverse = Command::ReplaceTextRunContent {
            item: sample_text_run(),
            after: "after".to_string(),
        }
        .inverse();

        let Command::ReplaceTextRunContent { item, after } = inverse else {
            panic!("the inverse of a text replacement is a text replacement");
        };
        assert_eq!(item.text, "after", "undo starts from the replaced text");
        assert_eq!(after, "before", "and restores the original");
        assert_eq!(item.id, ContentItemId(1), "targeting the same run");
        assert_eq!(item.resource_font_name, "F1", "with the same font");
    }

    /// A text run's size is the font's to decide, so undo restores where it
    /// was without ever claiming to restore how big it was.
    #[test]
    fn the_inverse_of_a_text_move_swaps_the_origins_and_keeps_the_measured_size() {
        let destination = Rect {
            x: 300.0,
            y: 200.0,
            width: 0.0,
            height: 0.0,
        };

        let inverse = Command::MoveTextRun {
            item: sample_text_run(),
            to: destination,
        }
        .inverse();

        let Command::MoveTextRun { item, to } = inverse else {
            panic!("the inverse of a move is a move");
        };
        assert_eq!(
            (item.bbox.x, item.bbox.y),
            (destination.x, destination.y),
            "undo starts from where it landed"
        );
        assert_eq!(
            (item.bbox.width, item.bbox.height),
            (sample_text_run().bbox.width, sample_text_run().bbox.height),
            "carrying the size the font gave it, not the destination's"
        );
        assert_eq!(to, sample_text_run().bbox, "and puts it back");
        assert_eq!(item.text, "before", "still the same run");
    }

    #[test]
    fn the_inverse_of_a_move_swaps_the_bounding_boxes() {
        let destination = sample_rect(200.0, 500.0);

        let inverse = Command::MoveImage {
            item: sample_image(),
            to: destination,
        }
        .inverse();

        let Command::MoveImage { item, to } = inverse else {
            panic!("the inverse of a move is a move");
        };
        assert_eq!(item.bbox, destination, "undo starts from where it landed");
        assert_eq!(to, sample_image().bbox, "and puts it back");
    }

    #[test]
    fn the_inverse_of_a_resize_swaps_the_bounding_boxes() {
        let resized = sample_rect(72.0, 400.0);

        let inverse = Command::ResizeImage {
            item: sample_image(),
            to: resized,
        }
        .inverse();

        let Command::ResizeImage { item, to } = inverse else {
            panic!("the inverse of a resize is a resize");
        };
        assert_eq!(item.bbox, resized);
        assert_eq!(to, sample_image().bbox);
    }

    /// Undoing a replacement takes it out of the queue rather than queueing
    /// a second replacement back to the old picture: with nothing queued,
    /// the save writes the file's own image, however it is encoded.
    #[test]
    fn undoing_an_image_source_replacement_leaves_nothing_queued() {
        let replacement = Command::ReplaceImageSource {
            item: sample_image(),
            after: vec![0xff, 0xd8],
        };
        let mut document = one_page_document();
        let mut log = EditLog::new();

        assert!(log.apply(&mut document, replacement.clone()));
        assert!(log.undo(&mut document));
        assert!(log.entries().is_empty());
        assert!(log.redo(&mut document));
        assert_eq!(log.entries(), &[replacement]);
    }

    /// An insertion styled after another run is undone like any insertion:
    /// the template is only how it looks, never something it changed.
    #[test]
    fn a_styled_insertion_is_undone_by_removing_the_run_it_added() {
        let mut template = sample_text_run();
        template.id = ContentItemId(4);
        let run = sample_text_run();
        assert_eq!(
            Command::InsertTextRunLike {
                item: run.clone(),
                template,
            }
            .inverse(),
            Command::RemoveTextRun(run)
        );
    }

    /// It changes nothing that is on the page, so a lock on the text it took
    /// its look from has nothing to say about it.
    #[test]
    fn a_painted_insertion_names_no_item_and_is_undone_by_removing_its_run() {
        let run = sample_text_run();
        let command = Command::InsertPaintedText {
            item: run.clone(),
            paint: sample_paint(),
        };
        assert!(command.is_content_edit() && command.is_batchable());
        assert!(!command.names_items());
        assert_eq!(command.inverse(), Command::RemoveTextRun(run));
    }

    #[test]
    fn inserting_and_removing_content_items_are_each_others_inverse() {
        let run = sample_text_run();
        let image = sample_image();

        assert_eq!(
            Command::InsertTextRun(run.clone()).inverse(),
            Command::RemoveTextRun(run.clone())
        );
        assert_eq!(
            Command::RemoveTextRun(run.clone()).inverse(),
            Command::InsertTextRun(run)
        );
        assert_eq!(
            Command::InsertImage {
                item: image.clone(),
                source: None
            }
            .inverse(),
            Command::RemoveImage {
                item: image.clone(),
                source: None
            }
        );
        assert_eq!(
            Command::RemoveImage {
                item: image.clone(),
                source: None
            }
            .inverse(),
            Command::InsertImage {
                item: image,
                source: None
            }
        );
    }

    /// An insertion that brought its own bytes must still have them after a
    /// round trip through undo — otherwise redoing it has no image to add.
    #[test]
    fn undoing_an_image_insertion_keeps_the_bytes_a_redo_needs() {
        let insertion = Command::InsertImage {
            item: sample_image(),
            source: Some(vec![0x89, b'P', b'N', b'G']),
        };

        let Command::RemoveImage { source, .. } = insertion.inverse() else {
            panic!("the inverse of an insertion is a removal");
        };

        assert_eq!(source, Some(vec![0x89, b'P', b'N', b'G']));
        assert_eq!(insertion.inverse().inverse(), insertion);
    }

    // --- EditLog::amend ---------------------------------------------------

    /// The case `amend` exists for: retyping a run that already has a queued
    /// replacement updates that entry rather than adding a second command no
    /// save could resolve.
    #[test]
    fn amending_a_content_command_replaces_the_entry_in_place() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        log.apply(
            &mut document,
            Command::ReplaceTextRunContent {
                item: sample_text_run(),
                after: "first".to_string(),
            },
        );

        let amended = log.amend(
            0,
            Command::ReplaceTextRunContent {
                item: sample_text_run(),
                after: "second".to_string(),
            },
        );

        assert!(amended);
        assert_eq!(
            log.entries(),
            &[Command::ReplaceTextRunContent {
                item: sample_text_run(),
                after: "second".to_string(),
            }],
            "one command per item, still keyed to the original snapshot"
        );
    }

    /// A plain [`EditLog::amend`] folds into the step that queued the entry:
    /// one undo takes back both edits.
    #[test]
    fn a_plain_amendment_is_undone_with_the_edit_it_folded_into() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        log.apply(&mut document, Command::InsertTextRun(sample_text_run()));
        let mut retyped = sample_text_run();
        retyped.text = "retyped".to_string();
        assert!(log.amend(0, Command::InsertTextRun(retyped)));

        assert!(log.undo(&mut document));
        assert!(log.entries().is_empty());
        assert!(!log.can_undo());
    }

    /// An [`EditLog::amend_step`] is an undo step of its own: undoing the second edit
    /// puts the first back in the queue, undoing again empties it, and redo
    /// brings them back one at a time — two retypes of one run, taken back
    /// separately, as `record` does for a move then a resize of one image.
    #[test]
    fn an_amendment_is_undone_and_redone_as_a_step_of_its_own() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        let first = Command::ReplaceTextRunContent {
            item: sample_text_run(),
            after: "first".to_string(),
        };
        let second = Command::ReplaceTextRunContent {
            item: sample_text_run(),
            after: "second".to_string(),
        };
        log.apply(&mut document, first.clone());
        assert!(log.amend_step(0, second.clone()));

        assert!(log.undo(&mut document));
        assert_eq!(
            log.entries(),
            std::slice::from_ref(&first),
            "the first edit is queued again"
        );
        assert!(log.can_undo(), "and is still there to undo");
        assert_eq!(log.peek_redo(), Some(&second));

        assert!(log.undo(&mut document));
        assert!(log.entries().is_empty());
        assert!(!log.can_undo());

        assert!(log.redo(&mut document));
        assert_eq!(log.entries(), std::slice::from_ref(&first));
        assert!(log.redo(&mut document));
        assert_eq!(log.entries(), std::slice::from_ref(&second));
        assert!(!log.can_redo());
        assert_eq!(log.peek_undo(), Some(&second));
    }

    /// The undo depth counts steps, not entries: an `amend_step` adds one
    /// with the queue as long as before, a plain `amend` adds none.
    #[test]
    fn the_undo_depth_counts_amendment_steps_but_not_plain_amendments() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        assert_eq!(log.undo_depth(), 0);
        let edit = |after: &str| Command::ReplaceTextRunContent {
            item: sample_text_run(),
            after: after.to_string(),
        };
        log.apply(&mut document, edit("first"));
        assert_eq!(log.undo_depth(), 1);
        assert!(log.amend_step(0, edit("second")));
        assert_eq!((log.entries().len(), log.undo_depth()), (1, 2));
        assert!(log.amend(0, edit("third")));
        assert_eq!((log.entries().len(), log.undo_depth()), (1, 2));
        assert!(log.undo(&mut document));
        assert_eq!(log.undo_depth(), 1);
        assert!(log.redo(&mut document));
        assert_eq!(log.undo_depth(), 2);
    }

    /// Steps since an entry count the step that queued it and every one
    /// above it, amendment steps included.
    #[test]
    fn steps_since_an_entry_count_amendment_steps_above_it() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        log.apply(&mut document, Command::InsertTextRun(sample_text_run()));
        let annotation = Command::AddAnnotation(sample_annotation(1, PageId(0)));
        log.apply(&mut document, annotation);
        assert_eq!(log.steps_since_entry(0), Some(2));
        assert!(log.amend_step(0, Command::InsertTextRun(sample_text_run())));
        assert_eq!(log.steps_since_entry(0), Some(3));
        assert_eq!(log.steps_since_entry(1), Some(2));
        assert_eq!(log.steps_since_entry(2), None);
    }

    /// An amendment of an entry under a later command is undone after that
    /// command, in the order the edits were made.
    #[test]
    fn steps_are_undone_newest_first_across_amendments_of_older_entries() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        let first = Command::InsertTextRun(sample_text_run());
        let mut retyped_run = sample_text_run();
        retyped_run.text = "retyped".to_string();
        let retyped = Command::InsertTextRun(retyped_run);
        log.apply(&mut document, first.clone());
        log.apply(
            &mut document,
            Command::AddAnnotation(sample_annotation(1, PageId(0))),
        );
        assert!(log.amend_step(0, retyped.clone()));

        assert!(log.undo(&mut document));
        assert_eq!(log.entries()[0], first, "the amendment goes first");
        assert_eq!(log.entries().len(), 2, "the annotation is still there");
        assert!(log.undo(&mut document));
        assert_eq!(log.entries(), std::slice::from_ref(&first));
    }

    /// The amended entry keeps the *original* `item`, so undoing it once
    /// restores the value the run had before either edit — the coalescing
    /// this method's doc calls out as its deliberate cost.
    #[test]
    fn undoing_an_amended_replacement_restores_the_original_text() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        log.apply(
            &mut document,
            Command::ReplaceTextRunContent {
                item: sample_text_run(),
                after: "first".to_string(),
            },
        );
        log.amend(
            0,
            Command::ReplaceTextRunContent {
                item: sample_text_run(),
                after: "second".to_string(),
            },
        );

        let Command::ReplaceTextRunContent { item, after } = log
            .peek_undo()
            .expect("the amended command is still the one to undo")
            .inverse()
        else {
            panic!("the inverse of a text replacement is a text replacement");
        };
        assert_eq!(item.text, "second", "undo starts from the amended text");
        assert_eq!(after, "before", "and lands on the run as it was parsed");
    }

    #[test]
    fn amending_clears_the_redo_stack_like_a_fresh_edit() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        log.apply(&mut document, Command::InsertTextRun(sample_text_run()));
        log.apply(
            &mut document,
            Command::AddAnnotation(sample_annotation(1, PageId(0))),
        );
        log.undo(&mut document);
        assert!(log.can_redo());

        let mut retyped = sample_text_run();
        retyped.text = "retyped".to_string();
        assert!(log.amend(0, Command::InsertTextRun(retyped)));

        assert!(!log.can_redo());
    }

    #[test]
    fn amending_an_index_no_entry_lives_at_changes_nothing() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        log.apply(&mut document, Command::InsertTextRun(sample_text_run()));
        let before = log.clone();

        assert!(!log.amend(7, Command::InsertTextRun(sample_text_run())));
        assert_eq!(log, before);
    }

    /// The guard that keeps this method honest: an annotation command has
    /// already mutated the model, so swapping its entry would leave the log
    /// describing a past the document never had.
    #[test]
    fn a_non_content_entry_cannot_be_amended() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        log.apply(
            &mut document,
            Command::AddAnnotation(sample_annotation(1, PageId(0))),
        );
        let before = log.clone();

        assert!(!log.amend(0, Command::InsertTextRun(sample_text_run())));
        assert_eq!(log, before);
    }

    #[test]
    fn a_content_entry_cannot_be_amended_into_a_non_content_command() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        log.apply(&mut document, Command::InsertTextRun(sample_text_run()));
        let before = log.clone();

        assert!(!log.amend(0, Command::AddAnnotation(sample_annotation(1, PageId(0)))));
        assert_eq!(log, before);
    }

    /// Amending must not disturb the entries around it: the log's order is
    /// what `pdf-save`'s replay depends on.
    #[test]
    fn amending_leaves_the_surrounding_entries_untouched() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        let first = Command::InsertTextRun(sample_text_run());
        let last = Command::MoveImage {
            item: sample_image(),
            to: sample_rect(200.0, 400.0),
        };
        log.apply(&mut document, first.clone());
        log.apply(
            &mut document,
            Command::ReplaceTextRunContent {
                item: sample_text_run(),
                after: "first".to_string(),
            },
        );
        log.apply(&mut document, last.clone());

        assert!(log.amend(
            1,
            Command::ReplaceTextRunContent {
                item: sample_text_run(),
                after: "second".to_string(),
            }
        ));

        assert_eq!(log.entries().len(), 3);
        assert_eq!(log.entries()[0], first);
        assert_eq!(log.entries()[2], last);
    }

    // --- Command::is_form_field_edit --------------------------------------

    fn all_form_field_commands() -> Vec<Command> {
        let field = sample_form_field(1);
        vec![
            Command::AddFormField(field.clone()),
            Command::RemoveFormField(field.clone()),
            Command::MoveFormField {
                id: field.id,
                from: field.rect,
                to: field.rect,
            },
            Command::ResizeFormField {
                id: field.id,
                from: field.rect,
                to: field.rect,
            },
            Command::RestyleFormField {
                id: field.id,
                from: field.style,
                to: field.style,
            },
            Command::SetFieldValue {
                id: field.id,
                from: FieldValue::Text(String::new()),
                to: FieldValue::Text("Ada".to_string()),
            },
            Command::RenameFormField {
                id: field.id,
                from: field.name.clone(),
                to: "Renamed".to_string(),
            },
        ]
    }

    /// Every form-field variant reports itself as one. A variant silently
    /// missing here is a mutation a shell would never rebuild its raster
    /// for, leaving the canvas showing the field as the opened file had it.
    #[test]
    fn every_form_field_command_reports_itself_as_a_form_field_edit() {
        for command in all_form_field_commands() {
            assert!(
                command.is_form_field_edit(),
                "{command:?} must report itself as a form-field edit"
            );
        }
    }

    /// And nothing else does — an annotation edit in particular, which is
    /// the one layer a shell draws for itself and must *not* pay a
    /// save-and-reopen for.
    #[test]
    fn annotation_page_and_content_commands_are_never_form_field_edits() {
        let annotation = sample_annotation(1, PageId(0));
        let page = Page::blank(PageId(0), PageSize::A4, Orientation::Portrait);
        let others = [
            Command::AddAnnotation(annotation.clone()),
            Command::RemoveAnnotation(annotation),
            a_blank_insert(0, page.clone()),
            Command::RemovePage {
                index: 0,
                page,
                annotations: Vec::new(),
                form_fields: Vec::new(),
            },
            Command::RotatePage {
                page: PageId(0),
                delta_degrees: 90,
            },
        ];

        for command in others {
            assert!(
                !command.is_form_field_edit(),
                "{command:?} must not report itself as a form-field edit"
            );
        }
    }

    /// The two classifiers name disjoint sets: a shell that reacts to both
    /// must never see one command answer yes twice and act on it twice.
    #[test]
    fn a_command_is_never_both_a_content_edit_and_a_form_field_edit() {
        for command in all_content_commands() {
            assert!(!command.is_form_field_edit(), "{command:?}");
        }
        for command in all_form_field_commands() {
            assert!(!command.is_content_edit(), "{command:?}");
        }
    }

    // --- Command::is_annotation_edit (T-235) --

    fn all_annotation_commands() -> Vec<Command> {
        let before = sample_annotation(1, PageId(0));
        let mut after = before.clone();
        after.page = PageId(1);
        vec![
            Command::AddAnnotation(before.clone()),
            Command::RemoveAnnotation(before.clone()),
            Command::ReplaceAnnotation { before, after },
        ]
    }

    #[test]
    fn every_annotation_command_reports_itself_as_an_annotation_edit() {
        for command in all_annotation_commands() {
            assert!(command.is_annotation_edit(), "{command:?}");
        }
    }

    /// The annotate permission covers form fields too, but that is the
    /// gate's union to make, not this predicate's: a field is not an
    /// annotation the session's `AnnotationSet` holds.
    #[test]
    fn no_form_page_or_content_command_is_an_annotation_edit() {
        let page = Page::blank(PageId(0), PageSize::A4, Orientation::Portrait);
        let others = all_form_field_commands()
            .into_iter()
            .chain(all_content_commands())
            .chain([
                a_blank_insert(0, page),
                Command::RotatePage {
                    page: PageId(0),
                    delta_degrees: 90,
                },
            ]);

        for command in others {
            assert!(!command.is_annotation_edit(), "{command:?}");
        }
    }

    /// The four classifiers a gate is built from never claim the same
    /// command twice.
    #[test]
    fn an_annotation_edit_is_never_an_assembly_content_or_form_edit() {
        for command in all_annotation_commands() {
            assert!(!command.is_document_assembly_edit(), "{command:?}");
            assert!(!command.is_content_edit(), "{command:?}");
            assert!(!command.is_form_field_edit(), "{command:?}");
        }
    }

    // --- Command::is_content_edit / EditLog::peek_undo/peek_redo (T-163) --

    /// Every one of the twelve page-content variants reports itself as a
    /// content edit — this is the whole set T-163's refresh path must react
    /// to, so a variant silently missing here would silently skip the
    /// re-render it needs.
    #[test]
    fn every_page_content_command_reports_itself_as_a_content_edit() {
        for command in all_content_commands() {
            assert!(
                command.is_content_edit(),
                "{command:?} must report itself as a content edit"
            );
        }
    }

    /// Every command above the "Page content (Batch 21)" section — annotation
    /// and page-op commands — must report `false`, or a shell would force an
    /// unnecessary save→reopen→re-render cycle on a plain annotation edit.
    #[test]
    fn annotation_and_page_commands_are_never_content_edits() {
        let annotation = sample_annotation(1, PageId(0));
        let page = Page::blank(PageId(0), PageSize::A4, Orientation::Portrait);
        let non_content_commands = [
            Command::AddAnnotation(annotation.clone()),
            Command::RemoveAnnotation(annotation.clone()),
            Command::ReplaceAnnotation {
                before: annotation.clone(),
                after: annotation,
            },
            Command::RotatePage {
                page: PageId(0),
                delta_degrees: 90,
            },
            a_blank_insert(0, page.clone()),
            a_remove_page(0, page),
            Command::MovePages {
                from: 0,
                count: 1,
                to: 1,
            },
        ];

        for command in non_content_commands {
            assert!(
                !command.is_content_edit(),
                "{command:?} must not report itself as a content edit"
            );
        }
    }

    /// A block of two runs moved as one gesture — the shape B25 T-207 records.
    fn a_two_run_move() -> Command {
        let second = TextRun {
            id: ContentItemId(2),
            text: "second".to_string(),
            ..sample_text_run()
        };
        Command::Batch(vec![
            Command::MoveTextRun {
                item: sample_text_run(),
                to: sample_rect(10.0, 10.0),
            },
            Command::MoveTextRun {
                item: second,
                to: sample_rect(110.0, 10.0),
            },
        ])
    }

    #[test]
    fn a_batch_is_one_undo_step() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        assert!(log.apply(&mut document, a_two_run_move()));
        assert_eq!(log.entries().len(), 1);

        assert!(log.undo(&mut document));
        assert!(!log.can_undo());
        assert!(log.redo(&mut document));
        assert_eq!(log.entries(), [a_two_run_move()]);
    }

    #[test]
    fn a_batch_inverts_its_children_in_reverse_order() {
        let Command::Batch(children) = a_two_run_move() else {
            unreachable!()
        };
        let Command::Batch(inverse) = a_two_run_move().inverse() else {
            panic!("the inverse of a batch must be a batch");
        };
        let expected: Vec<Command> = children.iter().rev().map(Command::inverse).collect();
        assert_eq!(inverse, expected);
        assert_eq!(a_two_run_move().inverse().inverse(), a_two_run_move());
    }

    #[test]
    fn a_batch_is_a_content_edit() {
        assert!(a_two_run_move().is_content_edit());
        assert!(!a_two_run_move().is_page_structure_edit());
        assert!(!a_two_run_move().is_form_field_edit());
    }

    /// Only inert content edits may ride in a batch: anything else either
    /// mutates the model, so a partial failure would need a rollback, or
    /// refuses itself on apply (watermarks).
    #[test]
    fn an_empty_or_mixed_batch_is_refused_without_recording() {
        let annotation = sample_annotation(1, PageId(0));
        let refused = [
            Command::Batch(Vec::new()),
            Command::Batch(vec![Command::AddAnnotation(annotation)]),
            Command::Batch(vec![a_two_run_move()]),
            Command::Batch(vec![Command::RotatePage {
                page: PageId(0),
                delta_degrees: 90,
            }]),
        ];
        for batch in refused {
            let mut document = Document::blank();
            let before = document.clone();
            let mut log = EditLog::new();
            assert!(!log.apply(&mut document, batch.clone()), "{batch:?}");
            assert!(!log.can_undo());
            assert_eq!(document, before);
        }
    }

    #[test]
    fn a_paste_onto_a_page_the_document_lacks_is_refused() {
        let mut document = one_page_document();
        let mut log = EditLog::new();
        let paste = |page| Command::PasteContent {
            page,
            clip: sample_clip(),
            to: sample_rect(10.0, 20.0),
        };
        assert!(!log.apply(&mut document, paste(PageId(9))));
        assert!(log.apply(&mut document, paste(PageId(0))));
        let empty = Command::PasteContent {
            page: PageId(0),
            clip: ContentClip {
                pdf: Vec::new(),
                bbox: sample_rect(0.0, 0.0),
                from_encrypted: false,
            },
            to: sample_rect(10.0, 20.0),
        };
        assert!(!log.apply(&mut document, empty));
    }

    #[test]
    fn every_single_item_content_edit_is_batchable() {
        for command in all_content_commands() {
            let names_pages = matches!(
                command,
                Command::AddWatermark(_)
                    | Command::RemoveWatermark(_)
                    | Command::PasteContent { .. }
                    | Command::RemovePastedContent { .. }
                    | Command::RepeatContent { .. }
                    | Command::RemoveRepeatedContent { .. }
            );
            // One image at a time, so nothing puts it in a batch.
            let is_alone = matches!(command, Command::CropImage { .. });
            assert_eq!(
                command.is_batchable(),
                !names_pages && !is_alone,
                "{command:?}"
            );
        }
    }

    #[test]
    fn peek_undo_reports_without_popping() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        assert!(log.peek_undo().is_none());

        let command = Command::AddAnnotation(sample_annotation(1, PageId(0)));
        log.apply(&mut document, command.clone());

        assert_eq!(log.peek_undo(), Some(&command));
        // Peeking must not consume the entry: undo still has it, twice.
        assert_eq!(log.peek_undo(), Some(&command));
        assert!(log.can_undo());
    }

    #[test]
    fn peek_redo_reports_without_popping() {
        let mut document = Document::blank();
        let mut log = EditLog::new();
        assert!(log.peek_redo().is_none());

        let command = Command::AddAnnotation(sample_annotation(1, PageId(0)));
        log.apply(&mut document, command.clone());
        log.undo(&mut document);

        assert_eq!(log.peek_redo(), Some(&command));
        assert_eq!(log.peek_redo(), Some(&command));
        assert!(log.can_redo());
    }

    /// A caller that wants to classify the *next* undo/redo before stepping
    /// it (T-163) needs `peek_undo`/`peek_redo` to line up with
    /// `Command::is_content_edit` on a mixed log.
    #[test]
    fn peek_undo_and_redo_classify_content_versus_annotation_commands() {
        let mut document = Document::blank();
        let mut log = EditLog::new();

        log.apply(
            &mut document,
            Command::AddAnnotation(sample_annotation(1, PageId(0))),
        );
        assert!(!log
            .peek_undo()
            .expect("an annotation add was just applied")
            .is_content_edit());

        log.apply(
            &mut document,
            Command::ReplaceTextRunContent {
                item: sample_text_run(),
                after: "after".to_string(),
            },
        );
        assert!(log
            .peek_undo()
            .expect("a content edit was just applied")
            .is_content_edit());

        log.undo(&mut document);
        assert!(log
            .peek_redo()
            .expect("the content edit just moved to redo")
            .is_content_edit());
        assert!(!log
            .peek_undo()
            .expect("the annotation add is next to undo")
            .is_content_edit());
    }

    /// A content edit and an annotation edit share one log, so undo has to
    /// unwind them in the order they were made — the inert apply must not
    /// let a content command fall out of sequence.
    #[test]
    fn content_and_annotation_edits_undo_in_reverse_order_of_a_shared_log() {
        let mut document = Document::blank();
        let annotation = sample_annotation(1, PageId(0));
        let mut log = EditLog::new();

        log.apply(&mut document, Command::AddAnnotation(annotation.clone()));
        log.apply(
            &mut document,
            Command::ReplaceTextRunContent {
                item: sample_text_run(),
                after: "after".to_string(),
            },
        );

        log.undo(&mut document);
        assert_eq!(
            document.annotations.len(),
            1,
            "undoing the content edit must not reach the annotation"
        );

        log.undo(&mut document);
        assert!(document.annotations.is_empty());
    }

    // --- Form field commands (B20, T-132) ---------------------------------

    fn sample_form_field(id: u64) -> FormField {
        FormField {
            id: FormFieldId(id),
            page: PageId(0),
            name: format!("Text_{id}"),
            rect: sample_rect(72.0, 700.0),
            style: TextStyle {
                font: FontFamily::Helvetica,
                size_pt: 12.0,
                color: Color { r: 0, g: 0, b: 0 },
            },
            value: FieldValue::Text(String::new()),
            kind: FormFieldKind::Text {
                multiline: false,
                max_len: None,
            },
            origin: crate::form::FieldOrigin::New,
        }
    }

    #[test]
    fn undo_redo_round_trip_add_form_field() {
        let mut document = Document::blank();
        let field = sample_form_field(1);
        let mut log = EditLog::new();

        log.apply(&mut document, Command::AddFormField(field.clone()));
        assert_eq!(document.form_fields.len(), 1);

        log.undo(&mut document);
        assert!(document.form_fields.is_empty());

        log.redo(&mut document);
        assert_eq!(document.form_fields.get(field.id), Some(&field));
    }

    #[test]
    fn undo_redo_round_trip_remove_form_field() {
        let mut document = Document::blank();
        let field = sample_form_field(1);
        document.form_fields.insert(field.clone());
        let mut log = EditLog::new();

        log.apply(&mut document, Command::RemoveFormField(field.clone()));
        assert!(document.form_fields.is_empty());

        log.undo(&mut document);
        assert_eq!(document.form_fields.get(field.id), Some(&field));

        log.redo(&mut document);
        assert!(document.form_fields.is_empty());
    }

    #[test]
    fn undo_redo_round_trip_move_form_field() {
        let mut document = Document::blank();
        let field = sample_form_field(1);
        let from = field.rect;
        let to = sample_rect(200.0, 500.0);
        document.form_fields.insert(field.clone());
        let mut log = EditLog::new();

        log.apply(
            &mut document,
            Command::MoveFormField {
                id: field.id,
                from,
                to,
            },
        );
        assert_eq!(document.form_fields.get(field.id).unwrap().rect, to);

        log.undo(&mut document);
        assert_eq!(document.form_fields.get(field.id).unwrap().rect, from);

        log.redo(&mut document);
        assert_eq!(document.form_fields.get(field.id).unwrap().rect, to);
    }

    #[test]
    fn undo_redo_round_trip_resize_form_field() {
        let mut document = Document::blank();
        let field = sample_form_field(1);
        let from = field.rect;
        let to = Rect {
            width: 200.0,
            height: 24.0,
            ..from
        };
        document.form_fields.insert(field.clone());
        let mut log = EditLog::new();

        log.apply(
            &mut document,
            Command::ResizeFormField {
                id: field.id,
                from,
                to,
            },
        );
        assert_eq!(document.form_fields.get(field.id).unwrap().rect, to);

        log.undo(&mut document);
        assert_eq!(document.form_fields.get(field.id).unwrap().rect, from);
    }

    /// A radio group's buttons are widgets of their own, each with its own
    /// box: a group moved or resized without them would leave them painted
    /// where they were (T-270). Each button keeps its place inside the group.
    #[test]
    fn a_radio_groups_buttons_follow_its_move_and_resize_and_come_back_on_undo() {
        let mut document = Document::blank();
        let group = Rect {
            x: 100.0,
            y: 100.0,
            width: 100.0,
            height: 40.0,
        };
        let options = vec![
            crate::form::RadioOption {
                export_value: "a".to_string(),
                rect: Rect {
                    x: 100.0,
                    y: 120.0,
                    width: 100.0,
                    height: 20.0,
                },
            },
            crate::form::RadioOption {
                export_value: "b".to_string(),
                rect: Rect {
                    x: 100.0,
                    y: 100.0,
                    width: 100.0,
                    height: 20.0,
                },
            },
        ];
        let field = FormField {
            rect: group,
            value: FieldValue::Choice(None),
            kind: FormFieldKind::RadioGroup { options },
            ..sample_form_field(1)
        };
        document.form_fields.insert(field.clone());
        let buttons = |document: &Document| match &document.form_fields.get(field.id).unwrap().kind
        {
            FormFieldKind::RadioGroup { options } => {
                options.iter().map(|option| option.rect).collect::<Vec<_>>()
            }
            other => panic!("not a radio group: {other:?}"),
        };
        let mut log = EditLog::new();

        let moved = Rect {
            x: 300.0,
            y: 50.0,
            ..group
        };
        log.apply(
            &mut document,
            Command::MoveFormField {
                id: field.id,
                from: group,
                to: moved,
            },
        );
        assert_eq!(
            buttons(&document),
            [
                Rect {
                    x: 300.0,
                    y: 70.0,
                    width: 100.0,
                    height: 20.0
                },
                Rect {
                    x: 300.0,
                    y: 50.0,
                    width: 100.0,
                    height: 20.0
                },
            ]
        );

        let resized = Rect {
            width: 50.0,
            height: 80.0,
            ..moved
        };
        log.apply(
            &mut document,
            Command::ResizeFormField {
                id: field.id,
                from: moved,
                to: resized,
            },
        );
        assert_eq!(
            buttons(&document),
            [
                Rect {
                    x: 300.0,
                    y: 90.0,
                    width: 50.0,
                    height: 40.0
                },
                Rect {
                    x: 300.0,
                    y: 50.0,
                    width: 50.0,
                    height: 40.0
                },
            ]
        );

        log.undo(&mut document);
        log.undo(&mut document);
        assert_eq!(document.form_fields.get(field.id), Some(&field));
    }

    #[test]
    fn undo_redo_round_trip_restyle_form_field() {
        let mut document = Document::blank();
        let field = sample_form_field(1);
        let from = field.style;
        let to = TextStyle {
            font: FontFamily::Courier,
            size_pt: 14.0,
            color: Color { r: 255, g: 0, b: 0 },
        };
        document.form_fields.insert(field.clone());
        let mut log = EditLog::new();

        log.apply(
            &mut document,
            Command::RestyleFormField {
                id: field.id,
                from,
                to,
            },
        );
        assert_eq!(document.form_fields.get(field.id).unwrap().style, to);

        log.undo(&mut document);
        assert_eq!(document.form_fields.get(field.id).unwrap().style, from);

        log.redo(&mut document);
        assert_eq!(document.form_fields.get(field.id).unwrap().style, to);
    }

    #[test]
    fn undo_redo_round_trip_set_field_value() {
        let mut document = Document::blank();
        let field = sample_form_field(1);
        let from = field.value.clone();
        let to = FieldValue::Text("hello".to_string());
        document.form_fields.insert(field.clone());
        let mut log = EditLog::new();

        log.apply(
            &mut document,
            Command::SetFieldValue {
                id: field.id,
                from,
                to: to.clone(),
            },
        );
        assert_eq!(document.form_fields.get(field.id).unwrap().value, to);

        log.undo(&mut document);
        assert_eq!(
            document.form_fields.get(field.id).unwrap().value,
            FieldValue::Text(String::new())
        );

        log.redo(&mut document);
        assert_eq!(document.form_fields.get(field.id).unwrap().value, to);
    }

    #[test]
    fn undo_redo_round_trip_rename_form_field() {
        let mut document = Document::blank();
        let field = sample_form_field(1);
        let from = field.name.clone();
        let to = "Signature_1".to_string();
        document.form_fields.insert(field.clone());
        let mut log = EditLog::new();

        log.apply(
            &mut document,
            Command::RenameFormField {
                id: field.id,
                from: from.clone(),
                to: to.clone(),
            },
        );
        assert_eq!(document.form_fields.get(field.id).unwrap().name, to);

        log.undo(&mut document);
        assert_eq!(document.form_fields.get(field.id).unwrap().name, from);

        log.redo(&mut document);
        assert_eq!(document.form_fields.get(field.id).unwrap().name, to);
    }

    #[test]
    fn a_form_field_edit_and_its_undo_both_keep_the_field_in_place() {
        let mut document = Document::blank();
        document.form_fields.insert(sample_form_field(1));
        let field = sample_form_field(2);
        document.form_fields.insert(field.clone());
        document.form_fields.insert(sample_form_field(3));
        let order: Vec<_> = document.form_fields.iter().map(|f| f.id).collect();
        let mut log = EditLog::new();

        log.apply(
            &mut document,
            Command::SetFieldValue {
                id: field.id,
                from: field.value.clone(),
                to: FieldValue::Text("changed".to_string()),
            },
        );
        assert_eq!(
            document
                .form_fields
                .iter()
                .map(|f| f.id)
                .collect::<Vec<_>>(),
            order,
            "applying an edit must not move the field"
        );

        log.undo(&mut document);
        assert_eq!(
            document
                .form_fields
                .iter()
                .map(|f| f.id)
                .collect::<Vec<_>>(),
            order,
            "undoing an edit must not move the field either"
        );
    }

    #[test]
    fn form_field_commands_are_not_content_edits() {
        let field = sample_form_field(1);
        let non_content_commands = [
            Command::AddFormField(field.clone()),
            Command::RemoveFormField(field.clone()),
            Command::MoveFormField {
                id: field.id,
                from: field.rect,
                to: field.rect,
            },
            Command::ResizeFormField {
                id: field.id,
                from: field.rect,
                to: field.rect,
            },
            Command::RestyleFormField {
                id: field.id,
                from: field.style,
                to: field.style,
            },
            Command::SetFieldValue {
                id: field.id,
                from: field.value.clone(),
                to: field.value.clone(),
            },
            Command::RenameFormField {
                id: field.id,
                from: field.name.clone(),
                to: field.name.clone(),
            },
        ];

        for command in non_content_commands {
            assert!(
                !command.is_content_edit(),
                "{command:?} must not report itself as a content edit"
            );
        }
    }

    // --- Document metadata commands (B22, T-168) ---------------------------

    use crate::metadata::{PdfDate, PdfDateOffset};

    fn sample_document_info(title: &str) -> DocumentInfo {
        DocumentInfo {
            title: Some(title.to_string()),
            author: Some("Ada Lovelace".to_string()),
            subject: None,
            keywords: None,
            creator: Some("pdf-editor-mvp".to_string()),
            producer: None,
            creation_date: Some(PdfDate {
                year: 2026,
                month: 8,
                day: 31,
                hour: 12,
                minute: 0,
                second: 0,
                offset: PdfDateOffset::Utc,
            }),
            mod_date: None,
        }
    }

    /// Batch decision 2: `Document` carries no `DocumentInfo` to mutate — the
    /// rewrite happens in `pdf-save` at write time. Applying must therefore
    /// be inert on the model, and the log entry is the whole record of the
    /// edit, mirroring the page-content commands (B21).
    #[test]
    fn applying_a_set_document_info_command_leaves_the_document_model_untouched() {
        let mut document = Document::blank();
        document
            .pages
            .push(Page::blank(PageId(0), PageSize::A4, Orientation::Portrait));
        document.annotations.insert(sample_annotation(1, PageId(0)));
        let untouched = document.clone();

        let command = Command::SetDocumentInfo {
            before: DocumentInfo::default(),
            after: sample_document_info("Report"),
        };
        let mut log = EditLog::new();
        log.apply(&mut document, command.clone());

        assert_eq!(
            document, untouched,
            "SetDocumentInfo must not mutate the pure document model"
        );
        assert_eq!(
            log.entries(),
            &[command],
            "but it must still be recorded for pdf-save to route"
        );
    }

    /// The bar B20/B21 set: a complete inverse from day one, not a subset.
    #[test]
    fn set_document_info_is_its_own_inverses_inverse() {
        let command = Command::SetDocumentInfo {
            before: DocumentInfo::default(),
            after: sample_document_info("Report"),
        };

        assert_eq!(command.inverse().inverse(), command);
    }

    /// The inverse swaps `before`/`after` wholesale (decision 5) — same
    /// shape as `ReplaceAnnotation`'s inverse, not a per-field diff.
    #[test]
    fn the_inverse_of_a_set_document_info_swaps_before_and_after() {
        let before = DocumentInfo::default();
        let after = sample_document_info("Report");

        let inverse = Command::SetDocumentInfo {
            before: before.clone(),
            after: after.clone(),
        }
        .inverse();

        assert_eq!(
            inverse,
            Command::SetDocumentInfo {
                before: after,
                after: before,
            }
        );
    }

    #[test]
    fn set_document_info_round_trips_through_undo_and_redo() {
        let mut document = Document::blank();
        let command = Command::SetDocumentInfo {
            before: DocumentInfo::default(),
            after: sample_document_info("Report"),
        };
        let mut log = EditLog::new();

        log.apply(&mut document, command.clone());
        assert!(log.can_undo());

        assert!(log.undo(&mut document));
        assert!(log.entries().is_empty(), "the command was not undone");
        assert!(log.can_redo());

        assert!(log.redo(&mut document));
        assert_eq!(log.entries(), &[command]);
    }

    #[test]
    fn set_document_info_is_not_a_content_edit() {
        let command = Command::SetDocumentInfo {
            before: DocumentInfo::default(),
            after: sample_document_info("Report"),
        };
        assert!(!command.is_content_edit());
    }

    /// A metadata edit shares the log with annotation and content edits, so
    /// undo has to unwind all three in the order they were made.
    #[test]
    fn a_mixed_log_of_metadata_annotation_and_content_edits_undoes_in_order() {
        let mut document = Document::blank();
        let annotation = sample_annotation(1, PageId(0));
        let mut log = EditLog::new();

        log.apply(
            &mut document,
            Command::SetDocumentInfo {
                before: DocumentInfo::default(),
                after: sample_document_info("Report"),
            },
        );
        log.apply(&mut document, Command::AddAnnotation(annotation.clone()));
        log.apply(
            &mut document,
            Command::ReplaceTextRunContent {
                item: sample_text_run(),
                after: "after".to_string(),
            },
        );

        assert!(log.undo(&mut document));
        assert!(
            matches!(log.peek_undo(), Some(Command::AddAnnotation(_))),
            "the content edit undoes first"
        );

        assert!(log.undo(&mut document));
        assert!(document.annotations.is_empty());
        assert!(matches!(
            log.peek_undo(),
            Some(Command::SetDocumentInfo { .. })
        ));

        assert!(log.undo(&mut document));
        assert!(log.entries().is_empty());
        assert!(!log.can_undo());
    }

    fn ids_of(document: &Document) -> Vec<u64> {
        document.annotations.iter().map(|a| a.id.0).collect()
    }

    #[test]
    fn removing_several_annotations_is_one_step_and_undo_puts_each_back_in_place() {
        let page = PageId(0);
        let mut document = document_with_pages(&[0]);
        for id in 1..=5 {
            document.annotations.insert(sample_annotation(id, page));
        }
        let command =
            Command::remove_annotations(&document.annotations, &[AnnotationId(4), AnnotationId(2)])
                .expect("both are present");
        assert!(command.is_annotation_edit());
        assert!(!command.is_content_edit());
        let mut log = EditLog::new();

        assert!(log.apply(&mut document, command));
        assert_eq!(ids_of(&document), vec![1, 3, 5]);
        assert_eq!(log.undo_depth(), 1);

        assert!(log.undo(&mut document));
        assert_eq!(ids_of(&document), vec![1, 2, 3, 4, 5]);
        assert!(log.redo(&mut document));
        assert_eq!(ids_of(&document), vec![1, 3, 5]);
    }

    #[test]
    fn removing_annotations_the_set_does_not_hold_is_refused() {
        let mut document = document_with_pages(&[0]);
        document.annotations.insert(sample_annotation(1, PageId(0)));

        assert!(Command::remove_annotations(&document.annotations, &[]).is_none());
        assert!(Command::remove_annotations(
            &document.annotations,
            &[AnnotationId(1), AnnotationId(9)]
        )
        .is_none());

        let stale = Command::remove_annotations(&document.annotations, &[AnnotationId(1)])
            .expect("present");
        document.annotations.remove(AnnotationId(1));
        assert!(!stale.apply(&mut document), "nothing left to remove");
    }

    #[test]
    fn restoring_annotations_the_set_already_holds_is_refused() {
        let mut document = document_with_pages(&[0]);
        document.annotations.insert(sample_annotation(1, PageId(0)));
        let removal = Command::remove_annotations(&document.annotations, &[AnnotationId(1)])
            .expect("present");

        assert!(
            !removal.inverse().apply(&mut document),
            "restoring would duplicate id 1"
        );
        assert_eq!(ids_of(&document), vec![1]);
    }

    fn path_on(page: u32) -> crate::content::PathItem {
        crate::content::PathItem {
            id: crate::content::ContentItemId(0),
            page: PageId(page),
            bbox: Rect {
                x: 0.0,
                y: 0.0,
                width: 10.0,
                height: 10.0,
            },
            paint: crate::content::PathPaint::Fill,
        }
    }

    /// A restack of content is one inert step, refused when it names nothing
    /// or two pages, and undone by popping it.
    #[test]
    fn a_content_restack_names_one_page_and_undoes_by_popping() {
        let mut document = Document::blank();
        let restack = |paths: Vec<crate::content::PathItem>| Command::RestackContent {
            runs: Vec::new(),
            images: Vec::new(),
            paths,
            to: Restack::ToFront,
        };
        let mut log = EditLog::new();
        assert!(!log.apply(&mut document, restack(Vec::new())));
        assert!(!log.apply(&mut document, restack(vec![path_on(0), path_on(1)])));
        let one = restack(vec![path_on(0), path_on(0)]);
        assert!(one.is_content_edit() && !one.is_batchable() && !one.is_annotation_edit());
        assert!(log.apply(&mut document, one.clone()));
        assert!(log.undo(&mut document));
        assert!(log.entries().is_empty());
        assert!(log.redo(&mut document));
        assert_eq!(log.entries(), [one]);
    }

    /// A crop is one inert step no batch holds, refused when it hides less
    /// than nothing, or leaves nothing to see, and undone by popping it.
    #[test]
    fn a_crop_is_a_step_of_its_own_and_undoes_by_popping() {
        let mut document = Document::blank();
        let crop = |left: f64, right: f64| Command::CropImage {
            item: sample_image(),
            crop: ImageCrop {
                left,
                right,
                ..ImageCrop::NONE
            },
        };
        let mut log = EditLog::new();
        for refused in [
            crop(-0.1, 0.0),
            crop(0.5, 0.5),
            crop(0.995, 0.0),
            crop(f64::NAN, 0.0),
            crop(0.0, f64::INFINITY),
        ] {
            assert!(!log.apply(&mut document, refused));
        }
        for taken in [crop(0.1, 0.89), crop(0.0, 0.0)] {
            assert!(taken.is_content_edit() && taken.names_items());
            assert!(!taken.is_batchable() && !taken.is_annotation_edit());
            assert!(log.apply(&mut document, taken.clone()));
            assert!(log.undo(&mut document));
            assert!(log.entries().is_empty());
            assert!(log.redo(&mut document));
            assert_eq!(log.entries(), [taken]);
            assert!(log.undo(&mut document));
        }
    }

    /// A transform is one inert step a batch may hold, refused when it names
    /// nothing, two pages or a matrix that cannot be undone, and undone by
    /// popping it.
    #[test]
    fn a_content_transform_names_one_page_and_undoes_by_popping() {
        let mut document = Document::blank();
        let transform = |pages: &[u32], by: Affine| Command::TransformContent {
            items: (pages.iter())
                .map(|page| TransformItem::Path(path_on(*page)))
                .collect(),
            by,
        };
        let mirror = Affine::mirror_x(5.0);
        let mut log = EditLog::new();
        for refused in [
            transform(&[], mirror),
            transform(&[0, 1], mirror),
            transform(&[0], Affine { a: 0.0, ..mirror }),
            transform(
                &[0],
                Affine {
                    e: f64::NAN,
                    ..mirror
                },
            ),
        ] {
            assert!(!log.apply(&mut document, refused));
        }
        let one = transform(&[0, 0], mirror);
        assert!(one.is_content_edit() && one.is_batchable() && !one.is_annotation_edit());
        assert!(log.apply(&mut document, one.clone()));
        assert!(log.undo(&mut document));
        assert!(log.entries().is_empty());
        assert!(log.redo(&mut document));
        assert_eq!(log.entries(), [one]);
    }

    /// An annotation restack moves it in the set, its inverse moves it
    /// back, and one whose `from` holds another annotation is refused.
    #[test]
    fn an_annotation_restack_moves_it_in_paint_order_and_back() {
        let mut document = Document::blank();
        for id in 1..=3 {
            document
                .annotations
                .insert(sample_annotation(id, PageId(0)));
        }
        let ids = |document: &Document| -> Vec<u64> {
            document.annotations.iter().map(|a| a.id.0).collect()
        };
        let command = Command::RestackAnnotation {
            id: AnnotationId(1),
            from: 0,
            to: 2,
        };
        assert!(command.is_annotation_edit() && !command.is_content_edit());
        let mut log = EditLog::new();
        assert!(log.apply(&mut document, command));
        assert_eq!(ids(&document), [2, 3, 1]);
        assert!(log.undo(&mut document));
        assert_eq!(ids(&document), [1, 2, 3]);
        let stale = Command::RestackAnnotation {
            id: AnnotationId(3),
            from: 0,
            to: 2,
        };
        assert!(!log.apply(&mut document, stale));
        assert_eq!(ids(&document), [1, 2, 3]);
        assert!(!document.annotations.move_to(0, 3));
    }
}

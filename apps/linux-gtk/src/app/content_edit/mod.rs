//! Content-edit mode: click existing text to select it, then press F2 or
//! double-click to retype it in place, preserving its font, size, and
//! position (T-161), or press Delete to remove it; drag it to move it
//! somewhere else on the page; select, move, resize, delete, and
//! replace-via-file-picker an existing page image (T-162); arm
//! "insert text"/"insert image" to add brand-new page content instead of
//! targeting whatever is already there (T-163).
//!
//! A press on text is told apart by how far the pointer travels
//! ([`CLICK_EPSILON_PX`], the same threshold this module already used to
//! collapse a short page drag into a click): one that stays put selects the
//! block, one that moves takes it with it. A blank insertion's box is the
//! one exception that is dragged as a widget — see `editor::wire_drag`.
//!
//! Wires `core/pdf-edit` (Batch 21's content-stream editor) into this shell
//! directly, the same bypass-`pdf-ffi` posture `annotations` already has.
//! Split by responsibility, mirroring `annotations`:
//!
//! - [`model`] loads a page's parsed content on first need, hit-tests a
//!   click against its text runs and images, and (T-163) picks an unused
//!   font/XObject resource name for something new to insert — pure
//!   functions, no GTK.
//! - [`geometry`] is the image drag/handle pointer maths — pure functions
//!   over rects and points, the image twin of `annotations::geometry`.
//! - [`command`] validates a text or image change (including an insertion)
//!   against the real `pdf-edit` call *before* recording it, then records it
//!   in the document's `EditLog`.
//! - [`editor`] is the inline `Entry` lifecycle for a text run: open (over an
//!   existing run, or blank for an insertion), drag to reposition, commit,
//!   cancel.
//! - [`block`] is the text block a click selects, and the keys and the
//!   double click that act on it: Delete, F2, Esc.
//! - [`image`] is the select/move/resize/delete/replace/insert lifecycle for
//!   an image.
//! - [`clipboard`] is CTRL+C, CTRL+X and CTRL+V over what is selected
//!   (B25 T-209); the clip is held by the shell, not the core.
//! - [`multi`] is several items at once (B25 T-208): marquee, SHIFT+click,
//!   group move and delete, each one batch.
//! - [`groups`] is Group and Ungroup (issue #940): items a press takes
//!   together, for as long as the tab is open.
//! - [`locks`] is Lock and Unlock (issue #942): items that can be picked and
//!   copied but not changed, for as long as the tab is open.
//! - [`tracked`] keeps the groups and the locks on their items while edits,
//!   undo and saves give those new ids.
//! - [`path`] is the select/move/reshape/delete lifecycle for a vector path —
//!   a table border, a rule, a shaded box (B25 T-206) — recorded through the
//!   core's queue policy (`pdf_save::record`).
//! - [`text`] is the page-gesture half of moving a run — press, drag,
//!   release — plus `record_move`, the single door every reposition goes
//!   through, whichever gesture asked for it.
//! - [`hover`] is what the pointer rests on: the outline round the item a
//!   press would grab, and the move cursor and whole-item move on its edge.
//! - [`turning`] is the round handle outside a selection that turns it
//!   (issue #950).
//! - [`quick_actions`] is the floating bar beside a selection: retype,
//!   replace, cut, copy and delete, each the same handler its key or Edit
//!   card button already calls.
//! - [`panel`] is the "Edit" page of the right-hand tools panel: the five
//!   controls above, the cards they sit in, and the two sentences that say
//!   what each gesture does and why a control is unavailable. It owns
//!   presentation only — every handler still lives here.
//!
//! This module owns the mode toggle, the two insert-kind toggles, and the
//! gesture dispatch that decides whether a page click is a content edit at
//! all, and which of an existing text run, an existing image, a new text
//! insertion, or a new image insertion it targets.
//!
//! Every commit that actually reaches the `EditLog` — from any of the above,
//! plus undo/redo of one — ends in
//! `write::refresh_preview` (T-163, batch decision 6): a
//! content edit changes what pdfium itself renders, so the canvas has to
//! show the real, reopened result, not a "pending save" status message over
//! a stale bitmap.

mod command;
// `pub(crate)` for one reason: `build_ui` wires the Edit page's "Delete text"
// button to `block::delete_text`, the same way it wires the two image
// buttons to `image`'s handlers. Everything else here is reached through this
// module.
pub(crate) mod block;
pub(crate) mod camouflage;
pub(crate) mod checkpoint;
pub(crate) mod clipboard;
pub(crate) mod crop;
pub(crate) mod duplicate;
pub(crate) mod editor;
pub(crate) mod format_painter;
pub(crate) mod geometry;
pub(crate) mod groups;
pub(crate) mod hover;
pub(crate) mod image;
pub(crate) mod image_extract;
mod image_menu;
pub(crate) mod inspector;
pub(crate) mod locks;
pub(crate) mod menu;
mod model;
pub(crate) mod multi;
#[cfg(test)]
mod new_text_tests;
pub(crate) mod offers;
pub(crate) mod outline;
pub(crate) mod panel;
mod paragraph_editor;
pub(crate) mod path;
pub(crate) mod quick_actions;
mod repeat;
pub(crate) mod restack;
mod snap;
pub(crate) mod spacing;
pub(crate) mod style_toggles;
#[cfg(test)]
pub(crate) mod test_support;
pub(crate) mod text;
pub(crate) mod text_look;
pub(crate) mod tracked;
pub(crate) mod transform;
pub(crate) mod turning;
pub(crate) mod watermark;

use gtk::prelude::*;
use gtk::ToggleButton;

use crate::app::annotations;
use crate::app::i18n::tr;
use crate::app::selection::{pointer_to_pdf, redraw};
use crate::app::state::{ContentInsertKind, SelectionGesture, Viewer};

use panel::NO_DOCUMENT_NOTICE;

/// The id of the page currently shown at canvas position `canvas_index`,
/// when that page has content this shell can parse and probe.
///
/// Three different numbers name a page in this shell and all three are
/// `usize`: the canvas/pdfium index a gesture arrives with, the logical index
/// into `Document.pages`, and the page's index inside whichever document
/// supplies its bytes. They were interchangeable while a document could only
/// be annotated; every page op breaks that, and confusing two of them is a
/// silent wrong-page edit rather than a crash. So content-edit converts once,
/// here, and passes a `PageId` from then on — [`page_probe`] turns that id
/// into the document and object that actually hold the page.
///
/// An **imported** page qualifies: its bytes live in the source PDF the graft
/// will copy them from, which [`page_probe`] resolves through the page's
/// origin (batch PDF assembly §6). A **blank** page does not — it paints
/// nothing and has no object anywhere until a save materializes it, so there
/// is nothing to parse and nothing a probe could be run against.
///
/// `None`, too, for a page the open handle does not hold. Callers refuse
/// rather than edit whatever unrelated page happens to sit at the same
/// number.
pub(crate) fn content_page(
    session: &crate::app::state::DocumentSession,
    canvas_index: usize,
) -> Option<pdf_document::PageId> {
    let id = session.backend_page_id(canvas_index)?;
    let page = session
        .document_model
        .as_ref()?
        .pages
        .iter()
        .find(|page| page.id == id)?;
    match page.origin {
        pdf_document::PageOrigin::Base { .. } | pdf_document::PageOrigin::Imported { .. } => {
            Some(id)
        }
        pdf_document::PageOrigin::Blank => None,
    }
}

/// The document and page object a content parse or validation probe for
/// `page` must run against.
///
/// Content editing used to resolve a page by walking `save_backing.base` and
/// taking the `PageId`-th entry. That held only while a `PageId` *was* a
/// position in the base document — which an imported page's never is: its
/// bytes are in the PDF it came from, and its id was allocated past every
/// base page's. `pdf_save::page_backing` answers from the page's own
/// `PageOrigin` instead, so this shell asks it rather than counting.
///
/// `None` for a blank page (nothing to probe, see [`content_page`]) and for
/// any page the model, the backing or the source registry cannot account
/// for — refusing beats probing the wrong bytes.
/// Takes the session's fields one by one rather than the session itself: a
/// caller that resolves a probe and then reaches for `session.pages` mutably
/// needs those borrows to stay disjoint, and a `&DocumentSession` argument
/// would borrow the whole thing.
pub(crate) fn page_probe<'a>(
    // Its own (elided) lifetime, not `'a`: the model is only read to find the
    // page's origin, and nothing in the result points into it. Tying it to
    // `'a` would keep `session.document_model` borrowed for as long as the
    // probe lives, which is exactly when a caller wants it back mutably.
    document: &pdf_document::Document,
    base: &'a pdf_manip::LopdfDocument,
    imported: &'a [crate::app::state::ImportedSource],
    page: pdf_document::PageId,
) -> Option<PageProbe<'a>> {
    // Built as a local: `ImportedSources` keeps the slice's lifetime separate
    // from the documents', so the reference resolved out of it outlives this
    // scaffolding.
    let sources: Vec<_> = imported
        .iter()
        .map(|source| (source.id, &source.document))
        .collect();
    match pdf_save::page_backing(
        document,
        page,
        base,
        pdf_save::ImportedSources::new(&sources),
    )
    .ok()?
    {
        pdf_save::PageBacking::Empty => None,
        pdf_save::PageBacking::Object { document, object } => Some(PageProbe {
            document: document.as_lopdf(),
            object,
        }),
    }
}

/// A page's content, addressed the only way that survives an import: the
/// document holding the bytes, and the object inside it.
#[derive(Clone, Copy)]
pub(crate) struct PageProbe<'a> {
    pub(crate) document: &'a lopdf::Document,
    pub(crate) object: lopdf::ObjectId,
}

/// What the Edit card's image half can offer for whatever is selected right
/// now — the single answer its two buttons and its hint are all read from.
///
/// It exists because those three had drifted into being gated by three
/// different expressions of the same question. "Is an image selected"
/// decided the buttons, and "does this image already carry an unsaved
/// edit" — which refuses every one of the four operations — was asked
/// nowhere in the UI at all, only
/// inside the handlers, after the gesture had been made and, for Replace,
/// after a file dialog had been opened and answered.
///
/// One enum with one resolver ([`image_controls`]) means the sentence beside
/// a control and the control's own sensitivity are two readings of the same
/// value and cannot disagree. It is deliberately *not* stored on the
/// session: see [`ImageControls::PendingEdit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImageControls {
    /// No image is selected — or there is no document, or this one refuses
    /// content editing outright. All three are "there is nothing to act on",
    /// and the card has always said the first one's sentence for all of them.
    Nothing,
    /// Selected, and all four operations are available — whatever the
    /// image is encoded as: replacing never reads the old picture back,
    /// because undo drops the queued replacement and leaves the file's own.
    Ready,
    /// Selected, and it already carries an edit that has not reached disk,
    /// in a session that may not checkpoint. Moving, resizing, mirroring
    /// and deleting stay on — the core folds them into the queued edit (B25
    /// T-207) or follows it — except for an inline image whose queued edit is
    /// a replacement: those are refused with [`panel::IMAGE_REPLACED_UNSAVED`] until a save,
    /// because only a checkpoint could rebind them to the new picture. And
    /// replacing is off until a save: the replacement is validated against
    /// the file, which does not hold the edit yet. Where the session may
    /// checkpoint, the core writes the queue into a new in-memory base and
    /// retries the replacement there (`checkpoint`), so the image is `Ready`.
    ///
    /// The one state here that is temporary, which is why the whole enum is
    /// recomputed rather than cached: a save→reopen clears the `EditLog`
    /// this reads, and a remembered `true` would outlive the condition and
    /// leave the card refusing an image that is free again.
    PendingEdit,
    /// Selected, but locked, or in a group with a locked item (#942): it is
    /// not changed until it is unlocked.
    Locked,
}

impl ImageControls {
    /// Deleting needs a selection that nothing else is queued against, and
    /// nothing more — it rewrites the operator and never reads the picture.
    pub(crate) fn delete_enabled(self) -> bool {
        matches!(self, Self::Ready | Self::PendingEdit)
    }

    /// Replacing is on only in the `Ready` state: a selection with nothing
    /// queued against it, or one in a session that may checkpoint
    /// (`image_controls` resolves both to `Ready`). A queued edit in a session
    /// that may not is `PendingEdit`, and stays off until a save: the
    /// replacement is validated against the file, which does not hold that
    /// edit yet.
    pub(crate) fn replace_enabled(self) -> bool {
        matches!(self, Self::Ready)
    }

    /// The sentence the card shows underneath them. Every state has one:
    /// a greyed control with no stated reason is what
    /// [`panel`]'s module doc exists to argue against.
    pub(crate) fn hint(self) -> String {
        tr(match self {
            Self::Nothing => panel::NO_IMAGE_SELECTED,
            Self::Ready => panel::IMAGE_SELECTED,
            Self::PendingEdit => panel::IMAGE_PENDING_EDIT,
            Self::Locked => locks::LOCKED,
        })
    }
}

/// Resolves [`ImageControls`] from the session as it stands.
///
/// Cheap enough to run on every control update, which is the property that
/// lets `PendingEdit` stay uncached: answering it is a scan of the
/// `EditLog`'s entries plus an id comparison — no page parse, no decode.
/// That is exactly what makes this refusal worth moving in front of the
/// gesture.
pub(crate) fn image_controls(
    session: Option<&crate::app::state::DocumentSession>,
) -> ImageControls {
    let Some(session) = session else {
        return ImageControls::Nothing;
    };
    if session.content_edit_access.refusal().is_some() {
        return ImageControls::Nothing;
    }
    let Some(selected) = session.selected_image.as_ref() else {
        return ImageControls::Nothing;
    };
    // No model means no `EditLog` to consult and no probe to validate
    // against, so nothing could be recorded anyway.
    let Some(document) = session.document_model.as_ref() else {
        return ImageControls::Nothing;
    };
    if locks::selected_refusal(session).is_some() {
        return ImageControls::Locked;
    }
    if command::image_already_edited(document, &selected.item)
        && !checkpoint::may_checkpoint(session)
    {
        return ImageControls::PendingEdit;
    }
    ImageControls::Ready
}

/// A drag shorter than this, in device pixels on either axis, is a click —
/// mirrors the annotation placement gesture's own click collapse
/// (`annotations::builder`'s "arrastre < 8pt"), in screen space rather than
/// PDF space because `GestureDrag` reports its offset in the former.
pub(crate) const CLICK_EPSILON_PX: f64 = 4.0;

/// Pages either side of the viewport whose content `load_visible_page_content`
/// parses ahead of a scroll, so outlines are already there when they arrive.
const CONTENT_PREFETCH_PAGES: usize = 1;

/// Wires the mode toggle, and turns the mode off when the user leaves the
/// Edit page: the toggle lives on that page, so a mode that outlived it kept
/// Annotate, Fill & Sign and the rest retyping on click with nothing on
/// screen able to turn it off.
///
/// Synchronous, unlike the editor's own focus-leave commit
/// (`editor::commit_on_focus_leave`): that one defers because GTK emits
/// focus-out while it is still walking the old focus widget's ancestors, and
/// removing the editor there cut the walk. A stack's `visible-child`
/// notification is emitted after the stack has finished moving focus, from
/// whatever click or call switched the page, so committing here removes the
/// editor outside any focus change.
pub(crate) fn connect_toggle(viewer: &Viewer) {
    viewer.content_edit_button.connect_toggled({
        let viewer = viewer.clone();
        move |button| set_mode(&viewer, button.is_active())
    });
    viewer.tools_stack.connect_visible_child_notify({
        let viewer = viewer.clone();
        move |stack| {
            if stack.visible_child_name().as_deref() != Some(crate::app::tools_panel::EDIT_PAGE) {
                set_mode(&viewer, false);
            }
        }
    });
}

/// Wires both insert toggles to [`set_insert_mode`], keeping at most one
/// active at a time. They are the mode toggle's siblings, not variants of it:
/// `content_edit_button` decides whether a click can touch content at all,
/// these decide what a click inside that mode *does*.
pub(crate) fn connect_insert_toggles(viewer: &Viewer) {
    connect_insert_toggle(viewer, &viewer.insert_text_button, ContentInsertKind::Text);
    connect_insert_toggle(
        viewer,
        &viewer.insert_image_button,
        ContentInsertKind::Image,
    );
}

fn connect_insert_toggle(viewer: &Viewer, button: &ToggleButton, kind: ContentInsertKind) {
    button.connect_toggled({
        let viewer = viewer.clone();
        move |button| {
            if button.is_active() {
                set_insert_mode(&viewer, Some(kind));
                return;
            }
            // Read into an owned value and let the borrow end here — the
            // branch below re-borrows `viewer.state` inside
            // `set_insert_mode`, which would panic against a `Ref` still
            // held open by a `match`/`if` condition on the field directly.
            let armed = viewer.state.borrow().content_insert_mode;
            if armed == Some(kind) {
                set_insert_mode(&viewer, None);
            }
            // Otherwise this button was switched off as a side effect of the
            // *other* insert kind being armed inside `set_insert_mode`
            // (which un-toggles whichever button is not the new one) —
            // `content_insert_mode` has already moved on to that kind by the
            // time this fires, so there is nothing left here to clear.
        }
    });
}

/// Refreshes the toggle's sensitivity — and the Edit page's stated reason for
/// it — from the open document's permission.
///
/// Unlike the annotation toolbar, nothing else here depends on a live
/// selection, so this only needs to run when the document itself changes —
/// see the call site in `document::show_document`.
///
/// The notice is the same fact as the sensitivity, said out loud: a document
/// whose `/P` bits refuse content changes used to leave five greyed tiles and
/// nothing at all to explain them, and the app rail's "Edit PDF" button did
/// visibly nothing on such a file (`home::tools::apply` skips an insensitive
/// control). Both are read from the one source here so they cannot drift.
pub(crate) fn update_controls(viewer: &Viewer) {
    let state = viewer.state.borrow();
    let refusal = match state.session.as_ref() {
        Some(session) => session.content_edit_access.refusal(),
        None => Some(tr(NO_DOCUMENT_NOTICE)),
    };
    drop(state);
    let enabled = refusal.is_none();
    match refusal {
        Some(reason) => {
            viewer.edit_panel.availability.set_text(&reason);
            viewer.edit_panel.availability.set_visible(true);
        }
        // Hidden rather than emptied: an empty notice still carries its own
        // padding and border, which would read as a box that failed to load.
        None => viewer.edit_panel.availability.set_visible(false),
    }
    viewer.content_edit_button.set_sensitive(enabled);
    // Same rule as `content_edit_button` itself (T-163): whether a click can
    // insert new content depends on the document's permission, not on
    // whether content-edit mode happens to be toggled on right now —
    // `set_insert_mode` arms the parent mode as a side effect when needed,
    // so gating these on `content_edit_mode` here would be redundant with
    // that, not an additional safeguard.
    viewer.insert_text_button.set_sensitive(enabled);
    viewer.insert_image_button.set_sensitive(enabled);
    // A watermark asks the same question as an insertion: whether the
    // document lets its page content change, not whether anything is
    // selected — it has no target on the page at all.
    viewer.add_watermark_button.set_sensitive(enabled);
}

pub(crate) fn mode_is_active(viewer: &Viewer) -> bool {
    viewer.state.borrow().content_edit_mode
}

/// Shows Edit PDF — its tools-panel page and its mode — for an entry point
/// outside it that acts on page content: the page menu's Edit text, Insert
/// text and Insert image.
pub(crate) fn open_edit_pdf(viewer: &Viewer) {
    viewer
        .tools_stack
        .set_visible_child_name(crate::app::tools_panel::EDIT_PAGE);
    set_mode(viewer, true);
}

/// The page menu's "Insert text": a new text box at `point` (PDF page
/// space) on `page_index`, as an armed Insert text click there composes.
pub(crate) fn insert_text_at(viewer: &Viewer, page_index: usize, point: (f64, f64)) {
    if let Some(refusal) = viewer.content_edit_refusal() {
        viewer.refuse(&refusal);
        return;
    }
    open_edit_pdf(viewer);
    editor::open_insert_editor(viewer, page_index, point);
}

/// The page menu's "Insert image…": the picture chooser, then the picked
/// image at `point` (PDF page space) on `page_index`, as an armed Insert
/// image click there inserts it.
pub(crate) fn insert_image_at(viewer: &Viewer, page_index: usize, point: (f64, f64)) {
    if let Some(refusal) = viewer.content_edit_refusal() {
        viewer.refuse(&refusal);
        return;
    }
    let Some(window) = viewer.window() else {
        viewer.fail(&tr("edit-no-window"));
        return;
    };
    open_edit_pdf(viewer);
    image::insert_at(&window, viewer, page_index, point);
}

/// Turns content-edit mode on or off.
///
/// Mutually exclusive with an armed annotation tool in both directions:
/// turning this on disarms whatever tool was armed
/// (`annotations::toolbar::disarm`), and `arm_tool` calls back in here to
/// turn this off — one mode claims a page click at a time. Turning it off
/// also resolves (commits) whatever inline text editor is open and clears
/// any selected image (T-162), the same way switching documents or clicking
/// a different run/image does.
pub(crate) fn set_mode(viewer: &Viewer, active: bool) {
    {
        let mut state = viewer.state.borrow_mut();
        if state.content_edit_mode == active {
            return;
        }
        state.content_edit_mode = active;
    }
    viewer.content_edit_button.set_active(active);
    if active {
        annotations::disarm(viewer);
        // Forms-edit mode (T-141) is the third mode claiming a page click —
        // same mutual exclusion, extended by one more caller.
        crate::app::forms::set_mode(viewer, false);
        // A selection made before the mode was armed means nothing inside it
        // — content-edit mode never selects text — and leaving it painted
        // over the page would read as state the next drag is about to act
        // on. `selection::extend_selection` refuses to touch it either way;
        // this is what stops it being *shown*.
        clear_text_selection(viewer);
        load_visible_page_content(viewer);
        viewer.info(&tr("edit-mode-armed"));
    } else {
        editor::commit(viewer);
        clear_selected_image(viewer);
        clear_text_drag(viewer);
        hover::clear(viewer);
        // T-163: an armed insert kind cannot outlive the mode that makes it
        // reachable — a page click only reaches an insert path while
        // `content_edit_mode` is true (`selection.rs`'s gesture dispatch), so
        // leaving this armed here would make a toggle look active while
        // doing nothing on the next click.
        {
            let mut state = viewer.state.borrow_mut();
            state.content_insert_mode = None;
        }
        // A copied format is for a press of this mode too.
        format_painter::release(viewer);
        viewer.insert_text_button.set_active(false);
        viewer.insert_image_button.set_active(false);
        viewer.info(&tr("edit-mode-disarmed"));
    }
    crate::app::update_content_edit_controls(viewer);
    redraw(viewer);
}

/// Arms or disarms which kind of new content a content-edit-mode click
/// inserts (T-163). At most one of `insert_text_button`/`insert_image_button`
/// is active at a time.
///
/// Arming either kind implies content-edit mode itself is armed: a page
/// click only reaches this module's insert routing (`handle_drag_end`) while
/// `content_edit_mode` is true, so an insert button that toggled on without
/// also arming the parent mode would look armed and then do nothing on the
/// next click. `set_mode` is idempotent when already active (see its own
/// guard at the top), so this is free once content-edit mode is already on.
pub(crate) fn set_insert_mode(viewer: &Viewer, kind: Option<ContentInsertKind>) {
    {
        let mut state = viewer.state.borrow_mut();
        if state.content_insert_mode == kind {
            return;
        }
        state.content_insert_mode = kind;
    }

    if kind.is_some() {
        format_painter::release(viewer);
        set_mode(viewer, true);
        // Every click now places something new, so nothing on the page is
        // what a press would grab.
        hover::clear(viewer);
    }

    // Resolves whatever is already open/selected first — the same
    // precondition `editor::open_editor`/`image::begin_image_drag` already
    // enforce before claiming a click, so switching insert kinds mid-edit
    // never abandons one silently.
    editor::commit(viewer);
    clear_selected_image(viewer);
    clear_text_drag(viewer);

    viewer
        .insert_text_button
        .set_active(kind == Some(ContentInsertKind::Text));
    viewer
        .insert_image_button
        .set_active(kind == Some(ContentInsertKind::Image));

    viewer.info(&tr(match kind {
        Some(ContentInsertKind::Text) => "edit-insert-text-armed",
        Some(ContentInsertKind::Image) => "edit-insert-image-armed",
        None => "edit-mode-armed",
    }));
    crate::app::update_content_edit_controls(viewer);
    redraw(viewer);
}

/// Drops whatever page text was selected before content-edit mode claimed
/// the page's gestures.
fn clear_text_selection(viewer: &Viewer) {
    let mut state = viewer.state.borrow_mut();
    if let Some(session) = state.session.as_mut() {
        session.selection = None;
    }
}

/// Clears any text drag left in flight — the twin of
/// [`clear_selected_image`] for the gesture that has no selection of its
/// own, only a drag.
fn clear_text_drag(viewer: &Viewer) {
    let mut state = viewer.state.borrow_mut();
    if let Some(session) = state.session.as_mut() {
        session.text_drag = None;
    }
}

/// Clears whatever image, path or text block is selected (and any drag in
/// flight), if any — the T-162 twin of `editor::commit`'s own resolve-and-close, but a
/// selection has nothing to validate on the way out, only to drop.
fn clear_selected_image(viewer: &Viewer) {
    let mut state = viewer.state.borrow_mut();
    if let Some(session) = state.session.as_mut() {
        session.selected_image = None;
        session.image_drag = None;
        session.selected_path = None;
        session.path_drag = None;
        session.content_selection = None;
        session.selection_gesture = None;
        session.selected_text_block = None;
        session.rotation_drag = None;
    }
}

/// Delegates a page's drag-begin to the item gestures: an image first
/// (T-162), then a text run. Both are live-claimed here, at press time,
/// mirroring `annotations::gesture::begin_annotation_drag`'s own timing —
/// so a press that lands on page content is already committed to moving it
/// before the pointer has travelled anywhere.
///
/// Images are asked first because their handles reach *outside* their box: a
/// corner grab a few points beyond the picture is aimed at the picture, and
/// asking text first could hand that press to a run that happens to sit
/// under the handle.
///
/// A vector path (B25 T-206) is asked last: a frame encloses the text of
/// its cells, so text outranks it, and so does a picture drawn over it.
///
/// Several items at once (B25 T-208) come around all of that: SHIFT makes a
/// press a toggle, a press inside the selection's box drags all of it, and a
/// press nothing claimed starts a marquee. A press on an item of a group
/// (`groups`) takes hold of the whole group before any item gesture is asked.
///
/// The rotation handle (`turning`) is asked before any of them, Shift held or
/// not: it stands outside the selection, over whatever else lies there.
///
/// A page with locked items on it answers before all of these (`locks`): a
/// press on one of them moves nothing, and one beside them goes on here.
///
/// A press on the border band round the hovered item (`hover`) comes after
/// the image ask, so a selected image's handles keep their reach, and before
/// every other: it moves the whole item, even off the item's own box, where
/// the asks below would find nothing and start a marquee.
///
/// A selected text block survives a press on text, which the release turns
/// into a selection or a move either way, and a marquee, which only decides
/// what it means once it has grown; a press that took an image or a shape
/// lets go of it.
///
/// None of them is asked while a copied format is armed: the press is for the
/// text under it, whatever else lies there, and its release gives the format.
///
/// Returns whether any claimed the press. `false` leaves the gesture to
/// resolve on `drag_end` as a click, which is what selects text.
pub(crate) fn begin_drag(
    viewer: &Viewer,
    page_index: usize,
    point: (f64, f64),
    reach: f64,
    shift: bool,
) -> bool {
    if format_painter::press_begins(viewer) {
        return false;
    }
    if turning::press(viewer, page_index, point, reach) {
        return true;
    }
    if shift {
        let claimed = multi::toggle_at(viewer, page_index, point, reach);
        if let Some(session) = viewer.state.borrow_mut().session.as_mut() {
            session.selection_gesture = claimed.then_some(SelectionGesture::Toggle);
        }
        return claimed;
    }
    if let Some(claimed) = locks::press(viewer, page_index, point, reach) {
        return claimed;
    }
    if multi::begin_group_move(viewer, page_index, point, reach) {
        return true;
    }
    multi::clear(viewer);
    if groups::press(viewer, page_index, point, reach) {
        return true;
    }
    if image::begin_image_drag(viewer, page_index, point, reach) {
        clear_selected_path(viewer);
        block::clear(viewer);
        return true;
    }
    match hover::begin_border_move(viewer, page_index, point, reach) {
        Some(hover::Grabbed::Image) => {
            clear_selected_path(viewer);
            block::clear(viewer);
            return true;
        }
        Some(hover::Grabbed::Text) => {
            clear_selected_path(viewer);
            return true;
        }
        Some(hover::Grabbed::Path) => {
            block::clear(viewer);
            return true;
        }
        None => {}
    }
    if text::begin_text_drag(viewer, page_index, point) {
        clear_selected_path(viewer);
        return true;
    }
    if path::begin_path_drag(viewer, page_index, point, reach) {
        block::clear(viewer);
        return true;
    }
    multi::begin_marquee(viewer, page_index, point)
}

/// The Delete key in content-edit mode: the selection, then a selected text
/// block, shape or image — Windows' order. At most one of them is selected
/// at a time. Returns whether any was there to delete.
pub(crate) fn delete_selection(viewer: &Viewer) -> bool {
    locks::refuse_selected(viewer)
        || multi::delete_selected(viewer)
        || block::delete_selected(viewer)
        || path::delete_selected(viewer)
        || delete_selected_image(viewer)
}

/// The key deletes an image exactly when the card's Delete button would —
/// both read [`ImageControls::delete_enabled`].
fn delete_selected_image(viewer: &Viewer) -> bool {
    let deletable = image_controls(viewer.state.borrow().session.as_ref()).delete_enabled();
    if deletable {
        image::delete_selected(viewer);
    }
    deletable
}

/// Drops the path selection when a press went to something else.
fn clear_selected_path(viewer: &Viewer) {
    let deselected = {
        let mut state = viewer.state.borrow_mut();
        state
            .session
            .as_mut()
            .is_some_and(|session| session.selected_path.take().is_some())
    };
    if deselected {
        crate::app::update_content_edit_controls(viewer);
        redraw(viewer);
    }
}

/// Delegates a page's drag-update to whichever item gesture is in flight.
/// Returns whether one was.
pub(crate) fn extend_drag(viewer: &Viewer, point: (f64, f64), shift: bool) -> bool {
    // Before the snapping: an angle is not taken to a grid or a guide.
    if turning::extend(viewer, point, shift) {
        return true;
    }
    let point = snap::drag_pointer(viewer, point, shift).unwrap_or(point);
    image::extend_image_drag(viewer, point)
        || path::extend_path_drag(viewer, point)
        || multi::extend(viewer, point)
        || text::extend_text_drag(viewer, point)
}

/// Re-does the mode's per-document work for a session that has just been
/// installed while the mode was already armed.
///
/// `content_edit_mode` is shell state, not document state — it deliberately
/// outlives the open document, the same as an armed annotation tool (see
/// `state::ViewerState`). But everything the mode *shows* is per document:
/// the outlines come from each page's parsed content, and a freshly
/// installed session's `PageSlot::content` caches all start out empty.
///
/// Without this, opening a second PDF with the mode already on left every
/// page without outlines — the button looked armed and the page looked
/// inert, and the only way back was toggling it off and on, which is exactly
/// the call this makes.
///
/// Deliberately a no-op while there is nothing to parse against:
/// `write::refresh_preview` lifts `save_backing` out of the
/// session *across* its own `show_document` call, so this runs with nothing
/// to read there and that path re-parses on its own once it puts the edit
/// state back.
pub(crate) fn rearm_for_session(viewer: &Viewer) {
    if !mode_is_active(viewer) {
        return;
    }
    load_visible_page_content(viewer);
    redraw(viewer);
}

/// Parses the content of the pages in view once content-edit mode turns on,
/// so the composite-font outline (`selection::draw_highlights`) is visible on
/// first paint rather than only after the first click. A page this
/// build cannot parse is silently left without outlines; the real refusal
/// still surfaces the moment its content is actually clicked
/// (`handle_drag_end`), so nothing is silently lost, only the proactive
/// outline for that one page.
///
/// `pub(crate)` rather than private (T-163): `write::refresh_preview`
/// calls this after every content-edit commit's save→reopen cycle, because
/// the reopened session's `PageSlot::content` caches start out empty again —
/// without a re-parse here, the outline would stay blank until the user
/// clicked a run, exactly the gap arming the mode for the first time already
/// avoids.
///
/// It re-parses the *preserved* `save_backing`, not the refreshed bytes on
/// screen, then layers the pending `EditLog` back on top via
/// `model::ensure_page_content`'s `pending` argument
/// (`model::overlay_pending_content`) — so content added, moved, retyped or
/// removed since the last disk save is both rendered *and* clickable,
/// closing the gap this doc used to describe. Reparsing from `save_backing`
/// rather than the refreshed bytes still matters: it is what the log was
/// recorded against, so hit-testing and validation keep agreeing with the
/// commands already queued.
///
/// A second edit on an item the overlay only shows because of a pending
/// command splits by kind. **Text** is retyped again freely: the edit folds
/// into the command already describing that run
/// (`command::pending_text_command_index`), so the log keeps exactly one
/// entry per run, still keyed to the snapshot the base document holds.
/// **Images** are still refused (`command::image_already_edited`) — a move
/// followed by a resize is two operations against two different geometries,
/// and the second would need a fresh bbox no live re-render exists to
/// re-read.
///
/// **Only the pages on screen (plus one either side) are parsed**, not the
/// whole document. Parsing every page's content stream on the main thread
/// froze a 1619-page PDF for seconds on arming, and again after *every*
/// commit (this runs at the tail of each preview refresh) — long enough for
/// GNOME to offer "Force Quit". `render::update_viewport` calls this on every
/// scroll tick while the mode is armed, so pages are parsed as they come into
/// view; a page already cached costs nothing. A click on a page outside the
/// window still parses it on demand (`ensure_page_content` at every hit-test
/// site), so laziness never makes a page unclickable.
pub(crate) fn load_visible_page_content(viewer: &Viewer) {
    let adjustment = viewer.scroll.vadjustment();
    let parsed = {
        let mut state = viewer.state.borrow_mut();
        let Some(session) = state.session.as_mut() else {
            return;
        };
        let Some((first, last)) = session
            .page_stack
            .visible_range(adjustment.value(), adjustment.page_size())
        else {
            return;
        };
        let range = crate::app::layout::nearby_range(
            first,
            last,
            session.pages.len(),
            CONTENT_PREFETCH_PAGES,
        );
        if range
            .clone()
            .all(|index| session.pages[index].content.is_some())
        {
            return;
        }
        let Some(base) = session.save_backing.as_ref().map(|backing| &backing.base) else {
            return;
        };
        let Some(document) = session.document_model.as_ref() else {
            return;
        };
        let pending = Some(&document.pending_edits);
        // Resolved up front: the loop below borrows `pages` mutably, and
        // `content_page` reads the whole session. A slot with no parsable
        // page (a blank one, or one whose source is not registered) is
        // skipped — there is nothing to parse for it.
        let probes: Vec<(usize, pdf_document::PageId, PageProbe<'_>)> = range
            .filter(|&index| session.pages[index].content.is_none())
            .filter_map(|index| Some((index, content_page(session, index)?)))
            .collect::<Vec<_>>()
            .into_iter()
            .filter_map(|(index, page_id)| {
                let probe = page_probe(document, base, &session.imported_sources, page_id)?;
                Some((index, page_id, probe))
            })
            .collect();
        let mut parsed = Vec::with_capacity(probes.len());
        for (index, page_id, probe) in probes {
            let page = &mut session.pages[index];
            if model::ensure_page_content(&mut page.content, probe, page_id, pending).is_ok() {
                parsed.push(page.highlights.clone());
            }
        }
        parsed
    };
    // Only the pages that just gained outlines need repainting.
    for highlights in parsed {
        highlights.queue_draw();
    }
}

/// The tail of a preview refresh that landed with the mode on: parse the
/// pages in view again, repaint them, and find the hover again under a
/// pointer that has not moved since the edit dropped it.
pub(crate) fn reload_after_refresh(viewer: &Viewer) {
    load_visible_page_content(viewer);
    style_toggles::restore_selection(viewer);
    redraw(viewer);
    hover::restore_soon(viewer);
}

/// Moves the selected image's or shape's box to where the page shows it
/// now, after an undo or redo stepped an edit of it back or forth. The queue
/// reads an edited item back under its own id, so the id finds it; an item
/// the step removed keeps the box it had, for the caller's own rules to
/// drop. Without this the outline, and the inspector's fields (#884), stayed
/// where the undone edit had put the item.
pub(crate) fn follow_selection_after_step(session: &mut crate::app::state::DocumentSession) {
    if let Some(page) = session.selected_image.as_ref().map(|held| held.item.page) {
        let content = image::pending_content(session, page);
        if let (Some(held), Some(content)) = (session.selected_image.as_mut(), content) {
            if let Some(item) = content
                .images
                .into_iter()
                .find(|image| image.id == held.item.id)
            {
                held.item = item;
            }
        }
    }
    if let Some(page) = session.selected_path.as_ref().map(|held| held.item.page) {
        let content = image::pending_content(session, page);
        if let (Some(held), Some(content)) = (session.selected_path.as_mut(), content) {
            if let Some(item) = content
                .paths
                .into_iter()
                .find(|path| path.id == held.item.id)
            {
                held.item = item;
            }
        }
    }
}

/// The content-edit half of a page's drag gesture.
///
/// Tries [`image::finish_image_drag`] first (T-162): if an image drag was in
/// flight — claimed back at `begin_drag` — it validates and records
/// whatever the drag did (or nothing, for a click that only selected the
/// image) and this function stops. Then the other item gestures, then a
/// text move; what is left is a click, resolved by [`resolve_click`].
pub(crate) fn handle_drag_end(
    viewer: &Viewer,
    page_index: usize,
    start: Option<(f64, f64)>,
    offset_x: f64,
    offset_y: f64,
) {
    viewer.page_grid.guide.replace(None);
    if turning::finish(viewer) {
        return;
    }
    if format_painter::is_armed(&viewer.state.borrow()) {
        // Where it was pressed, however far the hand went before letting go.
        let point = start.and_then(|(x, y)| pointer_to_pdf(viewer, page_index, x, y));
        if let Some(point) = point {
            format_painter::press(viewer, page_index, point);
        }
        return;
    }
    if image::finish_image_drag(viewer) || path::finish_path_drag(viewer) || multi::finish(viewer) {
        return;
    }

    // A text drag that never travelled reports `false` rather than claiming
    // the gesture, precisely so the press it began on can still resolve as
    // the click that selects the text below.
    if text::finish_text_drag(viewer, offset_x, offset_y) {
        return;
    }

    if offset_x.abs() >= CLICK_EPSILON_PX || offset_y.abs() >= CLICK_EPSILON_PX {
        // A real drag in content-edit mode targets nothing — resolve whatever
        // was already open and stop, rather than leaving it stranded.
        editor::commit(viewer);
        block::clear(viewer);
        return;
    }
    let Some((start_x, start_y)) = start else {
        return;
    };
    let Some(point) = pointer_to_pdf(viewer, page_index, start_x + offset_x, start_y + offset_y)
    else {
        return;
    };
    resolve_click(viewer, page_index, point);
}

/// A click at `point` (PDF page space) that no item gesture claimed.
///
/// While an insert kind is armed it places new content (T-163); otherwise a
/// click on text selects its block — Delete removes it, F2 or a double click
/// opens the editor (`block`) — and a click anywhere else resolves whatever
/// was open or selected.
fn resolve_click(viewer: &Viewer, page_index: usize, point: (f64, f64)) {
    // T-163: while an insert kind is armed, a click anywhere on the page
    // (that did not land on an existing image — `image::finish_image_drag`
    // already returned for that case) composes brand-new content instead
    // of targeting whatever, if anything, is already at the point.
    // Deliberately skips the text hit-test entirely rather than falling back
    // to it on a miss: while this sub-mode is armed, a click is *always*
    // about creating something new, never about whatever happens to sit
    // under the pointer.
    //
    // Read into an owned value first and let the borrow end here: a `match`
    // scrutinee's temporaries live for the whole match (all arm bodies), so
    // matching `viewer.state.borrow().content_insert_mode` directly would
    // keep the `Ref` open while the arms below re-borrow `viewer.state`
    // through `editor::open_insert_editor`/`image::insert_at` — a
    // `BorrowMutError` panic waiting to happen.
    let insert_kind = viewer.state.borrow().content_insert_mode;
    match insert_kind {
        Some(ContentInsertKind::Text) => {
            editor::open_insert_editor(viewer, page_index, point);
            return;
        }
        Some(ContentInsertKind::Image) => {
            let Some(window) = viewer.window() else {
                viewer.fail(&tr("edit-no-window"));
                return;
            };
            image::insert_at(&window, viewer, page_index, point);
            return;
        }
        None => {}
    }

    match block::text_block_at(viewer, page_index, point) {
        block::TextHit::Block(run, runs) => block::select(viewer, page_index, run, runs),
        // A click on the border band round a block, off its own box, is
        // still aimed at the block.
        block::TextHit::Miss => match hover::border_block(viewer, page_index, point) {
            Some((run, runs)) => block::select(viewer, page_index, run, runs),
            // An empty-space click resolves whatever was open rather than
            // opening nothing and leaving it stranded.
            None => {
                editor::commit(viewer);
                block::clear(viewer);
            }
        },
        block::TextHit::Unreadable(error) => viewer.refuse(&error),
        block::TextHit::Unavailable => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::ui_tests::built_ui;

    #[gtk::test]
    fn gtk_ui_spanish_edit_hints_and_modes_follow_existing_state() {
        let _spanish = crate::app::i18n::speak(crate::app::i18n::Language::Spanish);
        let built = built_with_selected_image();
        let viewer = &built.viewer;
        update_controls(viewer);
        assert!(!viewer.edit_panel.availability.get_visible());
        assert_eq!(
            viewer.edit_panel.image_hint.text(),
            "Imagen seleccionada: puedes reemplazarla o eliminarla."
        );
        assert!(viewer.delete_image_button.is_sensitive());
        assert!(viewer.replace_image_button.is_sensitive());
        for (kind, message) in [
            (Some(ContentInsertKind::Text), "Inserción de texto activada: haz clic en la página para colocar un nuevo cuadro de texto."),
            (Some(ContentInsertKind::Image), "Inserción de imágenes activada: haz clic en la página para insertar una imagen."),
            (None, "Edición de contenido activada: haz clic en el texto para seleccionarlo o haz doble clic para reescribirlo."),
        ] {
            set_insert_mode(viewer, kind);
            assert_eq!(viewer.last_said(), message);
            assert!(mode_is_active(viewer));
            assert_eq!(viewer.state.borrow().content_insert_mode, kind);
            assert_eq!(viewer.insert_text_button.is_active(), kind == Some(ContentInsertKind::Text));
            assert_eq!(viewer.insert_image_button.is_active(), kind == Some(ContentInsertKind::Image));
        }
        set_mode(viewer, false);
        assert_eq!(viewer.last_said(), "Edición de contenido desactivada.");
        viewer.state.borrow_mut().session = None;
        update_controls(viewer);
        crate::app::update_content_edit_controls(viewer);
        assert!(viewer.edit_panel.availability.get_visible());
        assert_eq!(
            viewer.edit_panel.availability.text(),
            "Abre un PDF para editar el texto y las imágenes de sus páginas."
        );
        assert_eq!(
            viewer.edit_panel.image_hint.text(),
            "Haz clic en una imagen de la página para seleccionarla."
        );
        assert_eq!(viewer.edit_panel.path_hint.text(), "Haz clic en una línea, un borde o un recuadro sombreado de la página para seleccionarlo.");
        assert_eq!(viewer.edit_panel.text_hint.text(), "Haz clic en el texto para seleccionarlo; haz doble clic para reescribirlo o arrástralo para moverlo.");
        assert!(!viewer.content_edit_button.is_sensitive());
        assert!(!viewer.delete_image_button.is_sensitive());
        built.window.close();
    }

    // --- image_controls ---------------------------------------------------
    //
    // No GTK here: the whole point of resolving the card's state into a value
    // is that the decision can be tested without a display, leaving the
    // `gtk_ui_` cases below to check only that widgets are spent from it.

    mod image_controls_tests {
        use super::super::{image_controls, ImageControls};
        use crate::app::state::{ContentEditAccess, DocumentSession, SaveBacking, SelectedImage};
        use crate::app::test_fixtures::model_session;
        use pdf_document::{
            Command, ContentItemId, Document, ImageItem, ImageSource, Orientation, Page, PageId,
            PageSize, Rect, Rotation,
        };

        fn an_image(id: u64) -> ImageItem {
            ImageItem {
                id: ContentItemId(id),
                page: PageId(0),
                bbox: Rect {
                    x: 100.0,
                    y: 600.0,
                    width: 80.0,
                    height: 40.0,
                },
                source: ImageSource::Resource("Im1".to_string()),
            }
        }

        fn a_session() -> DocumentSession {
            let mut session = model_session(Document::with_pages(vec![Page::base(
                PageId(0),
                0,
                PageSize::A4,
                Orientation::Portrait,
                Rotation::None,
            )]));
            session.save_backing = Some(SaveBacking {
                base: pdf_manip::LopdfDocument::from_lopdf(
                    gen_fixtures::content_edit::build_image_page_document(),
                )
                .into(),
                original_bytes: Vec::new().into(),
                password: None,
            });
            session
        }

        fn selecting(item: ImageItem) -> DocumentSession {
            let mut session = a_session();
            session.selected_image = Some(SelectedImage {
                page_index: 0,
                item,
            });
            session
        }

        /// Records a real `MoveImage` against `item` the way the shell does
        /// — through `command::apply_command`, so the log ends up in exactly
        /// the state a finished drag leaves it in.
        fn queue_move(session: &mut DocumentSession, item: &ImageItem) {
            let document = session
                .document_model
                .as_mut()
                .expect("the fixture session carries a model");
            crate::app::content_edit::command::apply_command(
                document,
                Command::MoveImage {
                    item: item.clone(),
                    to: item.bbox,
                },
            );
        }

        #[test]
        fn no_session_has_nothing_to_act_on() {
            assert_eq!(image_controls(None), ImageControls::Nothing);
        }

        #[test]
        fn a_session_with_no_selection_has_nothing_to_act_on() {
            assert_eq!(image_controls(Some(&a_session())), ImageControls::Nothing);
        }

        /// A document that forbids content changes says so through its own
        /// notice, not through this card — so the card must not claim an
        /// image is actionable underneath it.
        #[test]
        fn a_document_that_forbids_content_changes_offers_nothing() {
            let mut session = selecting(an_image(1));
            session.content_edit_access = ContentEditAccess::Forbidden;

            assert_eq!(image_controls(Some(&session)), ImageControls::Nothing);
        }

        #[test]
        fn a_plain_selection_offers_everything() {
            let controls = image_controls(Some(&selecting(an_image(1))));

            assert_eq!(controls, ImageControls::Ready);
            assert!(controls.delete_enabled());
            assert!(controls.replace_enabled());
        }

        /// A queued edit takes Replace only: the core folds a second move,
        /// resize or removal into it (B25 T-207), but a replacement is
        /// validated against a file that does not hold the edit yet.
        #[test]
        fn a_selection_with_a_queued_edit_keeps_delete_and_loses_replace() {
            let item = an_image(1);
            let mut session = selecting(item.clone());
            queue_move(&mut session, &item);

            let controls = image_controls(Some(&session));

            assert_eq!(controls, ImageControls::PendingEdit);
            assert!(controls.delete_enabled());
            assert!(!controls.replace_enabled());
        }

        /// The image of a file opened from real bytes, selected, with a move
        /// queued against it through the core — the state a finished drag
        /// leaves. `refuse_checkpoints` adds an imported PDF, which is one of
        /// the things that rules a checkpoint out.
        fn moved_and_selected(refuse_checkpoints: bool) -> DocumentSession {
            let mut session = crate::app::test_fixtures::image_page_session();
            let item = crate::app::test_fixtures::shown_images(&session).remove(0);
            crate::app::content_edit::command::record(
                &mut session,
                Command::MoveImage {
                    item: item.clone(),
                    to: Rect {
                        x: 200.0,
                        ..item.bbox
                    },
                },
            )
            .expect("the move records");
            if refuse_checkpoints {
                crate::app::test_fixtures::forbid_checkpoints(&mut session);
            }
            let shown = crate::app::test_fixtures::shown_images(&session).remove(0);
            session.selected_image = Some(SelectedImage {
                page_index: 0,
                item: shown,
            });
            session
        }

        /// A queued edit no longer takes Replace where the session may
        /// checkpoint: the replacement is retried against a base the queue
        /// was written into (`super::super::checkpoint`).
        #[test]
        fn a_queued_edit_keeps_replace_where_a_checkpoint_may_be_taken() {
            let session = moved_and_selected(false);
            assert!(crate::app::content_edit::checkpoint::may_checkpoint(
                &session
            ));

            let controls = image_controls(Some(&session));

            assert_eq!(controls, ImageControls::Ready);
            assert!(controls.replace_enabled());
        }

        /// Where no checkpoint may be taken the old rule holds: Replace is
        /// off until a save, Delete stays on.
        #[test]
        fn a_queued_edit_takes_replace_where_no_checkpoint_may_be_taken() {
            let session = moved_and_selected(true);
            assert!(!crate::app::content_edit::checkpoint::may_checkpoint(
                &session
            ));

            let controls = image_controls(Some(&session));

            assert_eq!(controls, ImageControls::PendingEdit);
            assert!(controls.delete_enabled());
            assert!(!controls.replace_enabled());
        }

        /// A queued edit against a *different* image on the same page leaves
        /// this one alone — the refusal is per item, not per page.
        #[test]
        fn a_queued_edit_on_another_image_leaves_this_one_ready() {
            let mut session = selecting(an_image(1));
            let other = an_image(2);
            queue_move(&mut session, &other);

            assert_eq!(image_controls(Some(&session)), ImageControls::Ready);
        }

        /// Every state carries a sentence, and no two states share one — a
        /// greyed control with no stated reason, or with the reason for a
        /// different state, is what the card exists to prevent.
        #[test]
        fn every_state_has_its_own_hint() {
            let hints = [
                ImageControls::Nothing.hint(),
                ImageControls::Ready.hint(),
                ImageControls::PendingEdit.hint(),
            ];

            for (index, hint) in hints.iter().enumerate() {
                assert!(!hint.is_empty());
                assert!(
                    !hints[index + 1..].contains(hint),
                    "two states share the sentence {hint:?}"
                );
            }
        }
    }

    /// The window opens with no document, so the Edit page opens saying so.
    ///
    /// This is the branch [`update_controls`] gained along with the page: the
    /// notice and the controls' sensitivity are read from one answer, so a
    /// column of greyed-out tiles can never be left standing with nothing to
    /// explain it.
    #[gtk::test]
    fn gtk_ui_the_edit_page_states_that_no_document_is_open() {
        let built = built_ui();

        update_controls(&built.viewer);

        // `get_visible`, not `is_visible`: the latter is
        // `gtk_widget_is_visible`, which answers for the whole ancestor chain
        // — and this notice sits on a `Stack` page inside a window the test
        // never presents, so it would report `false` however this function
        // set the flag. The flag itself is what is under test.
        assert!(built.viewer.edit_panel.availability.get_visible());
        assert_eq!(
            built.viewer.edit_panel.availability.text(),
            tr(NO_DOCUMENT_NOTICE)
        );
        assert!(!built.viewer.content_edit_button.is_sensitive());
        assert!(!built.viewer.insert_text_button.is_sensitive());
        assert!(!built.viewer.insert_image_button.is_sensitive());

        built.window.close();
    }

    /// "Delete text" reaches the `Viewer` and is driven by the same call that
    /// drives the image pair.
    ///
    /// `panel`'s own tests build the page in isolation, so they can only see
    /// the button leave the factory disabled — they cannot see whether it was
    /// ever wired to anything. This one goes through `build_ui`, which is the
    /// only place `update_content_edit_controls` and the button are joined
    /// up, and with no document open there is no selected block and no editor:
    /// the control is off and the card says what would turn it on.
    #[gtk::test]
    fn gtk_ui_delete_text_is_off_until_text_is_selected() {
        let built = built_ui();

        crate::app::update_content_edit_controls(&built.viewer);

        assert!(!built.viewer.delete_text_button.is_sensitive());
        assert_eq!(
            built.viewer.edit_panel.text_hint.text(),
            tr(panel::NO_TEXT_SELECTED)
        );

        built.window.close();
    }

    /// Installs a session with a selected image, then lets the one function
    /// that drives this card answer.
    fn built_with_selected_image() -> crate::app::BuiltUi {
        use crate::app::state::SelectedImage;
        use crate::app::test_fixtures::model_session;
        use pdf_document::{ContentItemId, ImageItem, ImageSource, PageId, Rect};

        let built = built_ui();
        let mut session = model_session(pdf_document::Document::blank());
        session.selected_image = Some(SelectedImage {
            page_index: 0,
            item: ImageItem {
                id: ContentItemId(1),
                page: PageId(0),
                bbox: Rect {
                    x: 100.0,
                    y: 600.0,
                    width: 80.0,
                    height: 40.0,
                },
                source: ImageSource::Resource("Im1".to_string()),
            },
        });
        built.viewer.state.borrow_mut().session = Some(session);
        crate::app::update_content_edit_controls(&built.viewer);
        built
    }

    /// The ordinary case, pinned as the baseline the tests below depart from.
    #[gtk::test]
    fn gtk_ui_a_selected_image_offers_both_of_its_buttons() {
        let built = built_with_selected_image();

        assert!(built.viewer.delete_image_button.is_sensitive());
        assert!(built.viewer.replace_image_button.is_sensitive());
        assert_eq!(
            built.viewer.edit_panel.image_hint.text(),
            tr(panel::IMAGE_SELECTED)
        );

        built.window.close();
    }

    /// The widget half of `ImageControls::PendingEdit`: an image carrying an
    /// unsaved edit keeps Delete and loses Replace, and the card says which
    /// state it is in.
    ///
    /// The unit tests above own the decision; this one owns only the claim
    /// that `update_content_edit_controls` still spends it — the two
    /// sensitivities and the label are three separate widget calls, and a
    /// regression that dropped one of them would leave the other two
    /// disagreeing with it.
    #[gtk::test]
    fn gtk_ui_an_image_with_a_queued_edit_loses_replace_and_says_why() {
        use pdf_document::Command;

        let built = built_with_selected_image();
        {
            let mut state = built.viewer.state.borrow_mut();
            let session = state.session.as_mut().expect("the fixture installed one");
            let item = session
                .selected_image
                .as_ref()
                .expect("the fixture selected one")
                .item
                .clone();
            let document = session.document_model.as_mut().expect("a model");
            command::apply_command(
                document,
                Command::MoveImage {
                    item: item.clone(),
                    to: item.bbox,
                },
            );
        }

        crate::app::update_content_edit_controls(&built.viewer);

        assert!(built.viewer.delete_image_button.is_sensitive());
        assert!(!built.viewer.replace_image_button.is_sensitive());
        assert_eq!(
            built.viewer.edit_panel.image_hint.text(),
            tr(panel::IMAGE_PENDING_EDIT)
        );

        built.viewer.state.borrow_mut().session = None;
        built.window.close();
    }

    /// The Delete key reaches a selected image, as on Windows: its action
    /// lights up with the card's Delete button and the key's handler claims
    /// the image instead of falling through to the annotation delete.
    #[gtk::test]
    fn gtk_ui_the_delete_key_claims_a_selected_image() {
        let built = built_with_selected_image();
        let action = &built.viewer.annotation_buttons.delete_action;

        assert!(action.is_enabled());
        assert!(delete_selection(&built.viewer));

        built
            .viewer
            .state
            .borrow_mut()
            .session
            .as_mut()
            .expect("the fixture installed one")
            .selected_image = None;
        crate::app::update_content_edit_controls(&built.viewer);

        assert!(!action.is_enabled());
        assert!(!delete_selection(&built.viewer));

        built.viewer.state.borrow_mut().session = None;
        built.window.close();
    }

    /// Replace is offered for an image in any encoding, records the swap,
    /// and undoing it saves the original exactly as the file held it.
    ///
    /// Over a real document whose four images are stored in encodings no
    /// picture file can carry back — `ICCBased`, a JPEG with a separate
    /// `/SMask`, `Indexed`, an inline image naming a page colour space — and
    /// which this shell used to refuse to replace at all. Driven through
    /// `apply_replacement`, the half of the Replace button that runs once
    /// the file picker has answered.
    #[gtk::test]
    fn gtk_ui_every_encoding_is_replaceable_and_undo_restores_the_original() {
        use crate::app::annotations::command::step_session;
        use crate::app::state::SelectedImage;
        use crate::app::test_fixtures::{any_encoding_session, saved_bytes};
        use pdf_document::{Command, PageId};

        let after = gen_fixtures::content_edit::replacement_image_png_bytes();
        let original = saved_bytes(&any_encoding_session());
        let items = {
            let session = any_encoding_session();
            let backing = session.save_backing.as_ref().expect("a backing");
            pdf_edit::read_page_content(backing.base.as_lopdf(), PageId(0))
                .expect("the fixture page parses")
                .images
        };
        assert_eq!(
            items.len(),
            gen_fixtures::content_edit::ANY_ENCODING_IMAGES.len()
        );

        for (item, kind) in items
            .into_iter()
            .zip(gen_fixtures::content_edit::ANY_ENCODING_IMAGES)
        {
            let built = built_ui();
            let mut session = any_encoding_session();
            session.selected_image = Some(SelectedImage {
                page_index: 0,
                item: item.clone(),
            });
            {
                let mut state = built.viewer.state.borrow_mut();
                state.session = Some(session);
                // Keeps the preview rebuild a replacement asks for out of
                // this test: it would run on whichever test owns the GTK
                // thread next.
                state.preview_refresh_in_flight = true;
            }
            crate::app::update_content_edit_controls(&built.viewer);

            assert!(
                built.viewer.replace_image_button.is_sensitive(),
                "{kind}: Replace is offered"
            );
            assert_eq!(
                built.viewer.edit_panel.image_hint.text(),
                tr(panel::IMAGE_SELECTED),
                "{kind}"
            );

            image::apply_replacement(&built.viewer, after.clone());

            {
                let mut state = built.viewer.state.borrow_mut();
                let session = state.session.as_mut().expect("still open");
                assert_eq!(
                    session
                        .document_model
                        .as_ref()
                        .expect("a model")
                        .pending_edits
                        .entries(),
                    &[Command::ReplaceImageSource {
                        item: item.clone(),
                        after: after.clone(),
                    }],
                    "{kind}: the replacement is recorded"
                );
                assert_ne!(saved_bytes(session), original, "{kind}: and saved");

                assert!(step_session(session, true).is_some(), "{kind}: undo");
                assert_eq!(
                    saved_bytes(session),
                    original,
                    "{kind}: undo saves the original exactly"
                );
            }

            let mut state = built.viewer.state.borrow_mut();
            state.session = None;
            state.preview_refresh_in_flight = false;
            state.preview_refresh_pending = None;
            drop(state);
            built.window.close();
        }
    }

    /// The one refusal left on that button: an image with a queued edit
    /// answers before the picker. With the guard removed the dialog would
    /// open and the status line would never carry this sentence, so the
    /// assertion below can only pass because the guard ran.
    #[gtk::test]
    fn gtk_ui_replacing_an_image_with_a_queued_edit_refuses_before_the_file_picker() {
        use crate::app::state::{SaveBacking, SelectedImage};
        use crate::app::test_fixtures::model_session;
        use pdf_document::{Command, Document, Orientation, Page, PageId, PageSize, Rotation};

        let built = built_ui();
        let base = gen_fixtures::content_edit::build_image_page_document();
        let item = pdf_edit::read_page_content(&base, PageId(0))
            .expect("the fixture page parses")
            .images
            .remove(0);

        let mut session = model_session(Document::with_pages(vec![Page::base(
            PageId(0),
            0,
            PageSize::A4,
            Orientation::Portrait,
            Rotation::None,
        )]));
        session.save_backing = Some(SaveBacking {
            base: pdf_manip::LopdfDocument::from_lopdf(base).into(),
            original_bytes: Vec::new().into(),
            password: None,
        });
        command::apply_command(
            session.document_model.as_mut().expect("a model"),
            Command::MoveImage {
                item: item.clone(),
                to: item.bbox,
            },
        );
        session.selected_image = Some(SelectedImage {
            page_index: 0,
            item,
        });
        built.viewer.state.borrow_mut().session = Some(session);

        image::replace_selected(&built.window, &built.viewer);

        assert_eq!(
            built.viewer.last_said(),
            tr(panel::IMAGE_PENDING_EDIT),
            "the queued edit was not answered before the picker"
        );
        assert!(
            built
                .viewer
                .state
                .borrow()
                .session
                .as_ref()
                .is_some_and(|session| session.selected_image.is_some()),
            "a refusal leaves the selection exactly as it was"
        );

        built.viewer.state.borrow_mut().session = None;
        built.window.close();
    }

    /// Leaving the Edit page with a retype typed but not committed keeps the
    /// text: the mode going off commits the box, as the toggle does. The
    /// field holds the focus throughout, which is the shape that used to
    /// hang GTK when a commit removed it from inside a focus handler — this
    /// one runs from the stack's notification, and must not.
    #[gtk::test]
    fn gtk_ui_leaving_the_edit_page_commits_an_open_retype() {
        use crate::app::tools_panel::{ANNOTATE_PAGE, EDIT_PAGE};
        let retype = test_support::OpenRetype::new();
        let viewer = retype.viewer();
        viewer.tools_stack.set_visible_child_name(EDIT_PAGE);
        crate::app::test_support::pump();
        assert!(retype.box_open(), "the fixture opens the box");

        viewer.tools_stack.set_visible_child_name(ANNOTATE_PAGE);
        crate::app::test_support::pump();

        assert!(!mode_is_active(viewer));
        assert!(!retype.box_open(), "the box was resolved, not left open");
        assert_eq!(retype.saved_texts(), [test_support::OpenRetype::TYPED]);
    }
}

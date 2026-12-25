//! Shared data types for the shell: the widget handle bundle, per-document
//! session state, and the small value types the feature modules pass around.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::app::i18n::tr;
use crate::app::organize::{CardRenders, PendingCards, ThumbnailRequest, Turns};
use crate::app::signature::SignatureStore;
use crate::app::thumbnails::Thumbnails;
use gtk::prelude::*;
use gtk::{
    cairo, gio, ApplicationWindow, Box as GtkBox, Button, CheckButton, DrawingArea, DropDown,
    Entry, Fixed, FlowBox, Label, Overlay, Picture, ProgressBar, ScrolledWindow, SpinButton, Stack,
    TextView, ToggleButton, Window,
};
use pdf_document::{
    AnnotationId, Document, FieldValue, FormFieldId, ImageItem, ImportedDocumentId, PageContent,
    PageId, PathItem, PdfDateOffset, TextRun,
};
use pdf_manip::LopdfDocument;
use pdf_render::{
    CancellationHandle, DocumentHandle, PageCharacters, PageGeometry, PagePlacement, PageRotation,
    TextMatch,
};

/// Where an open request's bytes come from.
///
/// The password-retry loop re-opens the *same* source, so this has to be
/// cheap to clone and outlive the first attempt — hence an owned path rather
/// than a borrow, and a `'static` slice for the compiled-in sample.
#[derive(Clone)]
pub(crate) enum DocumentSource {
    /// A file the user picked. GTK4 is the one shell that can hand pdfium a
    /// real filesystem path (see `PdfiumRenderer::open_document`).
    File(PathBuf),
    /// The sample document baked into the binary at compile time.
    Embedded(&'static [u8]),
    /// A PDF created in memory, such as Ctrl+N's new blank document.
    Bytes(Vec<u8>),
}

#[derive(Clone)]
pub(crate) struct Viewer {
    /// The window's two top-level pages: the Home view and the editor — see
    /// `home::HOME_PAGE`/`home::EDITOR_PAGE`.
    ///
    /// A widget handle rather than something `build_ui` keeps to itself,
    /// because the switch is not always the shell's to make: opening a
    /// document has to leave Home, and `document::show_document` is the only
    /// place that knows an open succeeded.
    pub(crate) view_stack: Stack,
    /// The right panel's Annotate/Edit/Comments/Fill & Sign pages. Held here
    /// for the same reason `view_stack` is: three of the mode bar's modes
    /// (and the matching Home tiles) navigate to a page on it, and none of
    /// them is built where `tools_panel::build_tools_panel` returned it.
    pub(crate) tools_stack: Stack,
    pub(crate) scroll: ScrolledWindow,
    pub(crate) pages: GtkBox,
    /// The left-side page navigator. Its contents mirror the current document
    /// session, while the session itself remains owned by [`ViewerState`].
    pub(crate) page_navigation: GtkBox,
    /// The right panel's editable document-properties fields (T-176), kept
    /// updated by `metadata::refresh` — see `MetadataPanel`.
    pub(crate) metadata: MetadataPanel,
    /// The "Organize pages" screen's thumbnail grid and its own status
    /// label, kept populated by `organize::show` — see `OrganizePanel`.
    pub(crate) organize: OrganizePanel,
    /// Brand mark overlaid on the page area. Visible exactly while there is
    /// nothing to show — see `brand::build_app_mark`.
    pub(crate) app_mark: Picture,
    pub(crate) status: Label,
    /// "Page N of M" for the first page on screen, beside the page size.
    /// Written by `page_field::show_page` even while the user types in the
    /// toolbar field, and never by status messages.
    pub(crate) footer_page: Label,
    pub(crate) page_dimensions: Label,
    /// The toolbar's effective zoom readout mirrored in the editor footer.
    pub(crate) footer_zoom: Label,
    /// Whether the active document matches its file — see `save_state`.
    /// Written only by `tabs::sync`, beside the tab marker and the title.
    pub(crate) save_state: Label,
    /// Live PDF page coordinates, separate from status and page dimensions.
    pub(crate) pointer_coordinates: Label,
    pub(crate) rulers: Rc<super::rulers::Rulers>,
    pub(crate) page_grid: Rc<super::page_grid::PageGrid>,
    /// Where outcomes are reported — the toast over the window's content.
    /// Nothing sets `status` or shows a toast directly: messages go through
    /// `Viewer::info`/`success`/`refuse`/`fail` (see `feedback`).
    pub(crate) feedback: crate::app::feedback::Feedback,
    /// The first page of the current `last_visible` range, as a number the
    /// user can type over to go to another page — see `page_field`. Kept in
    /// step by `render::update_viewport` alongside `status`.
    pub(crate) page_entry: Entry,
    /// "/ 12" beside `page_entry`.
    pub(crate) page_total: Label,
    /// "100%" readout of `layout::current_zoom_factor`, kept in step by
    /// `layout::refresh_layout`.
    pub(crate) zoom_label: Label,
    pub(crate) search_entry: Entry,
    pub(crate) find_previous: Button,
    pub(crate) find_next: Button,
    /// "Match case": off, the default, finds text whatever its case.
    pub(crate) match_case: CheckButton,
    /// Which match of how many, beside the Find entry — see
    /// `search::update_search_count`.
    pub(crate) search_count: Label,
    pub(crate) print_button: Button,
    pub(crate) save_button: Button,
    /// Opens the Export images dialog. Gated on the same page count as
    /// `print_button` and `save_button` — see `document::show_document`.
    pub(crate) export_button: Button,
    pub(crate) undo_action: gio::SimpleAction,
    pub(crate) redo_action: gio::SimpleAction,
    pub(crate) annotation_buttons: AnnotationToolbar,
    pub(crate) content_edit_button: ToggleButton,
    /// Arms "click anywhere to open a blank text editor" sub-mode (T-163),
    /// mutually exclusive with `insert_image_button`. Sensitivity is owned
    /// by `content_edit::update_controls`, the same gate as
    /// `content_edit_button` itself — inserting is only meaningful once
    /// content-edit mode itself is available.
    pub(crate) insert_text_button: ToggleButton,
    /// Arms "click anywhere to insert a picked image" sub-mode (T-163), the
    /// twin of `insert_text_button` for images. Same sensitivity gate.
    pub(crate) insert_image_button: ToggleButton,
    /// Removes the text run whose inline editor is open, recording
    /// `Command::RemoveTextRun` — the text half of what the image card has
    /// had since T-162, and the reason `pdf-edit::remove_text_run` was
    /// reachable from `pdf-save` but from no gesture in this shell.
    ///
    /// Gated on a selected text block, or on an editor being open over an
    /// *existing* run: a click on a run selects its block, and F2 or a
    /// double click opens the editor over it. Sensitivity is owned by
    /// `update_content_edit_controls` alongside the image pair.
    pub(crate) delete_text_button: Button,
    /// Deletes the selected image in content-edit mode (T-162 Slice 1).
    /// Sensitivity is owned by `update_content_edit_controls`, the
    /// content-edit twin of `annotations::toolbar::update_annotation_controls`.
    pub(crate) delete_image_button: Button,
    /// Opens a file picker and swaps the selected image's bytes (T-162
    /// Slice 2). Sensitivity is owned by `update_content_edit_controls`
    /// alongside `delete_image_button` — the same selection gates both.
    pub(crate) replace_image_button: Button,
    /// Deletes the selected vector path in content-edit mode (B25 T-206).
    /// Sensitivity is owned by `update_content_edit_controls`.
    pub(crate) delete_path_button: Button,
    /// Opens the Add watermark dialog (`content_edit::watermark`). Gated by
    /// `content_edit::update_controls` on the content-edit permission alone.
    pub(crate) add_watermark_button: Button,
    /// The "Edit" tools page's explanatory labels — see [`EditPanel`].
    pub(crate) edit_panel: EditPanel,
    /// The floating bar beside a content-edit selection, on the canvas
    /// overlay — see `content_edit::quick_actions`.
    pub(crate) content_quick_actions: crate::app::content_edit::quick_actions::QuickActions,
    pub(crate) selection_toolbar: Rc<crate::app::selection_toolbar::Toolbar>,
    /// Bold / italic / underline on the Edit page's text card; state and
    /// sensitivity are owned by `content_edit::style_toggles::update`.
    pub(crate) style_toggles: crate::app::content_edit::style_toggles::StyleToggles,
    /// "Copy format" on the same card; it is `content_edit::format_painter`'s.
    pub(crate) copy_format: ToggleButton,
    /// The forms toolbar (T-141): the mode toggle, the four placement
    /// toggles, and the style inspector for the selected field.
    pub(crate) forms: FormFieldToolbar,
    /// Opens the `.pfx`/`.p12` chooser and password prompt (Batch B23 Fase
    /// 2). Lives on the "Fill & Sign" tab alongside `forms`, but is its own
    /// field rather than folded into `FormFieldToolbar`: signing identities
    /// are not form fields, and `sign` is expected to grow its own toolbar
    /// struct once Fase 3 (PKCS#11) and Fase 4 (the identity picker) land.
    pub(crate) choose_signing_certificate: Button,
    /// Opens the PKCS#11 module discovery/PIN flow (Batch B23 Fase 3) —
    /// `choose_signing_certificate`'s twin for a card or token instead of a
    /// `.pfx` file. Lives alongside it for the same reason.
    pub(crate) choose_pkcs11_certificate: Button,
    /// Opens the NSS shared certificate database flow — `choose_signing_certificate`'s
    /// twin for certificates already imported into `~/.pki/nssdb` (Chrome,
    /// most Firefox profiles) instead of a standalone `.pfx` file or a
    /// separate smart card/token. Lives alongside the other two for the same
    /// reason.
    pub(crate) choose_nss_certificate: Button,
    /// Hidden until the open document has a signature — the persistent twin
    /// of `write::begin_sign`'s one-shot status-bar message. Kept current
    /// by `sign::update_sign_controls`, same lifecycle as the three buttons
    /// above.
    pub(crate) signed_indicator: Label,
    /// Opens the drawn-signature flow (T-088): the remembered signature when
    /// there is one, a blank pad otherwise. Lives in the Sign section beside
    /// the certificate buttons but is its own field — a drawn signature is a
    /// picture stamped on a page, not a cryptographic identity. Sensitivity is
    /// owned by `signature::update_draw_signature_control`.
    pub(crate) draw_signature: Button,
    pub(crate) state: Rc<RefCell<ViewerState>>,
    /// This window's autosave: one recovery entry per dirty tab, and the
    /// timer that writes them. Beside `state` rather than in it, because it
    /// outlives every document the window shows.
    pub(crate) recovery: crate::app::recovery::Recovery,
    /// What this window remembers between runs — its size, its panels, where
    /// each document was being read. Off until `session_state::install`,
    /// which only `run` calls, like `recovery`.
    pub(crate) remembered: crate::app::session_state::Remembered,
    /// The open documents other than the active one, and the order of every
    /// tab — see `tabs`. Beside `state` rather than in it so the dozens of
    /// readers of `state.session` never see a parked document.
    pub(crate) tabs: Rc<RefCell<crate::app::tabs::Tabs>>,
    /// The tab strip above the editor and Organize screens.
    pub(crate) tab_strip: crate::app::tabs::TabStrip,
    /// How many dialogs that act on the active tab are open — see
    /// `tabs::PromptGuard`.
    pub(crate) blocking_prompts: Rc<std::cell::Cell<u32>>,
    /// How many jobs started on the active document are still running — see
    /// `tabs::JobGuard`.
    pub(crate) jobs_in_flight: Rc<std::cell::Cell<u32>>,
    /// Whether a write of the active document (`write::worker::spawn_write`)
    /// is under way: the footer says "Saving…" until it lands.
    pub(crate) writing: Rc<std::cell::Cell<bool>>,
    /// Whether the hand tool (`pan`) is showing its cursor. While it is, the
    /// pages show no armed-tool cursor of their own — see `arming`. A cell
    /// beside the state rather than a field in it: the hand follows key
    /// events, which can land while a handler holds the state.
    pub(crate) hand_shown: Rc<std::cell::Cell<bool>>,
    /// Rendered page thumbnails kept by page, size and scale factor, shared
    /// by the Organize screen and the page rail (`thumbnails`): switching
    /// Organize views, coming back to the screen or scrolling the rail back
    /// repaints from pixels already in hand instead of asking pdfium again.
    /// `organize::invalidate_thumbnails` empties it; so does another
    /// document going on screen, whose `PageId`s start over at 0
    /// (`organize::document_changed`).
    pub(crate) thumbnails: Thumbnails,
    /// Whether a page rail pass is already queued for the next idle
    /// callback (`document::rail::schedule`).
    pub(crate) rail_pass_scheduled: Rc<std::cell::Cell<bool>>,
    /// The comments column beside the canvas (`comments`).
    pub(crate) comments: crate::app::comments::Column,
}

impl Viewer {
    /// The message to show instead of extracting the open document's text, or
    /// `None` when extraction is allowed.
    ///
    /// The single place the shell asks the permission question. Search asks it
    /// before querying pdfium; text selection asks it before putting a run on
    /// the clipboard. With no document open there is nothing to refuse — the
    /// caller reports that case in its own words.
    pub(crate) fn text_extraction_refusal(&self) -> Option<String> {
        self.state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.text_access.refusal())
    }

    pub(crate) fn annotation_editing_refusal(&self) -> Option<String> {
        self.state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.annotation_access.refusal())
    }

    pub(crate) fn content_edit_refusal(&self) -> Option<String> {
        self.state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.content_edit_access.refusal())
    }

    pub(crate) fn page_assembly_refusal(&self) -> Option<String> {
        self.state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.page_assembly_access.refusal())
    }

    /// Why the open document may not be printed, or `None` when it may (or
    /// when no document is open — Print reports that in its own words).
    pub(crate) fn print_refusal(&self) -> Option<String> {
        self.state
            .borrow()
            .session
            .as_ref()
            .and_then(|session| session.print_access.refusal())
    }

    /// Why an edit that rewrites the whole file cannot be started on this
    /// document, or `None` when it can (checklist "Seguridad y firmas" item 5,
    /// `docs/batch-pdf-assembly.md` section 5).
    ///
    /// A separate question from [`Self::page_assembly_refusal`], and asked
    /// second: that one is what the document's `/P` *permits*, this one is
    /// what its encryption can be *reproduced* as. A document may grant
    /// assembly freely and still be impossible to rewrite, because a PDF's
    /// second password cannot be derived from the one it was opened with.
    ///
    /// Only funnels whose operations force the full-rewrite writer ask it.
    /// Rotation, form fills, metadata and signing all stay on the incremental
    /// writer, which re-encrypts from lopdf's own retained state and needs no
    /// password of ours — asking there would invent a restriction the
    /// document never declared.
    ///
    /// With no editable model there is nothing to answer; the Organize screen
    /// already reports that case in its own words.
    /// Whether the document open right now is the one generation
    /// `generation` named.
    ///
    /// The staleness guard for a compression's result, which installs
    /// nothing: compressed bytes are offered for saving only while the
    /// document they were made from is still the one open. (Jobs that write
    /// their files straight away report them whatever happened meanwhile.)
    ///
    /// Deliberately weaker than `write::worker::prepare_reopened_session`, which also
    /// compares the edit revision. That one asks "may I install this result",
    /// and an edit landing mid-flight is exactly what must stop an install.
    /// Nothing is installed here, and an edit recorded while files were being
    /// written does not make those files any less true — only a different
    /// document does.
    pub(crate) fn session_is_generation(&self, generation: u64) -> bool {
        self.state.borrow().generation == generation
    }

    /// The window these widgets live in, or `None` before they are rooted.
    ///
    /// A toolbar click, a rail click and a Home tile all arrive with a
    /// `&Viewer` and no window, and three chains that open a modal — `protect`,
    /// `export` and `write::compress` — each need one to be transient for.
    /// Two of them carried a verbatim private `window_of` before this existed;
    /// the third would have made three copies of a lookup that is a property
    /// of the viewer, not of any one chain.
    pub(crate) fn window(&self) -> Option<ApplicationWindow> {
        self.status
            .root()
            .and_then(|root| root.downcast::<ApplicationWindow>().ok())
    }

    pub(crate) fn full_rewrite_refusal(&self) -> Option<String> {
        let state = self.state.borrow();
        let security = state
            .session
            .as_ref()?
            .document_model
            .as_ref()?
            .security
            .as_ref()?;
        pdf_save::full_rewrite_blocker(Some(security)).map(rewrite_refusal)
    }
}

/// The shell's words for a [`pdf_save::RewriteBlocker`].
///
/// The core reason is written for a developer reading a log; this is written
/// for the person looking at the Organize screen, and — like every refusal in
/// this module — it names no credential.
pub(crate) fn rewrite_refusal(blocker: pdf_save::RewriteBlocker) -> String {
    match blocker {
        pdf_save::RewriteBlocker::IncompleteCredentials => tr("refusal-rewrite-needs-passwords"),
        // Every other blocker is a property of the encryption itself rather
        // than of what the user supplied, so there is nothing for them to do
        // differently — say that, instead of asking for a password that would
        // not help.
        _ => tr("refusal-rewrite-unsupported-encryption"),
    }
}

pub(crate) struct ViewerState {
    pub(crate) generation: u64,
    /// Changes whenever the active document changes: `show_document`
    /// installs one, or a tab switch parks one and installs another.
    pub(crate) session_id: u64,
    pub(crate) session: Option<DocumentSession>,
    /// Set while a Ctrl+wheel step waits for its cursor anchor: the refit
    /// already holds the new page heights, but the scroll offset is restored
    /// only in the frame clock's layout phase. `render::update_viewport`
    /// skips every pass until then, because one read against the old offset
    /// targets — and evicts — the wrong pages. `wheel_zoom::anchor` owns it
    /// and runs the one pass owed once it clears it.
    pub(crate) viewport_deferred: bool,
    /// The creation tool armed on the toolbar, if any. A drag on a page while
    /// this is set draws an annotation instead of selecting text.
    ///
    /// Shell mode rather than document state: it deliberately outlives the
    /// open document, so opening a second PDF does not silently disarm the
    /// tool the user just picked.
    pub(crate) active_tool: Option<Tool>,
    /// "Keep tool selected" on the toolbar: when set, `active_tool` survives
    /// a placement instead of disarming after it (issue #835). Off by
    /// default and session-scoped — never persisted — so one-shot placement
    /// stays what a fresh window does.
    pub(crate) keep_tool_armed: bool,
    /// One preset per drawing tool (issue #839), independent of the selected
    /// annotation. Remembered between runs (issue #841, `session_state`).
    pub(crate) drawing_styles: DrawingStyles,
    /// The colours last applied through Restyle, newest first (issue #845):
    /// the toolbar's "Recent colors" swatches. Remembered between runs
    /// (`session_state`).
    pub(crate) recent_colors: crate::app::annotations::RecentColors,
    /// The colour new highlights, underlines and strikeouts are drawn in,
    /// chosen from the reading toolbar's colour button (issue #865). Every
    /// way of creating text markup uses it: the reading toolbar, the canvas
    /// context menu, an armed toolbar tool over a selection, and a drag with
    /// an armed tool. Shell state, like `active_tool`: it outlives the open
    /// document, and is not remembered between runs.
    pub(crate) markup_color: pdf_document::Color,
    /// Whether a page click opens the inline content editor instead of
    /// selecting text or placing an annotation. Lives here rather than on
    /// `DocumentSession` for the same reason `active_tool` does: it is a
    /// shell mode, not document state, so it deliberately outlives the open
    /// document. Mutually exclusive with `active_tool` — arming either one
    /// clears the other (`content_edit::set_mode`, `annotations::toolbar::arm_tool`).
    pub(crate) content_edit_mode: bool,
    /// Which kind of new content a content-edit-mode click inserts, if any
    /// (T-163) — `None` means an ordinary click still targets an existing
    /// run/image, same as before this sub-mode existed.
    ///
    /// Lives here rather than on `DocumentSession` for the same reason
    /// `content_edit_mode` does: it is a shell mode, not document state, so
    /// it deliberately outlives the open document. In practice it is always
    /// cleared alongside `content_edit_mode` (`content_edit::set_mode`), so
    /// the two never disagree about whether content-edit mode is active —
    /// only about what a click inside it does.
    pub(crate) content_insert_mode: Option<ContentInsertKind>,
    /// What CTRL+C or CTRL+X last copied out of a page in content-edit mode
    /// (B25 T-209): a self-contained one-page PDF and its box, with which of
    /// its items were grouped. Shell state,
    /// so it outlives the page — and the document — it came from.
    pub(crate) content_clip: Option<crate::app::content_edit::groups::HeldClip>,
    /// The format last copied off a text, and whether the next press on a
    /// page gives it to another. Shell state, as the clip is.
    pub(crate) format_painter: crate::app::content_edit::format_painter::Painter,
    /// Whether a `write::refresh_preview` preview refresh
    /// (save-to-buffer, reopen, rebuild every page widget) is currently
    /// running.
    ///
    /// Content-edit commits are recorded from two independent sites that
    /// never coordinate with each other — `content_edit::editor::commit`
    /// (retyping a run) and `content_edit::text::finish_text_drag` (dragging
    /// one) — so two refreshes can be requested back to back before the
    /// first one's `show_document` has finished tearing down and rebuilding
    /// `viewer.pages`. A second refresh starting mid-rebuild races the first
    /// one on that same `GtkBox`, which is unsafe: both `while let Some(child)
    /// = viewer.pages.first_child()` teardown and its rebuild `append` can
    /// observe a widget the other side is mutating. `refresh_preview`
    /// checks this flag and defers instead of starting a concurrent rebuild.
    pub(crate) preview_refresh_in_flight: bool,
    /// A view restore still waiting for the editor's scroller to be laid
    /// out for the pages it is resolved against — see
    /// `write::preview::view::PendingView`.
    pub(crate) pending_view: Option<crate::app::write::PendingView>,
    /// A refresh message queued because one arrived while
    /// `preview_refresh_in_flight` was already set. Replayed once the
    /// in-flight refresh finishes, so the second edit's preview still lands
    /// instead of being silently dropped.
    pub(crate) preview_refresh_pending: Option<String>,
    /// Whether a page click targets a form field instead of selecting text or
    /// placing an annotation (T-141). Shell mode, not document state, for the
    /// same reason `content_edit_mode` is — see `forms::set_mode`. Mutually
    /// exclusive with `active_tool` and `content_edit_mode`.
    pub(crate) form_edit_mode: bool,
    /// Which kind of new field a forms-edit-mode click places, if any
    /// (T-141) — the forms twin of `content_insert_mode`. `None` means an
    /// ordinary click targets an existing field (select, move, resize)
    /// instead of creating one.
    pub(crate) form_field_kind: Option<FieldKind>,
    /// The password prompt for the running open, if any. Opens are queued
    /// one at a time (`tabs::enqueue_open`), so there is at most one; tracked
    /// so its close can tell whether it is still the current prompt — see
    /// `document::dismiss_password_dialog`. (The tab rule does not read it:
    /// `tabs::busy_refusal` sees the prompt as a modal window.)
    pub(crate) password_dialog: Option<Window>,
    /// The source-password prompt for the active batch import. It is separate
    /// from `password_dialog`: imported PDFs have independent credentials and
    /// never replace or reuse the main document's password.
    pub(crate) import_password_dialog: Option<Window>,
    /// Cooperative cancellation for the active import worker. Lopdf calls are
    /// synchronous, so cancellation takes effect at the next stage boundary.
    pub(crate) import_cancellation: Option<Arc<AtomicBool>>,
    /// The `.pfx`/`.p12` password prompt for the in-flight certificate load,
    /// if any (Batch B23 Fase 2) — the signing twin of `password_dialog`,
    /// same reason: a later attempt can supersede this one before the
    /// background load resolves, and the stale attempt's result must not
    /// clobber the newer one's — see `sign::dismiss_pfx_dialog`.
    pub(crate) pfx_dialog: Option<Window>,
    /// The PKCS#11 PIN prompt for the in-flight token load, if any (Batch B23
    /// Fase 3) — `pfx_dialog`'s twin for the card/token flow, same reason.
    pub(crate) pkcs11_dialog: Option<Window>,
    /// The NSS certificate database password prompt for the in-flight load,
    /// if any — `pfx_dialog`/`pkcs11_dialog`'s twin for the shared
    /// `~/.pki/nssdb` flow, same reason.
    pub(crate) nss_dialog: Option<Window>,
    /// The identity picker opened once a `.pfx` password or a PKCS#11 PIN
    /// unlocks at least one identity (Batch B23 Fase 4) — tracked for the
    /// same supersede/dismiss reason as `pfx_dialog`/`pkcs11_dialog`: a fresh
    /// "Choose signing certificate" or "Use card or token" attempt while this
    /// picker is still open must tear it down rather than stack a second
    /// dialog underneath it — see `sign::dismiss_sign_picker`.
    pub(crate) sign_picker_dialog: Option<Window>,
    /// The tool a Home tile armed while there was no document to apply it to.
    ///
    /// Shell mode rather than document state, like `active_tool` and
    /// `content_edit_mode` above — but unlike them it is deliberately
    /// *short*-lived: it lives only for the open it was armed for.
    /// `home::apply_pending_tool` takes it when that open lands, and
    /// `home::abandon_pending_tool` drops it on every way the open can end
    /// without a document — a dismissed chooser, a file with no local path, a
    /// failed open, a cancelled or closed password prompt. Left behind, it
    /// would fire on the next open the user reached some other way (Recent, a
    /// drop, Ctrl+O). An open that a newer one supersedes leaves it alone:
    /// the newer open is the one it now belongs to.
    pub(crate) pending_tool: Option<HomeTool>,
    /// Whether the command palette (B27) is up. Set and cleared only by
    /// `palette::Palette::open`/`close`, the one path every way of closing
    /// it goes through; `escape::update` reads it to keep Esc's own action
    /// off while it is true.
    pub(crate) palette_open: bool,
    /// Whether the canvas hides every annotation, for reading
    /// (`annotation_visibility`). The window's, not a document's: a tab
    /// switch keeps it. View-only — it never reaches the document.
    pub(crate) annotations_hidden: bool,
    /// The drawn-signature flow's shell state (T-088) — see
    /// [`SignatureState`].
    pub(crate) signature: SignatureState,
}

/// Shell state of the drawn-signature flow.
///
/// Shell mode rather than document state, like `active_tool`: the armed PNG
/// is released explicitly (another tool, another mode, leaving the Sign tab),
/// and `signature::arm` refuses a PNG that was drawn over a document that has
/// since been replaced.
pub(crate) struct SignatureState {
    /// Where the remembered signature lives. Behind a trait so the flow is
    /// testable without touching the real home directory.
    pub(crate) store: Arc<dyn SignatureStore>,
    /// The pad or the saved-signature offer currently open, if any. Tracked
    /// so a PNG that finishes rendering after the user cancelled (or after a
    /// second dialog replaced this one) arms nothing — the same
    /// supersede/dismiss pattern as `pfx_dialog`.
    pub(crate) dialog: Option<Window>,
    /// The signature the next page click places as an image stamp. At most
    /// one armed thing claims a page click, so arming a tool, a content-edit
    /// mode or a forms mode clears this, and arming this clears them.
    pub(crate) armed: Option<ArmedSignature>,
}

/// A drawn signature waiting for the page click that places it.
pub(crate) struct ArmedSignature {
    /// The PNG the pad produced — transparent background, black ink.
    pub(crate) png: Vec<u8>,
    /// The document it was armed over. A click on a different document finds
    /// it stale and places nothing, so a signature can never land on a file
    /// the user did not mean it for.
    pub(crate) session_id: u64,
}

/// A tool the Home view can send the user to.
///
/// Each variant names a control that already exists in the editor; `home::
/// tools::apply` is the single place that says which. Deliberately not
/// `Tool` (the annotation-creation enum above): these are destinations in the
/// UI, not things that get drawn on a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HomeTool {
    Edit,
    Annotate,
    Sign,
    /// Unlike the other three, this does not focus a control inside the
    /// editor — `home::tools::apply`'s arm for it switches `view_stack` to
    /// `organize::ORGANIZE_PAGE` instead. Kept in this enum anyway rather
    /// than a parallel one: the mode bar, the Home tile, and the cold-start
    /// `pending_tool` resume path all already dispatch on `HomeTool`, and a
    /// second enum would only duplicate that plumbing for one entry.
    Organize,
    /// Also unlike the other three: this one opens a modal dialog rather than
    /// revealing a control that was already on screen. It is in this enum for
    /// the same reason `Organize` is — the mode bar, the Home tile and the
    /// cold-start `pending_tool` resume path all dispatch on `HomeTool`, and
    /// "protect the document I just picked" is exactly the cold-start gesture
    /// that path exists to serve.
    Protect,
    /// `Protect`'s twin in shape (T-199): a modal, not a control revealed on
    /// a page, and here for the same reason — "make the file I just picked
    /// smaller" is a cold-start gesture, and `pending_tool` is what carries it
    /// across the file chooser.
    Compress,
}

/// Inputs that must remain paired with the editable model for a valid save.
///
/// The two big halves are shared, not owned: every save, preview refresh and
/// export hands a copy of this to a worker thread, and a deep clone of the
/// parsed tree plus the file bytes — done on the main thread, per commit —
/// was a visible stall on a large document. Neither half is ever mutated
/// once opened; a new base arrives as a new `SaveBacking`.
#[derive(Clone)]
pub(crate) struct SaveBacking {
    pub(crate) base: Arc<LopdfDocument>,
    pub(crate) original_bytes: Arc<Vec<u8>>,
    pub(crate) password: Option<String>,
}

#[derive(Clone)]
pub(crate) struct ImportedSource {
    pub(crate) id: ImportedDocumentId,
    pub(crate) document: LopdfDocument,
    /// The file name this PDF was imported from, for the Organize
    /// "Documents" view to title its block card with. Captured at import
    /// time because nothing downstream remembers the path: the session keeps
    /// the parsed document, not where it came from.
    pub(crate) name: String,
}

/// Identifies the exact model revision from which asynchronous work started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SessionToken {
    pub(crate) generation: u64,
    pub(crate) edit_revision: u64,
}

impl SessionToken {
    pub(crate) fn matches(self, generation: u64, edit_revision: u64) -> bool {
        self.generation == generation && self.edit_revision == edit_revision
    }
}

/// Whether this document's text may be extracted — read once at open time
/// and cached for the session, because it cannot change while the document
/// stays open.
///
/// The shell links `pdf-render` directly and so never crosses the `pdf-ffi`
/// boundary where the other shells' gate lives; this is that gate. Anything
/// that would hand the user the document's text — search, and the selection
/// clipboard — must ask [`TextAccess::refusal`] first.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum TextAccess {
    /// Unencrypted, or the permissions (or an owner credential) allow it.
    Allowed,
    /// The document's `/P` withholds the copy-or-extract permission.
    Forbidden,
    /// The document's security could not be read at all. Refused rather than
    /// assumed permissive: an unreadable policy is not a permissive one. The
    /// document still renders — failing to classify it must not cost the user
    /// the ability to *view* it.
    Unreadable,
}

impl TextAccess {
    /// The message to show instead of extracting text, or `None` when
    /// extraction is allowed.
    pub(crate) fn refusal(self) -> Option<String> {
        match self {
            TextAccess::Allowed => None,
            TextAccess::Forbidden => Some(tr("refusal-text-forbidden")),
            TextAccess::Unreadable => Some(tr("refusal-text-unreadable")),
        }
    }
}

/// One annotation type the toolbar can create.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Tool {
    Highlight,
    Underline,
    Strikeout,
    Ink,
    TextNote,
    FreeText,
    Shape,
    Stamp,
}

impl Tool {
    /// Every creation tool — the single source of truth for the buttons that
    /// get built and the handlers wired to them, so the two cannot drift.
    pub(crate) const ALL: [Tool; 8] = [
        Tool::Highlight,
        Tool::Underline,
        Tool::Strikeout,
        Tool::Ink,
        Tool::TextNote,
        Tool::FreeText,
        Tool::Shape,
        Tool::Stamp,
    ];

    /// The tool's button label, also used to name it in status messages. A
    /// `match` rather than a lookup table so adding a variant fails to
    /// compile until it is named.
    pub(crate) fn label(self) -> String {
        tr(self.label_key())
    }

    /// The message id behind [`Self::label`].
    pub(crate) fn label_key(self) -> &'static str {
        match self {
            Tool::Highlight => "annotate-tool-highlight",
            Tool::Underline => "annotate-tool-underline",
            Tool::Strikeout => "annotate-tool-strikeout",
            Tool::Ink => "annotate-tool-ink",
            Tool::TextNote => "annotate-tool-note",
            Tool::FreeText => "annotate-tool-text-box",
            Tool::Shape => "annotate-tool-shape",
            Tool::Stamp => "annotate-tool-stamp",
        }
    }

    /// Whether this tool marks up existing text rather than drawing a shape.
    ///
    /// These three are the PDF text-markup kinds, and they are the ones that
    /// can be applied straight to a text selection: the user has already said
    /// which words they mean, so asking them to re-trace the same words with a
    /// drag would be busywork.
    pub(crate) fn marks_up_text(self) -> bool {
        matches!(self, Tool::Highlight | Tool::Underline | Tool::Strikeout)
    }

    /// Whether a freehand drag of this tool produces a straight rule rather
    /// than a region.
    ///
    /// An underline and a strikeout *are* lines, so how far the pointer
    /// drifted vertically says nothing about them — only how far it travelled
    /// along the line does. A highlight is a band and does use both axes.
    ///
    /// This is about the freehand drag only. Applied to a text selection these
    /// same tools take the selected line's own rect, and the rule is placed
    /// relative to it.
    pub(crate) fn draws_a_rule(self) -> bool {
        matches!(self, Tool::Underline | Tool::Strikeout)
    }

    /// Whether this tool is drawn as a freehand path rather than a rectangle.
    /// Ink is the one kind `pdf-annotate` models as a polyline, so it is the
    /// one kind whose placement drag records every point the pointer visited.
    pub(crate) fn is_freehand(self) -> bool {
        matches!(self, Tool::Ink)
    }
}

/// What kind of new page content a content-edit-mode click inserts, when
/// `ViewerState::content_insert_mode` is armed (T-163).
///
/// Mirrors `Tool`'s shape (a small `Copy` enum the toolbar arms one of at a
/// time) but needs none of `Tool`'s richer API — insertion has no drag-drawn
/// geometry, no markup/rule/freehand distinctions, just "what does the next
/// click create".
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum ContentInsertKind {
    Text,
    Image,
}

/// One form field kind the forms toolbar can place (T-141) — the field-kind
/// twin of `Tool`, minus everything about freehand strokes or markup that has
/// no meaning for a field.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum FieldKind {
    Text,
    Checkbox,
    RadioGroup,
    Dropdown,
}

impl FieldKind {
    pub(crate) const ALL: [FieldKind; 4] = [
        FieldKind::Text,
        FieldKind::Checkbox,
        FieldKind::RadioGroup,
        FieldKind::Dropdown,
    ];

    /// The kind's toolbar button label, also used in status messages.
    pub(crate) fn label(self) -> String {
        tr(self.label_key())
    }

    /// The message id behind [`Self::label`].
    pub(crate) fn label_key(self) -> &'static str {
        match self {
            FieldKind::Text => "forms-kind-text",
            FieldKind::Checkbox => "forms-kind-checkbox",
            FieldKind::RadioGroup => "forms-kind-radio-group",
            FieldKind::Dropdown => "forms-kind-dropdown",
        }
    }

    /// The base a freshly placed field of this kind's `/T` name is derived
    /// from — `FormFieldSet::unique_name` appends the first free `_N` suffix.
    pub(crate) fn name_base(self) -> &'static str {
        match self {
            FieldKind::Text => "Text",
            FieldKind::Checkbox => "Checkbox",
            FieldKind::RadioGroup => "RadioGroup",
            FieldKind::Dropdown => "Dropdown",
        }
    }
}

/// The forms toolbar's controls (T-141): the mode toggle, the four placement
/// toggles paired with the kind each arms, and the style inspector for the
/// selected field.
#[derive(Clone)]
pub(crate) struct FormFieldToolbar {
    pub(crate) mode: ToggleButton,
    pub(crate) place: Vec<(FieldKind, ToggleButton)>,
    pub(crate) font: DropDown,
    pub(crate) size: SpinButton,
    pub(crate) color: Button,
    /// Deletes the selected field; sensitive only while one is selected.
    pub(crate) delete: Button,
    /// True while the inspector is being written from the selected field's
    /// style, so the controls' own change handlers know not to treat that
    /// write-back as a user edit and record a spurious restyle.
    pub(crate) syncing: Rc<Cell<bool>>,
    /// Shown instead of `fill_rows` when the open document has no form
    /// fields (or none is open) — T-142's twin of `tools_panel`'s own
    /// "Comments aren't available" placeholder.
    pub(crate) fill_placeholder: Label,
    /// One row per form field, torn down and rebuilt by `forms::fill::refresh`
    /// on every document/selection/undo change — see that module's own doc
    /// for why a fill commit itself never triggers a rebuild.
    pub(crate) fill_rows: GtkBox,
    /// The control `forms::fill::focus_field` grabs keyboard focus on for a
    /// given field, rebuilt alongside `fill_rows` by `forms::fill::refresh`
    /// (T-143). Keyed separately from the row widgets themselves because a
    /// radio group's target is one of several buttons, not the row's own
    /// container.
    pub(crate) focus_targets: Rc<RefCell<HashMap<FormFieldId, gtk::Widget>>>,
}

/// The document-properties panel's widgets (T-176): the read-only page count
/// plus one `Entry` per `/Info` text field and per date field, kept in step
/// by `metadata::refresh`. Editing a field records `Command::SetDocumentInfo`
/// — see the `metadata` module doc for why the panel reads the log rather
/// than a value mirrored on `Document` itself.
#[derive(Clone)]
pub(crate) struct MetadataPanel {
    /// Guards against a programmatic `refresh` write-back being mistaken for
    /// a user edit by the entries' own `changed`/`activate` handlers — same
    /// shape as `FormFieldToolbar::syncing`.
    pub(crate) syncing: Rc<Cell<bool>>,
    pub(crate) pages: Label,
    pub(crate) title: Entry,
    pub(crate) author: Entry,
    pub(crate) subject: Entry,
    pub(crate) keywords: Entry,
    pub(crate) creator: Entry,
    pub(crate) producer: Entry,
    pub(crate) creation_date: Entry,
    pub(crate) mod_date: Entry,
    /// `creation_date`/`mod_date` show a friendly `YYYY-MM-DD HH:MM:SS` with
    /// no timezone of its own — these hold the UT offset the last-read
    /// `PdfDate` actually carried, so committing an edited date preserves it
    /// instead of silently resetting every edited date to UTC. Defaults to
    /// `Utc` for a field with no prior date to read one from — the same
    /// default `PdfDate::parse` itself falls back to for a wholly absent
    /// offset (PDF 32000-1:2008 §7.9.4).
    pub(crate) creation_offset: Rc<Cell<PdfDateOffset>>,
    pub(crate) mod_offset: Rc<Cell<PdfDateOffset>>,
}

/// One card in the Organize grid: the page it stands for, its root box, the
/// page-number label `organize::grid::renumber` keeps current, the
/// provenance line `organize::grid::relabel_sources` keeps current, and the
/// `Picture` `organize::spawn_thumbnail` fills in once a render lands.
///
/// The `Picture` is held rather than fished out of `root`'s children so that
/// "which widget is this card's thumbnail" is a field and not a convention
/// about child order that four call sites have to agree on. `source` is held
/// for the same reason.
///
/// `id` is the card's *stable* identity and the payload of its drag. A
/// position is not: the card carries none, and every gesture asks `Cards`
/// (for widget order) or the model (for page order) where it sits at the
/// moment it needs to know — see `organize::grid::handle_drop`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Card {
    pub(crate) id: PageId,
    pub(crate) root: GtkBox,
    pub(crate) number: Label,
    pub(crate) source: Label,
    pub(crate) picture: Picture,
    /// The thumbnail `picture` was last asked for — see
    /// `organize::grid::request`.
    pub(crate) thumbnail_request: Rc<Cell<ThumbnailRequest>>,
}

/// The Organize grid's running order — which page sits at which position —
/// and the only way to change it.
///
/// The grid orders its children by a `FlowBox` sort function that reads this
/// on every comparison, and GTK is free to sort inside `append`, `remove` or
/// `invalidate_sort`. A `RefMut` still alive when one of those runs is a
/// `BorrowMutError` — a runtime panic, in whatever unrelated feature happened
/// to be holding it.
///
/// So this type never hands one out. Every method takes its borrow, finishes
/// with it, and drops it before returning, which leaves the caller's GTK work
/// outside the borrow *by construction* rather than by remembering to wrap it
/// in a block. That is the whole reason it is a type and not a plain
/// `Rc<RefCell<Vec<Card>>>`.
#[derive(Clone)]
pub(crate) struct Cards(Rc<RefCell<CardOrder>>);

/// The order behind [`Cards`], plus a widget → position index kept in step
/// with it.
///
/// The index exists for the grid's sort function: GTK calls it O(n log n)
/// times per sort and once per neighbour on every `append`, and a linear scan
/// per comparison made a 1600-page build and every drop quadratic. Mutations
/// pay to keep the index current instead — they run once per gesture, not
/// once per comparison.
#[derive(Default)]
struct CardOrder {
    cards: Vec<Card>,
    positions: HashMap<GtkBox, usize>,
}

impl CardOrder {
    /// Re-indexes every card from `from` onward — the only positions a
    /// `push`, `remove` or `insert` at `from` can have shifted.
    fn reindex_from(&mut self, from: usize) {
        for (index, card) in self.cards.iter().enumerate().skip(from) {
            self.positions.insert(card.root.clone(), index);
        }
    }
}

impl Cards {
    pub(crate) fn new() -> Self {
        Self(Rc::new(RefCell::new(CardOrder::default())))
    }

    /// The cards as they stand. A clone rather than a borrow, so a caller can
    /// walk it while touching the grid — the common shape of the work here.
    pub(crate) fn snapshot(&self) -> Vec<Card> {
        self.0.borrow().cards.clone()
    }

    pub(crate) fn len(&self) -> usize {
        self.0.borrow().cards.len()
    }

    /// Empties the order and returns what was in it, for the caller to
    /// unparent outside the borrow.
    pub(crate) fn take_all(&self) -> Vec<Card> {
        let mut order = self.0.borrow_mut();
        order.positions.clear();
        std::mem::take(&mut order.cards)
    }

    /// Replaces the whole order with `cards`, for a grid brought in line with
    /// a changed page list in one step. Call this *before* appending any card
    /// in it that is new to the grid, for the same reason as [`Self::push`].
    pub(crate) fn replace_all(&self, cards: Vec<Card>) {
        let mut order = self.0.borrow_mut();
        order.cards = cards;
        order.positions.clear();
        order.reindex_from(0);
    }

    /// Appends `card` at the end. Call this *before* handing the card to the
    /// grid: the sort function can only place a card this already holds.
    pub(crate) fn push(&self, card: Card) {
        let mut order = self.0.borrow_mut();
        let index = order.cards.len();
        order.positions.insert(card.root.clone(), index);
        order.cards.push(card);
    }

    /// Moves the card at `from` to `to` — a `remove` then an `insert`, the
    /// same two steps in the same order as `Command::MovePage`, so the grid
    /// cannot drift from `Document.pages`.
    ///
    /// Out-of-range indices are ignored rather than panicking. The model and
    /// this order are maintained separately, and a disagreement between them
    /// is a bug worth a wrong-looking grid — not worth taking the window down
    /// with an unwrap in a drop handler.
    pub(crate) fn move_card(&self, from: usize, to: usize) {
        let mut order = self.0.borrow_mut();
        if from >= order.cards.len() || to >= order.cards.len() {
            return;
        }
        let card = order.cards.remove(from);
        order.cards.insert(to, card);
        order.reindex_from(from.min(to));
    }

    /// Drops the card at `index`, ignoring an out-of-range one for the same
    /// reason [`Self::move_card`] does.
    pub(crate) fn remove(&self, index: usize) {
        let mut order = self.0.borrow_mut();
        if index < order.cards.len() {
            let card = order.cards.remove(index);
            order.positions.remove(&card.root);
            order.reindex_from(index);
        }
    }

    /// Where `root`'s card sits right now, by widget identity.
    ///
    /// Read fresh on every drag, drop and delete rather than cached on the
    /// card, so it can never disagree with what is on screen. O(1): this is
    /// the grid's sort key — see [`CardOrder`].
    pub(crate) fn position(&self, root: &GtkBox) -> Option<usize> {
        self.0.borrow().positions.get(root).copied()
    }
}

#[cfg(test)]
mod card_order_tests {
    use super::{Card, Cards};
    use gtk::{Box as GtkBox, Label, Orientation, Picture};
    use pdf_document::PageId;
    use std::cell::Cell;
    use std::rc::Rc;

    fn card(id: u32) -> Card {
        Card {
            id: PageId(id),
            root: GtkBox::new(Orientation::Vertical, 0),
            number: Label::new(None),
            source: Label::new(None),
            picture: Picture::new(),
            thumbnail_request: Rc::new(Cell::new(Default::default())),
        }
    }

    /// The index answers exactly what a scan of the order would — for every
    /// card in it, and `None` for a card it no longer holds.
    fn assert_index_matches(cards: &Cards, gone: &[&Card]) {
        for (index, card) in cards.snapshot().iter().enumerate() {
            assert_eq!(
                cards.position(&card.root),
                Some(index),
                "page {:?}",
                card.id
            );
        }
        for card in gone {
            assert_eq!(cards.position(&card.root), None, "page {:?}", card.id);
        }
    }

    #[gtk::test]
    fn gtk_ui_the_position_index_follows_every_mutation() {
        let cards = Cards::new();
        let all: Vec<Card> = (0..6).map(card).collect();
        for card in &all {
            cards.push(card.clone());
        }
        assert_index_matches(&cards, &[]);

        cards.move_card(0, 4);
        assert_index_matches(&cards, &[]);
        cards.move_card(5, 1);
        assert_index_matches(&cards, &[]);
        cards.move_card(9, 0);
        assert_index_matches(&cards, &[]);

        let removed = cards.snapshot()[2].clone();
        cards.remove(2);
        assert_index_matches(&cards, &[&removed]);

        cards.replace_all(vec![all[3].clone(), all[0].clone()]);
        assert_index_matches(&cards, &[&all[1], &all[2], &all[4], &all[5]]);

        let taken = cards.take_all();
        assert_eq!(taken.len(), 2);
        assert_index_matches(&cards, &all.iter().collect::<Vec<_>>());
    }
}

/// The "Organize pages" screen's static chrome — see `organize` module docs.
///
/// [`Cards`] is the single source of truth for "which card sits where", and
/// `grid` does not keep an order of its own: it sorts its children by their
/// position in `cards`, so the two cannot disagree. Status messages go
/// through the shared `Viewer::status` bar, the same as every other feature
/// module's.
#[derive(Clone)]
pub(crate) struct OrganizePanel {
    /// The screen's two ways of looking at the same page order: one card per
    /// *document block* and one card per *page* — `organize::documents::
    /// DOCUMENTS_VIEW` and `organize::documents::PAGES_VIEW`.
    ///
    /// A `Stack` rather than one container refilled twice: the pages grid is
    /// a `FlowBox` whose children cannot be taken out and put back (see
    /// `organize::reorder_cards`), so the two views must own their widgets
    /// outright.
    pub(crate) views: Stack,
    /// The `Documents | Pages` selector. Grouped, so exactly one is active;
    /// `organize::show` opens on `documents_toggle`.
    pub(crate) documents_toggle: ToggleButton,
    pub(crate) pages_toggle: ToggleButton,
    /// The line under the header describing the gesture available in the
    /// view currently on show.
    pub(crate) hint: Label,
    /// The Documents view's list: alternating drop gaps and block cards,
    /// rebuilt whole by `organize::documents::populate` — blocks are derived
    /// fresh from the page order on every call, so there is no card identity
    /// worth preserving across one.
    pub(crate) documents_list: GtkBox,
    pub(crate) grid: FlowBox,
    /// The Pages view's scroller: its vertical adjustment says which cards
    /// are on screen, and so which get a thumbnail (`organize::grid::viewport`).
    pub(crate) pages_scroll: ScrolledWindow,
    pub(crate) cards: Cards,
    /// The cards a large grid has yet to build, on idle, after the first
    /// screen (`organize::grid::build`).
    pub(crate) pending: PendingCards,
    /// Set when the session on screen became another document: the cards are
    /// pictures of the one left behind, under `PageId`s the new one reuses,
    /// so the next fill rebuilds the grid. `organize::grid::populate_grid`
    /// clears it.
    pub(crate) cards_stale: Rc<Cell<bool>>,
    /// Set when something that changes a page's *pixels* — as opposed to the
    /// page set's order — has landed while the grid still holds the cards it
    /// rendered before. The next fill of the grid empties every card's
    /// picture for the render pass to paint again, and clears it.
    pub(crate) thumbnails_stale: Rc<Cell<bool>>,
    /// Whether a render pass is already queued for the next idle callback, so a
    /// burst of scroll and layout signals asks for one pass, not one each.
    pub(crate) render_pass_scheduled: Rc<Cell<bool>>,
    /// Held while a preview refresh reinstalls the document already on
    /// screen (`organize::SameDocument`), so the install path it shares with a
    /// real open does not mark the grid as another document's.
    pub(crate) same_document: Rc<Cell<bool>>,
    /// The Pages cards' renders still on the pdfium queue and the cards
    /// whose picture shows one (`organize::grid::renders`): what a pass takes
    /// back when the user scrolls away, and empties when it is far.
    pub(crate) card_renders: CardRenders,
    /// Page turns the open handle does not show yet (`organize::turns`).
    pub(crate) turns: Turns,
    pub(crate) add_pdfs_button: Button,
    pub(crate) import_progress: ProgressBar,
    pub(crate) cancel_import_button: Button,
    /// Pulls the pages the user names out into a second PDF
    /// (`write::begin_extract`). Beside Save rather than on a card, because
    /// it acts on a selection spanning the whole document rather than on one
    /// page — the same reason "Add PDFs" is a header button and "Delete" is
    /// a card one.
    pub(crate) extract_button: Button,
    /// Cuts the document into one PDF per part at the pages the user names
    /// (`write::begin_split`). Beside [`Self::extract_button`] because it is
    /// the same gesture with a different shape: both read the open document
    /// and write new files somewhere else, leaving the session untouched.
    pub(crate) split_button: Button,
    pub(crate) save_button: Button,
}

/// The three sentences the "Edit" tools page keeps current — see
/// `content_edit::panel` for why the page states its own condition instead of
/// leaving a column of greyed-out tiles to be interpreted.
///
/// The inspector and hints live here. The controls they describe stay flat
/// `Viewer` fields, because `content_edit`, `content_edit::image` and
/// `home::tools` all address them by name and moving them would be a rename
/// across four modules for no behavioural gain.
#[derive(Clone)]
pub(crate) struct EditPanel {
    pub(crate) inspector: crate::app::content_edit::inspector::Inspector,
    /// Why content editing is unavailable — no document, or a document whose
    /// permission bits refuse it. Maintained by `content_edit::update_controls`,
    /// the same call that owns the controls' sensitivity.
    pub(crate) availability: Label,
    /// What the image controls are waiting for, or what they can now do.
    /// Maintained by `crate::app::update_content_edit_controls`, off the same
    /// image selection that gates the buttons.
    pub(crate) image_hint: Label,
    /// The shapes card's twin of [`Self::image_hint`], off the path
    /// selection.
    pub(crate) path_hint: Label,
    /// The text card's twin of [`Self::image_hint`], off the open inline
    /// editor rather than off an image selection — the same call maintains
    /// both, so the card that has a target and the card that does not always
    /// say so in the same breath.
    pub(crate) text_hint: Label,
    /// Font, size and colour of the selected text, under the style toggles.
    pub(crate) text_look: crate::app::content_edit::text_look::TextLookRows,
}

/// The annotation toolbar's buttons, held by name rather than by position.
///
/// An earlier shape was a flat `Vec<Button>` indexed with literals at three
/// separate call sites; inserting a button in the middle would have silently
/// rewired every handler after it, with nothing for the compiler to catch.
#[derive(Clone)]
pub(crate) struct AnnotationToolbar {
    /// One creation button per tool, paired with the tool it arms. These are
    /// toggles, not push buttons: creating an annotation takes two steps —
    /// arm the tool here, then draw it on the page.
    pub(crate) create: Vec<(Tool, ToggleButton)>,
    /// "Keep tool selected": mirrors `ViewerState::keep_tool_armed`.
    pub(crate) keep_tool: ToggleButton,
    pub(crate) select_previous: Button,
    pub(crate) move_selection: Button,
    pub(crate) resize_selection: Button,
    /// What the selected annotation looks like, under the toolbar.
    pub(crate) appearance: crate::app::annotations::AppearanceCard,
    /// The card's colour button: opens the colour dialog.
    pub(crate) restyle_selection: Button,
    /// One swatch per recently applied colour (issue #845): picking one
    /// recolours the selection the way the colour dialog does. On the
    /// Appearance card, and sensitive exactly when the colour button is and
    /// there is a colour to offer.
    pub(crate) recent_colors: gtk::MenuButton,
    /// The next ink or shape's width, opacity and line style, each while its
    /// tool is armed. Away while the Appearance card has the selection's.
    pub(crate) stroke_width: gtk::MenuButton,
    pub(crate) opacity: gtk::MenuButton,
    pub(crate) dash: gtk::MenuButton,
    /// "Smooth strokes" for the next ink stroke (issue #843): mirrors
    /// `DrawingStyles::ink.smooth`, and is sensitive only while ink is armed.
    pub(crate) smooth: ToggleButton,
    /// Re-types the selected text box. Only sensitive for a `FreeText`.
    pub(crate) edit_text_selection: Button,
    pub(crate) delete_selection: Button,
    /// The Delete-key half of the delete button. Kept here so the same place
    /// that decides whether the button is usable decides whether the
    /// accelerator is live — see `annotations::update_annotation_controls`.
    pub(crate) delete_action: gio::SimpleAction,
    /// Ctrl+D: duplicates the selected annotation, or the selected page
    /// content in content-edit mode (`crate::app::duplicate`). Its enabled
    /// state is kept beside Delete's, by
    /// `annotations::update_annotation_controls`.
    pub(crate) duplicate_action: gio::SimpleAction,
    /// Bring forward, Send backward, Bring to front and Send to back, in
    /// `Restack::ALL`'s order (`crate::app::z_order`), kept beside Ctrl+D.
    pub(crate) restack_actions: [gio::SimpleAction; 4],
    /// Group and Ungroup, in `Act::ALL`'s order
    /// (`crate::app::content_edit::groups::act`), kept beside Ctrl+D.
    pub(crate) group_actions: [gio::SimpleAction; 2],
    /// Lock and Unlock, one toggle (`crate::app::content_edit::locks::act`),
    /// kept beside Ctrl+D.
    pub(crate) lock_action: gio::SimpleAction,
}

/// Which corner of a selected annotation a resize drag has hold of.
///
/// Named by PDF-space position, where `y` grows upward — so `BottomLeft` is
/// the corner at the rect's own `(x, y)`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Corner {
    BottomLeft,
    BottomRight,
    TopLeft,
    TopRight,
}

impl Corner {
    pub(crate) const ALL: [Corner; 4] = [
        Corner::BottomLeft,
        Corner::BottomRight,
        Corner::TopLeft,
        Corner::TopRight,
    ];
}

/// What a drag on an already-selected annotation is doing to it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum AnnotationDragMode {
    /// Sliding the whole annotation, body grabbed anywhere inside it.
    Move,
    /// Pulling one corner, with the opposite one held still.
    Resize(Corner),
}

/// The inline text editor open over a content-edit-mode click, if any.
///
/// Lives on the session rather than being committed immediately, the same
/// posture as [`Placement`]: nothing reaches the `EditLog` until the entry is
/// committed, and replacing the document drops a half-typed edit with it.
pub(crate) struct ContentEditor {
    pub(crate) page_index: usize,
    /// The run this editor is replacing, or — when [`Self::is_insertion`] is
    /// `true` — a template for the run it will insert: `page`/`bbox`/
    /// `resource_font_name`/`font_kind` are already the values the new run
    /// will carry, and `text` is the empty string until commit. Kept whole
    /// (not just an id) because `Command::ReplaceTextRunContent` is matched
    /// against the exact snapshot it was read from — see
    /// `pdf_document::content`'s module docs — and an insertion needs
    /// somewhere to hold the same fields before there is a run to match
    /// against at all.
    pub(crate) run: TextRun,
    /// The text field the user types into: a one-line entry, or a wrapping
    /// multi-line view over a paragraph block.
    pub(crate) field: EditorField,
    /// The `Fixed` the [`Self::field`] sits in, and the page overlay's actual
    /// child.
    ///
    /// GTK4 has no way to turn a widget except through a `GtkFixed`'s child
    /// transform, and on a page carrying a `/Rotate` the box has to turn with
    /// the text it is editing. The frame is sized and positioned like the
    /// bare `Entry` used to be; the turn lives in the transform inside it.
    /// Kept on the editor because detaching has to remove the overlay's own
    /// child, which is this and no longer the entry.
    pub(crate) frame: Fixed,
    /// `true` when this editor is composing a brand-new run (T-163's "insert
    /// text" sub-mode) rather than retyping `run` in place. `commit` branches
    /// on this to call `pdf_edit::insert_text_run`/`Command::InsertTextRun`
    /// instead of the replace path — the empty-`run.text` template above is
    /// what makes the existing "no-op when nothing changed" check double as
    /// "close without recording an empty insertion".
    pub(crate) is_insertion: bool,
    /// The position in the document's `EditLog` of the command this edit must
    /// be folded into, when `run` already has one queued against it — an
    /// insertion made this session, or a replacement already recorded.
    ///
    /// `None` is the ordinary case: the run comes from the file as last
    /// saved, and committing records a new command. When it is `Some`,
    /// `commit` amends that entry instead, and takes precedence over
    /// `is_insertion` — see `content_edit::command::pending_text_command_index`
    /// for why a second command against one item could never resolve at save
    /// time.
    pub(crate) amends: Option<usize>,
    /// Every run of the text block this editor retypes, left to right, when
    /// it has more than one (B25 T-207); empty for a single run. With a
    /// block, `run` stands in for the whole of it — its box and text are the
    /// block's — and a commit records one batch over these.
    pub(crate) block: Vec<TextRun>,
    /// How the field is drawn to look like the text it retypes, and the CSS
    /// that draws it so — removed from the display when the editor drops.
    /// `None` for an insertion with no text near it to look like.
    pub(crate) camouflage: Option<super::content_edit::camouflage::Camouflage>,
    /// Whether the field stands upright on a turned page too, as a new text in
    /// the look of the page does: its look is placed on the page as it is read.
    pub(crate) upright: bool,
    /// The text a new one is to look like, if there is one near it.
    pub(crate) like: Option<pdf_edit::TextModel>,
}

/// The text field of an open [`ContentEditor`].
///
/// A run, a one-line block and an insertion are typed into a single-line
/// `Entry`. A paragraph block — several lines a leading apart — gets a
/// wrapping `TextView` instead, where Enter is a line break the retype keeps.
#[derive(Clone, PartialEq)]
pub(crate) enum EditorField {
    Line(Entry),
    /// The view, and the `ScrolledWindow` that fixes its size to the
    /// paragraph's box — the widget the editor's frame actually holds.
    Paragraph {
        view: TextView,
        scroller: ScrolledWindow,
    },
}

impl EditorField {
    /// Everything typed into the field, line breaks included.
    pub(crate) fn text(&self) -> String {
        match self {
            Self::Line(entry) => entry.text().to_string(),
            Self::Paragraph { view, .. } => {
                let buffer = view.buffer();
                buffer
                    .text(&buffer.start_iter(), &buffer.end_iter(), false)
                    .to_string()
            }
        }
    }

    /// The selected text's bounds, as character offsets into [`Self::text`];
    /// `None` when there is only a caret.
    pub(crate) fn selection(&self) -> Option<(usize, usize)> {
        let (start, end) = match self {
            Self::Line(entry) => entry.selection_bounds()?,
            Self::Paragraph { view, .. } => {
                let (start, end) = view.buffer().selection_bounds()?;
                (start.offset(), end.offset())
            }
        };
        Some((usize::try_from(start).ok()?, usize::try_from(end).ok()?))
    }

    /// The widget that takes the keyboard.
    pub(crate) fn focus_widget(&self) -> gtk::Widget {
        match self {
            Self::Line(entry) => entry.clone().upcast(),
            Self::Paragraph { view, .. } => view.clone().upcast(),
        }
    }

    /// The widget the editor's frame holds.
    pub(crate) fn outer_widget(&self) -> gtk::Widget {
        match self {
            Self::Line(entry) => entry.clone().upcast(),
            Self::Paragraph { scroller, .. } => scroller.clone().upcast(),
        }
    }
}

/// A selected annotation being moved or resized right now.
///
/// Like [`Placement`], it lives on the session and reaches the `EditLog` only
/// when the pointer comes up: a drag in progress is not an edit yet, and an
/// abandoned one must leave no trace.
pub(crate) struct AnnotationDrag {
    pub(crate) id: AnnotationId,
    pub(crate) mode: AnnotationDragMode,
    /// Where the pointer went down, in PDF page space.
    pub(crate) origin: (f64, f64),
    /// Where the pointer is now, in PDF page space.
    pub(crate) current: (f64, f64),
    /// Shift is held on a corner resize: the annotation keeps the width to
    /// height ratio it had when the drag began. Re-read on every pointer
    /// update, so pressing or releasing Shift mid-drag takes effect at once.
    pub(crate) lock_aspect: bool,
}

/// The content-edit twin of [`AnnotationDrag`]: a selected image being moved
/// or resized right now, in content-edit mode (T-162).
///
/// Forked rather than shared with `AnnotationDrag` per design: images are
/// page content, not `document.annotations`, so unifying the two would blur
/// that boundary for no shared behavior beyond the shape.
pub(crate) struct ImageDrag {
    pub(crate) page_index: usize,
    /// The image this drag is moving or resizing. Held by value, the same
    /// reason [`ContentEditor`] holds a whole `TextRun`: page content has no
    /// document-wide id to re-fetch by, only the snapshot the parser handed
    /// back.
    pub(crate) item: ImageItem,
    pub(crate) mode: AnnotationDragMode,
    /// Where the pointer went down, in PDF page space.
    pub(crate) origin: (f64, f64),
    /// Where the pointer is now, in PDF page space.
    pub(crate) current: (f64, f64),
    /// Whether the image is at an odd angle to the page, so that a resize
    /// has to keep its proportions. Read as the press lands, off the matrix
    /// that paints it; a move does not ask.
    pub(crate) oblique: bool,
}

/// A text run being dragged across the page right now, in content-edit
/// mode — the text twin of [`ImageDrag`].
///
/// Simpler than its image sibling in one way and richer in another. There is
/// no `mode`: a run has no resize handles, because its width and height come
/// from its font rather than from a box anyone may pull on. But it carries
/// the reason it may not be moved, resolved once when the press lands (what
/// makes a run unmovable is a pending command, and the log cannot change
/// while the pointer is down) and reported only if the press turns out to be
/// a drag.
pub(crate) struct TextDrag {
    pub(crate) page_index: usize,
    /// The page as it is rendered right now, captured once when the press
    /// lands, so the drag can show the *text* moving rather than an empty
    /// box. `None` when the page's pixels could not be read — the outline
    /// still follows the pointer, which is the same feedback an image drag
    /// gives.
    pub(crate) preview: Option<DragPreview>,
    /// The run being moved. Held by value for the same reason
    /// [`ContentEditor`] holds one: page content has no document-wide id to
    /// re-fetch by, only the snapshot the parser handed back.
    pub(crate) run: TextRun,
    /// Message id of why this run cannot be moved, if it cannot.
    pub(crate) refusal: Option<&'static str>,
    /// Every run of the block being moved, when it has more than one
    /// (B25 T-207); empty for a single run. With a block, `run` stands in for
    /// the whole of it, its box the block's.
    pub(crate) block: Vec<TextRun>,
    /// Where the pointer went down, in PDF page space.
    pub(crate) origin: (f64, f64),
    /// Where the pointer is now, in PDF page space.
    pub(crate) current: (f64, f64),
}

/// A copy of a page's rendered pixels, taken when a text drag begins.
///
/// Captured once rather than per frame: downloading a page texture is
/// megabytes of memcpy, and nothing about the page changes while the pointer
/// is down — only where the run is being carried to.
pub(crate) struct DragPreview {
    /// The page's rendered bitmap.
    pub(crate) page: cairo::ImageSurface,
    /// Bitmap pixels per widget unit, so the patch can be cut out of the
    /// bitmap using coordinates computed in the widget's own space.
    pub(crate) scale: f64,
    /// What to paint over the area the run is being carried away from,
    /// sampled from the page just outside the run's own box — a page is not
    /// necessarily white, and a white hole on a coloured one would read as
    /// damage rather than as a preview.
    pub(crate) background: (f64, f64, f64),
}

/// An image selected in content-edit mode, if any (T-162).
///
/// Like [`ContentEditor`], this holds the item by value rather than an id:
/// an `ImageItem` is not addressable page state, only a parser's snapshot of
/// one `Do` operator, so there is nothing to re-fetch by id once selected.
pub(crate) struct SelectedImage {
    pub(crate) page_index: usize,
    pub(crate) item: ImageItem,
}

/// A text block selected by a click in content-edit mode — the Windows
/// `_selectedTextBlock`. Delete removes it, F2 or a double click opens the
/// inline editor over it (`content_edit::block`).
///
/// Holds exactly what [`ContentEditor`] is opened with, so retyping a
/// selection is the same call a click used to make. Held by value for the
/// same reason as [`SelectedImage`]: the runs are the parser's snapshot of
/// the page, which is also why every refresh of that page drops it.
pub(crate) struct SelectedTextBlock {
    pub(crate) page_index: usize,
    /// The block's stand-in (`content_edit::model::block_stand_in`): the
    /// first run's font and id with the block's box and text — or the run
    /// itself when it stands alone.
    pub(crate) run: TextRun,
    /// Every run of the block, empty when `run` stands alone.
    pub(crate) block: Vec<TextRun>,
}

/// A vector path selected in content-edit mode — a table border, a rule, a
/// shaded box (B25 T-206). Held by value for the same reason as
/// [`SelectedImage`]: a `PathItem` is a parser's snapshot, not addressable
/// page state.
pub(crate) struct SelectedPath {
    pub(crate) page_index: usize,
    pub(crate) item: PathItem,
}

/// The selected path being moved, or reshaped by a corner, right now — the
/// path twin of [`ImageDrag`].
pub(crate) struct PathDrag {
    pub(crate) page_index: usize,
    pub(crate) item: PathItem,
    pub(crate) mode: AnnotationDragMode,
    /// Where the pointer went down, in PDF page space.
    pub(crate) origin: (f64, f64),
    /// Where the pointer is now, in PDF page space.
    pub(crate) current: (f64, f64),
}

/// Several content items selected at once on one page (B25 T-208), by a
/// marquee or SHIFT+click. The members are held as the page reads them now,
/// which is what `pdf_edit::selection` builds its batches from.
pub(crate) struct ContentSelection {
    pub(crate) page_index: usize,
    pub(crate) members: pdf_edit::Selection,
}

/// A marquee being drawn, a selection being dragged or a SHIFT press being
/// held right now — in PDF page space.
pub(crate) enum SelectionGesture {
    Marquee {
        page_index: usize,
        origin: (f64, f64),
        current: (f64, f64),
    },
    Move {
        page_index: usize,
        origin: (f64, f64),
        current: (f64, f64),
    },
    /// A press on locked items (`content_edit::locks`): they stay where they
    /// are, so it is a click on them, a marquee, or with Ctrl a copy.
    Locked {
        page_index: usize,
        members: pdf_edit::Selection,
        origin: (f64, f64),
        current: (f64, f64),
    },
    /// A SHIFT press, which already took an item in or out: its release is
    /// not a click on that item.
    Toggle,
}

/// A form field being moved or resized right now, in forms-edit mode
/// (T-141) — the forms twin of [`AnnotationDrag`].
///
/// Id-based, like `AnnotationDrag` and unlike `ImageDrag`/`TextDrag`: a form
/// field is addressable document state (`FormFieldSet::get`/`get_mut` by
/// `FormFieldId`), not a page-content snapshot with nothing to re-fetch by.
pub(crate) struct FormFieldDrag {
    pub(crate) id: FormFieldId,
    pub(crate) mode: AnnotationDragMode,
    /// Where the pointer went down, in PDF page space.
    pub(crate) origin: (f64, f64),
    /// Where the pointer is now, in PDF page space.
    pub(crate) current: (f64, f64),
}

/// A form field being placed on a page right now, between the pointer going
/// down and coming back up (T-141) — the forms twin of [`Placement`], minus
/// `tool`/`points`: a field is never freehand, so there is nothing to record
/// but the two corners of the drag.
pub(crate) struct FormPlacement {
    pub(crate) kind: FieldKind,
    pub(crate) page_index: usize,
    /// Where the pointer went down, in PDF page space.
    pub(crate) origin: (f64, f64),
    /// Where the pointer is now, in PDF page space.
    pub(crate) current: (f64, f64),
}

/// Captured at pointer-down so preview and commit use the same presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DrawingStyle {
    pub(crate) width_pt: std::num::NonZeroU8,
    pub(crate) opacity: pdf_document::annotation::Opacity,
    pub(crate) dash: pdf_document::annotation::DashPattern,
    /// "Smooth strokes" (issue #843): a finished ink stroke is smoothed and
    /// simplified before it is recorded (`annotations::smoothing`). Only the
    /// ink preset offers it; a rectangle has no stroke to smooth and ignores
    /// it. Off by default, which records the samples exactly as drawn.
    pub(crate) smooth: bool,
}

impl DrawingStyle {
    /// The stroke widths, in points, the toolbar's width menu offers.
    pub(crate) const WIDTH_PRESETS: [u8; 7] = [1, 2, 3, 4, 6, 8, 12];
    /// The opacities, in percent, the toolbar's opacity menu offers.
    pub(crate) const OPACITY_PRESETS: [u8; 6] = [10, 25, 50, 75, 90, 100];
}

impl Default for DrawingStyle {
    fn default() -> Self {
        Self {
            width_pt: std::num::NonZeroU8::MIN,
            opacity: pdf_document::annotation::Opacity::OPAQUE,
            dash: pdf_document::annotation::DashPattern::Solid,
            smooth: false,
        }
    }
}

/// The width, opacity and line style each drawing tool remembers on its own:
/// changing the ink preset never touches the rectangle's, and vice versa.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DrawingStyles {
    pub(crate) ink: DrawingStyle,
    pub(crate) shape: DrawingStyle,
}

impl DrawingStyles {
    /// The preset `tool` draws with, or `None` for a tool that has no line
    /// (text markup keeps its own opacity handling).
    pub(crate) fn get(&self, tool: Tool) -> Option<DrawingStyle> {
        match tool {
            Tool::Ink => Some(self.ink),
            Tool::Shape => Some(self.shape),
            _ => None,
        }
    }

    pub(crate) fn get_mut(&mut self, tool: Tool) -> Option<&mut DrawingStyle> {
        match tool {
            Tool::Ink => Some(&mut self.ink),
            Tool::Shape => Some(&mut self.shape),
            _ => None,
        }
    }
}

/// An annotation being drawn on a page right now, between the pointer going
/// down and coming back up.
///
/// Held on the session rather than committed immediately because it is not an
/// edit yet: nothing reaches the `EditLog` until the drag ends. Replacing the
/// document drops any half-drawn annotation with it.
pub(crate) struct Placement {
    pub(crate) tool: Tool,
    pub(crate) style: DrawingStyle,
    /// `ViewerState::markup_color` when the drag began: the colour a text
    /// markup tool draws in. Every other tool ignores it.
    pub(crate) markup_color: pdf_document::Color,
    pub(crate) page_index: usize,
    /// Where the pointer went down, in PDF page space.
    pub(crate) origin: (f64, f64),
    /// Where the pointer is now, in PDF page space.
    pub(crate) current: (f64, f64),
    /// Every position the pointer has visited, in PDF page space. Recorded
    /// only for freehand tools (see [`Tool::is_freehand`]); a rectangular tool
    /// needs nothing but `origin` and `current`.
    pub(crate) points: Vec<(f64, f64)>,
    /// Shift is held while drawing a shape: it traces a square anchored at
    /// the press point. Re-read on every pointer update, like the move axis
    /// lock, and only ever set for [`Tool::Shape`].
    pub(crate) lock_aspect: bool,
}

/// Shown when the document allows annotation changes but this shell could not
/// build an editable model for it. Lives here as one function because both
/// [`AnnotationAccess::refusal`] and the model unwrap in `app::annotations`
/// report it, and a document that says two different things about why its
/// toolbar is dead is worse than one that says nothing.
pub(crate) fn annotation_model_unavailable() -> String {
    tr("refusal-annotation-model-unavailable")
}

/// Shown when the document allows content changes but this shell could not
/// build an editable model for it — the content-edit twin of
/// [`annotation_model_unavailable`], both driven by the same `document_model`.
pub(crate) fn content_model_unavailable() -> String {
    tr("refusal-content-model-unavailable")
}

/// Refusal for a canvas page index that no longer names a page of the open
/// document — a page removed by a page op whose preview refresh has already
/// landed, or one the handle never held. Nothing is placed rather than
/// placed on whatever page inherited that number.
pub(crate) fn page_no_longer_present() -> String {
    tr("refusal-page-no-longer-present")
}

/// Whether this document's annotations may be edited — the annotation twin of
/// [`TextAccess`], read once at open time and cached for the session.
///
/// Kept separate from `document_model.is_some()` on purpose: "the document
/// forbids this" and "this shell could not load it" are different facts, and
/// collapsing them makes the shell claim a permission restriction the document
/// never declared.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum AnnotationAccess {
    /// Unencrypted, or the permissions (or an owner credential) allow it, and
    /// the editable model was built.
    Allowed,
    /// The document's `/P` withholds the annotate permission.
    Forbidden,
    /// The permission question could not be answered, or the editable model
    /// could not be built. Refused rather than assumed permissive, for the
    /// same reason as [`TextAccess::Unreadable`]; the document still renders.
    Unavailable,
}

impl AnnotationAccess {
    /// The message to show instead of editing annotations, or `None` when
    /// editing is allowed.
    pub(crate) fn refusal(self) -> Option<String> {
        match self {
            AnnotationAccess::Allowed => None,
            AnnotationAccess::Forbidden => Some(tr("refusal-annotation-forbidden")),
            AnnotationAccess::Unavailable => Some(annotation_model_unavailable()),
        }
    }
}

/// Whether this document's page content (text runs, images) may be edited —
/// the content-edit twin of [`AnnotationAccess`], read once at open time and
/// cached for the session.
///
/// A separate type rather than reusing `AnnotationAccess`: a document can
/// grant the annotate permission while withholding the modify-contents
/// permission, or vice versa (see `pdf_manip::content_editing_is_allowed`),
/// so the two must be able to disagree.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ContentEditAccess {
    /// Unencrypted, or the permissions (or an owner credential) allow it, and
    /// the editable model was built.
    Allowed,
    /// The document's `/P` withholds the modify-contents permission.
    Forbidden,
    /// The permission question could not be answered, or the editable model
    /// could not be built. Refused rather than assumed permissive, for the
    /// same reason as [`AnnotationAccess::Unavailable`].
    Unavailable,
}

impl ContentEditAccess {
    /// The message to show instead of editing content, or `None` when
    /// editing is allowed.
    pub(crate) fn refusal(self) -> Option<String> {
        match self {
            ContentEditAccess::Allowed => None,
            ContentEditAccess::Forbidden => Some(tr("refusal-content-forbidden")),
            ContentEditAccess::Unavailable => Some(content_model_unavailable()),
        }
    }
}

/// Whether this document may have its pages inserted, imported, removed,
/// moved or rotated — the PDF document-assembly permission
/// (`pdf_manip::document_assembly_is_allowed`).
///
/// Shaped like [`TextAccess`] rather than [`ContentEditAccess`]: this asks a
/// permission question only. Whether the editable model happens to exist is a
/// separate failure the Organize screen already reports in its own words, and
/// folding the two together would have the shell claim a restriction the
/// document never declared.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PageAssemblyAccess {
    /// Unencrypted, or the permissions (or an owner credential) allow it.
    Allowed,
    /// The document's `/P` withholds the assembly permission.
    Forbidden,
    /// The document's security could not be read at all. Refused rather than
    /// assumed permissive, for the same reason as [`TextAccess::Unreadable`];
    /// the document still renders and can still be read.
    Unreadable,
}

impl PageAssemblyAccess {
    /// The message to show instead of changing the page list, or `None` when
    /// assembly is allowed.
    pub(crate) fn refusal(self) -> Option<String> {
        match self {
            PageAssemblyAccess::Allowed => None,
            PageAssemblyAccess::Forbidden => Some(tr("refusal-assembly-forbidden")),
            PageAssemblyAccess::Unreadable => Some(tr("refusal-assembly-unreadable")),
        }
    }
}

/// Whether the open document may be printed — the PDF print permission
/// (`/P` bit 3, `pdf_manip::printing_is_allowed`), read once at open time by
/// `print::print_access_from`. Printing never needs the editable model — a
/// session without one prints straight from the pdfium handle.
///
/// Unlike its siblings there is no `Unreadable`: a security dictionary that
/// cannot be read does not refuse printing (see `print_access_from`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PrintAccess {
    /// Unencrypted, the permissions (or an owner credential) allow it, or
    /// the permissions could not be read at all.
    Allowed,
    /// The document's `/P` withholds the print permission.
    Forbidden,
}

impl PrintAccess {
    /// The message to show instead of printing, or `None` when printing is
    /// allowed.
    pub(crate) fn refusal(self) -> Option<String> {
        match self {
            PrintAccess::Allowed => None,
            PrintAccess::Forbidden => Some(tr("refusal-print-forbidden")),
        }
    }
}

pub(crate) struct DocumentSession {
    pub(crate) document: DocumentHandle,
    /// What to call the PDF this session was opened with — the file name for
    /// a file, a stand-in for the sample and for a document that only ever
    /// existed in memory.
    ///
    /// The Organize "Documents" view titles the base block's card with it,
    /// the same way it titles an imported block with
    /// [`ImportedSource::name`]. Preserved across a preview refresh
    /// (`document::restore_edit_state`), which reopens from bytes that carry
    /// no name of their own.
    pub(crate) base_name: String,
    /// The file this document was opened from or last saved to, when there
    /// is one — `None` for the sample and for a document that only ever
    /// existed in memory.
    ///
    /// What the Save chooser suggests, and what a recovery entry records so
    /// that a restored document — which reopens from in-memory bytes — still
    /// knows where it belongs. Carried across a preview refresh like
    /// `base_name`, for the same reason.
    pub(crate) origin_path: Option<PathBuf>,
    /// What the file at `origin_path` looked like when this session's bytes
    /// were read from it — and so again after every save, which reopens the
    /// file it wrote. `None` whenever those bytes did not come from that
    /// file: no file at all, or a copy restored after a crash. Travels with
    /// `origin_path` wherever that is carried.
    ///
    /// What lets a Save tell "the file I read" from "a file someone has
    /// written since" before replacing it — see `write::in_place`.
    pub(crate) origin_stamp: Option<FileStamp>,
    /// Whether search and text selection may read this document's text.
    pub(crate) text_access: TextAccess,
    pub(crate) annotation_access: AnnotationAccess,
    pub(crate) content_edit_access: ContentEditAccess,
    pub(crate) page_assembly_access: PageAssemblyAccess,
    /// Whether Print may run — see [`PrintAccess`].
    pub(crate) print_access: PrintAccess,
    /// The editable core model. Rendering remains backed by pdfium until a
    /// future save/reopen refresh, but every annotation command is recorded in
    /// this model's EditLog immediately.
    pub(crate) document_model: Option<Document>,
    /// The page ids the **currently open pdfium handle** holds, in that
    /// handle's own page order — entry `i` is the id of the page pdfium
    /// answers for page index `i`.
    ///
    /// A page has two positions and they are not the same number. The logical
    /// one is its index into `document_model.pages`, the order `pdf-save`
    /// materializes. The backend one is its index into whatever bytes pdfium
    /// currently holds. They agree on open and after every preview refresh,
    /// and diverge in between: for as long as a recorded page op has not been
    /// materialized, the handle is still in the pre-op order.
    ///
    /// This vector is the backend half, so anything addressing pdfium — a
    /// thumbnail request, a canvas page index arriving from a gesture — must
    /// resolve through [`DocumentSession::backend_index`] or
    /// [`DocumentSession::backend_page_id`] rather than read `PageId.0`. That
    /// shortcut worked only while every id was an open-time position; a page
    /// grafted from an imported PDF gets an id that was never a position at
    /// all.
    ///
    /// Installed with the handle (`document::show_document`) and re-installed
    /// from the preserved model when a preview refresh reopens
    /// (`document::restore_edit_state`) — those bytes were written in that
    /// model's page order, so its ids describe the new handle exactly.
    pub(crate) backend_pages: Vec<PageId>,
    /// The form-field values the **currently open pdfium handle** already
    /// draws, keyed by each field's `/T` name.
    ///
    /// pdfium rasterizes every widget annotation a file carries from that
    /// widget's own `/AP` (`FPDF_ANNOT`, on by default in
    /// `PdfRenderConfig`), so a field the open bytes hold is on screen before
    /// the overlay draws a single pixel. This is the record of which ones
    /// those are, and it is what
    /// `selection::draw_form_field_values` consults to keep from painting a
    /// value pdfium has already painted — the doubling every filled field in
    /// an opened form used to show.
    ///
    /// Keyed by name, not `FormFieldId`: ids are handed out sequentially per
    /// parse (`pdf_form::read_form_fields`), so bytes holding a different
    /// number of fields renumber them all, while `/T` is the field's own
    /// identity and is unique within a `FormFieldSet`.
    ///
    /// Installed with the handle and **never** restored from the preserved
    /// model the way `backend_pages` is (`document::restore_edit_state`).
    /// That is the whole point: this describes the bytes pdfium was handed,
    /// not what the user has edited since. A value the model holds and this
    /// map does not is precisely the overlay's to draw.
    pub(crate) rendered_field_values: HashMap<String, FieldValue>,
    pub(crate) save_backing: Option<SaveBacking>,
    /// Parsed PDFs backing every [`pdf_document::PageOrigin::Imported`] page
    /// in the model. They belong to the session rather than the pure model and
    /// must survive preview refreshes so save/undo/redo can materialize them.
    pub(crate) imported_sources: Vec<ImportedSource>,
    /// The entry of `imported_sources` that is a copy of `save_backing`'s
    /// base, with the base it copies: what a duplicated page is grafted from
    /// (`organize::shown_page`). Kept so a second duplicate of the same base
    /// reuses that copy instead of cloning the whole document again; a base
    /// replaced since (a checkpoint, a compress) is not `Arc::ptr_eq` to it.
    pub(crate) base_copy_source: Option<(ImportedDocumentId, Arc<LopdfDocument>)>,
    /// The bases `save_backing` replaced when the core wrote this session's
    /// pending page-content edits into memory, so a second edit of an edited
    /// item needs no save and reopen, and undo can step back across one.
    /// See `pdf_save::checkpoint` and `content_edit::checkpoint`.
    ///
    /// Belongs with `save_backing`: whatever installs a backing of its own
    /// (an open, a disk-save reopen) starts this empty, and the preview
    /// refresh, which keeps the backing, keeps this with it.
    pub(crate) content_checkpoints: pdf_save::Checkpoints<SaveBacking>,
    /// The groups made of this document's page content (issue #940) and the
    /// items locked in it (#942). Kept in this window only, never written to
    /// the file.
    pub(crate) content_tracked: crate::app::content_edit::tracked::Tracked,
    /// Form-field renames already surfaced for the current edit state. A
    /// preview refresh replays every imported page from the original backing,
    /// so the core reports the same collision again until a real save resets
    /// the session.
    pub(crate) import_warning_revision: Option<u64>,
    /// A content edit to this document still waiting for a preview refresh
    /// that shows it — see `write::preview::change`. On the session, so it is
    /// parked with its tab and never mistaken for another document's.
    pub(crate) preview_content_pending: bool,
    /// Whether the in-memory model — and, since T-163, the pdfium handle
    /// currently rendering `document` — has diverged from whatever is on
    /// disk.
    ///
    /// Set by whatever *records* a command — `annotations::command::command`,
    /// `annotations::command::history`, and each content-edit commit site —
    /// never by the refresh that later catches the canvas up. That ordering
    /// is the whole point: `write::refresh_preview` runs a
    /// background save+reopen that can fail, and a document whose edit is
    /// already in the `EditLog` must report itself dirty even when the
    /// preview behind it never updated.
    ///
    /// Only `show_document`'s own default (`false`, a freshly opened document
    /// matches disk) and the real disk-save reopen (`document::spawn_save`,
    /// which also leaves it `false` — the file it just wrote *is* what is now
    /// shown) clear this. The preview refresh restores it to `true` across
    /// its own reopen (`document::restore_edit_state`), because the bytes it
    /// showed were never written anywhere.
    pub(crate) unsaved_to_disk: bool,
    /// The bytes this session opened from were never written to its file —
    /// a crash-recovery restore (`recovery::restore`). Unlike
    /// `unsaved_to_disk` no undo can take it back, so it alone keeps Save lit
    /// with an empty history. Only a disk save's fresh session clears it.
    pub(crate) unsaved_base: bool,
    /// The bytes this session opened from had already broken a signature
    /// the document's file carries — a crash-recovery restore of a snapshot
    /// taken after an edit only the rewriter can write. The edit that broke
    /// it is gone with the undo history, so `pdf_save` can no longer see it;
    /// this keeps Save asking before it writes over the signed original.
    /// Only a disk save's fresh session clears it.
    pub(crate) base_breaks_signatures: bool,
    pub(crate) edit_revision: u64,
    pub(crate) next_annotation_id: u64,
    // There is no `next_page_id` beside these two, and deliberately so: page
    // ids are minted by `Document` itself (`allocate_page_id` /
    // `next_page_id`), so the counter rides along inside `document_model`
    // and is carried across a preview refresh with it, for free. It used to
    // live here, and every other shell had to reimplement the same rule.
    pub(crate) selected_annotation: Option<AnnotationId>,
    /// Next id a placed form field gets (T-141). Unlike
    /// `next_annotation_id`, this cannot always start at 0: an opened PDF's
    /// own AcroForm fields are read into `document.form_fields` at open time
    /// with ids assigned sequentially from 0 (`pdf_form::read_form_fields`),
    /// so a freshly placed field's id must continue past whatever that read
    /// already claimed — see `document::next_form_field_id`.
    pub(crate) next_form_field_id: u64,
    pub(crate) selected_form_field: Option<FormFieldId>,
    /// The form field being placed right now, if a placement drag is in
    /// flight (T-141).
    pub(crate) form_placement: Option<FormPlacement>,
    /// The selected form field being moved or resized right now, if any
    /// (T-141).
    pub(crate) form_field_drag: Option<FormFieldDrag>,
    /// Decoded stamp images stay in the GTK session, never in the editable PDF
    /// model, so the pending-save representation remains toolkit-independent.
    ///
    /// Cairo surfaces rather than `gdk::Texture`: the draw function runs on
    /// every frame, and downloading a texture there would copy the whole
    /// bitmap out of the GPU per redraw — visible as stutter while dragging a
    /// screenshot-sized stamp. Decoding once on insert makes painting a blit.
    ///
    /// Entries are never removed. Deleting an annotation is undoable, so the
    /// surface has to outlive it; ids are allocated monotonically per session,
    /// so a stale entry can never be matched by a later annotation.
    pub(crate) stamp_surfaces: HashMap<AnnotationId, cairo::ImageSurface>,
    /// The annotation being drawn right now, if a placement drag is in flight.
    pub(crate) placement: Option<Placement>,
    /// The selected annotation being moved or resized right now, if any.
    pub(crate) annotation_drag: Option<AnnotationDrag>,
    /// Whether the move drag in flight is a Ctrl+drag copy, and whether
    /// Escape cancelled it (`drag_copy`).
    pub(crate) drag_copy: crate::app::drag_copy::DragCopy,
    /// The inline content editor open right now, if any. Lives on the session
    /// so replacing the document drops it with the run it addressed — same
    /// reasoning as `annotation_drag`.
    pub(crate) content_editor: Option<ContentEditor>,
    /// The selected image in content-edit mode, if any (T-162). Mutually
    /// exclusive with `content_editor` per design: at most one of a text-run
    /// editor and an image selection is open on the page at a time.
    pub(crate) selected_image: Option<SelectedImage>,
    /// The selected image being moved or resized right now, if a drag is in
    /// flight. Lives on the session for the same reason `annotation_drag`
    /// does: nothing reaches the `EditLog` until the pointer comes up.
    pub(crate) image_drag: Option<ImageDrag>,
    /// The text block a click selected in content-edit mode, if any. At most
    /// one of this, `selected_image`, `selected_path`, `content_selection`
    /// and `content_editor` is live.
    pub(crate) selected_text_block: Option<SelectedTextBlock>,
    /// The selected vector path in content-edit mode, if any (B25 T-206).
    /// At most one of this, `selected_image` and `content_editor` is live.
    pub(crate) selected_path: Option<SelectedPath>,
    /// The selected path being moved or reshaped right now, if any.
    pub(crate) path_drag: Option<PathDrag>,
    /// Several items selected at once (B25 T-208). Mutually exclusive with
    /// `selected_image`, `selected_path` and `content_editor`.
    pub(crate) content_selection: Option<ContentSelection>,
    /// The marquee or group drag in flight, if any.
    pub(crate) selection_gesture: Option<SelectionGesture>,
    /// The rotation handle being dragged, if it is.
    pub(crate) rotation_drag: Option<crate::app::content_edit::turning::RotationDrag>,
    /// Where the pointer last was over a page in content-edit mode, in PDF
    /// page space — where CTRL+V pastes (B25 T-209).
    pub(crate) content_pointer: Option<(usize, (f64, f64))>,
    /// The content item the pointer rests on in content-edit mode, outlined
    /// so the reader can see what a press would grab — see
    /// `content_edit::hover`.
    pub(crate) content_hover: Option<crate::app::content_edit::hover::Hover>,
    /// Where the pointer rests on a page's layer, in layer coordinates,
    /// until it leaves: where the hover is found again once an edit has
    /// re-parsed the page under a pointer that has not moved.
    pub(crate) content_hover_pointer: Option<(usize, f64, f64)>,
    /// The page the pointer rests on the rotation handle of, which is
    /// hovered instead of what lies under it.
    pub(crate) content_hover_turn: Option<usize>,
    /// The text run being dragged across the page right now, if any. Same
    /// reasoning as `image_drag`, and mutually exclusive with it in
    /// practice: a press is claimed by at most one item.
    pub(crate) text_drag: Option<TextDrag>,
    pub(crate) physical_width: u32,
    pub(crate) physical_height: u32,
    pub(crate) scale_factor: i32,
    /// The boxes `pages`' widgets live in, which the window carries while
    /// this session is active and which go with it when its tab is parked
    /// (`document::PageColumn`). `None` until the session is first shown —
    /// a document opened into a background tab has no widgets yet.
    pub(crate) page_column: Option<super::document::PageColumn>,
    pub(crate) pages: Vec<PageSlot>,
    /// Cached logical heights and stacked tops, one per page — recomputed
    /// only when the fit changes (`show_document`/`refresh_layout`) so the
    /// per-scroll `update_viewport` never re-queries every widget's size
    /// request, and answers its page queries without walking every page.
    pub(crate) page_stack: super::page_stack::PageStack,
    /// The pages that may hold a bitmap, tiles or a tile DPI, so scroll-time
    /// eviction visits only those (`render::update_viewport`). Marked by
    /// every path that gives a page one; cleared when `pages` is replaced or
    /// every page lets go of its pixels.
    pub(crate) resident: super::resident_pages::ResidentPages,
    /// The last `(first, last)` range reported to the status label, so a
    /// scroll tick that doesn't move the visible range skips the redundant
    /// `format!` + `set_text`.
    pub(crate) last_visible: Option<(usize, usize)>,
    /// Matches for the last query run against *this* document. Lives in the
    /// session so replacing the document drops them with it.
    pub(crate) search: Option<SearchState>,
    /// Id of the most recently issued search. A slow search whose id is no
    /// longer current has been superseded by a later query and must not
    /// overwrite its results.
    pub(crate) next_search_id: u64,
    /// The current drag-selection, if any. Lives in the session so replacing
    /// the document drops it with the text it addressed.
    pub(crate) selection: Option<Selection>,
    pub(crate) active: HashMap<usize, ActiveRender>,
    pub(crate) next_render_id: u64,
    pub(crate) zoom: super::layout::Zoom,
    pub(crate) zoom_generation: u64,
    /// Real length per paper length, independent of display zoom.
    pub(crate) drawing_scale: f64,
    /// The ruler guides on this document's pages: display only, never saved.
    pub(crate) guides: super::guides::Guides,
    pub(crate) active_tiles: HashMap<usize, ActiveRender>,
}

pub(crate) struct SearchState {
    pub(crate) query: String,
    /// Whether `query` was matched with or without regard to case.
    pub(crate) case: pdf_render::MatchCase,
    /// In page order. While the search runs, the pages searched so far.
    pub(crate) matches: Vec<TextMatch>,
    pub(crate) current: usize,
    pub(crate) progress: SearchProgress,
}

/// How far a search got. A search runs a chunk of pages at a time
/// (`search::job`), so its matches land while it is still going.
pub(crate) enum SearchProgress {
    /// More chunks to come. Dropping the state — a new query, a document
    /// replaced, a tab parked — cancels the chunks still queued.
    Running(crate::app::search::job::RunningSearch),
    /// Every page was searched.
    Done,
    /// Find was closed while it ran: the matches cover only the pages
    /// searched until then.
    Stopped,
}

/// A drag-selection on one page, stored as the two PDF-space points the
/// pointer touched rather than as resolved carets.
///
/// Points, because a page's characters load asynchronously: a drag that
/// starts before its text arrives still records where it began, and the
/// carets resolve on the first paint after the load lands. Resolved carets
/// would have to be back-filled by the load handler instead, which then has
/// to know whether the drag it is completing is still the current one.
///
/// One page, not a document-wide range: a selection is only ever consumed
/// per page — by the paint below and by the text-markup annotations of T-047,
/// whose `/Rect` lives on a single page by construction.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Selection {
    pub(crate) page_index: usize,
    pub(crate) anchor: (f32, f32),
    pub(crate) focus: (f32, f32),
}

impl DocumentSession {
    /// Drops every half-finished gesture and transient pointer state: they
    /// were made against page widgets, or page frames, that are about to go —
    /// a tab parked, or pages turned under them. What the user *chose* — the
    /// selected annotation, field, image or text block — stays.
    pub(crate) fn forget_gestures(&mut self) {
        self.placement = None;
        self.annotation_drag = None;
        self.drag_copy = Default::default();
        self.form_placement = None;
        self.form_field_drag = None;
        self.image_drag = None;
        self.path_drag = None;
        self.text_drag = None;
        self.selection_gesture = None;
        self.rotation_drag = None;
        self.content_pointer = None;
        self.content_hover_pointer = None;
        self.selection = None;
        self.search = None;
        self.last_visible = None;
        crate::app::content_edit::hover::forget(self);
    }

    /// The pdfium page index currently holding `id`, or `None` when the open
    /// handle does not hold that page — a page recorded by an insert whose
    /// preview refresh has not landed yet, or one a `RemovePage` took out.
    ///
    /// Use this, never `PageId.0`, whenever a page id has to become a number
    /// pdfium understands. See [`DocumentSession::backend_pages`] for why the
    /// two stopped being interchangeable.
    pub(crate) fn backend_index(&self, id: PageId) -> Option<usize> {
        self.backend_pages.iter().position(|page| *page == id)
    }

    /// The page id pdfium's page `index` currently holds, or `None` past the
    /// end of the open handle.
    ///
    /// The inverse of [`DocumentSession::backend_index`], and the one a
    /// canvas wants: a gesture and a draw call both arrive with a page index,
    /// so resolve it to an id **once** and then compare ids, rather than
    /// resolving an index per annotation or per field.
    pub(crate) fn backend_page_id(&self, index: usize) -> Option<PageId> {
        self.backend_pages.get(index).copied()
    }
}

pub(crate) struct ActiveRender {
    pub(crate) id: u64,
    pub(crate) generation: u64,
    pub(crate) cancellation: CancellationHandle,
}

pub(crate) struct PageSlot {
    pub(crate) overlay: Overlay,
    pub(crate) picture: Picture,
    /// Transparent layer painting this page's selection and search matches.
    /// It is also the drag target — being the topmost overlay child, it is
    /// what the pointer lands on.
    pub(crate) highlights: DrawingArea,
    /// This page's characters, loaded on first use. `None` means "not loaded
    /// yet", which `characters_requested` disambiguates from "load in
    /// flight" so a drag over a page cannot queue one job per motion event.
    pub(crate) characters: Option<PageCharacters>,
    pub(crate) characters_requested: bool,
    /// This page's content-stream text runs and images, loaded on first entry
    /// into content-edit mode. Unlike `characters`, this is pure computation
    /// over the already-in-memory base document (no pdfium round trip), so it
    /// is filled in synchronously the first time it is needed — see
    /// `content_edit::model::ensure_page_content`.
    pub(crate) content: Option<PageContent>,
    /// The page's size **as drawn** — pdfium already swaps the two for a
    /// quarter turn, so this is the box the canvas lays out, not the
    /// `/MediaBox`.
    pub(crate) width_pt: f32,
    pub(crate) height_pt: f32,
    /// The page's `/Rotate` and where it starts in page space, or where to
    /// read them from. Kept beside the size
    /// rather than derived from the document model, because the overlays
    /// this feeds have to agree with the *raster*, and the raster is
    /// pdfium's — see [`PageSlot::placement`]. Whatever *uses* the turn goes
    /// through [`PageSlot::rotation`], which reads one not read yet rather
    /// than guess it. The field itself is only for code that carries a turn
    /// as it stands — a tab parking its page shapes — or asks whether it was
    /// read yet.
    pub(crate) turn: Cell<PageTurn>,
    pub(crate) state: PageState,
    pub(crate) target_dpi: u32,
    pub(crate) budget: super::layout::TileBudget,
    pub(crate) tiles: HashMap<super::layout::TileRect, Picture>,
    pub(crate) tile_dpi: u32,
    pub(crate) tile_generation: u64,
    /// DPI whose tile batch failed, or 0. Terminal for that DPI so a doomed
    /// batch isn't re-queued on every scroll tick; a new zoom clears it.
    pub(crate) tile_failed_dpi: u32,
}

impl PageSlot {
    /// How this page maps PDF space onto the canvas right now: its drawn
    /// size, its turn, and the zoom it is displayed at.
    ///
    /// Every overlay goes through this rather than reaching for `height_pt`
    /// and `budget.factor` itself. That is not tidiness — a caller that
    /// assembled the transform by hand is a caller that can forget the turn,
    /// and forgetting the turn is precisely the bug that put every content
    /// outline, form field and annotation in the wrong place on a rotated
    /// page.
    pub(crate) fn placement(&self) -> PagePlacement {
        let PageFrame {
            rotation,
            origin_pt,
        } = self.frame();
        PagePlacement {
            width_pt: self.width_pt,
            height_pt: self.height_pt,
            rotation,
            scale: self.budget.factor,
            origin_x_pt: origin_pt.0,
            origin_y_pt: origin_pt.1,
        }
    }

    /// The page's `/Rotate` — see [`PageSlot::frame`], which this may have
    /// to read.
    pub(crate) fn rotation(&self) -> PageRotation {
        self.frame().rotation
    }

    /// How the page sits in page space. One the open did not read yet is
    /// read from pdfium now, for this one page, and kept — see [`PageTurn`].
    ///
    /// **May block the calling thread** while pdfium loads that page: the
    /// read is queued ahead of everything else, but waits for the job
    /// pdfium is already running — at most a render, or one chunk of the
    /// background read (`document::rotations`), which makes this rare.
    ///
    /// A read that fails is not kept, and answers upright from 0,0 for this
    /// call only. It fails for a page pdfium cannot load — which pdfium draws
    /// nothing for either, so no overlay can disagree with its raster, and
    /// upright is what a page with no `/Rotate` means — or for a handle no
    /// session holds any more. Not keeping it means the next use asks again
    /// rather than building on the guess.
    fn frame(&self) -> PageFrame {
        match self.turn.get() {
            PageTurn::Known(frame) => frame,
            PageTurn::Unread {
                document,
                page_index,
            } => match super::document::read_page_frame(document, page_index) {
                Some(frame) => {
                    self.set_frame(frame);
                    frame
                }
                None => PageFrame::default(),
            },
        }
    }

    /// Records how the page sits in page space, read from pdfium.
    pub(crate) fn set_frame(&self, frame: PageFrame) {
        self.turn.set(PageTurn::Known(frame));
    }
}

/// How a page sits in page space, the unturned space its content is measured
/// in: the turn it is drawn at, and where its drawn box's lower-left corner
/// is — not always 0,0, and in the same place whatever the turn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PageFrame {
    pub(crate) rotation: PageRotation,
    pub(crate) origin_pt: (f32, f32),
}

impl From<PageGeometry> for PageFrame {
    fn from(page: PageGeometry) -> Self {
        Self {
            rotation: page.rotation,
            origin_pt: (page.origin_x_pt, page.origin_y_pt),
        }
    }
}

/// What a page slot knows of its page's `/Rotate` and of where the page
/// starts in page space, which pdfium tells together ([`PageFrame`]); "turn"
/// is short for both wherever this is passed on.
///
/// An open asks pdfium for every page's size only
/// (`PdfiumRenderer::page_sizes`): the sizes come already turned, so they are
/// all the layout needs, and reading a turn means loading the page, which on
/// a long document costs a few hundred milliseconds the first paint should
/// not wait for.
/// The turns are read behind it (`document::rotations`), and until a page's
/// lands, the slot holds where to read it from instead.
///
/// Nothing may place, hit-test or write against a guessed turn, so there is
/// no guess: [`PageSlot::rotation`] — and [`PageSlot::placement`], every
/// overlay's way to the turn — reads an unread one from pdfium on the spot,
/// one page, before answering.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PageTurn {
    Known(PageFrame),
    /// Not read yet: page `page_index` of `document` has it.
    Unread {
        document: DocumentHandle,
        page_index: u32,
    },
}

#[cfg(test)]
impl PageTurn {
    /// The known turn of a page that starts at 0,0.
    pub(crate) const fn at_zero(rotation: PageRotation) -> Self {
        Self::Known(PageFrame {
            rotation,
            origin_pt: (0.0, 0.0),
        })
    }
}

/// Render lifecycle of a single page slot. `Skipped`/`Failed` are terminal
/// for the current fit: they keep `update_viewport` from re-queuing a job
/// that can only be rejected or fail again. A new fit (`refresh_layout`)
/// resets every slot to `Idle`, giving oversized/failed pages one retry at
/// the new size.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum PageState {
    Idle,
    Rendered,
    Skipped,
    Failed,
}

/// A rendered page in `Send` form: produced on a worker thread, converted
/// into a non-`Send` pixbuf only on the GTK main thread.
pub(crate) struct RenderedPage {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) stride: u32,
    pub(crate) pixels: Vec<u8>,
}

/// What a file looked like at one moment: enough to notice, later, that it
/// is no longer the file that was read.
///
/// Size and modification time catch a file edited where it is; device and
/// inode catch one replaced by another — which is what most programs' saves
/// do, this one's included. Two stamps that are equal do not prove the bytes
/// are (a rewrite of the same length inside the clock's resolution would
/// slip through), so this decides when to *ask*, never what to trust.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FileStamp {
    len: u64,
    modified: Option<std::time::SystemTime>,
    device: u64,
    inode: u64,
}

impl FileStamp {
    /// The stamp of the file `path` names now, links followed; `None` when
    /// there is no reading it.
    pub(crate) fn of(path: &Path) -> Option<Self> {
        use std::os::unix::fs::MetadataExt;

        let metadata = std::fs::metadata(path).ok()?;
        Some(Self {
            len: metadata.len(),
            modified: metadata.modified().ok(),
            device: metadata.dev(),
            inode: metadata.ino(),
        })
    }
}

pub(crate) struct OpenedDocument {
    pub(crate) document: DocumentHandle,
    /// See [`DocumentSession::base_name`], which this becomes.
    pub(crate) name: String,
    /// See [`DocumentSession::origin_path`], which this becomes.
    pub(crate) origin_path: Option<PathBuf>,
    /// See [`DocumentSession::origin_stamp`], which this becomes.
    pub(crate) origin_stamp: Option<FileStamp>,
    /// Every page's drawn size and turn. The turns mean something only when
    /// `rotations_read` says so: an open reads the sizes alone and leaves
    /// the turns to be read behind it — see [`PageTurn`].
    pub(crate) page_geometry: Vec<PageGeometry>,
    pub(crate) rotations_read: bool,
    pub(crate) text_access: TextAccess,
    pub(crate) annotation_access: AnnotationAccess,
    pub(crate) content_edit_access: ContentEditAccess,
    pub(crate) page_assembly_access: PageAssemblyAccess,
    pub(crate) print_access: PrintAccess,
    pub(crate) document_model: Option<Document>,
    pub(crate) save_backing: Option<SaveBacking>,
}

impl OpenedDocument {
    /// What a slot showing page `page_index` of this document knows of its
    /// turn: the one read with the sizes, or where to read it.
    pub(crate) fn turn(&self, page_index: u32) -> PageTurn {
        if self.rotations_read {
            PageTurn::Known(self.page_geometry[page_index as usize].into())
        } else {
            PageTurn::Unread {
                document: self.document,
                page_index,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{annotation_model_unavailable, AnnotationAccess, SessionToken, TextAccess};

    #[test]
    fn a_session_token_rejects_a_newer_generation_or_edit_revision() {
        let captured = SessionToken {
            generation: 4,
            edit_revision: 2,
        };

        assert!(captured.matches(4, 2));
        assert!(!captured.matches(5, 2));
        assert!(!captured.matches(4, 3));
    }

    #[test]
    fn only_allowed_access_skips_the_refusal() {
        assert!(TextAccess::Allowed.refusal().is_none());
    }

    #[test]
    fn an_unreadable_policy_refuses_just_like_a_forbidding_one() {
        // Fail closed: a document whose security could not be read is not a
        // document that granted permission.
        assert!(TextAccess::Forbidden.refusal().is_some());
        assert!(TextAccess::Unreadable.refusal().is_some());
    }

    #[test]
    fn each_refusal_explains_its_own_cause() {
        assert_ne!(
            TextAccess::Forbidden.refusal(),
            TextAccess::Unreadable.refusal()
        );
    }

    #[test]
    fn only_allowed_annotation_access_skips_the_refusal() {
        assert!(AnnotationAccess::Allowed.refusal().is_none());
    }

    #[test]
    fn an_unavailable_model_refuses_just_like_a_forbidding_document() {
        // Fail closed, for the same reason `TextAccess::Unreadable` does.
        assert!(AnnotationAccess::Forbidden.refusal().is_some());
        assert!(AnnotationAccess::Unavailable.refusal().is_some());
    }

    /// A document that withholds the annotate permission and one this shell
    /// merely failed to model are different facts, and the user is told which
    /// one they hit. Collapsing them would have the shell report a restriction
    /// the document never declared.
    #[test]
    fn a_permission_refusal_never_reads_like_a_load_failure() {
        assert_ne!(
            AnnotationAccess::Forbidden.refusal(),
            AnnotationAccess::Unavailable.refusal()
        );
        assert_eq!(
            AnnotationAccess::Unavailable.refusal(),
            Some(annotation_model_unavailable())
        );
    }
}

#[derive(Clone, Copy)]
pub(crate) struct FitRequest {
    pub(crate) available_width: u32,
    pub(crate) available_height: u32,
    pub(crate) scale_factor: i32,
}

impl FitRequest {
    pub(crate) fn measure(viewer: &Viewer) -> Self {
        let scale_factor = viewer.scroll.scale_factor().max(1);
        FitRequest {
            available_width: (viewer.scroll.width().max(1) * scale_factor) as u32,
            available_height: (viewer.scroll.height().max(1) * scale_factor) as u32,
            scale_factor,
        }
    }

    /// The same measurement expressed the way the layout math wants it:
    /// logical pixels, with the display scale alongside.
    pub(crate) fn viewport(self) -> Viewport {
        let scale = self.scale_factor.max(1) as u32;
        Viewport {
            logical_width: f64::from(self.available_width / scale),
            logical_height: f64::from(self.available_height / scale),
            scale_factor: f64::from(self.scale_factor),
        }
    }
}

/// The area pages are fitted into, in logical pixels, plus the display scale
/// their bitmaps are rasterised at.
///
/// These three travel together everywhere, so they travel as one value. Passed
/// separately they were three bare `f64`s in a row at every call site, where
/// nothing but argument order stops width and height being swapped — a
/// mix-up the compiler cannot catch and that silently mis-fits every page. The
/// Windows shell carries the same measurement in `ViewportSize` for the same
/// reason.
#[derive(Clone, Copy)]
pub(crate) struct Viewport {
    pub(crate) logical_width: f64,
    pub(crate) logical_height: f64,
    pub(crate) scale_factor: f64,
}

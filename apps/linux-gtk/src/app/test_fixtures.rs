//! Model-side fixtures for the shell's tests: a session, and the objects that
//! live in one.
//!
//! Split from [`super::ui_tests`], which owns the other half — standing up a
//! real `Application` and a real window. Two responsibilities, two modules: a
//! test that only needs a `Document` inside a session has no business pulling
//! in the GTK application plumbing, and neither file has to grow every time
//! the other one does.

use super::state::{
    AnnotationAccess, ContentEditAccess, DocumentSession, PageAssemblyAccess, PrintAccess,
    TextAccess,
};
use pdf_document::{
    Annotation, AnnotationId, AnnotationKind, Color, Document, FieldOrigin, FieldValue, FontFamily,
    FormField, FormFieldId, FormFieldKind, PageId, Rect, TextStyle,
};

/// A yellow highlight on `page` — the cheapest annotation to build, and the
/// one every test that only needs *an* annotation should reach for.
///
/// Here rather than per test module for the same reason [`model_session`] is:
/// three copies of this literal is what the duplication gate flags, and none
/// of the three cares what shape the annotation has.
pub(crate) fn a_highlight(id: u64, page: PageId) -> Annotation {
    Annotation {
        id: AnnotationId(id),
        page,
        kind: AnnotationKind::Highlight {
            comment: None,
            opacity: pdf_document::annotation::Opacity::OPAQUE,
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 20.0,
            },
            color: Color {
                r: 255,
                g: 255,
                b: 0,
            },
        },
    }
}

/// A `/Text` sticky note the opened file carried, lifted into the model over
/// `rect` on `page`: the comment pdfium draws in the page bitmap and no
/// overlay paints (`AnnotationKind::FileComment`).
pub(crate) fn a_file_comment(id: u64, page: PageId, rect: Rect, text: &str) -> Annotation {
    Annotation {
        id: AnnotationId(id),
        page,
        kind: AnnotationKind::FileComment {
            subtype: "Text".to_owned(),
            rect,
            contents: text.to_owned(),
            meta: pdf_document::CommentMeta::default(),
        },
    }
}

/// An empty single-line text field named `Text_{id}` on page 0 — the
/// form-field counterpart of [`a_highlight`], and here for the same reason:
/// the id-counter tests in `document` and the selection-survival tests in
/// `write::preview::carry` both need *a* field and neither cares what shape
/// it has.
pub(crate) fn a_form_field(id: u64) -> FormField {
    FormField {
        id: FormFieldId(id),
        page: PageId(0),
        name: format!("Text_{id}"),
        rect: Rect {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 20.0,
        },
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
        origin: FieldOrigin::Existing((id as u32, 0)),
    }
}

/// A session that owns `document` and nothing else — no pdfium handle worth
/// submitting, no widgets, no caches.
///
/// `pub(crate)` and here for the same reason [`built_ui`] is: `DocumentSession`
/// has a few dozen fields, and a per-module copy of that literal turns every
/// new field into a sweep across unrelated test modules. Tests that need a
/// session to reason about the *model* start from this and set only the
/// handful of fields they are actually about.
///
/// `backend_pages` starts as the document's own page order, which is what
/// `document::show_document` installs for a freshly opened file: the handle
/// holds exactly these pages, in exactly this order.
pub(crate) fn model_session(document: Document) -> DocumentSession {
    let backend_pages = document.pages.iter().map(|page| page.id).collect();
    DocumentSession {
        // SAFETY: `DocumentHandle` wraps a `u64`. A session built here never
        // submits the handle to PDFium — tests that render capture the
        // request at the renderer boundary instead.
        document: unsafe { std::mem::zeroed() },
        base_name: "Fixture document".to_owned(),
        origin_path: None,
        origin_stamp: None,
        text_access: TextAccess::Allowed,
        annotation_access: AnnotationAccess::Allowed,
        content_edit_access: ContentEditAccess::Allowed,
        page_assembly_access: PageAssemblyAccess::Allowed,
        print_access: PrintAccess::Allowed,
        document_model: Some(document),
        // Model-only fixture: no pdfium handle, so nothing is rasterized and
        // there is no rendered value for the overlay to defer to. Every field
        // is the overlay's here, which is what these tests assert against.
        rendered_field_values: Default::default(),
        backend_pages,
        save_backing: None,
        imported_sources: Vec::new(),
        base_copy_source: None,
        content_checkpoints: Default::default(),
        content_tracked: Default::default(),
        preview_content_pending: false,
        import_warning_revision: None,
        unsaved_to_disk: false,
        unsaved_base: false,
        base_breaks_signatures: false,
        edit_revision: 0,
        next_annotation_id: 0,
        selected_annotation: None,
        next_form_field_id: 0,
        selected_form_field: None,
        form_placement: None,
        form_field_drag: None,
        stamp_surfaces: Default::default(),
        placement: None,
        annotation_drag: None,
        drag_copy: Default::default(),
        content_editor: None,
        selected_image: None,
        image_drag: None,
        selected_text_block: None,
        selected_path: None,
        path_drag: None,
        content_selection: None,
        selection_gesture: None,
        rotation_drag: None,
        content_pointer: None,
        content_hover: None,
        content_hover_pointer: None,
        content_hover_turn: None,
        text_drag: None,
        physical_width: 800,
        physical_height: 600,
        scale_factor: 1,
        page_column: None,
        pages: Vec::new(),
        page_stack: Default::default(),
        resident: Default::default(),
        last_visible: None,
        search: None,
        next_search_id: 0,
        selection: None,
        active: Default::default(),
        next_render_id: 0,
        zoom: super::layout::Zoom::FitWidth,
        zoom_generation: 0,
        drawing_scale: 1.0,
        guides: Default::default(),
        active_tiles: Default::default(),
    }
}

/// An encrypted document opened the only way this shell can open one: with a
/// single password. A PDF's second password cannot be derived from the first,
/// so no full rewrite of such a document can reproduce its encryption — which
/// is what `Viewer::full_rewrite_refusal` exists to refuse.
///
/// Shared rather than copied, and the copies are what motivated the move:
/// `organize::tests` asserts that it turns a move and a delete down, `organize
/// ::tests::rotation` that it lets a quarter-turn through, and
/// `write::extract` that it stops an extraction before the dialog is built.
/// Three modules asking the same question deserve one answer to ask it with.
///
/// The string below is a **test fixture credential** — it names no real
/// document and unlocks nothing. CodeQL's `rust/hard-coded-cryptographic-value`
/// fires critical on it, as it does on every fixture password in this
/// repository; the established handling is to dismiss that alert as a false
/// positive with the comment "test fixture credential" rather than to
/// path-filter the query. Keeping the literal in one place keeps that to a
/// single ruling instead of one per test module.
/// A one-page session over `base` with a real save backing, so content
/// edits can be recorded through the core's queue policy and validated
/// against real bytes.
pub(crate) fn backed_session(base: lopdf::Document) -> DocumentSession {
    use pdf_document::{Orientation, Page, PageSize, Rotation};
    let mut session = model_session(Document::with_pages(vec![Page::base(
        PageId(0),
        0,
        PageSize::A4,
        Orientation::Portrait,
        Rotation::None,
    )]));
    session.save_backing = Some(crate::app::state::SaveBacking {
        base: pdf_manip::LopdfDocument::from_lopdf(base).into(),
        original_bytes: Vec::new().into(),
        password: None,
    });
    session
}

/// A session over a page of `lines` opened the way `document::open` opens a
/// file: the model read from the parse, and a backing holding the real bytes.
/// That is what lets the core checkpoint it (`content_edit::checkpoint`),
/// which [`backed_session`]'s empty bytes and hand-built page do not.
pub(crate) fn checkpointable_session(lines: &[&str]) -> DocumentSession {
    let mut fixture = gen_fixtures::build_multi_line_page_document(lines);
    let mut bytes = Vec::new();
    fixture.save_to(&mut bytes).expect("serialize the fixture");
    let (base, _) = pdf_manip::open_document_from_bytes(&bytes, None).expect("the fixture opens");
    let document = pdf_save::document_from_lopdf(&base, None).expect("the fixture reads");
    let mut session = model_session(document);
    session.save_backing = Some(crate::app::state::SaveBacking {
        base: base.into(),
        original_bytes: bytes.into(),
        password: None,
    });
    session
}

/// A session over [`gen_fixtures::content_edit::build_any_encoding_image_page_document`],
/// opened the way [`checkpointable_session`] opens its page of text.
pub(crate) fn any_encoding_session() -> DocumentSession {
    opened_session(gen_fixtures::content_edit::build_any_encoding_image_page_document())
}

/// A session over [`gen_fixtures::content_edit::build_image_page_document`]'s
/// one plain image, opened the way [`checkpointable_session`] opens its page
/// of text, so an edit of that image can checkpoint.
pub(crate) fn image_page_session() -> DocumentSession {
    opened_session(gen_fixtures::content_edit::build_image_page_document())
}

/// A session over [`gen_fixtures::content_edit::build_inline_image_page_document`]:
/// an inline (`BI … EI`) image painted before a control XObject.
pub(crate) fn inline_image_session() -> DocumentSession {
    opened_session(gen_fixtures::content_edit::build_inline_image_page_document())
}

/// A session over `fixture` opened the way `document::open` opens a file:
/// the model read from the parse, and a backing holding the real bytes.
pub(crate) fn opened_session(mut fixture: lopdf::Document) -> DocumentSession {
    let mut bytes = Vec::new();
    fixture.save_to(&mut bytes).expect("serialize the fixture");
    let (base, _) = pdf_manip::open_document_from_bytes(&bytes, None).expect("the fixture opens");
    let document = pdf_save::document_from_lopdf(&base, None).expect("the fixture reads");
    let mut session = model_session(document);
    session.save_backing = Some(crate::app::state::SaveBacking {
        base: base.into(),
        original_bytes: bytes.into(),
        password: None,
    });
    session
}

/// The text runs page 0 of `session` shows, its pending edits layered on —
/// what the canvas hit-tests and what a gesture hands back to `record`.
pub(crate) fn shown_runs(session: &DocumentSession) -> Vec<pdf_document::TextRun> {
    let document = session.document_model.as_ref().expect("a model");
    let backing = session.save_backing.as_ref().expect("a backing");
    pdf_save::read_pending_page_content_of(
        document,
        PageId(0),
        &backing.base,
        pdf_save::ImportedSources::none(),
    )
    .expect("the page reads")
    .text_runs
}

/// The images page 0 of `session` shows, its pending edits layered on.
pub(crate) fn shown_images(session: &DocumentSession) -> Vec<pdf_document::ImageItem> {
    let document = session.document_model.as_ref().expect("a model");
    let backing = session.save_backing.as_ref().expect("a backing");
    pdf_save::read_pending_page_content_of(
        document,
        PageId(0),
        &backing.base,
        pdf_save::ImportedSources::none(),
    )
    .expect("the page reads")
    .images
}

/// Rules a checkpoint out for `session` by adding an imported PDF to it —
/// one of the things `pdf_save::checkpoint::may_checkpoint` refuses on.
pub(crate) fn forbid_checkpoints(session: &mut DocumentSession) {
    let document = (*session.save_backing.as_ref().expect("a backing").base).clone();
    session
        .imported_sources
        .push(crate::app::state::ImportedSource {
            id: pdf_document::ImportedDocumentId(0),
            document,
            name: "imported.pdf".to_string(),
        });
}

/// The bytes `session` saves to.
pub(crate) fn saved_bytes(session: &DocumentSession) -> Vec<u8> {
    let backing = session.save_backing.as_ref().expect("a backing");
    pdf_save::save_document(pdf_save::SaveInput {
        document: session.document_model.as_ref().expect("a model"),
        base: &backing.base,
        original_bytes: Some(&backing.original_bytes),
        intent: pdf_save::SaveIntent::Default,
        signatures: pdf_save::SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    })
    .expect("the session saves")
}

/// The text runs page 0 holds once `session` is saved and the bytes reopened.
pub(crate) fn saved_runs(session: &DocumentSession) -> Vec<pdf_document::TextRun> {
    let bytes = saved_bytes(session);
    let (reopened, _) =
        pdf_manip::open_document_from_bytes(&bytes, None).expect("the save reopens");
    pdf_edit::read_page_content(reopened.as_lopdf(), PageId(0))
        .expect("the saved page reads")
        .text_runs
}

pub(crate) fn one_password_security() -> pdf_document::SecurityContext {
    pdf_document::SecurityContext {
        handler: pdf_document::SecurityHandler::Aes128,
        credential: pdf_document::Credential::User,
        credentials: pdf_document::EncryptionCredentials::user("only-the-user-password"),
        permissions: pdf_document::Permissions(0xFFFF_FFFC),
    }
}

/// The user password of [`unprintable_pdf`].
pub(crate) const UNPRINTABLE_USER_PASSWORD: &str = "user-print-pass";
/// The owner password of [`unprintable_pdf`].
pub(crate) const UNPRINTABLE_OWNER_PASSWORD: &str = "owner-print-pass";

/// A one-page blank PDF, RC4-128 encrypted, granting every permission **but**
/// printing: a user-password open must refuse to print it, an owner-password
/// open may.
pub(crate) fn unprintable_pdf() -> Vec<u8> {
    use lopdf::{EncryptionState, EncryptionVersion, Object, Permissions};
    use pdf_document::{Orientation, PageSize};

    let base = pdf_manip::create_blank_document(PageSize::A4, Orientation::Portrait);
    let base = pdf_manip::insert_blank_page(&base, 0, PageSize::A4, Orientation::Portrait)
        .expect("a blank page");
    let mut document = base.into_lopdf();
    // The keys derive from the file ID; a fixed one keeps the bytes stable.
    let file_id = Object::string_literal("linux-gtk-print-test");
    document.trailer.set("ID", vec![file_id.clone(), file_id]);
    let state = EncryptionState::try_from(EncryptionVersion::V2 {
        document: &document,
        owner_password: UNPRINTABLE_OWNER_PASSWORD,
        user_password: UNPRINTABLE_USER_PASSWORD,
        key_length: 128,
        permissions: Permissions::all() - Permissions::PRINTABLE,
    })
    .expect("an encryption state");
    document.encrypt(&state).expect("it encrypts");
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("it saves");
    bytes
}

/// An A4 page slot around `overlay`, drawn 1:1 and never
/// rendered — what a test that hit-tests a page or hangs an editor box on it
/// needs, without pdfium. Pair it with a session whose backing holds the
/// page's real bytes, so its content still parses.
pub(crate) fn page_slot(overlay: gtk::Overlay) -> super::state::PageSlot {
    super::state::PageSlot {
        overlay,
        picture: gtk::Picture::new(),
        highlights: gtk::DrawingArea::new(),
        characters: None,
        characters_requested: false,
        content: None,
        width_pt: 595.0,
        height_pt: 842.0,
        turn: std::cell::Cell::new(super::state::PageTurn::at_zero(
            pdf_render::PageRotation::None,
        )),
        state: super::state::PageState::Idle,
        target_dpi: 72,
        budget: super::layout::TileBudget {
            factor: 1.0,
            base_dpi: 72,
        },
        tiles: Default::default(),
        tile_dpi: 0,
        tile_generation: 0,
        tile_failed_dpi: 0,
    }
}

//! Integration tests (T-032..T-035, TDD): the full open -> edit -> save ->
//! reopen pipeline, exercising both writer strategies against real files —
//! including the incremental writer's happy path (not covered by
//! `strategy.rs`'s unit tests, which only exercise its rejection paths).

use pdf_document::{
    Annotation, AnnotationId, AnnotationKind, AuditActor, AuditEvent, Color, Command, Credential,
    EncryptionCredentials, PageId, Permissions, Rect, SecurityContext, SecurityHandler,
};
use pdf_save::{save_document, save_preview, SaveInput, SaveIntent, SignatureAcknowledgement};

fn fixture_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("fixtures")
        .join("encrypted")
        .join(name)
}

fn apply_command(document: &mut pdf_document::Document, command: Command) {
    let mut log = std::mem::take(&mut document.pending_edits);
    log.apply(document, command);
    document.pending_edits = log;
}

/// Bumped on every call: parallel test threads can read the same
/// `SystemTime` on Windows, so pid + nanos alone is not unique.
static TEMP_DIR_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn temp_pdf_path(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "pdf-save-roundtrip-{label}-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        TEMP_DIR_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("doc.pdf")
}

fn unencrypted_two_page_pdf() -> std::path::PathBuf {
    use lopdf::content::{Content, Operation};
    use lopdf::{dictionary, Object, Stream};

    let mut doc = lopdf::Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut kid_ids = Vec::new();
    for label in ["one", "two"] {
        let content = Content {
            operations: vec![Operation::new("Tj", vec![Object::string_literal(label)])],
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

    let path = temp_pdf_path("plain");
    doc.save(&path).unwrap();
    path
}

fn highlight(id: u64, page: u32) -> Annotation {
    Annotation {
        id: AnnotationId(id),
        page: PageId(page),
        kind: AnnotationKind::Highlight {
            comment: None,
            opacity: pdf_document::annotation::Opacity::OPAQUE,
            rect: Rect {
                x: 1.0,
                y: 2.0,
                width: 30.0,
                height: 10.0,
            },
            color: Color { r: 250, g: 0, b: 0 },
        },
    }
}

/// T-032's primary path, end to end: open a real (unencrypted) file, rotate
/// one page and add an annotation (both non-structural), save — must select
/// the incremental writer — then reopen and verify both changes landed
/// while the untouched page's content is byte-for-byte unchanged.
#[test]
fn incremental_save_happy_path_rotates_and_annotates_real_file() {
    let path = unencrypted_two_page_pdf();
    let original_bytes = std::fs::read(&path).unwrap();
    let (base, security) = pdf_manip::open_document(&path, None).unwrap();
    assert!(security.is_none());

    let mut document = pdf_save::document_from_lopdf(&base, security).unwrap();
    let page1 = document.pages[1].id;
    apply_command(
        &mut document,
        Command::RotatePage {
            page: page1,
            delta_degrees: 90,
        },
    );
    apply_command(&mut document, Command::AddAnnotation(highlight(1, page1.0)));

    let input = SaveInput {
        document: &document,
        base: &base,
        original_bytes: Some(&original_bytes),
        intent: SaveIntent::Default,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    };
    // Incremental append must be strictly larger than the original (bytes
    // were appended, not rewritten from scratch).
    let saved = save_document(input).expect("save should succeed");
    assert!(saved.len() > original_bytes.len());
    assert!(
        saved.starts_with(&original_bytes[..original_bytes.len().min(8)]),
        "incremental save must preserve the original file's leading bytes verbatim"
    );

    let reloaded = lopdf::Document::load_mem(&saved).expect("must reload");
    assert_eq!(reloaded.get_pages().len(), 2);

    let page2_id = *reloaded.get_pages().get(&2).unwrap();
    let rotate = reloaded
        .get_dictionary(page2_id)
        .unwrap()
        .get(b"Rotate")
        .and_then(|o| o.as_i64())
        .unwrap_or(0);
    assert_eq!(rotate, 90);

    let annots = reloaded
        .get_dictionary(page2_id)
        .unwrap()
        .get(b"Annots")
        .and_then(|o| o.as_array())
        .unwrap();
    assert_eq!(annots.len(), 1);

    // Page 1 (untouched) must still decode to its original content.
    let page1_id = *reloaded.get_pages().get(&1).unwrap();
    let content = reloaded.get_and_decode_page_content(page1_id).unwrap();
    let op = &content.operations[0];
    match &op.operands[0] {
        lopdf::Object::String(bytes, _) => assert_eq!(bytes, b"one"),
        other => panic!("unexpected operand: {other:?}"),
    }
}

/// T-171: a pending `SetDocumentInfo` must reach `/Info` even when nothing
/// else in the edit forces a full rewrite — decision 8's whole point is that
/// metadata alone must not force one. `unencrypted_two_page_pdf` has no
/// `/Info` dict at all, so this also exercises `apply_document_info`
/// creating one (and pointing the incremental writer's trailer at it) for
/// real, not just against a bare `lopdf::IncrementalDocument` in a unit test.
#[test]
fn incremental_save_writes_a_pending_document_info() {
    let path = unencrypted_two_page_pdf();
    let original_bytes = std::fs::read(&path).unwrap();
    let (base, security) = pdf_manip::open_document(&path, None).unwrap();
    assert!(base.as_lopdf().trailer.get(b"Info").is_err());

    let mut document = pdf_save::document_from_lopdf(&base, security).unwrap();
    apply_command(
        &mut document,
        Command::SetDocumentInfo {
            before: pdf_document::DocumentInfo::default(),
            after: pdf_document::DocumentInfo {
                title: Some("Contrato".to_string()),
                ..pdf_document::DocumentInfo::default()
            },
        },
    );

    let input = SaveInput {
        document: &document,
        base: &base,
        original_bytes: Some(&original_bytes),
        intent: SaveIntent::Default,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    };
    let saved = save_document(input).expect("save should succeed");
    assert!(
        saved.starts_with(&original_bytes[..original_bytes.len().min(8)]),
        "a metadata-only edit must still select the incremental writer"
    );

    let reloaded = lopdf::Document::load_mem(&saved).expect("must reload");
    let info_id = reloaded
        .trailer
        .get(b"Info")
        .expect("save must have created an /Info entry")
        .as_reference()
        .unwrap();
    let title = reloaded
        .get_dictionary(info_id)
        .unwrap()
        .get(b"Title")
        .unwrap()
        .as_str()
        .unwrap();
    assert_eq!(title, b"Contrato");
}

/// The other half of decision 8: a save with no pending `SetDocumentInfo`
/// must leave `/Info` exactly as absent as it started — the incremental
/// writer gaining metadata support must not mean it starts inventing one.
#[test]
fn incremental_save_without_a_pending_document_info_creates_no_info_dict() {
    let path = unencrypted_two_page_pdf();
    let original_bytes = std::fs::read(&path).unwrap();
    let (base, security) = pdf_manip::open_document(&path, None).unwrap();

    let mut document = pdf_save::document_from_lopdf(&base, security).unwrap();
    let page1 = document.pages[1].id;
    apply_command(
        &mut document,
        Command::RotatePage {
            page: page1,
            delta_degrees: 90,
        },
    );

    let input = SaveInput {
        document: &document,
        base: &base,
        original_bytes: Some(&original_bytes),
        intent: SaveIntent::Default,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    };
    let saved = save_document(input).expect("save should succeed");

    let reloaded = lopdf::Document::load_mem(&saved).expect("must reload");
    assert!(
        reloaded.trailer.get(b"Info").is_err(),
        "no pending SetDocumentInfo means /Info stays exactly as absent as before"
    );
}

/// T-034: default save behavior on an encrypted document re-encrypts with
/// the same handler/credentials — the incremental writer gets this for free
/// via lopdf's `encryption_state` propagation once opened via
/// `load_with_options`, which `pdf_manip::open_document` already does.
#[test]
fn incremental_save_on_encrypted_document_reencrypts_with_same_credential() {
    let path = fixture_path("aes_128_user_and_owner.pdf");
    let original_bytes = std::fs::read(&path).unwrap();
    let (base, security) = pdf_manip::open_document(&path, Some("user-aes-pass")).unwrap();
    let security = security.expect("fixture is encrypted");

    let mut document = pdf_save::document_from_lopdf(&base, Some(security)).unwrap();
    let page0 = document.pages[0].id;
    apply_command(&mut document, Command::AddAnnotation(highlight(1, page0.0)));

    let input = SaveInput {
        document: &document,
        base: &base,
        original_bytes: Some(&original_bytes),
        intent: SaveIntent::Default,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    };
    let saved = save_document(input).expect("save should succeed");

    // Per the lopdf gotcha documented in `pdf_manip::open`: `load_mem()`
    // without a password on an encrypted PDF, followed by `.decrypt()`, is a
    // silent no-op (the raw objects are never populated) — must load with
    // the password from the start via `load_mem_with_password`.
    let reloaded = lopdf::Document::load_mem_with_options(
        &saved,
        lopdf::LoadOptions::with_password("user-aes-pass"),
    )
    .expect("must reload and decrypt with the original credential");
    assert!(
        reloaded.was_encrypted(),
        "default save must remain encrypted"
    );
    assert_eq!(reloaded.get_pages().len(), 1);
}

/// T-033: an `InsertPage` command is a structural change — `save_document`
/// must select the full-rewrite writer, producing a valid PDF with the new
/// page count even though the source came from a real previously-saved file.
#[test]
fn structural_edit_forces_full_rewrite_against_a_real_file() {
    let path = unencrypted_two_page_pdf();
    let original_bytes = std::fs::read(&path).unwrap();
    let (base, security) = pdf_manip::open_document(&path, None).unwrap();

    let mut document = pdf_save::document_from_lopdf(&base, security).unwrap();
    let insert = Command::insert_blank_page(
        &mut document,
        1,
        pdf_document::PageSize::A4,
        pdf_document::Orientation::Portrait,
    )
    .expect("a two-page document has ids to spare");
    apply_command(&mut document, insert);

    let input = SaveInput {
        document: &document,
        base: &base,
        original_bytes: Some(&original_bytes),
        intent: SaveIntent::Default,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    };
    let saved = save_document(input).expect("save should succeed");
    let reloaded = lopdf::Document::load_mem(&saved).expect("must reload");
    assert_eq!(reloaded.get_pages().len(), 3);
}

#[test]
fn encrypted_full_rewrite_preserves_distinct_user_and_owner_passwords() {
    let path = fixture_path("aes_128_user_and_owner.pdf");
    let original_bytes = std::fs::read(&path).unwrap();
    let (base, security) =
        pdf_manip::open_document_with_passwords(&path, "user-aes-pass", "owner-aes-pass").unwrap();

    let mut document = pdf_save::document_from_lopdf(&base, security).unwrap();
    let insert = Command::insert_blank_page(
        &mut document,
        1,
        pdf_document::PageSize::A4,
        pdf_document::Orientation::Portrait,
    )
    .expect("a two-page document has ids to spare");
    apply_command(&mut document, insert);

    let saved = save_document(SaveInput {
        document: &document,
        base: &base,
        original_bytes: Some(&original_bytes),
        intent: SaveIntent::Default,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    })
    .expect("full rewrite should preserve encryption with both passwords");

    for password in ["user-aes-pass", "owner-aes-pass"] {
        let reloaded = lopdf::Document::load_mem_with_options(
            &saved,
            lopdf::LoadOptions::with_password(password),
        )
        .expect("rewritten PDF must accept each original password");
        assert_eq!(reloaded.get_pages().len(), 2);
    }
}

/// Checklist §5 item 6 (`docs/batch-pdf-assembly.md`): the destination's
/// encryption policy survives a save that reassembles its pages.
///
/// Its sibling above pins that both passwords still open the result — which
/// is the credential half. The policy is the other half: the same security
/// handler and the same `/P` bitmask. A rewrite that quietly re-encrypted
/// with a different handler, or with permissions widened to "everything the
/// writer felt like", would pass that test and still hand the user a
/// document whose restrictions no longer say what its author wrote.
#[test]
fn encrypted_full_rewrite_preserves_the_documents_encryption_policy() {
    let path = fixture_path("aes_128_user_and_owner.pdf");
    let original_bytes = std::fs::read(&path).unwrap();
    let (base, security) =
        pdf_manip::open_document_with_passwords(&path, "user-aes-pass", "owner-aes-pass").unwrap();
    let before = security.clone().expect("fixture is encrypted");

    let mut document = pdf_save::document_from_lopdf(&base, security).unwrap();
    // A page move, not an insertion: reordering is the assembly operation
    // this batch adds, and it takes the same full-rewrite path.
    apply_command(&mut document, Command::MovePage { from: 0, to: 1 });

    let saved = save_document(SaveInput {
        document: &document,
        base: &base,
        original_bytes: Some(&original_bytes),
        intent: SaveIntent::Default,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    })
    .expect("full rewrite should preserve encryption with both passwords");

    let after = pdf_manip::read_security_context_from_bytes(&saved, Some("user-aes-pass"))
        .expect("the rewritten PDF must still be readable as an encrypted document")
        .expect("the rewritten PDF must still be encrypted");

    assert_eq!(after.handler, before.handler);
    assert_eq!(after.permissions, before.permissions);
}

/// T-035: explicit strip-protection removes encryption on save and MUST NOT
/// touch `EditLog` (spec "Strip is not undoable") — the caller records the
/// consent event to the audit log itself, independent of pdf-save.
///
/// The caller keeps its `Document` across the save (as a real shell would)
/// and the test asserts on that retained state after the full strip flow:
/// the log holds exactly the pre-strip edits (length AND content), so the
/// only thing undo can ever revert is the rotation — never the strip.
#[test]
fn explicit_strip_protection_removes_encryption_and_bypasses_edit_log() {
    let path = fixture_path("rc4_128_user_and_owner.pdf");
    let original_bytes = std::fs::read(&path).unwrap();
    let (base, security) = pdf_manip::open_document(&path, Some("owner-rc4-pass")).unwrap();
    let security = security.expect("fixture is encrypted");

    let mut document = pdf_save::document_from_lopdf(&base, Some(security)).unwrap();

    // One real undoable edit before the strip, so the EditLog comparison has
    // content to protect (an empty-vs-empty check would be vacuous).
    let page0 = document.pages[0].id;
    apply_command(
        &mut document,
        Command::RotatePage {
            page: page0,
            delta_degrees: 90,
        },
    );
    let edits_before = document.pending_edits.entries().to_vec();
    assert_eq!(edits_before.len(), 1);

    document
        .audit_log
        .record(AuditEvent::StripProtectionConsent, AuditActor::User);

    // No clone needed to keep inspecting `document` after the save — the
    // input only borrows it.
    let input = SaveInput {
        document: &document,
        base: &base,
        original_bytes: Some(&original_bytes),
        intent: SaveIntent::StripProtection,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    };
    let saved = save_document(input).expect("save should succeed");

    // The strip flow left the caller's EditLog identical — length and content.
    assert_eq!(
        document.pending_edits.entries(),
        edits_before.as_slice(),
        "strip-protection must never append to (or alter) the EditLog"
    );
    assert!(
        matches!(
            document.pending_edits.entries(),
            [Command::RotatePage { .. }]
        ),
        "the only undoable entry must be the rotation, not the strip"
    );
    // ...while the audit log DID record the consent event.
    assert!(
        document
            .audit_log
            .entries()
            .iter()
            .any(|entry| entry.event == AuditEvent::StripProtectionConsent),
        "audit log must hold the strip-consent event"
    );

    let reloaded = lopdf::Document::load_mem(&saved).expect("must reload");
    assert!(
        !reloaded.is_encrypted(),
        "strip-protection must remove encryption"
    );
    assert_eq!(reloaded.get_pages().len(), 1);

    // The rotation landed in the stripped output — proving the save consumed
    // exactly the document state asserted on above.
    let page_id = *reloaded.get_pages().get(&1).unwrap();
    let rotate = reloaded
        .get_dictionary(page_id)
        .unwrap()
        .get(b"Rotate")
        .and_then(|o| o.as_i64())
        .unwrap_or(0);
    assert_eq!(rotate, 90);
}

/// A two-page unsigned file with a signature dictionary added, saved to disk.
/// Enough for `pdf_manip::document_has_signatures` — which is what decides
/// whether a save is worth warning about — without needing a real CMS blob.
fn signed_two_page_pdf() -> std::path::PathBuf {
    use lopdf::dictionary;

    let source = unencrypted_two_page_pdf();
    let mut doc = lopdf::Document::load(&source).unwrap();
    doc.add_object(dictionary! { "Type" => "Sig", "Filter" => "Adobe.PPKLite" });
    let path = temp_pdf_path("signed-two-page");
    doc.save(&path).unwrap();
    path
}

/// Checklist §5 items 8 and 9 (`docs/batch-pdf-assembly.md`), for the
/// operation this batch adds: **reordering pages** breaks a signature exactly
/// as a content edit does, and the save says so instead of doing it quietly.
///
/// The existing coverage all went through content edits. Reordering reaches
/// the same full-rewrite writer by a different route
/// (`has_structural_page_changes` rather than `has_content_edits`), so a
/// narrowing of either condition would go unnoticed without this.
#[test]
fn reordering_a_signed_document_warns_and_refuses_an_unacknowledged_save() {
    let path = signed_two_page_pdf();
    let original_bytes = std::fs::read(&path).unwrap();
    let (base, security) = pdf_manip::open_document(&path, None).unwrap();

    let mut document = pdf_save::document_from_lopdf(&base, security).unwrap();
    apply_command(&mut document, Command::MovePage { from: 0, to: 1 });

    let input = || SaveInput {
        document: &document,
        base: &base,
        original_bytes: Some(&original_bytes),
        intent: SaveIntent::Default,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    };

    assert!(
        pdf_save::will_invalidate_signatures(input()).expect("the query should succeed"),
        "a reorder rewrites the file, which breaks the signature it carries"
    );
    assert!(
        matches!(
            save_document(input()),
            Err(pdf_save::SaveError::SignaturesWouldBeInvalidated)
        ),
        "the save must ask before breaking a signature, not after"
    );
}

/// The same reorder, once the caller says the user has been told. The
/// acknowledgement is the only thing that changes; the work is identical.
#[test]
fn an_acknowledged_reorder_of_a_signed_document_saves() {
    let path = signed_two_page_pdf();
    let original_bytes = std::fs::read(&path).unwrap();
    let (base, security) = pdf_manip::open_document(&path, None).unwrap();

    let mut document = pdf_save::document_from_lopdf(&base, security).unwrap();
    apply_command(&mut document, Command::MovePage { from: 0, to: 1 });

    let saved = save_document(SaveInput {
        document: &document,
        base: &base,
        original_bytes: Some(&original_bytes),
        intent: SaveIntent::Default,
        signatures: SignatureAcknowledgement::ProceedAndInvalidate,
        imported_sources: pdf_save::ImportedSources::none(),
    })
    .expect("an acknowledged save proceeds");

    let reloaded = lopdf::Document::load_mem(&saved).expect("must reload");
    assert_eq!(reloaded.get_pages().len(), 2);
}

/// The regression this pair of assertions exists for: before `RemovePage`
/// carried the page's annotations with it, highlighting a page and then
/// deleting that page left the annotation naming a `PageId` the saved
/// document no longer held. `attach_annotations` refuses that outright, so
/// the *whole document* became unsaveable — every Ctrl+S and every preview
/// refresh failed with `InvalidSaveRequest` until the user undid the delete.
#[test]
fn deleting_an_annotated_page_leaves_the_document_saveable() {
    let path = unencrypted_two_page_pdf();
    let original_bytes = std::fs::read(&path).unwrap();
    let (base, security) = pdf_manip::open_document(&path, None).unwrap();

    let mut document = pdf_save::document_from_lopdf(&base, security).unwrap();
    let page1 = document.pages[1].id;
    apply_command(&mut document, Command::AddAnnotation(highlight(1, page1.0)));

    let removal = Command::remove_page(&document, 1).expect("page 1 exists");
    apply_command(&mut document, removal);
    assert!(
        document.annotations.is_empty(),
        "the annotation must leave with the page it was drawn on"
    );

    let saved = save_document(SaveInput {
        document: &document,
        base: &base,
        original_bytes: Some(&original_bytes),
        intent: SaveIntent::Default,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    })
    .expect("a document whose annotated page was deleted must still save");

    let reloaded = lopdf::Document::load_mem(&saved).expect("must reload");
    assert_eq!(reloaded.get_pages().len(), 1);
}

/// The other half of the contract: undoing that delete must put the
/// annotation back, so the page the user gets back is the page they lost.
#[test]
fn undoing_the_delete_brings_the_annotation_back_and_still_saves() {
    let path = unencrypted_two_page_pdf();
    let original_bytes = std::fs::read(&path).unwrap();
    let (base, security) = pdf_manip::open_document(&path, None).unwrap();

    let mut document = pdf_save::document_from_lopdf(&base, security).unwrap();
    let page1 = document.pages[1].id;
    apply_command(&mut document, Command::AddAnnotation(highlight(1, page1.0)));

    let removal = Command::remove_page(&document, 1).expect("page 1 exists");
    apply_command(&mut document, removal);

    let mut log = std::mem::take(&mut document.pending_edits);
    log.undo(&mut document);
    document.pending_edits = log;

    assert_eq!(document.pages.len(), 2);
    assert_eq!(
        document
            .annotations
            .iter()
            .map(|a| a.id)
            .collect::<Vec<_>>(),
        vec![AnnotationId(1)]
    );

    let saved = save_document(SaveInput {
        document: &document,
        base: &base,
        original_bytes: Some(&original_bytes),
        intent: SaveIntent::Default,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    })
    .expect("save should succeed");
    let reloaded = lopdf::Document::load_mem(&saved).expect("must reload");
    assert_eq!(reloaded.get_pages().len(), 2);
}

/// `save_preview`'s incremental half. Undoing a page operation can leave a
/// model with no structural change at all, and the shell still refreshes its
/// preview afterwards — so this writer has to honour the same layer rule the
/// full rewrite does, or the annotation the overlay is painting gets appended
/// underneath it.
#[test]
fn preview_save_leaves_the_annotation_layer_out_of_an_incremental_append() {
    let path = unencrypted_two_page_pdf();
    let original_bytes = std::fs::read(&path).unwrap();
    let (base, security) = pdf_manip::open_document(&path, None).unwrap();

    let mut document = pdf_save::document_from_lopdf(&base, security).unwrap();
    let page1 = document.pages[1].id;
    apply_command(
        &mut document,
        Command::RotatePage {
            page: page1,
            delta_degrees: 90,
        },
    );
    apply_command(&mut document, Command::AddAnnotation(highlight(1, page1.0)));

    let input = SaveInput {
        document: &document,
        base: &base,
        original_bytes: Some(&original_bytes),
        intent: SaveIntent::Default,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    };
    let preview = save_preview(input).expect("preview should succeed");

    let reopened = lopdf::Document::load_mem(&preview).expect("preview must reload");
    let page_object = *reopened.get_pages().get(&2).unwrap();
    let page = reopened.get_dictionary(page_object).unwrap();

    assert_eq!(
        page.get(b"Rotate").unwrap().as_i64().unwrap(),
        90,
        "the rotation this refresh exists to show must still land"
    );
    assert!(
        page.get(b"Annots").is_err(),
        "the model annotation must not be appended: the overlay is already drawing it"
    );

    // The same input through the real save still writes it — the difference
    // is the entry point, not the document.
    let saved = save_document(input).expect("save should succeed");
    let reopened = lopdf::Document::load_mem(&saved).expect("save must reload");
    let page_object = *reopened.get_pages().get(&2).unwrap();
    assert_eq!(
        reopened
            .get_dictionary(page_object)
            .unwrap()
            .get(b"Annots")
            .and_then(|object| object.as_array())
            .unwrap()
            .len(),
        1
    );
}

// ---------------------------------------------------------------------------
// Protect: applying protection a document never had.
// ---------------------------------------------------------------------------

/// The protection a user asks for from the shell's Protect dialog: AES-128,
/// both password roles supplied, every permission bit left set.
///
/// `credential` is `Owner` because that is what the person applying
/// protection holds — they chose both passwords, so they are not merely a
/// reader of the result.
fn requested_protection(open_password: &str, permissions_password: &str) -> SecurityContext {
    SecurityContext {
        handler: SecurityHandler::Aes128,
        credential: Credential::Owner,
        credentials: EncryptionCredentials::both(open_password, permissions_password),
        permissions: Permissions(0xFFFF_FFFC),
    }
}

fn write_temp(label: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = temp_pdf_path(label);
    std::fs::write(&path, bytes).unwrap();
    path
}

/// Protect, the happy path: a document that was never encrypted gets a
/// security context it did not have, and the saved bytes actually carry it.
///
/// This needs its own intent rather than riding on `Default`. `Default` means
/// "reproduce the protection this file already had", and its natural writer
/// for an edit-free save is the incremental one — which cannot encrypt
/// anything, because it re-encrypts appended objects from the *base*
/// document's encryption state and an unprotected base has none.
#[test]
fn apply_protection_encrypts_a_previously_unprotected_document() {
    let path = unencrypted_two_page_pdf();
    let original_bytes = std::fs::read(&path).unwrap();
    let (base, security) = pdf_manip::open_document(&path, None).unwrap();
    assert!(security.is_none(), "fixture must start unprotected");

    let mut document = pdf_save::document_from_lopdf(&base, None).unwrap();
    document.security = Some(requested_protection("open-pw", "perms-pw"));

    let saved = save_document(SaveInput {
        document: &document,
        base: &base,
        original_bytes: Some(&original_bytes),
        intent: SaveIntent::ApplyProtection,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    })
    .expect("applying protection should succeed");

    let after = pdf_manip::read_security_context_from_bytes(&saved, Some("open-pw"))
        .expect("the protected PDF must be readable with its open password")
        .expect("the saved PDF must be encrypted");
    assert_eq!(after.handler, SecurityHandler::Aes128);

    // The real proof: without a password the file no longer opens at all.
    let saved_path = write_temp("protected", &saved);
    assert!(
        matches!(
            pdf_manip::open_document(&saved_path, None),
            Err(pdf_manip::ManipError::PasswordRequired)
        ),
        "a protected document must not open without its password"
    );
}

/// The two password roles stay two roles. A single-field Protect dialog would
/// have to assign one password to both, which is precisely the silent
/// security-policy change `RewriteBlocker::IncompleteCredentials` exists to
/// refuse — so the dialog collects both, and this asserts they survive the
/// save as *different* credentials rather than one string written twice.
#[test]
fn apply_protection_keeps_the_open_and_permissions_passwords_distinct() {
    let path = unencrypted_two_page_pdf();
    let original_bytes = std::fs::read(&path).unwrap();
    let (base, _) = pdf_manip::open_document(&path, None).unwrap();

    let mut document = pdf_save::document_from_lopdf(&base, None).unwrap();
    document.security = Some(requested_protection("open-pw", "perms-pw"));

    let saved = save_document(SaveInput {
        document: &document,
        base: &base,
        original_bytes: Some(&original_bytes),
        intent: SaveIntent::ApplyProtection,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    })
    .expect("applying protection should succeed");

    let as_user = pdf_manip::read_security_context_from_bytes(&saved, Some("open-pw"))
        .unwrap()
        .expect("encrypted");
    let as_owner = pdf_manip::read_security_context_from_bytes(&saved, Some("perms-pw"))
        .unwrap()
        .expect("encrypted");

    assert_eq!(as_user.credential, Credential::User);
    assert_eq!(as_owner.credential, Credential::Owner);
}

/// The hole this change closes, pinned as a regression test.
///
/// Before `ApplyProtection` existed, the obvious way to protect a document
/// was to put a `SecurityContext` on the model and save. With no structural
/// or content edit in the log that save took the incremental path, which
/// re-encrypts from the base document's encryption state — and the base had
/// none. The user was told "protected"; the bytes on disk were plaintext.
///
/// A save that would drop a declared context on the floor is now refused. The
/// point is not the error type, it is that the plaintext write is unreachable.
#[test]
fn a_newly_declared_security_context_is_never_written_as_plaintext() {
    let path = unencrypted_two_page_pdf();
    let original_bytes = std::fs::read(&path).unwrap();
    let (base, _) = pdf_manip::open_document(&path, None).unwrap();

    let mut document = pdf_save::document_from_lopdf(&base, None).unwrap();
    document.security = Some(requested_protection("open-pw", "perms-pw"));

    let result = save_document(SaveInput {
        document: &document,
        base: &base,
        original_bytes: Some(&original_bytes),
        // The mistake: protection declared on the model, but the save never
        // says so.
        intent: SaveIntent::Default,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    });

    assert!(
        matches!(result, Err(pdf_save::SaveError::InvalidSaveRequest(_))),
        "a security context the base file does not carry must never be silently dropped, \
         got: {result:?}"
    );
}

/// The mirror of the case above: the intent says protect, but nothing says
/// with what. Refused rather than writing an unprotected file that the caller
/// believes is protected.
#[test]
fn apply_protection_without_a_security_context_is_refused() {
    let path = unencrypted_two_page_pdf();
    let original_bytes = std::fs::read(&path).unwrap();
    let (base, _) = pdf_manip::open_document(&path, None).unwrap();

    let document = pdf_save::document_from_lopdf(&base, None).unwrap();
    assert!(document.security.is_none());

    let result = save_document(SaveInput {
        document: &document,
        base: &base,
        original_bytes: Some(&original_bytes),
        intent: SaveIntent::ApplyProtection,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    });

    assert!(
        matches!(result, Err(pdf_save::SaveError::InvalidSaveRequest(_))),
        "ApplyProtection with no SecurityContext must be refused, got: {result:?}"
    );
}

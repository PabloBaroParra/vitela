//! Content the user deleted or replaced must not survive inside the saved
//! file.
//!
//! A page-content edit routes the save through the full-rewrite writer,
//! which rewrites the edited page's content stream. Before this suite the
//! stream it replaced stayed in the object table — unreferenced, invisible
//! to every viewer, and still readable by anyone who opened the file in a
//! text editor. Only a compressed save, whose prune sweeps what the trailer
//! cannot reach, used to drop it.
//!
//! Each test looks for the old bytes twice: in the raw file, and in every
//! stream of the reloaded document after decoding, so a leftover that a
//! Flate filter hides from a byte search is still caught.

use pdf_document::{Command, Document, PageId};
use pdf_save::{save_document, SaveInput, SaveIntent, SignatureAcknowledgement};

static TEMP_DIR_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn temp_pdf_path(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "pdf-save-deleted-{label}-{}-{}-{}",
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

struct Opened {
    document: Document,
    base: pdf_manip::LopdfDocument,
    original_bytes: Vec<u8>,
}

fn open_fixture(mut fixture: lopdf::Document, label: &str) -> Opened {
    let path = temp_pdf_path(label);
    fixture.save(&path).expect("write fixture");
    let original_bytes = std::fs::read(&path).expect("read fixture");
    let (base, security) = pdf_manip::open_document(&path, None).expect("open fixture");
    let document = pdf_save::document_from_lopdf(&base, security).expect("convert fixture");
    Opened {
        document,
        base,
        original_bytes,
    }
}

fn apply_command(document: &mut Document, command: Command) {
    let mut log = std::mem::take(&mut document.pending_edits);
    log.apply(document, command);
    document.pending_edits = log;
}

fn save(opened: &Opened) -> Vec<u8> {
    save_document(SaveInput {
        document: &opened.document,
        base: &opened.base,
        original_bytes: Some(&opened.original_bytes),
        intent: SaveIntent::Default,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    })
    .expect("save should succeed")
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// Fails if `needle` is anywhere in `saved`: in its raw bytes, or in the
/// decoded content of any stream object it carries.
fn assert_absent(saved: &[u8], needle: &[u8], what: &str) {
    assert!(
        !contains(saved, needle),
        "{what} is still in the raw bytes of the saved file"
    );
    let reloaded = lopdf::Document::load_mem(saved).expect("output must reload");
    for (id, object) in &reloaded.objects {
        if let lopdf::Object::Stream(stream) = object {
            let decoded = stream
                .decompressed_content()
                .unwrap_or_else(|_| stream.content.clone());
            assert!(
                !contains(&decoded, needle),
                "{what} is still in stream object {id:?} of the saved file"
            );
        }
    }
}

fn page_texts(saved: &[u8]) -> Vec<String> {
    let reloaded = lopdf::Document::load_mem(saved).expect("output must reload");
    pdf_edit::read_page_content(&reloaded, PageId(0))
        .expect("readable page")
        .text_runs
        .into_iter()
        .map(|run| run.text)
        .collect()
}

#[test]
fn a_removed_text_run_is_not_left_in_the_saved_file() {
    let mut opened = open_fixture(
        gen_fixtures::build_multi_line_page_document(&["kept line", "SECRET-REMOVED-RUN"]),
        "remove-run",
    );
    assert!(contains(&opened.original_bytes, b"SECRET-REMOVED-RUN"));
    let runs = pdf_save::read_page_content(&opened.base, PageId(0))
        .expect("readable page")
        .text_runs;
    apply_command(
        &mut opened.document,
        Command::RemoveTextRun(runs[1].clone()),
    );

    let saved = save(&opened);

    assert_absent(&saved, b"SECRET-REMOVED-RUN", "the removed run");
    assert_eq!(page_texts(&saved), vec!["kept line".to_string()]);
}

#[test]
fn a_retyped_text_run_does_not_keep_its_old_text_in_the_saved_file() {
    let mut opened = open_fixture(
        gen_fixtures::build_multi_line_page_document(&["SECRET-OLD-TEXT", "kept line"]),
        "retype-run",
    );
    let run = pdf_save::read_page_content(&opened.base, PageId(0))
        .expect("readable page")
        .text_runs
        .remove(0);
    apply_command(
        &mut opened.document,
        Command::ReplaceTextRunContent {
            item: run,
            after: "new text".to_string(),
        },
    );

    let saved = save(&opened);

    assert_absent(&saved, b"SECRET-OLD-TEXT", "the retyped run's old text");
    assert_eq!(
        page_texts(&saved),
        vec!["new text".to_string(), "kept line".to_string()]
    );
}

#[test]
fn a_replaced_image_does_not_keep_its_old_samples_in_the_saved_file() {
    let mut opened = open_fixture(
        gen_fixtures::content_edit::build_roundtrip_image_page_document(),
        "replace-image",
    );
    let target_samples = gen_fixtures::content_edit::target_image_pixels();
    let control_samples = gen_fixtures::content_edit::control_image_pixels();
    let images = pdf_save::read_page_content(&opened.base, PageId(0))
        .expect("readable page")
        .images;
    apply_command(
        &mut opened.document,
        Command::ReplaceImageSource {
            item: images[0].clone(),
            after: gen_fixtures::content_edit::replacement_image_png_bytes(),
        },
    );

    let saved = save(&opened);

    assert_absent(&saved, &target_samples, "the replaced image's samples");
    let reloaded = lopdf::Document::load_mem(&saved).expect("output must reload");
    assert!(
        reloaded.objects.values().any(|object| matches!(
            object,
            lopdf::Object::Stream(stream)
                if stream.decompressed_content().ok().as_deref() == Some(&control_samples[..])
        )),
        "the untouched control image is still in the file"
    );
    let after = pdf_edit::read_page_content(&reloaded, PageId(0)).expect("readable page");
    assert_eq!(after.images.len(), 2, "both images still paint");
}

/// The sweep runs before the writer re-encrypts, so it must keep what an
/// encrypted rewrite needs and still drop the old stream. Searched after
/// decryption: in the raw file the old text would be ciphertext either way.
#[test]
fn an_encrypted_document_drops_the_removed_run_and_reopens_with_both_passwords() {
    const USER: &str = "deleted-user-pass";
    const OWNER: &str = "deleted-owner-pass";
    let mut fixture =
        gen_fixtures::build_multi_line_page_document(&["kept line", "SECRET-ENCRYPTED-RUN"]);
    // The standard security handler derives its key from the file /ID.
    let file_id = lopdf::Object::string_literal("deleted-content-id");
    fixture.trailer.set("ID", vec![file_id.clone(), file_id]);
    gen_fixtures::encrypt_with_spec(
        &mut fixture,
        &gen_fixtures::FixtureSpec {
            file_name: "deleted.pdf",
            algorithm: gen_fixtures::Algorithm::Aes128,
            user_password: USER,
            owner_password: OWNER,
        },
    )
    .expect("encrypt fixture");
    let path = temp_pdf_path("encrypted");
    fixture.save(&path).expect("write fixture");
    let original_bytes = std::fs::read(&path).expect("read fixture");
    let (base, security) =
        pdf_manip::open_document_with_passwords(&path, USER, OWNER).expect("open fixture");
    let mut opened = Opened {
        document: pdf_save::document_from_lopdf(&base, security).expect("convert fixture"),
        base,
        original_bytes,
    };
    let runs = pdf_save::read_page_content(&opened.base, PageId(0))
        .expect("readable page")
        .text_runs;
    apply_command(
        &mut opened.document,
        Command::RemoveTextRun(runs[1].clone()),
    );

    let saved = save(&opened);

    for password in [USER, OWNER] {
        let reloaded = lopdf::Document::load_mem_with_options(
            &saved,
            lopdf::LoadOptions::with_password(password),
        )
        .expect("the rewrite accepts each original password");
        assert!(
            reloaded.encryption_state.is_some(),
            "the rewrite is still encrypted"
        );
        for (id, object) in &reloaded.objects {
            if let lopdf::Object::Stream(stream) = object {
                let decoded = stream
                    .decompressed_content()
                    .unwrap_or_else(|_| stream.content.clone());
                assert!(
                    !contains(&decoded, b"SECRET-ENCRYPTED-RUN"),
                    "the removed run is still in stream object {id:?}"
                );
            }
        }
        let texts: Vec<String> = pdf_edit::read_page_content(&reloaded, PageId(0))
            .expect("readable page")
            .text_runs
            .into_iter()
            .map(|run| run.text)
            .collect();
        assert_eq!(texts, vec!["kept line".to_string()]);
    }
}

//! Comment threads survive a save (comments panel spec §8): what a session
//! builds — authors, dates, names, locks, replies, review states — reads
//! back from the written file as the same threads, with every optional key
//! still absent when it was never set. And a file shaped the way Acrobat
//! writes "highlight + comment, reply, resolved" opens as one resolved
//! thread.

use lopdf::{dictionary, Object};
use pdf_document::{
    Color, Command, CommentMeta, Document, EditLog, PageId, PdfDate, PdfDateOffset, Rect,
    ReviewStatus,
};
use pdf_manip::LopdfDocument;
use pdf_save::{
    comment_threads, save_document, CommentThread, ImportedSourceRegistry, SaveInput, SaveIntent,
    SignatureAcknowledgement,
};

fn one_page_pdf() -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(page_id)],
            "Count" => 1,
        }),
    );
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

fn open(bytes: &[u8]) -> (LopdfDocument, Document) {
    let base = LopdfDocument::from_lopdf(lopdf::Document::load_mem(bytes).expect("parse"));
    let document = pdf_save::document_from_lopdf(&base, None).expect("model");
    (base, document)
}

fn threads(base: &LopdfDocument, document: &Document) -> Vec<CommentThread> {
    comment_threads(document, base, &ImportedSourceRegistry::new())
}

fn date(day: u8, hour: u8) -> PdfDate {
    PdfDate {
        year: 2026,
        month: 12,
        day,
        hour,
        minute: 7,
        second: 0,
        offset: PdfDateOffset::Plus {
            hours: 1,
            minutes: 0,
        },
    }
}

fn rect(x: f64) -> Rect {
    Rect {
        x,
        y: 600.0,
        width: 120.0,
        height: 16.0,
    }
}

/// Clears the ids: the reopened file's comments are lifted under ids of
/// their own (`AnnotationIdCursor` order is not `/Annots` order). And the
/// file's date string, which a session's own comments have none of.
fn without_ids(mut threads: Vec<CommentThread>) -> Vec<CommentThread> {
    for thread in &mut threads {
        thread.root.annotation = None;
        thread.root.file_date = None;
        for reply in &mut thread.replies {
            reply.annotation = None;
            reply.file_date = None;
        }
        if let Some(state) = &mut thread.state {
            state.annotation = None;
        }
    }
    threads
}

/// A thread root's subtype and colour.
type Kind = (String, Option<(u8, u8, u8)>);

/// Each thread root's subtype and colour.
fn kinds(threads: &[CommentThread]) -> Vec<Kind> {
    threads
        .iter()
        .map(|thread| {
            let root = &thread.root;
            (root.subtype.clone(), root.color.map(|c| (c.r, c.g, c.b)))
        })
        .collect()
}

/// A session with two threads on page 0:
/// - a signed, dated, named, locked note with an anonymous reply, resolved;
/// - a highlight comment with only a date, a signed reply, resolved then
///   reopened.
fn session(page: PageId) -> Vec<Command> {
    let mut ids = pdf_annotate::AnnotationIdCursor::new();
    let mut document = Document::with_pages(vec![pdf_document::Page::blank(
        page,
        pdf_document::PageSize::Letter,
        pdf_document::Orientation::Portrait,
    )]);
    let mut log = EditLog::new();
    let mut record = |document: &mut Document, command: Command| {
        assert!(log.apply(document, command.clone()));
        command
    };
    let mut commands = Vec::new();

    let mut note = pdf_annotate::text_note(ids.allocate(), page, rect(40.0), "Check this figure");
    *note.kind.comment_meta_mut().unwrap() = CommentMeta {
        author: Some("Ana Núñez".to_string()),
        created: Some(date(15, 9)),
        modified: Some(date(15, 10)),
        name: Some("vitela-note-1".to_string()),
        locked: false,
    };
    let note_id = note.id;
    commands.push(record(&mut document, Command::AddAnnotation(note)));
    let highlight = pdf_annotate::highlight_comment(
        ids.allocate(),
        page,
        rect(300.0),
        Color {
            r: 255,
            g: 230,
            b: 0,
        },
        "¿Fuente?",
        CommentMeta {
            created: Some(date(16, 8)),
            ..CommentMeta::default()
        },
    );
    let highlight_id = highlight.id;
    commands.push(record(&mut document, Command::AddAnnotation(highlight)));

    let bea = CommentMeta {
        author: Some("Bea".to_string()),
        ..CommentMeta::default()
    };
    for (parent, text, meta) in [
        (note_id, "Fixed", CommentMeta::default()),
        (highlight_id, "Wikipedia", bea),
    ] {
        let command =
            pdf_annotate::add_reply(&mut ids, &document.annotations, parent, text, meta).unwrap();
        commands.push(record(&mut document, command));
    }
    for (parent, status) in [
        (note_id, ReviewStatus::Completed),
        (highlight_id, ReviewStatus::Completed),
        (highlight_id, ReviewStatus::None),
    ] {
        let command = pdf_annotate::set_review_state(
            &mut ids,
            &document.annotations,
            parent,
            status,
            CommentMeta::default(),
        )
        .unwrap();
        commands.push(record(&mut document, command));
    }
    // Locked last: a locked thread takes no reply and no state (spec §9.5).
    let lock = pdf_annotate::set_comment_locked(&document.annotations, note_id, true)
        .unwrap()
        .expect("was unlocked");
    commands.push(record(&mut document, lock));
    commands
}

#[test]
fn threads_built_in_a_session_read_back_the_same_after_save() {
    let original = one_page_pdf();
    let (base, mut document) = open(&original);
    let page = document.pages[0].id;
    let mut log = std::mem::take(&mut document.pending_edits);
    for command in session(page) {
        assert!(log.apply(&mut document, command));
    }
    document.pending_edits = log;
    let pending = threads(&base, &document);
    assert_eq!(pending.len(), 2);
    let pending_kinds = kinds(&pending);

    let saved = save_document(SaveInput {
        document: &document,
        base: &base,
        original_bytes: Some(&original),
        intent: SaveIntent::Default,
        signatures: SignatureAcknowledgement::Unacknowledged,
        imported_sources: pdf_save::ImportedSources::none(),
    })
    .expect("save");
    let (reopened_base, reopened) = open(&saved);
    let read_back = threads(&reopened_base, &reopened);

    assert!(
        read_back
            .iter()
            .all(|thread| thread.root.annotation.is_some()),
        "the file's threads are lifted with ids"
    );
    assert_eq!(without_ids(read_back.clone()), without_ids(pending));
    let reopened_state = read_back[1].state.as_ref().expect("a state");
    assert_eq!(
        reopened_state.status,
        ReviewStatus::None,
        "reopened is the latest"
    );
    assert!(read_back[0].root.meta.locked);
    let expected = vec![
        ("Text".to_string(), None),
        ("Highlight".to_string(), Some((255, 230, 0))),
    ];
    assert_eq!(
        pending_kinds, expected,
        "a note has no colour; a highlight has its own"
    );
    assert_eq!(kinds(&read_back), expected, "and both read back the same");
    assert_eq!(
        read_back[1].root.meta,
        CommentMeta {
            created: Some(date(16, 8)),
            ..CommentMeta::default()
        },
        "a date without an author writes no /T, /M or /NM"
    );
}

/// The shape Acrobat writes for a comment on selected text that someone
/// answered and then marked completed: a `/Highlight` with `/Contents` and a
/// `/Popup`, a `/Text` reply with `/IRT` + `/RT /R`, and a `/Text` state
/// change with `/StateModel /Review` that carries its own text.
#[test]
fn an_acrobat_shaped_highlight_reply_and_completed_state_read_as_one_resolved_thread() {
    let original = one_page_pdf();
    let mut doc = lopdf::Document::load_mem(&original).unwrap();
    let page_id = *doc.get_pages().get(&1).unwrap();
    let rect = || -> Object {
        vec![
            Object::Real(72.0),
            Object::Real(700.0),
            Object::Real(200.0),
            Object::Real(714.0),
        ]
        .into()
    };
    let highlight = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Highlight",
        "Rect" => rect(),
        "QuadPoints" => vec![
            72.into(), 714.into(), 200.into(), 714.into(),
            72.into(), 700.into(), 200.into(), 700.into(),
        ],
        "C" => vec![1.into(), 1.into(), 0.into()],
        "Contents" => Object::string_literal("Is this current?"),
        "T" => Object::string_literal("Reviewer"),
        "NM" => Object::string_literal("3f2a9c1e-0001"),
        "CreationDate" => Object::string_literal("D:20261210093000+01'00'"),
        "M" => Object::string_literal("D:20261210093500+01'00'"),
        "F" => 4,
    });
    let popup = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Popup",
        "Rect" => vec![612.into(), 600.into(), 792.into(), 700.into()],
        "Parent" => highlight,
        "Open" => false,
    });
    doc.get_dictionary_mut(highlight)
        .unwrap()
        .set("Popup", Object::Reference(popup));
    let reply = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Text",
        "Rect" => rect(),
        "Contents" => Object::string_literal("Yes, checked last week."),
        "T" => Object::string_literal("Author"),
        "NM" => Object::string_literal("3f2a9c1e-0002"),
        "M" => Object::string_literal("D:20261211120000+01'00'"),
        "IRT" => highlight,
        "RT" => "R",
        "F" => 28,
        "Name" => "Comment",
    });
    let state = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Text",
        "Rect" => rect(),
        "Contents" => Object::string_literal("Completed set by Reviewer"),
        "T" => Object::string_literal("Reviewer"),
        "NM" => Object::string_literal("3f2a9c1e-0003"),
        "M" => Object::string_literal("D:20261212080000+01'00'"),
        "IRT" => highlight,
        "StateModel" => "Review",
        "State" => "Completed",
        "F" => 30,
    });
    doc.get_dictionary_mut(page_id).unwrap().set(
        "Annots",
        vec![highlight, popup, reply, state]
            .into_iter()
            .map(Object::Reference)
            .collect::<Vec<_>>(),
    );
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    let (base, document) = open(&bytes);

    let threads = threads(&base, &document);

    assert_eq!(threads.len(), 1, "{threads:#?}");
    let thread = &threads[0];
    assert_eq!(thread.root.contents, "Is this current?");
    assert_eq!(thread.root.meta.author.as_deref(), Some("Reviewer"));
    assert_eq!(thread.root.meta.name.as_deref(), Some("3f2a9c1e-0001"));
    assert_eq!(
        thread.root.meta.created,
        Some(PdfDate::parse("D:20261210093000+01'00'").unwrap())
    );
    assert!(!thread.root.meta.locked);
    assert_eq!(thread.root.subtype, "Highlight");
    assert_eq!(
        thread.root.color,
        Some(Color {
            r: 255,
            g: 255,
            b: 0
        }),
        "a lifted comment keeps the file's colour"
    );
    assert_eq!(
        thread
            .replies
            .iter()
            .map(|reply| (reply.contents.as_str(), reply.meta.author.as_deref()))
            .collect::<Vec<_>>(),
        vec![("Yes, checked last week.", Some("Author"))]
    );
    let state = thread.state.as_ref().expect("resolved");
    assert_eq!(state.status, ReviewStatus::Completed);
    assert!(state.status.is_resolved());
    assert_eq!(state.meta.author.as_deref(), Some("Reviewer"));
}

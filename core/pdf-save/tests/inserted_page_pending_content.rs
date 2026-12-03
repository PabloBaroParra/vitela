//! Content queued on a page inserted in this session, read as the reader sees
//! it before any save.
//!
//! A blank page the model inserted has no backing bytes until a save
//! materializes it, and the pending read used to answer "nothing there" for
//! it outright — so text inserted, an image placed or a clip pasted onto it
//! painted in the preview but could not be selected or edited until the
//! reader saved, although the save wrote it correctly.

use pdf_document::{
    Command, ContentItemId, Document, FontKind, ImageItem, ImageSource, Orientation, PageId,
    PageSize, Rect, TextRun,
};
use pdf_edit::{pending_log_index, Selection};
use pdf_manip::LopdfDocument;
use pdf_save::{
    read_pending_page_content_of, record_content_command, record_paste, ImportedSources,
};

fn open_fixture(name: &str) -> (LopdfDocument, Document) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/compress")
        .join(name);
    let bytes = std::fs::read(path).expect("committed fixture must be readable");
    let (base, security) = pdf_manip::open_document_from_bytes(&bytes, None).unwrap();
    let document = pdf_save::document_from_lopdf(&base, security).unwrap();
    (base, document)
}

/// Inserts a blank A4 page after the first one, the way every shell does,
/// and returns the id the core minted for it.
fn insert_blank_page(document: &mut Document) -> PageId {
    let command =
        Command::insert_blank_page(document, 1, PageSize::A4, Orientation::Portrait).unwrap();
    let Command::InsertPage { page, .. } = &command else {
        unreachable!("insert_blank_page builds an InsertPage")
    };
    let id = page.id;
    let mut log = std::mem::take(&mut document.pending_edits);
    assert!(log.apply(document, command));
    document.pending_edits = log;
    id
}

/// A `width` x `height` opaque PNG.
fn png(width: u32, height: u32) -> Vec<u8> {
    use image::{DynamicImage, ImageFormat, RgbImage};
    let mut bytes = std::io::Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(RgbImage::from_pixel(width, height, image::Rgb([0, 0, 255])))
        .write_to(&mut bytes, ImageFormat::Png)
        .expect("encodes");
    bytes.into_inner()
}

fn read(document: &Document, base: &LopdfDocument, page: PageId) -> pdf_document::PageContent {
    read_pending_page_content_of(document, page, base, ImportedSources::none())
        .expect("an inserted page reads")
}

#[test]
fn text_inserted_on_an_unsaved_page_reads_as_pending() {
    let (base, mut document) = open_fixture("vector_only.pdf");
    let page = insert_blank_page(&mut document);
    let run = TextRun {
        id: ContentItemId(0),
        page,
        bbox: Rect {
            x: 72.0,
            y: 700.0,
            width: 1.0,
            height: 14.0,
        },
        resource_font_name: "VFins".to_string(),
        font_kind: FontKind::Standard14,
        text: "Added on a new page".to_string(),
    };
    record_content_command(
        &mut document,
        &base,
        ImportedSources::none(),
        Command::InsertTextRun(run),
    )
    .unwrap();

    let content = read(&document, &base, page);

    assert_eq!(content.text_runs.len(), 1, "{content:?}");
    let shown = &content.text_runs[0];
    assert_eq!(shown.text, "Added on a new page");
    assert_eq!(shown.page, page);
    assert_eq!(pending_log_index(shown.id), Some(1));
    // Measured in the inserted font, not left at the placeholder width.
    assert!(shown.bbox.width > 50.0, "{:?}", shown.bbox);
}

#[test]
fn an_image_inserted_on_an_unsaved_page_reads_as_pending() {
    let (base, mut document) = open_fixture("vector_only.pdf");
    let page = insert_blank_page(&mut document);
    let bbox = Rect {
        x: 100.0,
        y: 400.0,
        width: 120.0,
        height: 60.0,
    };
    record_content_command(
        &mut document,
        &base,
        ImportedSources::none(),
        Command::InsertImage {
            item: ImageItem {
                id: ContentItemId(0),
                page,
                bbox,
                source: ImageSource::Resource("VImg1".to_string()),
            },
            source: Some(png(4, 2)),
        },
    )
    .unwrap();

    let content = read(&document, &base, page);

    assert_eq!(content.images.len(), 1, "{content:?}");
    assert_eq!(content.images[0].bbox, bbox);
    assert_eq!(pending_log_index(content.images[0].id), Some(1));
}

#[test]
fn a_clip_pasted_on_an_unsaved_page_of_the_same_document_reads_as_pending() {
    let (base, mut document) = open_fixture("scan_200dpi.pdf");
    let original = read(&document, &base, PageId(0)).images;
    assert_eq!(original.len(), 1);
    let clip = pdf_save::copy_selection_content(
        &document,
        &base,
        ImportedSources::none(),
        &Selection {
            runs: Vec::new(),
            images: original.clone(),
            paths: Vec::new(),
        },
    )
    .unwrap();
    let page = insert_blank_page(&mut document);

    record_paste(
        &mut document,
        &base,
        ImportedSources::none(),
        page,
        clip,
        40.0,
        800.0,
    )
    .unwrap();

    let content = read(&document, &base, page);

    assert_eq!(content.images.len(), 1, "{content:?}");
    let pasted = &content.images[0];
    assert_eq!(pasted.page, page);
    assert_eq!(pending_log_index(pasted.id), Some(1));
    assert!((pasted.bbox.x - 40.0).abs() < 1e-6, "{:?}", pasted.bbox);
    assert!((pasted.bbox.y + pasted.bbox.height - 800.0).abs() < 1e-6);
    assert!((pasted.bbox.width - original[0].bbox.width).abs() < 1e-6);
    // The page the clip was copied from is untouched.
    assert_eq!(read(&document, &base, PageId(0)).images, original);
}

#[test]
fn an_unsaved_page_with_nothing_queued_still_reads_empty() {
    let (base, mut document) = open_fixture("vector_only.pdf");
    let page = insert_blank_page(&mut document);

    let content = read(&document, &base, page);

    assert!(content.text_runs.is_empty());
    assert!(content.images.is_empty());
    assert!(content.paths.is_empty());
}

// ---------------------------------------------------------------------------
// Copying and replacing what was queued on an unsaved page.
//
// A blank page the model inserted can never be checkpointed (its insertion
// is not a content edit, and the model's pages no longer match the base), so
// the queue-written-in-memory escape hatch the other pages use is shut for
// it. What is on it is still what the save will write, and it is copied and
// replaced from that.
// ---------------------------------------------------------------------------

use pdf_save::{
    save_document, CheckpointSession, Checkpoints, ContentEditRefusal, SaveError, SaveInput,
    SaveIntent, SignatureAcknowledgement,
};

/// An editing session the way a shell keeps one.
struct Session {
    document: Document,
    base: LopdfDocument,
    bytes: Vec<u8>,
    checkpoints: Checkpoints<(LopdfDocument, Vec<u8>)>,
}

impl Session {
    fn open(name: &str) -> Self {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/compress")
            .join(name);
        let bytes = std::fs::read(path).expect("committed fixture must be readable");
        let (base, security) = pdf_manip::open_document_from_bytes(&bytes, None).unwrap();
        let document = pdf_save::document_from_lopdf(&base, security).unwrap();
        Self {
            document,
            base,
            bytes,
            checkpoints: Checkpoints::default(),
        }
    }

    fn from_bytes(bytes: Vec<u8>) -> Self {
        let (base, security) = pdf_manip::open_document_from_bytes(&bytes, None).unwrap();
        let document = pdf_save::document_from_lopdf(&base, security).unwrap();
        Self {
            document,
            base,
            bytes,
            checkpoints: Checkpoints::default(),
        }
    }

    fn read(&self, page: PageId) -> pdf_document::PageContent {
        read(&self.document, &self.base, page)
    }

    fn record(&mut self, command: Command) {
        pdf_save::content_edit::record_content(self, command, |session, command| {
            record_content_command(
                &mut session.document,
                &session.base,
                ImportedSources::none(),
                command,
            )
            .map_err(|error| Refusal::Save(error.to_string()))
        })
        .expect("the edit records");
    }

    fn try_record(&mut self, command: Command) -> Result<(), Refusal> {
        pdf_save::content_edit::record_content(self, command, |session, command| {
            record_content_command(
                &mut session.document,
                &session.base,
                ImportedSources::none(),
                command,
            )
            .map_err(|error| Refusal::Save(error.to_string()))
        })
    }

    fn try_record_batch(&mut self, command: Command) -> Result<(), Refusal> {
        pdf_save::content_edit::record_content(self, command, |session, command| {
            pdf_save::record_content_batch(
                &mut session.document,
                &session.base,
                ImportedSources::none(),
                command,
            )
            .map_err(|error| Refusal::Save(error.to_string()))
        })
    }

    /// Pastes the file's own first-page images onto a new blank page at
    /// `(40, 800)`, and returns that page with the one pasted image.
    fn pasted_image_on_a_blank_page(&mut self) -> (PageId, ImageItem) {
        let original = self.read(PageId(0)).images;
        let clip = self
            .copy(&Selection {
                runs: Vec::new(),
                images: original,
                paths: Vec::new(),
            })
            .expect("the file's own image copies");
        let page = insert_blank_page(&mut self.document);
        self.paste(page, clip, 40.0, 800.0);
        let mut images = self.read(page).images;
        assert_eq!(images.len(), 1, "{images:?}");
        (page, images.remove(0))
    }

    fn paste(&mut self, page: PageId, clip: pdf_document::ContentClip, left: f64, top: f64) {
        record_paste(
            &mut self.document,
            &self.base,
            ImportedSources::none(),
            page,
            clip,
            left,
            top,
        )
        .expect("the paste records");
    }

    fn copy(&self, selection: &Selection) -> Result<pdf_document::ContentClip, String> {
        pdf_save::checkpoint::copy_selection(self, ImportedSources::none(), selection)
            .map_err(|error| error.to_string())
    }

    fn check_replacement(&self, image: &ImageItem) -> Result<(), Refusal> {
        pdf_save::check_image_replacement(self, ImportedSources::none(), image)
    }

    /// Saves, reopens, and reads every page back.
    fn saved(&self) -> (LopdfDocument, Document) {
        let bytes = save_document(SaveInput {
            document: &self.document,
            base: &self.base,
            original_bytes: Some(&self.bytes),
            intent: SaveIntent::Default,
            signatures: SignatureAcknowledgement::Unacknowledged,
            imported_sources: ImportedSources::none(),
        })
        .expect("the session saves");
        let (base, security) = pdf_manip::open_document_from_bytes(&bytes, None).unwrap();
        let document = pdf_save::document_from_lopdf(&base, security).unwrap();
        (base, document)
    }
}

impl CheckpointSession for Session {
    type Base = (LopdfDocument, Vec<u8>);

    fn document(&self) -> &Document {
        &self.document
    }
    fn document_mut(&mut self) -> &mut Document {
        &mut self.document
    }
    fn base(&self) -> &LopdfDocument {
        &self.base
    }
    fn original_bytes(&self) -> Option<&[u8]> {
        Some(&self.bytes)
    }
    fn has_password(&self) -> bool {
        false
    }
    fn has_imported_sources(&self) -> bool {
        false
    }
    fn checkpoints(&self) -> &Checkpoints<Self::Base> {
        &self.checkpoints
    }
    fn checkpoints_mut(&mut self) -> &mut Checkpoints<Self::Base> {
        &mut self.checkpoints
    }
    fn checkpointed_base(&self, base: LopdfDocument, bytes: Vec<u8>) -> Self::Base {
        (base, bytes)
    }
    fn replace_base(&mut self, (base, bytes): Self::Base) -> Self::Base {
        let old_base = std::mem::replace(&mut self.base, base);
        let old_bytes = std::mem::replace(&mut self.bytes, bytes);
        (old_base, old_bytes)
    }
}

/// What [`pdf_save::check_image_replacement`] can refuse with.
#[derive(Debug)]
#[allow(dead_code)]
enum Refusal {
    Content(ContentEditRefusal),
    Save(String),
    Edit(String),
}

impl From<ContentEditRefusal> for Refusal {
    fn from(refusal: ContentEditRefusal) -> Self {
        Self::Content(refusal)
    }
}

impl From<SaveError> for Refusal {
    fn from(error: SaveError) -> Self {
        Self::Save(error.to_string())
    }
}

impl From<pdf_edit::EditError> for Refusal {
    fn from(error: pdf_edit::EditError) -> Self {
        Self::Edit(error.to_string())
    }
}

/// A run inserted at `(x, y)` on `page`, in the inserted standard font.
fn inserted_run(page: PageId, x: f64, y: f64, text: &str) -> TextRun {
    TextRun {
        id: ContentItemId(0),
        page,
        bbox: Rect {
            x,
            y,
            width: 1.0,
            height: 14.0,
        },
        resource_font_name: "VFins".to_string(),
        font_kind: FontKind::Standard14,
        text: text.to_string(),
    }
}

fn inserted_image(page: PageId, bbox: Rect) -> Command {
    Command::InsertImage {
        item: ImageItem {
            id: ContentItemId(0),
            page,
            bbox,
            source: ImageSource::Resource("VImg1".to_string()),
        },
        source: Some(png(4, 2)),
    }
}

/// Everything on `page` as one selection.
fn all_of(content: pdf_document::PageContent) -> Selection {
    Selection {
        runs: content.text_runs,
        images: content.images,
        paths: content.paths,
    }
}

/// The `/Width` of every image XObject painted on `page` of a saved file.
fn saved_image_widths(base: &LopdfDocument, document: &Document, page: usize) -> Vec<i64> {
    let content = pdf_save::read_page_content_of(
        document,
        document.pages[page].id,
        base,
        ImportedSources::none(),
    )
    .unwrap();
    let object = base.as_lopdf().get_pages()[&(page as u32 + 1)];
    let resources = base
        .as_lopdf()
        .get_dictionary(object)
        .unwrap()
        .get(b"Resources")
        .unwrap();
    let resources = match resources {
        lopdf::Object::Reference(id) => base.as_lopdf().get_dictionary(*id).unwrap(),
        lopdf::Object::Dictionary(dict) => dict,
        other => panic!("unexpected /Resources {other:?}"),
    };
    let xobjects = match resources.get(b"XObject").unwrap() {
        lopdf::Object::Reference(id) => base.as_lopdf().get_dictionary(*id).unwrap(),
        lopdf::Object::Dictionary(dict) => dict,
        other => panic!("unexpected /XObject {other:?}"),
    };
    let mut widths: Vec<i64> = content
        .images
        .iter()
        .map(|image| {
            let name = image.resource_xobject_name().expect("an XObject image");
            let id = xobjects
                .get(name.as_bytes())
                .unwrap()
                .as_reference()
                .unwrap();
            let stream = base.as_lopdf().get_object(id).unwrap().as_stream().unwrap();
            stream.dict.get(b"Width").unwrap().as_i64().unwrap()
        })
        .collect();
    widths.sort_unstable();
    widths
}

#[test]
fn text_and_an_image_inserted_on_an_unsaved_page_copy_as_they_read() {
    let mut session = Session::open("vector_only.pdf");
    let page = insert_blank_page(&mut session.document);
    session.record(Command::InsertTextRun(inserted_run(
        page,
        72.0,
        700.0,
        "Copied from a new page",
    )));
    session.record(inserted_image(
        page,
        Rect {
            x: 100.0,
            y: 400.0,
            width: 120.0,
            height: 60.0,
        },
    ));
    let selection = all_of(session.read(page));
    assert_eq!(selection.runs.len() + selection.images.len(), 2);

    let clip = session.copy(&selection).expect("an unsaved page copies");

    // From the image's foot (400) up past the run's baseline (700).
    assert!((clip.bbox.x - 72.0).abs() < 1.0, "{:?}", clip.bbox);
    assert!((clip.bbox.y - 400.0).abs() < 1e-3, "{:?}", clip.bbox);
    assert!(clip.bbox.y + clip.bbox.height > 700.0, "{:?}", clip.bbox);
    let copied = pdf_edit::pasted_content(&clip, clip.bbox, page).unwrap();
    assert_eq!(copied.text_runs.len(), 1, "{copied:?}");
    assert_eq!(copied.text_runs[0].text, "Copied from a new page");
    assert_eq!(copied.images.len(), 1, "{copied:?}");

    // Pasted onto the file's own first page, it saves there.
    session.paste(PageId(0), clip, 300.0, 300.0);
    let (base, document) = session.saved();
    let first = pdf_save::read_page_content_of(
        &document,
        document.pages[0].id,
        &base,
        ImportedSources::none(),
    )
    .unwrap();
    assert!(first
        .text_runs
        .iter()
        .any(|run| run.text == "Copied from a new page"));
    assert_eq!(first.images.len(), 1, "{first:?}");
}

#[test]
fn a_clip_pasted_on_an_unsaved_page_copies_again() {
    let mut session = Session::open("scan_200dpi.pdf");
    let original = session.read(PageId(0)).images;
    let clip = session
        .copy(&Selection {
            runs: Vec::new(),
            images: original.clone(),
            paths: Vec::new(),
        })
        .expect("the file's own image copies");
    let page = insert_blank_page(&mut session.document);
    session.paste(page, clip, 40.0, 800.0);

    let again = session
        .copy(&all_of(session.read(page)))
        .expect("the pasted image copies from the unsaved page");

    assert!((again.bbox.x - 40.0).abs() < 1e-3, "{:?}", again.bbox);
    assert!((again.bbox.y + again.bbox.height - 800.0).abs() < 1e-3);
    assert!((again.bbox.width - original[0].bbox.width).abs() < 1e-3);
}

#[test]
fn an_image_inserted_on_an_unsaved_page_can_be_replaced_and_saved() {
    let mut session = Session::open("vector_only.pdf");
    let page = insert_blank_page(&mut session.document);
    let bbox = Rect {
        x: 100.0,
        y: 400.0,
        width: 120.0,
        height: 60.0,
    };
    session.record(inserted_image(page, bbox));
    let image = session.read(page).images.remove(0);

    session
        .check_replacement(&image)
        .expect("an image the page will hold is replaceable");
    session.record(Command::ReplaceImageSource {
        item: image,
        after: png(8, 4),
    });

    let shown = session.read(page).images;
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert_eq!(shown[0].bbox, bbox);
    let (base, document) = session.saved();
    assert_eq!(saved_image_widths(&base, &document, 1), [8]);
}

#[test]
fn a_moved_image_on_an_unsaved_page_can_be_replaced_and_saved() {
    let mut session = Session::open("vector_only.pdf");
    let page = insert_blank_page(&mut session.document);
    let bbox = Rect {
        x: 100.0,
        y: 400.0,
        width: 120.0,
        height: 60.0,
    };
    session.record(inserted_image(page, bbox));
    let image = session.read(page).images.remove(0);
    let moved = Rect {
        x: 150.0,
        y: 300.0,
        ..bbox
    };
    session.record(Command::MoveImage {
        item: image,
        to: moved,
    });
    let image = session.read(page).images.remove(0);
    assert_eq!(image.bbox, moved);

    session
        .check_replacement(&image)
        .expect("a moved image the page will hold is replaceable");
    session.record(Command::ReplaceImageSource {
        item: image,
        after: png(8, 4),
    });

    let (base, document) = session.saved();
    assert_eq!(saved_image_widths(&base, &document, 1), [8]);
}

#[test]
fn an_image_pasted_on_an_unsaved_page_can_be_replaced_and_saved() {
    let mut session = Session::open("scan_200dpi.pdf");
    let original = session.read(PageId(0)).images;
    let clip = session
        .copy(&Selection {
            runs: Vec::new(),
            images: original,
            paths: Vec::new(),
        })
        .expect("the file's own image copies");
    let page = insert_blank_page(&mut session.document);
    session.paste(page, clip, 40.0, 800.0);
    let pasted = session.read(page).images.remove(0);

    session
        .check_replacement(&pasted)
        .expect("a pasted image the page will hold is replaceable");
    session.record(Command::ReplaceImageSource {
        item: pasted,
        after: png(8, 4),
    });

    let (base, document) = session.saved();
    assert_eq!(saved_image_widths(&base, &document, 1), [8]);
}

#[test]
fn an_image_an_unsaved_page_does_not_hold_is_still_refused() {
    let mut session = Session::open("vector_only.pdf");
    let page = insert_blank_page(&mut session.document);
    let stray = ImageItem {
        id: ContentItemId(pdf_edit::PENDING_ITEM_ID_BASE + 7),
        page,
        bbox: Rect {
            x: 10.0,
            y: 10.0,
            width: 10.0,
            height: 10.0,
        },
        source: ImageSource::Resource("Nowhere".to_string()),
    };

    let refused = session.check_replacement(&stray);

    assert!(
        matches!(
            refused,
            Err(Refusal::Content(ContentEditRefusal::NoOriginalImage))
        ),
        "{refused:?}"
    );
}

// ---------------------------------------------------------------------------
// Every other single-item edit on an unsaved page: whatever records, saves.
// ---------------------------------------------------------------------------

/// The images `page` of a saved file paints.
fn saved_images(base: &LopdfDocument, document: &Document, page: usize) -> Vec<ImageItem> {
    pdf_save::read_page_content_of(
        document,
        document.pages[page].id,
        base,
        ImportedSources::none(),
    )
    .unwrap()
    .images
}

fn near(a: Rect, b: Rect) -> bool {
    [a.x - b.x, a.y - b.y, a.width - b.width, a.height - b.height]
        .iter()
        .all(|delta| delta.abs() < 1e-3)
}

#[test]
fn a_pasted_image_on_an_unsaved_page_moves_resizes_and_saves() {
    let mut session = Session::open("scan_200dpi.pdf");
    let (page, pasted) = session.pasted_image_on_a_blank_page();
    let moved = Rect {
        x: pasted.bbox.x + 30.0,
        y: pasted.bbox.y - 20.0,
        ..pasted.bbox
    };
    session.record(Command::MoveImage {
        item: pasted,
        to: moved,
    });
    let shown = session.read(page).images.remove(0);
    assert!(near(shown.bbox, moved), "{:?}", shown.bbox);
    let resized = Rect {
        width: moved.width / 2.0,
        height: moved.height / 2.0,
        ..moved
    };
    session.record(Command::ResizeImage {
        item: shown,
        to: resized,
    });
    let shown = session.read(page).images;
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(near(shown[0].bbox, resized), "{:?}", shown[0].bbox);

    let (base, document) = session.saved();
    let saved = saved_images(&base, &document, 1);
    assert_eq!(saved.len(), 1, "{saved:?}");
    assert!(near(saved[0].bbox, resized), "{:?}", saved[0].bbox);
}

#[test]
fn a_pasted_image_on_an_unsaved_page_is_removed_and_saves() {
    let mut session = Session::open("scan_200dpi.pdf");
    let (page, pasted) = session.pasted_image_on_a_blank_page();

    session.record(Command::RemoveImage {
        item: pasted,
        source: None,
    });

    assert!(session.read(page).images.is_empty());
    let (base, document) = session.saved();
    assert!(saved_images(&base, &document, 1).is_empty());
    assert_eq!(saved_images(&base, &document, 0).len(), 1);
}

#[test]
fn a_pasted_image_on_an_unsaved_page_is_replaced_twice_then_moved_and_saves() {
    let mut session = Session::open("scan_200dpi.pdf");
    let (page, pasted) = session.pasted_image_on_a_blank_page();
    session.record(Command::ReplaceImageSource {
        item: pasted,
        after: png(8, 4),
    });
    let image = session.read(page).images.remove(0);
    session
        .check_replacement(&image)
        .expect("a replaced image is replaceable again");
    session.record(Command::ReplaceImageSource {
        item: image,
        after: png(16, 8),
    });
    let image = session.read(page).images.remove(0);
    let moved = Rect {
        x: image.bbox.x + 10.0,
        ..image.bbox
    };
    session.record(Command::MoveImage {
        item: image,
        to: moved,
    });

    let (base, document) = session.saved();
    assert_eq!(saved_image_widths(&base, &document, 1), [16]);
    assert!(near(saved_images(&base, &document, 1)[0].bbox, moved));
}

#[test]
fn a_selection_moved_on_an_unsaved_page_saves_where_it_reads() {
    let mut session = Session::open("vector_only.pdf");
    let page = insert_blank_page(&mut session.document);
    session.record(Command::InsertTextRun(inserted_run(
        page,
        72.0,
        700.0,
        "Moved together",
    )));
    session.record(inserted_image(
        page,
        Rect {
            x: 100.0,
            y: 400.0,
            width: 120.0,
            height: 60.0,
        },
    ));
    let selection = all_of(session.read(page));
    let moved = pdf_edit::move_selection(&selection, 15.0, -25.0).expect("a move");

    session.try_record_batch(moved).expect("the move records");

    let read = session.read(page);
    let (base, document) = session.saved();
    let saved = pdf_save::read_page_content_of(
        &document,
        document.pages[1].id,
        &base,
        ImportedSources::none(),
    )
    .unwrap();
    assert!(near(saved.images[0].bbox, read.images[0].bbox), "{saved:?}");
    assert!((saved.images[0].bbox.x - 115.0).abs() < 1e-3);
    let run = &saved.text_runs[0];
    assert_eq!(run.text, "Moved together");
    assert!(
        (run.bbox.x - read.text_runs[0].bbox.x).abs() < 1.0,
        "{run:?}"
    );
    assert!((run.bbox.x - 87.0).abs() < 1.0, "{run:?}");
}

#[test]
fn text_inserted_on_an_unsaved_page_is_retyped_and_moved_and_saves() {
    let mut session = Session::open("vector_only.pdf");
    let page = insert_blank_page(&mut session.document);
    session.record(Command::InsertTextRun(inserted_run(
        page, 72.0, 700.0, "Draft",
    )));
    let run = session.read(page).text_runs.remove(0);
    session.record(Command::ReplaceTextRunContent {
        item: run,
        after: "Final".to_string(),
    });
    let run = session.read(page).text_runs.remove(0);
    let to = Rect {
        x: 90.0,
        y: 650.0,
        ..run.bbox
    };
    session.record(Command::MoveTextRun { item: run, to });

    let (base, document) = session.saved();
    let saved = pdf_save::read_page_content_of(
        &document,
        document.pages[1].id,
        &base,
        ImportedSources::none(),
    )
    .unwrap()
    .text_runs;
    assert_eq!(saved.len(), 1, "{saved:?}");
    assert_eq!(saved[0].text, "Final");
    assert!((saved[0].bbox.x - 90.0).abs() < 1.0, "{:?}", saved[0].bbox);
}

/// The invariant behind every rule above: on an unsaved page, an edit the
/// save could not replay is refused when it is made, leaving the queue as it
/// was — never queued to fail the whole save later.
#[test]
fn an_edit_an_unsaved_page_cannot_replay_is_refused_and_queues_nothing() {
    let mut session = Session::open("scan_200dpi.pdf");
    let (page, pasted) = session.pasted_image_on_a_blank_page();
    let before = session.document.pending_edits.clone();
    let ghost = ImageItem {
        id: ContentItemId(3),
        page,
        bbox: Rect {
            x: 500.0,
            y: 20.0,
            width: 5.0,
            height: 5.0,
        },
        source: ImageSource::Resource("Ghost".to_string()),
    };

    let edits = [
        Command::MoveImage {
            item: ghost.clone(),
            to: ghost.bbox,
        },
        Command::RemoveImage {
            item: ghost.clone(),
            source: None,
        },
        Command::ReplaceImageSource {
            item: pasted,
            after: b"not an image".to_vec(),
        },
    ];
    for edit in edits {
        let refused = session.try_record(edit.clone());
        assert!(refused.is_err(), "{edit:?} recorded");
        assert!(session.document.pending_edits == before, "{edit:?} queued");
    }
    session.saved();
}

/// Restyling, retyping or moving what was pasted on an unsaved page is
/// either refused or saved — never queued to break the save.
#[test]
fn text_pasted_on_an_unsaved_page_is_never_queued_unsaveably() {
    let mut session = Session::open("vector_only.pdf");
    let page = insert_blank_page(&mut session.document);
    session.record(Command::InsertTextRun(inserted_run(
        page, 72.0, 700.0, "Copy me",
    )));
    let clip = session
        .copy(&all_of(session.read(page)))
        .expect("an unsaved page copies");
    let other = insert_blank_page(&mut session.document);
    session.paste(other, clip, 100.0, 500.0);
    let pasted = session.read(other).text_runs.remove(0);

    let edits = [
        Command::RestyleTextRun {
            item: pasted.clone(),
            from: pdf_document::TextRunLook::default(),
            to: pdf_document::TextRunLook {
                bold: true,
                ..pdf_document::TextRunLook::default()
            },
        },
        Command::ReplaceTextRunContent {
            item: pasted.clone(),
            after: "Copied".to_string(),
        },
        Command::MoveTextRun {
            item: pasted.clone(),
            to: Rect {
                x: 120.0,
                ..pasted.bbox
            },
        },
    ];
    for edit in edits {
        let _ = session.try_record(edit);
        session.saved();
    }
}

#[test]
fn a_pasted_inline_image_on_an_unsaved_page_is_replaced_then_moved_and_saves() {
    let mut fixture = gen_fixtures::content_edit::build_inline_image_page_document();
    let mut bytes = Vec::new();
    fixture.save_to(&mut bytes).expect("the fixture serializes");
    let mut session = Session::from_bytes(bytes);
    let inline: Vec<ImageItem> = session
        .read(PageId(0))
        .images
        .into_iter()
        .filter(|image| image.source == ImageSource::Inline)
        .collect();
    assert_eq!(inline.len(), 1, "{inline:?}");
    let (page, pasted) = {
        let clip = session
            .copy(&Selection {
                runs: Vec::new(),
                images: inline,
                paths: Vec::new(),
            })
            .expect("the inline image copies");
        let page = insert_blank_page(&mut session.document);
        session.paste(page, clip, 40.0, 700.0);
        let pasted = session.read(page).images.remove(0);
        (page, pasted)
    };
    assert_eq!(pasted.source, ImageSource::Inline);
    session.record(Command::ReplaceImageSource {
        item: pasted,
        after: png(8, 4),
    });
    let image = session.read(page).images.remove(0);
    let moved = Rect {
        x: image.bbox.x + 25.0,
        ..image.bbox
    };
    session.record(Command::MoveImage {
        item: image,
        to: moved,
    });

    let (base, document) = session.saved();
    let saved = saved_images(&base, &document, 1);
    assert_eq!(saved.len(), 1, "{saved:?}");
    assert!(near(saved[0].bbox, moved), "{:?}", saved[0].bbox);
    assert_eq!(saved_image_widths(&base, &document, 1), [8]);
}

#[test]
fn a_pasted_path_on_an_unsaved_page_moves_resizes_is_removed_and_saves() {
    let mut session = Session::open("vector_only.pdf");
    let path = session.read(PageId(0)).paths.remove(0);
    let clip = session
        .copy(&Selection {
            runs: Vec::new(),
            images: Vec::new(),
            paths: vec![path],
        })
        .expect("a path copies");
    let page = insert_blank_page(&mut session.document);
    session.paste(page, clip, 100.0, 600.0);
    let pasted = session.read(page).paths.remove(0);
    let moved = Rect {
        x: pasted.bbox.x + 20.0,
        y: pasted.bbox.y + 10.0,
        ..pasted.bbox
    };
    session.record(Command::MovePath {
        item: pasted,
        to: moved,
    });
    let shown = session.read(page).paths.remove(0);
    assert!(near(shown.bbox, moved), "{:?}", shown.bbox);
    let (base, document) = session.saved();
    let saved = pdf_save::read_page_content_of(
        &document,
        document.pages[1].id,
        &base,
        ImportedSources::none(),
    )
    .unwrap()
    .paths;
    assert_eq!(saved.len(), 1, "{saved:?}");
    assert!(
        (saved[0].bbox.x - moved.x).abs() < 1e-2,
        "{:?}",
        saved[0].bbox
    );

    session.record(Command::RemovePath(shown));
    assert!(session.read(page).paths.is_empty());
    let (base, document) = session.saved();
    let saved = pdf_save::read_page_content_of(
        &document,
        document.pages[1].id,
        &base,
        ImportedSources::none(),
    )
    .unwrap();
    assert!(saved.paths.is_empty(), "{saved:?}");
}

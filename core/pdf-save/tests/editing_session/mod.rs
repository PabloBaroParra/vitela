//! An editing session over a one-page file with a picture on it, for the
//! tests of what takes page content through a matrix (#946, #948). After
//! every step the page the reader is shown must also be the page the save
//! writes, box for box: that is how the next edit finds the item.

// Each test binary compiles its own copy and uses what it needs of it.
#![allow(dead_code)]

use lopdf::{dictionary, Object, Stream};
use pdf_document::{
    Command, ContentClip, Document, ImageCrop, ImageItem, PageContent, PageId, Rect,
};
use pdf_edit::{mirror_selection, rotate_selection, ImageFrame, ImageTurn, MirrorAxis, Selection};
use pdf_manip::LopdfDocument;
use pdf_save::{
    save_document, CheckpointSession, Checkpoints, ContentEditRefusal, ImportedSources, SaveInput,
    SaveIntent, SignatureAcknowledgement,
};

pub const PAGE_PT: f64 = 300.0;
pub const FIRST: PageId = PageId(0);

/// 20×20 samples, a colour to each quarter: red and blue over green and
/// black.
pub fn quarters() -> Vec<u8> {
    let mut samples = Vec::new();
    for row in 0..20 {
        for column in 0..20 {
            samples.extend_from_slice(match (row < 10, column < 10) {
                (true, true) => &[255, 0, 0],
                (true, false) => &[0, 0, 255],
                (false, true) => &[0, 255, 0],
                (false, false) => &[0, 0, 0],
            });
        }
    }
    samples
}

/// A page painting the picture 100×60 at (20, 200) and, after it, `shapes`.
pub fn page_with(picture: &[u8], shapes: &[u8]) -> Vec<u8> {
    let mut content = b"q 100 0 0 60 20 200 cm ".to_vec();
    content.extend_from_slice(picture);
    content.extend_from_slice(b" Q ");
    content.extend_from_slice(shapes);

    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let content_id = doc.add_object(Stream::new(dictionary! {}, content));
    let image_id = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Image", "Width" => 20, "Height" => 20,
            "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8,
        },
        quarters(),
    ));
    let side = PAGE_PT as i64;
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), side.into(), side.into()],
        "Contents" => content_id,
        "Resources" => dictionary! { "XObject" => dictionary! { "Im1" => image_id } },
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1,
        }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

pub fn resource_picture(shapes: &[u8]) -> Vec<u8> {
    page_with(b"/Im1 Do", shapes)
}

pub fn inline_picture() -> Vec<u8> {
    let mut picture = b"BI /W 20 /H 20 /CS /RGB /BPC 8 ID ".to_vec();
    picture.extend_from_slice(&quarters());
    picture.extend_from_slice(b" EI");
    page_with(&picture, b"")
}

/// An editing session the way a shell keeps one.
pub struct Session {
    pub document: Document,
    pub base: LopdfDocument,
    pub bytes: Vec<u8>,
    pub checkpoints: Checkpoints<(LopdfDocument, Vec<u8>)>,
}

impl Session {
    pub fn open(bytes: Vec<u8>) -> Self {
        let (base, security) = pdf_manip::open_document_from_bytes(&bytes, None).unwrap();
        let document = pdf_save::document_from_lopdf(&base, security).unwrap();
        Self {
            document,
            base,
            bytes,
            checkpoints: Checkpoints::default(),
        }
    }

    /// A file under a user's and an owner's password, open with both.
    pub fn unlocked(bytes: Vec<u8>, (user, owner): (&str, &str)) -> Self {
        let (base, security) =
            pdf_manip::open_document_with_passwords_from_bytes(&bytes, user, owner).unwrap();
        Self {
            document: pdf_save::document_from_lopdf(&base, security).unwrap(),
            base,
            bytes,
            checkpoints: Checkpoints::default(),
        }
    }

    /// The file as it is, protected with these passwords and opened again.
    pub fn protected(&self, passwords: (&str, &str)) -> Self {
        let source = pdf_save::SaveSource {
            document: &self.document,
            base: &self.base,
            original_bytes: Some(&self.bytes),
            imported_sources: ImportedSources::none(),
        };
        let signatures = SignatureAcknowledgement::Unacknowledged;
        let (user, owner) = passwords;
        let bytes = pdf_save::protected_bytes(source, user, owner, signatures).expect("protects");
        Self::unlocked(bytes, passwords)
    }

    pub fn read_page(&self, page: PageId) -> PageContent {
        pdf_save::read_pending_page_content_of(
            &self.document,
            page,
            &self.base,
            ImportedSources::none(),
        )
        .unwrap()
    }

    pub fn read(&self) -> PageContent {
        self.read_page(FIRST)
    }

    pub fn image(&self) -> ImageItem {
        self.read().images[0].clone()
    }

    pub fn try_record(&mut self, command: Command) -> Result<(), String> {
        let batch = matches!(command, Command::Batch(_));
        pdf_save::content_edit::record_content(self, command, |session, command| {
            let record = if batch {
                pdf_save::record_content_batch
            } else {
                pdf_save::record_content_command
            };
            record(
                &mut session.document,
                &session.base,
                ImportedSources::none(),
                command,
            )
            .map_err(|error| Refusal(error.to_string()))
        })
        .map_err(|refusal| refusal.0)
    }

    /// Records `command` as a session that may take no checkpoint does.
    pub fn record_in_the_queue(&mut self, command: Command) -> Result<(), pdf_save::RecordError> {
        let record = if matches!(command, Command::Batch(_)) {
            pdf_save::record_content_batch
        } else {
            pdf_save::record_content_command
        };
        let sources = ImportedSources::none();
        record(&mut self.document, &self.base, sources, command)
    }

    /// Records the format of a text given to another ([`pdf_save::record_text_format`]).
    pub fn try_format(&mut self, command: Command) -> Result<(), String> {
        pdf_save::content_edit::record_content(self, command, |session, command| {
            let sources = ImportedSources::none();
            pdf_save::record_text_format(&mut session.document, &session.base, sources, command)
                .map_err(|error| Refusal(error.to_string()))
        })
        .map_err(|refusal| refusal.0)
    }

    /// Records `command` and holds the page shown to the page saved.
    pub fn record(&mut self, command: Command) {
        self.try_record(command).expect("the edit records");
        self.assert_saved_as_shown();
    }

    pub fn mirror(&mut self, selection: &Selection, axis: MirrorAxis) {
        self.record(mirror_selection(selection, axis).expect("something to mirror"));
    }

    pub fn mirror_image(&mut self, axis: MirrorAxis) {
        let selection = Selection {
            images: vec![self.image()],
            ..Selection::default()
        };
        self.mirror(&selection, axis);
    }

    /// Turns the first picture by `degrees`, clockwise as seen.
    pub fn rotate_image(&mut self, degrees: f64) {
        let selection = Selection {
            images: vec![self.image()],
            ..Selection::default()
        };
        self.record(rotate_selection(&selection, degrees).expect("something to turn"));
    }

    pub fn frame_of(&self, item: &ImageItem) -> ImageFrame {
        let sources = ImportedSources::none();
        pdf_save::image_frames_of(&self.document, item.page, &self.base, sources).unwrap()[&item.id]
    }

    /// What is hidden of the first picture.
    pub fn crop(&self) -> ImageCrop {
        self.frame_of(&self.image()).crop()
    }

    pub fn crop_image(&mut self, crop: ImageCrop) {
        let item = self.image();
        self.record(Command::CropImage { item, crop });
    }

    /// How `item` lies on its page.
    pub fn turn_of(&self, item: &ImageItem) -> ImageTurn {
        let sources = ImportedSources::none();
        pdf_save::image_turns_of(&self.document, item.page, &self.base, sources).unwrap()[&item.id]
    }

    /// The first picture's angle.
    pub fn angle(&self) -> f64 {
        self.turn_of(&self.image()).clockwise(0.0)
    }

    /// Writes the queue into a new base, as an edit the queue cannot take
    /// does, and records `command` on it.
    pub fn record_after_checkpoint(&mut self, command: Command) {
        let refused = Refusal("no checkpoint may be taken".to_string());
        let recorded = pdf_save::checkpoint::record_after_checkpoint(
            self,
            command,
            refused,
            |session, command| session.try_record(command).map_err(Refusal),
        );
        recorded.map_err(|refusal| refusal.0).unwrap();
        self.assert_saved_as_shown();
    }

    pub fn move_image(&mut self, x: f64, y: f64) {
        let item = self.image();
        let to = Rect { x, y, ..item.bbox };
        self.record(Command::MoveImage { item, to });
    }

    pub fn paste(&mut self, page: PageId, selection: &Selection, left: f64, top: f64) {
        let clip = pdf_save::checkpoint::copy_selection(self, ImportedSources::none(), selection)
            .expect("copies");
        self.paste_clip(page, clip, left, top);
    }

    pub fn paste_clip(&mut self, page: PageId, clip: ContentClip, left: f64, top: f64) {
        pdf_save::record_paste(
            &mut self.document,
            &self.base,
            ImportedSources::none(),
            page,
            clip,
            left,
            top,
        )
        .expect("pastes");
    }

    pub fn save(&self) -> Vec<u8> {
        save_document(SaveInput {
            document: &self.document,
            base: &self.base,
            original_bytes: Some(&self.bytes),
            intent: SaveIntent::Default,
            signatures: SignatureAcknowledgement::Unacknowledged,
            imported_sources: ImportedSources::none(),
        })
        .expect("the session saves")
    }

    pub fn assert_saved_as_shown(&self) {
        let reopened = Session::open(self.save());
        let (saved, shown) = (reopened.read(), self.read());
        for (saved, shown) in saved.images.iter().zip(&shown.images) {
            let (saved, shown) = (reopened.frame_of(saved), self.frame_of(shown));
            assert!(same_crop(saved.crop(), shown.crop()));
        }
        let boxes = |content: &PageContent| -> Vec<Rect> {
            let images = content.images.iter().map(|image| image.bbox);
            images
                .chain(content.paths.iter().map(|path| path.bbox))
                .collect()
        };
        let (saved, shown) = (boxes(&saved), boxes(&shown));
        assert_eq!(saved.len(), shown.len());
        for (saved, shown) in saved.iter().zip(&shown) {
            assert!(close(*saved, *shown), "saved {saved:?}, shown {shown:?}");
        }
    }

    /// The colours of the picture's quarters where the page shows it.
    pub fn picture(&self) -> String {
        quarters_at(self.save(), 0, self.image().bbox)
    }

    pub fn undo(&mut self) {
        assert!(pdf_save::checkpoint::undo(self));
        self.assert_saved_as_shown();
    }

    pub fn redo(&mut self) {
        assert!(pdf_save::checkpoint::redo(self));
        self.assert_saved_as_shown();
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

pub struct Refusal(String);

impl From<ContentEditRefusal> for Refusal {
    fn from(refusal: ContentEditRefusal) -> Self {
        Self(refusal.to_string())
    }
}

pub fn close(a: Rect, b: Rect) -> bool {
    (a.x - b.x).abs() < 1e-6
        && (a.y - b.y).abs() < 1e-6
        && (a.width - b.width).abs() < 1e-6
        && (a.height - b.height).abs() < 1e-6
}

pub fn same_crop(a: ImageCrop, b: ImageCrop) -> bool {
    let sides = |crop: ImageCrop| [crop.left, crop.top, crop.right, crop.bottom];
    (sides(a).iter().zip(sides(b))).all(|(a, b)| (a - b).abs() < 1e-9)
}

pub fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

/// The page as pdfium draws it, turned as its own `/Rotate` says, a pixel to
/// a point: its width, its height, and red, green, blue and alpha of each.
pub fn raster(bytes: Vec<u8>, page: u32) -> (usize, usize, Vec<u8>) {
    let renderer = pdf_render::PdfiumRenderer::new();
    let doc = renderer.open_document_from_bytes(bytes, None).unwrap();
    let bitmap = renderer
        .render_page(
            doc,
            page,
            72,
            None,
            pdf_render::RenderOptions::default(),
            pdf_render::Priority::Visible,
        )
        .wait()
        .unwrap();
    let (width, height) = (bitmap.width().unwrap(), bitmap.height().unwrap());
    (
        width as usize,
        height as usize,
        bitmap.get_pixels().unwrap(),
    )
}

/// The colour in the middle of each quarter of `bbox`, read across and down.
pub fn quarters_at(bytes: Vec<u8>, page: u32, bbox: Rect) -> String {
    let (width, height, pixels) = raster(bytes, page);
    [(0.25, 0.75), (0.75, 0.75), (0.25, 0.25), (0.75, 0.25)]
        .iter()
        .map(|(across, up)| {
            let x = (bbox.x + bbox.width * across) as usize;
            let y = (height as f64 - (bbox.y + bbox.height * up)) as usize;
            let at = (y * width + x) * 4;
            let on = |channel: usize| pixels[at + channel] > 128;
            match (on(0), on(1), on(2)) {
                (true, false, false) => 'R',
                (false, true, false) => 'G',
                (false, false, true) => 'B',
                (false, false, false) => 'K',
                (true, true, true) => '.',
                _ => '?',
            }
        })
        .collect()
}

/// The picture as the file has it, and mirrored each way.
pub const UPRIGHT: &str = "RBGK";
pub const LEFT_RIGHT: &str = "BRKG";
pub const TOP_BOTTOM: &str = "GKRB";

/// One edit of the session.
pub type Step<'a> = &'a dyn Fn(&mut Session);

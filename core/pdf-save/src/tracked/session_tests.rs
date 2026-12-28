//! The sets of a session that keeps its base and the bytes it was parsed
//! from, through a checkpoint, undo and redo across it, and a save.

use std::collections::HashSet;
use std::sync::Arc;

use lopdf::{dictionary, Object, Stream};
use pdf_document::{Command, Document, PageContent, PageId, Rect, TextRun};
use pdf_edit::Selection;
use pdf_manip::LopdfDocument;

use super::{keys, restore_saved, subset, take_saved, watch, Key, Tracked, TrackedSession, View};
use crate::bridge::ImportedSources;
use crate::checkpoint::{CheckpointSession, Checkpoints};
use crate::{ContentEditRefusal, SaveInput, SaveIntent, SignatureAcknowledgement};

const PAGE: PageId = PageId(0);

/// A page of three lines, none near another.
fn three_lines() -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let stream = doc.add_object(Stream::new(
        dictionary! {},
        b"BT /F1 24 Tf 100 700 Td (Alpha) Tj ET\n\
          BT /F1 24 Tf 100 500 Td (Beta) Tj ET\n\
          BT /F1 24 Tf 100 300 Td (Gamma) Tj ET"
            .to_vec(),
    ));
    let font = Object::Dictionary(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let page = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Contents" => stream,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
    });
    let pages = dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()] };
    doc.objects.insert(pages_id, Object::Dictionary(pages));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).expect("the fixture serializes");
    bytes
}

type Base = (Arc<LopdfDocument>, Vec<u8>);

struct Session {
    document: Document,
    base: Arc<LopdfDocument>,
    bytes: Vec<u8>,
    checkpoints: Checkpoints<Base>,
    tracked: Tracked,
}

impl CheckpointSession for Session {
    type Base = Base;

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
    fn checkpoints(&self) -> &Checkpoints<Base> {
        &self.checkpoints
    }
    fn checkpoints_mut(&mut self) -> &mut Checkpoints<Base> {
        &mut self.checkpoints
    }
    fn checkpointed_base(&self, base: LopdfDocument, bytes: Vec<u8>) -> Base {
        (Arc::new(base), bytes)
    }
    fn replace_base(&mut self, (base, bytes): Base) -> Base {
        let base = std::mem::replace(&mut self.base, base);
        (base, std::mem::replace(&mut self.bytes, bytes))
    }
}

impl TrackedSession for Session {
    fn shared_base(&self) -> Arc<LopdfDocument> {
        self.base.clone()
    }
    fn tracked_mut(&mut self) -> &mut Tracked {
        &mut self.tracked
    }
}

struct Refusal(String);

impl From<ContentEditRefusal> for Refusal {
    fn from(refusal: ContentEditRefusal) -> Self {
        Self(refusal.to_string())
    }
}

impl Session {
    fn open(bytes: Vec<u8>) -> Self {
        let (base, security) = pdf_manip::open_document_from_bytes(&bytes, None).unwrap();
        Self {
            document: crate::document_from_lopdf(&base, security).unwrap(),
            base: Arc::new(base),
            bytes,
            checkpoints: Checkpoints::default(),
            tracked: Tracked::default(),
        }
    }

    fn page(&self) -> PageContent {
        let sources = ImportedSources::none();
        crate::read_pending_page_content_of(&self.document, PAGE, &self.base, sources).unwrap()
    }

    fn line(&self, text: &str) -> TextRun {
        let runs = self.page().text_runs;
        let mut runs = runs.into_iter().filter(|run| run.text == text);
        runs.next().unwrap_or_else(|| panic!("no {text:?}"))
    }

    fn record(&mut self, command: Command) {
        let watch = watch(self);
        crate::content_edit::record_content(self, command, |session, command| {
            let sources = ImportedSources::none();
            crate::record_content_command(&mut session.document, &session.base, sources, command)
                .map_err(|error| Refusal(error.to_string()))
        })
        .map_err(|refusal| refusal.0)
        .expect("the edit records");
        watch.edited(self);
    }

    fn step(&mut self, undo: bool) {
        let watch = watch(self);
        let stepped = if undo {
            crate::checkpoint::undo(self)
        } else {
            crate::checkpoint::redo(self)
        };
        assert!(stepped);
        watch.stepped(self, undo);
    }

    /// The text of what `items` holds of the page, in alphabetical order.
    fn texts(&self, items: &HashSet<Key>) -> Vec<String> {
        let shown = Selection {
            runs: self.page().text_runs,
            ..Selection::default()
        };
        let mut runs = subset(&shown, items).runs;
        runs.sort_by(|a, b| a.text.cmp(&b.text));
        runs.into_iter().map(|run| run.text).collect()
    }

    /// What a press on `text` takes: its whole group.
    fn picked(&self, text: &str) -> Vec<String> {
        let one = selection([self.line(text)]);
        let view = View::new(&self.tracked, &self.document.pending_edits);
        self.texts(&keys(&view.whole(&self.page(), one)))
    }

    fn locked(&self) -> Vec<String> {
        self.texts(&self.tracked.locked_on(PAGE, &self.document.pending_edits))
    }
}

fn selection<const N: usize>(runs: [TextRun; N]) -> Selection {
    Selection {
        runs: runs.into(),
        ..Selection::default()
    }
}

/// A session with Alpha and Beta grouped and Gamma locked.
fn grouped_and_locked() -> Session {
    let mut session = Session::open(three_lines());
    let pair = selection([session.line("Alpha"), session.line("Beta")]);
    let last = selection([session.line("Gamma")]);
    session.tracked.group(PAGE, &keys(&pair));
    assert_eq!(session.tracked.lock(PAGE, &[keys(&last)]), 1);
    session
}

/// Moves Alpha and retypes it, which takes a checkpoint.
fn move_and_retype(session: &mut Session) {
    let item = session.line("Alpha");
    let to = Rect {
        y: 100.0,
        ..item.bbox
    };
    session.record(Command::MoveTextRun { item, to });
    assert_eq!(session.checkpoints.generation(), 0);
    session.record(Command::ReplaceTextRunContent {
        item: session.line("Alpha"),
        after: "Altered".to_string(),
    });
    assert_eq!(session.checkpoints.generation(), 1);
}

#[test]
fn the_sets_follow_their_items_across_a_checkpoint_and_back() {
    let mut session = grouped_and_locked();
    move_and_retype(&mut session);
    assert_eq!(session.picked("Beta"), ["Altered", "Beta"]);
    assert_eq!(session.locked(), ["Gamma"]);

    for _ in 0..2 {
        session.step(true);
        assert_eq!(session.picked("Beta"), ["Alpha", "Beta"]);
        assert_eq!(session.locked(), ["Gamma"]);
    }
    session.step(false);
    assert_eq!(session.picked("Beta"), ["Alpha", "Beta"]);
    session.step(false);
    assert_eq!(session.picked("Beta"), ["Altered", "Beta"]);
    assert_eq!(session.locked(), ["Gamma"]);
}

#[test]
fn the_sets_are_put_back_on_the_file_a_save_wrote() {
    let mut session = grouped_and_locked();
    move_and_retype(&mut session);
    let none = ImportedSources::none();
    let saved = take_saved(&session.document, &session.base, none, &mut session.tracked);
    let written = crate::save_document(SaveInput {
        document: &session.document,
        base: &session.base,
        original_bytes: Some(&session.bytes),
        intent: SaveIntent::Default,
        imported_sources: ImportedSources::none(),
        signatures: SignatureAcknowledgement::Unacknowledged,
    })
    .expect("saves");

    let mut reopened = Session::open(written);
    let none = ImportedSources::none();
    let (document, base) = (&reopened.document, &reopened.base);
    restore_saved(saved, document, base, none, &mut reopened.tracked);
    assert_eq!(reopened.picked("Beta"), ["Altered", "Beta"]);
    assert_eq!(reopened.locked(), ["Gamma"]);
}

//! A checkpoint parked behind or ahead of the live base keeps the bytes it
//! was parsed from, not the parse, and undo and redo parse it again when they
//! step back into it.

use lopdf::{dictionary, Object, Stream};
use pdf_document::{Command, Document, PageContent, PageId, Rect, TextRun};
use pdf_manip::LopdfDocument;

use super::{CheckpointSession, Checkpoints, Parked};
use crate::bridge::ImportedSources;

/// A one-page PDF painting "Hello" and " world" in Helvetica.
fn hello_pdf() -> Vec<u8> {
    hello_pdf_with(false)
}

/// [`hello_pdf`], with a comment on the page when `commented`.
fn hello_pdf_with(commented: bool) -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let stream = doc.add_object(Stream::new(
        dictionary! {},
        b"BT /F1 12 Tf 72 700 Td (Hello) Tj ( world) Tj ET".to_vec(),
    ));
    let font = Object::Dictionary(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let page = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Contents" => stream,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()],
        }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    if commented {
        let note = doc.add_object(dictionary! {
            "Type" => "Annot",
            "Subtype" => "Text",
            "Rect" => vec![300.into(), 300.into(), 320.into(), 320.into()],
            "Contents" => Object::string_literal("From the file"),
        });
        doc.get_dictionary_mut(page)
            .unwrap()
            .set("Annots", vec![Object::Reference(note)]);
    }
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).expect("the fixture serializes");
    bytes
}

/// An editing session the way the FFI keeps one: the model, the parse it is
/// recorded against, that parse's bytes, and its checkpoints.
struct Session {
    document: Document,
    base: LopdfDocument,
    bytes: Vec<u8>,
    checkpoints: Checkpoints<(LopdfDocument, Vec<u8>)>,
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

/// What a reader sees and what undo and redo walk: page 0 as the pending
/// edits overlay it, and the queue.
#[derive(Debug, PartialEq)]
struct Snapshot {
    page: PageContent,
    queue: Vec<Command>,
    bytes: Vec<u8>,
}

impl Session {
    fn open() -> Self {
        Self::open_bytes(hello_pdf())
    }

    fn open_bytes(bytes: Vec<u8>) -> Self {
        let (base, security) = pdf_manip::open_document_from_bytes(&bytes, None).unwrap();
        let document = crate::document_from_lopdf(&base, security).unwrap();
        Session {
            document,
            base,
            bytes,
            checkpoints: Checkpoints::default(),
        }
    }

    fn page(&self) -> PageContent {
        crate::read_pending_page_content_of(
            &self.document,
            PageId(0),
            &self.base,
            ImportedSources::none(),
        )
        .expect("page 0 reads")
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            page: self.page(),
            queue: self.document.pending_edits.entries().to_vec(),
            bytes: self.bytes.clone(),
        }
    }

    /// The run that is not " world": the one every edit here changes.
    fn edited_run(&self) -> TextRun {
        self.page()
            .text_runs
            .into_iter()
            .find(|run| run.text != " world")
            .expect("the edited run is on the page")
    }

    fn record(&mut self, command: Command) {
        super::record(self, command, |session, command| {
            crate::record_content_command(
                &mut session.document,
                &session.base,
                ImportedSources::none(),
                command,
            )
        })
        .expect("the edit records");
    }

    /// Edit `step` of a chain that alternately retypes and moves the same
    /// run, so that every edit after the first takes a checkpoint.
    fn edit(&mut self, step: usize) {
        let run = self.edited_run();
        let command = if step.is_multiple_of(2) {
            Command::ReplaceTextRunContent {
                item: run,
                after: format!("Edit{step}"),
            }
        } else {
            let to = Rect {
                x: run.bbox.x + 5.0,
                ..run.bbox
            };
            Command::MoveTextRun { item: run, to }
        };
        self.record(command);
    }

    /// How many checkpoints kept behind or ahead still hold a parse.
    fn parked_parses(&self) -> usize {
        self.checkpoints
            .behind
            .iter()
            .chain(&self.checkpoints.ahead)
            .filter(|checkpoint| matches!(checkpoint.base, Parked::Base(_)))
            .count()
    }

    /// Every parked base's bytes replaced by bytes that do not parse.
    fn corrupt_parked_bytes(&mut self) -> usize {
        let mut corrupted = 0;
        for checkpoint in self
            .checkpoints
            .behind
            .iter_mut()
            .chain(&mut self.checkpoints.ahead)
        {
            if let Parked::Bytes(bytes) = &mut checkpoint.base {
                *bytes = b"not a pdf".to_vec();
                corrupted += 1;
            }
        }
        corrupted
    }

    fn stacks(&self) -> (usize, usize, u64) {
        (
            self.checkpoints.behind.len(),
            self.checkpoints.ahead.len(),
            self.checkpoints.generation(),
        )
    }
}

/// A session edited `edits` times, and what it read before the first edit
/// and after each one.
fn edited(edits: usize) -> (Session, Vec<Snapshot>) {
    let mut session = Session::open();
    let mut snapshots = vec![session.snapshot()];
    for step in 0..edits {
        session.edit(step);
        snapshots.push(session.snapshot());
    }
    (session, snapshots)
}

/// What `page` shows, whichever base it was read from: a step inside a
/// queue and the same step across a checkpoint read different bases, which
/// number and order their runs differently, and where a pending edit's box
/// is an estimate that may be off by a rounding.
fn shown(page: &PageContent) -> Vec<(String, i64, i64)> {
    let tenths = |value: f64| (value * 10.0).round() as i64;
    let mut runs: Vec<_> = page
        .text_runs
        .iter()
        .map(|run| (run.text.clone(), tenths(run.bbox.x), tenths(run.bbox.y)))
        .collect();
    runs.sort_by(|a, b| a.0.cmp(&b.0));
    runs
}

#[test]
fn every_edit_after_the_first_takes_a_checkpoint() {
    let (session, _) = edited(4);
    assert_eq!(session.checkpoints.behind.len(), 3);
}

#[test]
fn a_checkpoint_behind_keeps_its_bytes_and_no_parse() {
    let (mut session, _) = edited(4);
    assert_eq!(session.parked_parses(), 0, "nothing behind holds a parse");
    match &session.checkpoints.behind[0].base {
        Parked::Bytes(bytes) => assert_eq!(*bytes, hello_pdf(), "the file as opened"),
        Parked::Base(_) => unreachable!("checked above"),
    }

    // Undo back across all three checkpoints: what is parked ahead is lean
    // too.
    for _ in 0..4 {
        assert!(super::undo(&mut session));
    }
    assert_eq!(session.checkpoints.ahead.len(), 3);
    assert_eq!(session.parked_parses(), 0, "nothing ahead holds a parse");
}

#[test]
fn undo_across_a_checkpoint_lands_on_what_was_there_before_it() {
    let (mut session, snapshots) = edited(2);
    let generation = session.checkpoints.generation();

    assert!(super::undo(&mut session), "the move, in the live queue");
    assert_eq!(session.checkpoints.generation(), generation);
    assert!(
        super::undo(&mut session),
        "the retype, behind the checkpoint"
    );

    assert_eq!(session.snapshot(), snapshots[0]);
    assert_eq!(session.checkpoints.generation(), generation + 1);
    assert!(!super::can_undo(&session));
}

/// What a shell needs to compare the two sides of a swap: the queue left
/// behind in one direction, ahead in the other.
#[test]
fn the_queue_a_swap_left_can_be_read_on_either_side() {
    let (mut session, _) = edited(2);
    let entries = |log: Option<&pdf_document::EditLog>| log.map(|log| log.entries().len());
    assert_eq!(entries(session.checkpoints.log_behind()), Some(1));
    assert_eq!(entries(session.checkpoints.log_ahead()), None);

    assert!(super::undo(&mut session));
    assert!(super::undo(&mut session));

    assert_eq!(entries(session.checkpoints.log_behind()), None);
    assert_eq!(entries(session.checkpoints.log_ahead()), Some(0));
}

#[test]
fn redo_across_a_checkpoint_lands_on_what_was_there_after_it() {
    let (mut session, snapshots) = edited(2);
    assert!(super::undo(&mut session));
    assert!(super::undo(&mut session));

    assert!(super::redo(&mut session), "the retype");
    assert_eq!(session.snapshot().page, snapshots[1].page);
    assert!(
        super::redo(&mut session),
        "the move, ahead of the checkpoint"
    );

    assert_eq!(session.snapshot(), snapshots[2]);
    assert!(!super::can_redo(&session));
    assert_eq!(session.parked_parses(), 0);
}

#[test]
fn undo_and_redo_walk_through_several_checkpoints_in_a_row() {
    let edits = 6;
    let (mut session, snapshots) = edited(edits);
    assert_eq!(session.checkpoints.behind.len(), edits - 1);

    for back in 1..=edits {
        assert!(super::undo(&mut session), "undo {back}");
        assert_eq!(
            shown(&session.page()),
            shown(&snapshots[edits - back].page),
            "after undo {back}"
        );
    }
    assert_eq!(session.snapshot(), snapshots[0]);
    assert!(!super::undo(&mut session));

    for (forward, after) in snapshots.iter().enumerate().skip(1) {
        assert!(super::redo(&mut session), "redo {forward}");
        assert_eq!(
            shown(&session.page()),
            shown(&after.page),
            "after redo {forward}"
        );
    }
    assert_eq!(session.snapshot(), snapshots[edits]);
    assert!(!super::redo(&mut session));
    assert_eq!(session.parked_parses(), 0);
}

#[test]
fn an_undo_whose_checkpoint_does_not_parse_changes_nothing() {
    let (mut session, _) = edited(2);
    assert!(super::undo(&mut session), "the move, in the live queue");
    assert_eq!(session.corrupt_parked_bytes(), 1);
    let before = (session.snapshot(), session.stacks());

    assert!(!super::undo(&mut session));

    assert_eq!((session.snapshot(), session.stacks()), before);
    assert!(super::can_undo(&session), "the checkpoint is still behind");
}

#[test]
fn a_redo_whose_checkpoint_does_not_parse_changes_nothing() {
    let (mut session, _) = edited(2);
    assert!(super::undo(&mut session));
    assert!(super::undo(&mut session));
    assert!(super::redo(&mut session), "the retype, in the live queue");
    assert_eq!(session.corrupt_parked_bytes(), 1);
    let before = (session.snapshot(), session.stacks());

    assert!(!super::redo(&mut session));

    assert_eq!((session.snapshot(), session.stacks()), before);
    assert!(super::can_redo(&session), "the checkpoint is still ahead");
}

/// The file's comments are lifted into the model, which a checkpoint keeps:
/// the rewrite leaves them the same objects, so they stay the same model.
#[test]
fn a_file_with_comments_still_checkpoints_and_keeps_them() {
    let mut session = Session::open_bytes(hello_pdf_with(true));
    let lifted = session.document.annotations.clone();
    assert_eq!(lifted.len(), 1);

    session.edit(0);
    session.edit(1);

    assert_eq!(session.checkpoints.behind.len(), 1);
    assert_eq!(session.document.annotations, lifted);
}

/// A rewrite that would move a lifted comment to another object leaves the
/// model naming objects the new base does not have — so no checkpoint.
#[test]
fn a_rewrite_that_would_renumber_a_lifted_comment_takes_no_checkpoint() {
    let mut session = Session::open_bytes(hello_pdf_with(true));
    session.edit(0);
    let mut entry = session
        .document
        .file_annotations
        .iter()
        .next()
        .expect("lifted")
        .clone();
    entry.object.number += 100;
    session.document.file_annotations.insert(entry);

    let run = session.edited_run();
    let to = Rect {
        x: run.bbox.x + 5.0,
        ..run.bbox
    };
    let refused = super::record(
        &mut session,
        Command::MoveTextRun { item: run, to },
        |session, command| {
            crate::record_content_command(
                &mut session.document,
                &session.base,
                ImportedSources::none(),
                command,
            )
        },
    );

    assert!(refused.is_err());
    assert!(session.checkpoints.behind.is_empty());
}

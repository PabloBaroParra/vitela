//! A paragraph moved as a block, then retyped as a block, then one of its
//! runs moved on its own — every step recorded before any save.
//!
//! The single move used to fold into the *first* queued batch naming the
//! run (the block move) and was checked against that batch alone. The
//! retype queued after it still expected the run where the block move had
//! put it, so the queue no longer replayed: the move was accepted, and every
//! save after it failed. These tests pin that the move is either refused
//! with "save first" — which the checkpoint path turns into a write of the
//! intact queue and a retry — or recorded so that the document still saves.

use pdf_document::{Command, Document, PageId, TextRun};
use pdf_edit::group_text_runs;
use pdf_manip::LopdfDocument;
use pdf_save::{
    record_content_batch, record_content_command, save_document, CheckpointSession, Checkpoints,
    ImportedSources, RecordError, SaveInput, SaveIntent, SignatureAcknowledgement,
};

const RETYPED: &str = "COMPOSICIÓN: Aluminio lacado con rotura de puente térmico\n\
                       COLOR: Negro RAL 9005 mate\n\
                       APERTURA: Corredera de dos hojas\n\
                       GARANTÍA: Total en perfilería y herrajes";

fn fixture_bytes() -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/content-edit/reportlab_quote_paragraph.pdf");
    std::fs::read(path).expect("committed fixture must be readable")
}

struct Session {
    document: Document,
    base: LopdfDocument,
    bytes: Vec<u8>,
    checkpoints: Checkpoints<(LopdfDocument, Vec<u8>)>,
}

impl Session {
    fn open(bytes: Vec<u8>) -> Self {
        let (base, security) = pdf_manip::open_document_from_bytes(&bytes, None).unwrap();
        let document = pdf_save::document_from_lopdf(&base, security).unwrap();
        Session {
            document,
            base,
            bytes,
            checkpoints: Checkpoints::default(),
        }
    }

    /// The runs of page 0 as a shell shows them: pending edits overlaid.
    fn runs(&self) -> Vec<TextRun> {
        pdf_save::read_pending_page_content_of(
            &self.document,
            PageId(0),
            &self.base,
            ImportedSources::none(),
        )
        .unwrap()
        .text_runs
    }

    /// The spec paragraph's runs as shown, in block order.
    fn spec_runs(&self) -> Vec<TextRun> {
        let runs = self.runs();
        let block = group_text_runs(&runs)
            .into_iter()
            .find(|block| block.text.starts_with("COMPOSICI"))
            .expect("the spec paragraph");
        assert!(block.lines.len() > 1, "a multi-line paragraph: {block:?}");
        block
            .runs
            .iter()
            .map(|id| runs.iter().find(|run| run.id == *id).unwrap().clone())
            .collect()
    }

    fn record_batch(&mut self, command: Command) -> Result<(), RecordError> {
        record_content_batch(
            &mut self.document,
            &self.base,
            ImportedSources::none(),
            command,
        )
    }

    /// Records with no checkpoint to fall back on.
    fn record_plain(&mut self, command: Command) -> Result<(), RecordError> {
        record_content_command(
            &mut self.document,
            &self.base,
            ImportedSources::none(),
            command,
        )
    }

    /// Records through the checkpointing path every shell uses.
    fn record(&mut self, command: Command) -> Result<(), RecordError> {
        pdf_save::checkpoint::record(self, command, |session, command| {
            record_content_command(
                &mut session.document,
                &session.base,
                ImportedSources::none(),
                command,
            )
        })
    }

    fn saved(&self) -> Result<Session, String> {
        let bytes = save_document(SaveInput {
            document: &self.document,
            base: &self.base,
            original_bytes: Some(&self.bytes),
            intent: SaveIntent::Default,
            signatures: SignatureAcknowledgement::Unacknowledged,
            imported_sources: ImportedSources::none(),
        })
        .map_err(|error| error.to_string())?;
        Ok(Session::open(bytes))
    }

    /// Steps 1 and 2: the paragraph moved as a block, then retyped.
    fn moved_then_retyped() -> Session {
        let mut session = Session::open(fixture_bytes());
        let moved = pdf_edit::move_block(&session.spec_runs(), 30.0, -40.0).expect("a batch");
        session.record_batch(moved).expect("the block move records");
        let block = session.spec_runs();
        let retype = pdf_save::retype_text_block_of(
            &session.document,
            &session.base,
            ImportedSources::none(),
            &block,
            RETYPED,
            false,
        )
        .expect("retypable")
        .expect("a batch");
        session.record_batch(retype).expect("the retype records");
        session
            .saved()
            .expect("the queue saves before the third step");
        session
    }

    /// Step 3: the first run of the paragraph, as shown, moved on its own.
    fn first_run_moved(&self) -> (TextRun, Command) {
        let first = self.spec_runs().into_iter().next().unwrap();
        let mut to = first.bbox;
        to.x += 15.0;
        to.y += 25.0;
        let command = Command::MoveTextRun {
            item: first.clone(),
            to,
        };
        (first, command)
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

/// A run starting with `prefix` on the saved page sits at `(x, y)`.
fn assert_run_at(saved: &Session, prefix: &str, x: f64, y: f64) {
    let runs = saved.runs();
    let found = runs
        .iter()
        .find(|run| run.text.starts_with(prefix))
        .unwrap_or_else(|| panic!("no run {prefix:?} in {runs:?}"));
    assert!(
        (found.bbox.x - x).abs() < 1.0 && (found.bbox.y - y).abs() < 1.0,
        "{prefix:?} at ({}, {}), expected ({x}, {y})",
        found.bbox.x,
        found.bbox.y
    );
}

#[test]
fn moving_a_run_of_a_moved_then_retyped_paragraph_never_breaks_the_save() {
    let mut session = Session::moved_then_retyped();
    let (first, command) = session.first_run_moved();
    let before = session.document.pending_edits.entries().to_vec();

    match session.record_plain(command) {
        Ok(()) => {
            let saved = session
                .saved()
                .expect("an accepted move must leave a saveable queue");
            let prefix: String = first.text.chars().take(8).collect();
            assert_run_at(&saved, &prefix, first.bbox.x + 15.0, first.bbox.y + 25.0);
        }
        Err(RecordError::Refused(reason)) => {
            assert!(reason.contains("save"), "a save-first refusal: {reason}");
            assert_eq!(
                session.document.pending_edits.entries(),
                &before[..],
                "a refusal leaves the queue as it was"
            );
            session.saved().expect("the queue still saves");
        }
        Err(other) => panic!("unexpected failure: {other}"),
    }
}

#[test]
fn moving_a_run_of_a_moved_then_retyped_paragraph_goes_through_a_checkpoint() {
    let mut session = Session::moved_then_retyped();
    let (first, command) = session.first_run_moved();

    let generation = session.checkpoints.generation();

    session
        .record(command)
        .expect("recorded, through a checkpoint if need be");

    assert_eq!(
        session.checkpoints.generation(),
        generation + 1,
        "the queue the move cannot join is written into a new base first"
    );

    let saved = session.saved().expect("the document still saves");
    let prefix: String = first.text.chars().take(8).collect();
    assert_run_at(&saved, &prefix, first.bbox.x + 15.0, first.bbox.y + 25.0);
    assert!(
        saved.runs().iter().any(|run| run.text.contains("Negro")),
        "the retype is kept"
    );
}

//! Bring forward, Send backward, Bring to front and Send to back (#935). For
//! page content, `pdf_save::record_restack` through this session's
//! checkpoints, gated like every multi-item content edit; for annotations,
//! `pdf_annotate::restack_annotation`, gated like every annotation edit.
//!
//! What cannot go the way asked is an answer rather than an error, so a shell
//! says why in the reader's language.

use pdf_document::{AnnotationId, Command, Restack};
use pdf_edit::RestackRefusal;

use crate::content_selection::{core_selection, FfiContentSelection};
use crate::document::{apply_command, DocumentHandle, DocumentState};
use crate::error::FfiError;

/// Where in the order its page paints things a selection goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiRestack {
    /// Over the next item that overlaps it.
    Forward,
    /// Under the next item that overlaps it.
    Backward,
    ToFront,
    ToBack,
}

/// Why a selection cannot go the way asked: `pdf_edit::RestackRefusal`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiRestackRefusal {
    NothingAbove,
    NothingBelow,
    AlreadyFront,
    AlreadyBack,
    InForm,
    MarkedContent,
    TextClip,
    SpacingOperator,
}

/// What [`restack_content_selection`] did.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum FfiRestackOutcome {
    /// Recorded as one undo step. The ids are what the page calls the members
    /// now, each kind in the order given: a checkpoint names them anew.
    Done {
        runs: Vec<u64>,
        images: Vec<u64>,
        paths: Vec<u64>,
    },
    /// Nothing was recorded.
    Refused { refusal: FfiRestackRefusal },
}

/// Sends every member of `selection` `to` another place in what its page
/// paints over what, the members keeping their order among themselves.
#[uniffi::export]
pub fn restack_content_selection(
    handle: &DocumentHandle,
    selection: FfiContentSelection,
    to: FfiRestack,
) -> Result<FfiRestackOutcome, FfiError> {
    let mut state = handle.lock();
    pdf_save::ensure_content_editing(state.document().security.as_ref())?;
    let selection = core_selection(&state, selection)?;
    if selection.is_empty() {
        return Err(FfiError::UnsupportedOperation {
            detail: "The selection is empty.".to_string(),
        });
    }
    let to = Restack::from(to);
    // Asked first: one that changes nothing must not cost the checkpoint a
    // refusal from the queue would try.
    if let Some(refusal) = refusal_of(&state, &selection, to) {
        return Ok(refused(refusal));
    }
    let command = Command::RestackContent {
        runs: selection.runs,
        images: selection.images,
        paths: selection.paths,
        to,
    };
    // What the core says of the restack itself, also when only the try after
    // a checkpoint got that far.
    let mut why = None;
    let recorded =
        pdf_save::content_edit::record_content(&mut *state, command, |state, command| {
            state.record(|document, base, sources| {
                pdf_save::record_restack(document, base, sources, command)
                    .inspect_err(|error| why = pdf_save::restack_refusal(error).or(why))
            })
        });
    match (recorded, why) {
        (Ok(()), _) => Ok(done(&state)),
        (Err(_), Some(refusal)) => Ok(refused(refusal)),
        (Err(error), None) => Err(error),
    }
}

/// Why an annotation cannot go the way asked: `pdf_annotate::RestackRefusal`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiAnnotationRestackRefusal {
    /// The document holds no annotation with that id.
    NotFound,
    /// It came with the file, whose annotations keep their order.
    FromFile,
    /// A reply or a review state: it paints nothing of its own.
    NotPainted,
    Locked,
    NothingAbove,
    NothingBelow,
    AlreadyFront,
    AlreadyBack,
}

/// Sends an annotation this session drew `to` another place among the others
/// it drew on that page, as one undo step. `None` once it is recorded; the
/// reason, with nothing recorded, when it cannot go there.
#[uniffi::export]
pub fn restack_annotation(
    handle: &DocumentHandle,
    annotation_id: u64,
    to: FfiRestack,
) -> Result<Option<FfiAnnotationRestackRefusal>, FfiError> {
    let mut state = handle.lock();
    let class = pdf_save::EditClass {
        annotation: true,
        ..Default::default()
    };
    pdf_save::check_edit(state.document().security.as_ref(), class)?;
    let id = AnnotationId(annotation_id);
    let command = match pdf_annotate::restack_annotation(state.document(), id, to.into()) {
        Ok(command) => command,
        Err(refusal) => return Ok(Some(refusal.into())),
    };
    pdf_save::check_file_comment_edit(state.document(), &command)?;
    if !apply_command(state.document_mut(), command) {
        return Err(FfiError::UnsupportedOperation {
            detail: "The order was rejected against the open document.".to_string(),
        });
    }
    Ok(None)
}

impl From<pdf_annotate::RestackRefusal> for FfiAnnotationRestackRefusal {
    fn from(refusal: pdf_annotate::RestackRefusal) -> Self {
        use pdf_annotate::RestackRefusal as R;
        match refusal {
            R::NotFound => Self::NotFound,
            R::FromFile => Self::FromFile,
            R::NotPainted => Self::NotPainted,
            R::Locked => Self::Locked,
            R::NothingAbove => Self::NothingAbove,
            R::NothingBelow => Self::NothingBelow,
            R::AlreadyFront => Self::AlreadyFront,
            R::AlreadyBack => Self::AlreadyBack,
        }
    }
}

fn refusal_of(
    state: &DocumentState,
    selection: &pdf_edit::Selection,
    to: Restack,
) -> Option<RestackRefusal> {
    let offer = state.with_imported_sources(|sources| {
        pdf_save::restack_offer_of(state.document(), state.base(), sources, selection)
    })?;
    let at = Restack::ALL.iter().position(|one| *one == to)?;
    offer[at].err()
}

/// The members by the ids the restack just recorded names them by.
fn done(state: &DocumentState) -> FfiRestackOutcome {
    let ids = match state.document().pending_edits.entries().last() {
        Some(Command::RestackContent {
            runs,
            images,
            paths,
            ..
        }) => (
            runs.iter().map(|item| item.id.0).collect(),
            images.iter().map(|item| item.id.0).collect(),
            paths.iter().map(|item| item.id.0).collect(),
        ),
        _ => Default::default(),
    };
    let (runs, images, paths) = ids;
    FfiRestackOutcome::Done {
        runs,
        images,
        paths,
    }
}

fn refused(refusal: RestackRefusal) -> FfiRestackOutcome {
    FfiRestackOutcome::Refused {
        refusal: refusal.into(),
    }
}

impl From<FfiRestack> for Restack {
    fn from(to: FfiRestack) -> Self {
        match to {
            FfiRestack::Forward => Restack::Forward,
            FfiRestack::Backward => Restack::Backward,
            FfiRestack::ToFront => Restack::ToFront,
            FfiRestack::ToBack => Restack::ToBack,
        }
    }
}

impl From<RestackRefusal> for FfiRestackRefusal {
    fn from(refusal: RestackRefusal) -> Self {
        match refusal {
            RestackRefusal::NothingAbove => Self::NothingAbove,
            RestackRefusal::NothingBelow => Self::NothingBelow,
            RestackRefusal::AlreadyFront => Self::AlreadyFront,
            RestackRefusal::AlreadyBack => Self::AlreadyBack,
            RestackRefusal::InForm => Self::InForm,
            RestackRefusal::MarkedContent => Self::MarkedContent,
            RestackRefusal::TextClip => Self::TextClip,
            RestackRefusal::SpacingOperator => Self::SpacingOperator,
        }
    }
}

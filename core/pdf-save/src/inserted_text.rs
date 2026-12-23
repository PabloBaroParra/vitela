//! New text that takes the look of the text it is typed next to (#974).

use lopdf::{Document as LopdfDoc, ObjectId};
use pdf_document::{Command, Document, PageId, TextPaint, TextRun};
use pdf_edit::{EditError, TextModel};
use pdf_manip::LopdfDocument;

use crate::bridge::ImportedSources;
use crate::content::{page_after_pending, writes_on};
use crate::error::SaveError;
use crate::origin::{page_backing, written_blank_page, PageBacking};
use crate::record::{record_content_command, RecordError};

/// The text on `page` that text typed at `point` looks like, as the reader
/// sees the page: what the queue added or changed counts as it is now.
/// One for which `suits` is false gives way to the next near one, and there is
/// `None` when none is left.
pub fn text_model_of(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    page: PageId,
    point: (f64, f64),
    suits: impl Fn(&TextModel) -> bool,
) -> Result<Option<TextModel>, SaveError> {
    let shown = document.pages.iter().find(|shown| shown.id == page);
    let turn = shown.map(|page| page.rotation).unwrap_or_default();
    on_page_as_shown(document, base, sources, page, |written, object| {
        pdf_edit::text_model(written, object, page, turn, point, suits)
    })
}

/// Records `run`, a new text, in the look of `model`: one undo step.
///
/// What is typed is never refused for its look. Where it cannot be written in
/// that of `model` it is recorded as [`Command::InsertTextRun`] has it, and
/// only what that is refused for is an error.
pub fn record_inserted_text(
    document: &mut Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    run: TextRun,
    model: Option<&TextModel>,
) -> Result<(), RecordError> {
    if let Some(model) = model {
        let painted = painted_like(document, base, sources, &run, model);
        let recorded = painted
            .map_err(RecordError::from)
            .and_then(|painted| record_content_command(document, base, sources, painted));
        if recorded.is_ok() {
            return Ok(());
        }
    }
    record_content_command(document, base, sources, Command::InsertTextRun(run))
}

/// `run` in the look of `model`, with the place and the box that gives it.
fn painted_like(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    run: &TextRun,
    model: &TextModel,
) -> Result<Command, SaveError> {
    let point = (run.bbox.x, run.bbox.y);
    let mut painted = on_page_as_shown(document, base, sources, run.page, |page, object| {
        model.at(page, object, point, &run.text)
    })?;
    let in_the_file = crate::page_font_families_of(document, run.page, base, sources)?;
    if !in_the_file.contains_key(&painted.0.resource_font_name) {
        painted = model.with_its_font(painted);
    }
    let (painted, paint) = painted;
    let item = TextRun {
        id: run.id,
        page: run.page,
        ..painted
    };
    measured(document, base, sources, item, paint)
}

/// `item`, painted with `paint`, in the box its words take by now.
pub(crate) fn measured(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    item: TextRun,
    paint: TextPaint,
) -> Result<Command, SaveError> {
    let bbox = on_page_as_shown(document, base, sources, item.page, |page, object| {
        pdf_edit::painted_text_bbox(page, object, &item, &paint)
    })?;
    let item = TextRun { bbox, ..item };
    Ok(Command::InsertPaintedText { item, paint })
}

/// `ask`ed of `page` with the queue written on it, which takes a copy of its
/// document only where something is.
fn on_page_as_shown<T>(
    document: &Document,
    base: &LopdfDocument,
    sources: ImportedSources<'_, '_>,
    page: PageId,
    ask: impl FnOnce(&LopdfDoc, ObjectId) -> Result<T, EditError>,
) -> Result<T, SaveError> {
    let mut entries = document.pending_edits.entries().iter();
    let is_written_on = entries.any(|entry| match entry {
        Command::Batch(children) => children.iter().any(|child| writes_on(child, page)),
        single => writes_on(single, page),
    });
    if !is_written_on {
        if let PageBacking::Object { document, object } =
            page_backing(document, page, base, sources)?
        {
            return Ok(ask(document.as_lopdf(), object)?);
        }
    }
    if let Some((written, object)) = page_after_pending(document, base, sources, page)? {
        return Ok(ask(&written, object)?);
    }
    let (written, object) = written_blank_page(document, page)?;
    Ok(ask(written.as_lopdf(), object)?)
}

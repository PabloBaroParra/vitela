//! A copy of the open document with its annotations flattened: drawn into
//! the pages, and no longer annotations (#916).
//!
//! Every rule is the core's (`pdf_save::flatten`): what is drawn and what
//! stays interactive, and the two gates — `/P` bits 4 and 6 (the copy
//! changes both the page content and the annotations, and keeps the
//! document's protection), then a full rewrite, which an encrypted document
//! opened with only one of its two passwords can never have.
//!
//! The copy is the session as it is now, pending edits included, and it is
//! written from a signed document too: its signature no longer verifies
//! there, which [`pdf_save::FlattenedCopy::signed`] says. Flattening is not
//! an edit: it records no undo step and leaves the session as it found it.

use super::DocumentModel;
use crate::error::{EngineError, ErrorKind};

impl From<pdf_save::FlattenError> for EngineError {
    /// A withheld permission is `EditNotPermitted`, as for an edit or a new
    /// protection; an encryption the rewrite cannot reproduce is
    /// `UnsupportedOperation`, as for an extraction. Both keep the core's
    /// sentence, and a failed save keeps the save's kinds.
    fn from(err: pdf_save::FlattenError) -> Self {
        use pdf_save::FlattenError as E;
        match err {
            E::Save(err) => err.into(),
            E::ModificationDenied => Self::new(ErrorKind::EditNotPermitted, err.to_string()),
            // `RewriteBlocked`, and whatever refusal the core adds later
            // (the enum is `#[non_exhaustive]`).
            refused => Self::new(ErrorKind::UnsupportedOperation, refused.to_string()),
        }
    }
}

impl DocumentModel {
    /// Why this document's annotations cannot be flattened, as the core's
    /// sentence, or `None` when they can. Cheap: it reads the security, it
    /// saves nothing.
    pub fn flatten_refusal(&self) -> Option<String> {
        pdf_save::flatten_refusal(&self.document).map(|refusal| refusal.to_string())
    }

    /// The document with every pending edit applied and its annotations
    /// drawn into the pages, with the core's report. The session is
    /// untouched. A document with none is copied all the same.
    pub fn flattened_copy(&self) -> Result<pdf_save::FlattenedCopy, EngineError> {
        Ok(self.with_save_source(pdf_save::flattened_copy)?)
    }
}

#[cfg(test)]
mod tests {
    use pdf_annotate::NewAnnotation;
    use pdf_document::{Color, Rect};
    use pdf_manip::OpenCredentials;
    use pdf_save::FlattenReport;

    use crate::error::{EngineError, ErrorKind};
    use crate::model::{pdfs, AnnotationEdit, DocumentModel, ImageEdit, TextRunEdit};

    fn open(bytes: &[u8]) -> DocumentModel {
        DocumentModel::open(bytes, &OpenCredentials::NoPassword).expect("opens")
    }

    fn open_with(bytes: &[u8], password: &str) -> Result<DocumentModel, EngineError> {
        DocumentModel::open(bytes, &OpenCredentials::Password(password.into()))
    }

    const BOX: Rect = Rect {
        x: 72.0,
        y: 690.0,
        width: 120.0,
        height: 30.0,
    };

    fn add(model: &mut DocumentModel, annotation: NewAnnotation) {
        model
            .apply_annotation_edit(AnnotationEdit::Add {
                page: 0,
                annotation,
            })
            .expect("added");
    }

    fn highlight() -> NewAnnotation {
        NewAnnotation::Highlight {
            rect: BOX,
            color: Color { r: 255, g: 0, b: 0 },
        }
    }

    /// The `/Subtype` of every annotation the pages of `bytes` have.
    fn subtypes(bytes: &[u8]) -> Vec<String> {
        let document = lopdf::Document::load_mem(bytes).expect("the copy parses");
        document
            .get_pages()
            .into_values()
            .flat_map(|page| document.get_page_annotations(page).unwrap_or_default())
            .map(|annotation| {
                let name = annotation.get(b"Subtype").and_then(lopdf::Object::as_name);
                String::from_utf8_lossy(name.expect("a subtype")).into_owned()
            })
            .collect()
    }

    /// The text of every run on the first page of `bytes`.
    fn texts(bytes: &[u8]) -> Vec<String> {
        let content = open(bytes).read_page_content(0).expect("reads");
        content.runs.into_iter().map(|run| run.text).collect()
    }

    #[test]
    fn the_annotations_of_the_file_and_of_the_session_become_page_content() {
        let mut model = open(&pdfs::linked_document());
        assert_eq!(subtypes(&pdfs::linked_document()), ["Highlight", "Link"]);
        add(&mut model, highlight());
        add(
            &mut model,
            NewAnnotation::Stamp {
                image: pdfs::PNG_1X1.to_vec(),
                rect: BOX,
            },
        );
        assert_eq!(model.flatten_refusal(), None);

        let copy = model.flattened_copy().unwrap();
        assert_eq!(copy.report.flattened, 3, "{:?}", copy.report);
        assert_eq!(copy.report.kept_without_appearance, 0);
        assert!(!copy.signed);
        assert_eq!(subtypes(&copy.bytes), ["Link"]);
        // The stamp's picture is painted by the page now, not lost with it.
        let saved = lopdf::Document::load_mem(&copy.bytes).unwrap();
        assert!(saved.objects.values().any(|object| {
            object.as_stream().is_ok_and(|stream| {
                let subtype = stream.dict.get(b"Subtype").and_then(lopdf::Object::as_name);
                subtype.is_ok_and(|name| name == b"Image")
            })
        }));

        // The session is as it was: its two steps to undo, its two annotations.
        assert_eq!(model.annotations().len(), 2);
        assert!(!model.can_redo());
        assert!(model.undo() && model.undo() && !model.undo());
    }

    #[test]
    fn unsaved_content_edits_are_in_the_copy() {
        let mut model = open(&pdfs::content_document());
        let run = model.read_page_content(0).unwrap().runs[0].id;
        model
            .apply_text_run_edit(TextRunEdit::Retype {
                page: 0,
                run,
                text: "Changed".into(),
            })
            .unwrap();
        model
            .apply_image_edit(ImageEdit::Insert {
                page: 0,
                at: (300.0, 600.0),
                bytes: pdfs::PNG_1X1.to_vec(),
            })
            .unwrap();
        add(&mut model, highlight());

        let copy = model.flattened_copy().unwrap();
        assert!(texts(&copy.bytes).iter().any(|text| text == "Changed"));
        assert_eq!(
            open(&copy.bytes).read_page_content(0).unwrap().images.len(),
            2,
            "the page's own image and the inserted one"
        );
        assert!(subtypes(&copy.bytes).is_empty());
    }

    #[test]
    fn a_document_with_nothing_to_flatten_is_still_copied() {
        let copy = open(&pdfs::text_document(&["one", "two"]))
            .flattened_copy()
            .unwrap();
        assert_eq!(copy.report, FlattenReport::default());
        assert_eq!(open(&copy.bytes).page_count(), 2);
    }

    #[test]
    fn a_document_withholding_modification_is_refused_ahead() {
        let model = open_with(&pdfs::restricted_document(), pdfs::USER_PASSWORD).unwrap();
        let refusal = model.flatten_refusal().expect("refused");
        assert_eq!(
            refusal,
            "this document does not permit changing its pages or annotations"
        );
        let err = model.flattened_copy().unwrap_err();
        assert_eq!(err.kind, ErrorKind::EditNotPermitted);
        assert_eq!(err.message, refusal);
        // One that opens with no prompt is held to its `/P` all the same.
        let promptless = open(&pdfs::promptless_restricted_document());
        assert_eq!(promptless.flatten_refusal(), Some(refusal));
    }

    #[test]
    fn one_password_of_two_cannot_rewrite_and_both_keep_the_protection() {
        let locked = pdfs::locked_document(&["one", "two"]);
        let one = open_with(&locked, pdfs::USER_PASSWORD).unwrap();
        let refusal = one.flatten_refusal().expect("refused");
        assert!(refusal.contains("user") && refusal.contains("owner"));
        let err = one.flattened_copy().unwrap_err();
        assert_eq!(err.kind, ErrorKind::UnsupportedOperation);

        let mut both = DocumentModel::open(
            &locked,
            &OpenCredentials::UserAndOwner {
                user: pdfs::USER_PASSWORD.into(),
                owner: pdfs::OWNER_PASSWORD.into(),
            },
        )
        .unwrap();
        assert_eq!(both.flatten_refusal(), None);
        add(&mut both, highlight());
        let copy = both.flattened_copy().unwrap();
        assert_eq!(copy.report.flattened, 1);
        let err = DocumentModel::open(&copy.bytes, &OpenCredentials::NoPassword);
        assert_eq!(err.err().unwrap().kind, ErrorKind::PasswordRequired);
        let reopened = open_with(&copy.bytes, pdfs::USER_PASSWORD).unwrap();
        assert_eq!(reopened.page_count(), 2);
    }

    #[test]
    fn a_signed_document_is_copied_and_says_so() {
        let copy = open(pdfs::SIGNED).flattened_copy().unwrap();
        assert!(copy.signed);
        assert_eq!(open(&copy.bytes).page_count(), 1);
    }
}

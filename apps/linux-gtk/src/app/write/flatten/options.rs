//! What a flatten says, as plain functions: the suggested file name, the
//! refusals, and the completion sentence. No widget in sight, so each is
//! pinned by a test that reaches it directly — the cut `extract::options`
//! makes.

use std::path::Path;

use pdf_document::SecurityContext;
use pdf_save::{FlattenError, FlattenReport};

use crate::app::i18n::{tr, tr_args};

/// The name the destination chooser opens on: `<stem>-flattened.pdf`, in the
/// user's language.
pub(super) fn suggested_file_name(stem: &str) -> String {
    format!(
        "{}.pdf",
        tr_args("flatten-file-name", &[("stem", stem.to_owned().into())])
    )
}

/// The shell's words for why a document cannot be flattened.
///
/// Every refusal is one the viewer already speaks elsewhere: the permission
/// a flatten lacks is the one content editing or annotation editing lacks,
/// and a rewrite the encryption cannot survive is refused in the words
/// Extract and Split use for the same gate. The core's own `Display` is the
/// fallback for whatever a later core adds.
pub(super) fn refusal_text(error: &FlattenError, security: Option<&SecurityContext>) -> String {
    match error {
        FlattenError::ModificationDenied if !pdf_manip::content_editing_is_allowed(security) => {
            tr("refusal-content-forbidden")
        }
        FlattenError::ModificationDenied => tr("refusal-annotation-forbidden"),
        FlattenError::RewriteBlocked(blocker) => crate::app::state::rewrite_refusal(*blocker),
        other => other.to_string(),
    }
}

/// What the status line says once the flattened copy is on disk.
///
/// The count, then — only when they apply — the annotations kept because
/// nothing could draw them, and the signature the rewrite left behind (the
/// sentence afterwards rather than a modal before, for the reason
/// `extract::options::extract_summary` gives: nothing the user is looking at
/// is saved over). Hidden annotations are not mentioned: the screen does not
/// show them either, so the copy looks as the user expects.
pub(super) fn flatten_summary(report: &FlattenReport, destination: &Path, signed: bool) -> String {
    let path = destination.display().to_string();
    let mut summary = if report.flattened == 0 {
        tr_args("flatten-summary-none", &[("path", path.into())])
    } else {
        tr_args(
            "flatten-summary",
            &[("count", report.flattened.into()), ("path", path.into())],
        )
    };
    if report.kept_without_appearance > 0 {
        summary.push(' ');
        summary.push_str(&tr_args(
            "flatten-kept-without-appearance",
            &[("count", report.kept_without_appearance.into())],
        ));
    }
    if signed {
        summary.push(' ');
        summary.push_str(&tr("flatten-signed-note"));
    }
    summary
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use pdf_document::{Credential, Permissions, SecurityContext};
    use pdf_save::{FlattenError, FlattenReport, RewriteBlocker};

    use super::{flatten_summary, refusal_text, suggested_file_name};
    use crate::app::i18n::{speak, Language};
    use crate::app::test_fixtures::one_password_security;

    const OUT: &str = "/tmp/report-flattened.pdf";

    fn report(flattened: usize, kept_without_appearance: usize) -> FlattenReport {
        FlattenReport {
            flattened,
            kept_without_appearance,
            ..FlattenReport::default()
        }
    }

    /// A user-password open granting every permission but the `/P` bits in
    /// `withheld`.
    fn withholding(withheld: u32) -> SecurityContext {
        SecurityContext {
            permissions: Permissions(0xFFFF_FFFC & !withheld),
            credential: Credential::User,
            ..one_password_security()
        }
    }

    #[test]
    fn the_suggested_name_is_the_stem_with_a_suffix() {
        assert_eq!(suggested_file_name("report"), "report-flattened.pdf");
    }

    #[test]
    fn the_suggested_name_speaks_spanish() {
        let _spanish = speak(Language::Spanish);
        assert_eq!(suggested_file_name("informe"), "informe-aplanado.pdf");
    }

    #[test]
    fn one_flattened_annotation_is_singular() {
        assert_eq!(
            flatten_summary(&report(1, 0), Path::new(OUT), false),
            format!("Flattened 1 annotation into {OUT}.")
        );
    }

    #[test]
    fn kept_annotations_and_a_signature_are_each_a_sentence() {
        assert_eq!(
            flatten_summary(&report(3, 2), Path::new(OUT), true),
            format!(
                "Flattened 3 annotations into {OUT}. 2 annotations without an appearance \
                 were kept. The original document is signed, so the flattened PDF's \
                 signature no longer verifies."
            )
        );
        assert_eq!(
            flatten_summary(&report(3, 1), Path::new(OUT), false),
            format!(
                "Flattened 3 annotations into {OUT}. 1 annotation without an appearance \
                 was kept."
            )
        );
    }

    /// The copy is still written: the sentence says there was nothing to
    /// draw, and where the file went.
    #[test]
    fn nothing_to_flatten_still_names_the_copy() {
        assert_eq!(
            flatten_summary(&report(0, 0), Path::new(OUT), false),
            format!("There were no annotations to flatten. The copy was written to {OUT}.")
        );
    }

    #[test]
    fn the_summary_speaks_spanish() {
        let _spanish = speak(Language::Spanish);
        assert_eq!(
            flatten_summary(&report(2, 1), Path::new(OUT), true),
            format!(
                "Se han aplanado 2 anotaciones en {OUT}. Se ha conservado 1 anotación sin \
                 apariencia. El documento original está firmado, así que la firma del PDF \
                 aplanado ya no es válida."
            )
        );
        assert_eq!(
            flatten_summary(&report(1, 0), Path::new(OUT), false),
            format!("Se ha aplanado 1 anotación en {OUT}.")
        );
    }

    /// `/P` bit 4 withheld reads as the content-edit refusal, bit 6 alone as
    /// the annotation one.
    #[test]
    fn a_withheld_permission_is_refused_in_the_viewer_s_words() {
        let content = withholding(1 << 3);
        assert_eq!(
            refusal_text(&FlattenError::ModificationDenied, Some(&content)),
            "This document does not permit content changes."
        );
        let annotations = withholding(1 << 5);
        assert_eq!(
            refusal_text(&FlattenError::ModificationDenied, Some(&annotations)),
            "This document does not permit annotation changes."
        );
    }

    #[test]
    fn a_blocked_rewrite_is_refused_as_extract_refuses_it() {
        assert_eq!(
            refusal_text(
                &FlattenError::RewriteBlocked(RewriteBlocker::IncompleteCredentials),
                None
            ),
            crate::app::state::rewrite_refusal(RewriteBlocker::IncompleteCredentials)
        );
    }
}

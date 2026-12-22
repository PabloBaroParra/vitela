//! Which pages a repeat goes on, and how its refusals read: rules without
//! widgets.
//!
//! The dialog and its status line talk of pages by the number the app shows,
//! the first being 1; everything else here is a zero-based position.

use pdf_document::PageId;
use pdf_save::{PageSelectionError, RepeatRefusal};

use crate::app::i18n::{tr, tr_args};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PageChoice {
    AllOthers,
    Odd,
    Even,
    Range,
}

/// The document as the dialog needs to know it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Pages {
    pub(super) total: u32,
    /// Where the page with the selection is. It never gets a copy.
    pub(super) source: u32,
}

impl Pages {
    /// The positions `choice` names, ascending, without the source; or why
    /// there are none. `typed` is only read for a range.
    pub(super) fn chosen(self, choice: PageChoice, typed: &str) -> Result<Vec<u32>, String> {
        let mut pages: Vec<u32> = match choice {
            PageChoice::AllOthers => (0..self.total).collect(),
            // Position 0 is page 1.
            PageChoice::Odd => (0..self.total).step_by(2).collect(),
            PageChoice::Even => (1..self.total).step_by(2).collect(),
            PageChoice::Range => {
                pdf_save::parse_page_selection(typed, self.total).map_err(|error| worded(&error))?
            }
        };
        pages.retain(|page| *page != self.source);
        if pages.is_empty() {
            return Err(tr("edit-repeat-no-other"));
        }
        Ok(pages)
    }
}

/// What is wrong with a typed range: the core says it in English only.
fn worded(error: &PageSelectionError) -> String {
    match error {
        PageSelectionError::Empty => tr("edit-repeat-range-empty"),
        PageSelectionError::NotANumber(text) if text.is_empty() => tr("edit-repeat-range-open"),
        PageSelectionError::NotANumber(text) => {
            tr_args("edit-repeat-range-number", &[("text", text.clone().into())])
        }
        PageSelectionError::DescendingRange { from, to } => tr_args(
            "edit-repeat-range-order",
            &[("from", (*from).into()), ("to", (*to).into())],
        ),
        PageSelectionError::PageOutOfRange { page, total_pages } => tr_args(
            "edit-repeat-range-past",
            &[("page", (*page).into()), ("count", (*total_pages).into())],
        ),
        other => other.to_string(),
    }
}

/// How many pages the choice made so far gives a copy to.
pub(super) fn count_line(count: usize) -> String {
    tr_args("edit-repeat-count", &[("count", count.into())])
}

/// `refusal` in the reader's words, its page called what `number_of` says.
pub(super) fn refused(
    refusal: RepeatRefusal,
    number_of: impl Fn(PageId) -> Option<usize>,
) -> String {
    let (key, page) = match refusal {
        RepeatRefusal::NoPages => return tr("edit-repeat-no-other"),
        RepeatRefusal::OutsidePage(page) => ("edit-repeat-outside", page),
        RepeatRefusal::Turned(page) => ("edit-repeat-turned", page),
        RepeatRefusal::NotSavedYet(page) => ("edit-repeat-unsaved", page),
        RepeatRefusal::Unreadable(page) => ("edit-repeat-unreadable", page),
    };
    tr_args(key, &[("page", number_of(page).unwrap_or_default().into())])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::i18n::{has_message, Language};

    fn pages(total: u32, source: u32) -> Pages {
        Pages { total, source }
    }

    #[test]
    fn the_page_with_the_selection_never_gets_a_copy() {
        let of = pages(6, 2);
        assert_eq!(
            of.chosen(PageChoice::AllOthers, ""),
            Ok(vec![0, 1, 3, 4, 5])
        );
        assert_eq!(of.chosen(PageChoice::Odd, ""), Ok(vec![0, 4]));
        assert_eq!(of.chosen(PageChoice::Even, ""), Ok(vec![1, 3, 5]));
        assert_eq!(of.chosen(PageChoice::Range, "2-4,6"), Ok(vec![1, 3, 5]));
    }

    #[test]
    fn a_choice_that_leaves_no_page_says_so() {
        let none = Err(tr("edit-repeat-no-other"));
        assert_eq!(pages(1, 0).chosen(PageChoice::AllOthers, ""), none);
        assert_eq!(pages(2, 0).chosen(PageChoice::Odd, ""), none);
        assert_eq!(pages(2, 1).chosen(PageChoice::Even, ""), none);
        assert_eq!(pages(5, 3).chosen(PageChoice::Range, "4"), none);
    }

    #[test]
    fn a_range_that_cannot_be_read_says_what_is_wrong_with_it() {
        let said = |typed| pages(5, 0).chosen(PageChoice::Range, typed).unwrap_err();
        assert_eq!(said(" "), tr("edit-repeat-range-empty"));
        assert_eq!(said(","), tr("edit-repeat-range-empty"));
        assert_eq!(said("2-"), tr("edit-repeat-range-open"));
        assert!(said("two").contains("two"));
        assert!(said("4-2").contains("4-2"));
        assert!(said("9").contains('9') && said("9").contains('5'));
    }

    #[test]
    fn every_text_exists_in_both_languages() {
        for key in [
            "edit-menu-repeat",
            "edit-menu-repeat-needs",
            "edit-repeat-title",
            "edit-repeat-pages",
            "edit-repeat-all",
            "edit-repeat-odd",
            "edit-repeat-even",
            "edit-repeat-range",
            "edit-repeat-accept",
            "edit-repeat-cancel",
            "edit-repeat-cancelled",
            "edit-repeat-count",
            "edit-repeat-no-other",
            "edit-repeat-range-empty",
            "edit-repeat-range-open",
            "edit-repeat-range-number",
            "edit-repeat-range-order",
            "edit-repeat-range-past",
            "edit-repeat-outside",
            "edit-repeat-turned",
            "edit-repeat-unsaved",
            "edit-repeat-unreadable",
            "edit-repeat-changed",
            "edit-repeat-did",
        ] {
            for language in [Language::English, Language::Spanish] {
                assert!(has_message(language, key), "{key} in {language:?}");
            }
        }
    }
}

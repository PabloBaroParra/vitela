//! The comments search (issue #905): which cards a query leaves on screen.
//! Kept free of widgets so the rules can be tested alone.
//!
//! A card is searched by its text, its replies' text and the author of its
//! root and of every reply. Matching is case- and accent-insensitive with
//! the command palette's fold (`palette::matcher::normalize`), so
//! "revisión", "REVISION" and "revision" find each other. A query of
//! several words matches a card holding every one of them, anywhere and in
//! any order. Filtering is view-only: it never touches the document.

use super::model::CardModel;
use crate::app::palette::matcher::normalize;

/// The words of `query`, folded: what [`matches`] looks for. Empty for a
/// blank query, which every card matches.
pub(crate) fn terms(query: &str) -> Vec<String> {
    normalize(query)
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// Everything a card is searched by, folded, one field per line so a word
/// never matches across two of them.
pub(crate) fn haystack(model: &CardModel) -> String {
    let mut fields: Vec<&str> = Vec::with_capacity(2 + 2 * model.replies.len());
    fields.extend(model.author.as_deref());
    fields.push(&model.text);
    for reply in &model.replies {
        fields.extend(reply.author.as_deref());
        fields.push(&reply.text);
    }
    normalize(&fields.join("\n"))
}

/// Whether a card searched by `haystack` (from [`haystack`]) holds every
/// one of `terms` (from [`terms`]).
pub(crate) fn matches(haystack: &str, terms: &[String]) -> bool {
    terms.iter().all(|term| haystack.contains(term.as_str()))
}

/// The indices of `shown` that are true: the cards a step and the layout
/// go through, in column order.
pub(crate) fn shown_indices(shown: impl IntoIterator<Item = bool>) -> Vec<usize> {
    shown
        .into_iter()
        .enumerate()
        .filter_map(|(index, shown)| shown.then_some(index))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::comments::model::{CardKey, ReplyModel};
    use pdf_document::{AnnotationId, Rect};

    fn card(author: Option<&str>, text: &str, replies: &[(Option<&str>, &str)]) -> CardModel {
        CardModel {
            key: CardKey::Annotation(AnnotationId(1)),
            annotation: Some(AnnotationId(1)),
            page: 0,
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: 10.0,
                height: 10.0,
            },
            author: author.map(str::to_string),
            date: None,
            text: text.to_string(),
            replies: replies
                .iter()
                .map(|(author, text)| ReplyModel {
                    annotation: None,
                    author: author.map(str::to_string),
                    date: None,
                    text: text.to_string(),
                })
                .collect(),
            resolved: false,
            locked: false,
            text_editable: true,
        }
    }

    fn finds(query: &str, model: &CardModel) -> bool {
        matches(&haystack(model), &terms(query))
    }

    #[test]
    fn a_blank_query_matches_every_card() {
        assert!(terms("   ").is_empty());
        assert!(finds("", &card(None, "anything", &[])));
    }

    #[test]
    fn the_text_is_searched_case_and_accent_insensitively() {
        let model = card(None, "Falta la revisión del Índice", &[]);
        assert!(finds("revision", &model));
        assert!(finds("REVISIÓN", &model));
        assert!(finds("indice", &model));
        assert!(!finds("portada", &model));
    }

    #[test]
    fn authors_of_the_root_and_replies_are_searched() {
        let model = card(Some("Ana Muñoz"), "Check", &[(Some("José"), "Done")]);
        assert!(finds("munoz", &model));
        assert!(finds("jose", &model));
    }

    #[test]
    fn reply_text_is_searched() {
        let model = card(None, "Totals?", &[(None, "See the annex")]);
        assert!(finds("annex", &model));
    }

    #[test]
    fn every_word_must_appear_in_any_order() {
        let model = card(Some("Ana"), "Check the totals", &[(None, "fixed")]);
        assert!(finds("totals ana", &model));
        assert!(finds("fixed  check", &model));
        assert!(!finds("totals pedro", &model));
    }

    #[test]
    fn a_word_does_not_match_across_two_fields() {
        let model = card(Some("Ana"), "bel", &[]);
        assert!(!finds("anabel", &model));
        assert!(finds("ana bel", &model));
    }

    #[test]
    fn shown_indices_keep_column_order() {
        assert_eq!(shown_indices([true, false, true, true]), vec![0, 2, 3]);
        assert!(shown_indices([false, false]).is_empty());
    }
}

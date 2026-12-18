//! Which cards the comments column leaves on screen: the comments search
//! (issue #905) and the comments filter (issue #907). Kept free of widgets
//! so the rules can be tested alone.
//!
//! A card is searched by its text, its replies' text and the author of its
//! root and of every reply. Matching is case- and accent-insensitive with
//! the command palette's fold (`palette::matcher::normalize`), so
//! "revisión", "REVISION" and "revision" find each other. A query of
//! several words matches a card holding every one of them, anywhere and in
//! any order.
//!
//! The filter picks values in four facets — author, page, colour and type
//! ([`Filters`]). A card is kept when it matches every facet that has a
//! value picked (AND across facets) and, within one facet, any of the
//! values picked (OR within a facet). The search and the filter must both
//! keep a card for it to show. Both are view-only: they never touch the
//! document.

use std::collections::BTreeSet;

use super::model::CardModel;
use crate::app::palette::matcher::normalize;

/// The kind of annotation a thread's root is, as the filter's Type facet
/// names it: read off its PDF `/Subtype`, kinds a reader would not tell
/// apart folded together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum CommentKind {
    Note,
    Highlight,
    /// `/Underline` and `/Squiggly`.
    Underline,
    Strikeout,
    Ink,
    /// `/Square`, `/Circle`, `/Line`, `/Polygon` and `/PolyLine`.
    Shape,
    FreeText,
    Stamp,
    /// Anything else: a caret, a file attachment, a sound, a redaction.
    Other,
}

impl CommentKind {
    pub(crate) fn of_subtype(subtype: &str) -> Self {
        match subtype {
            "Text" => Self::Note,
            "Highlight" => Self::Highlight,
            "Underline" | "Squiggly" => Self::Underline,
            "StrikeOut" => Self::Strikeout,
            "Ink" => Self::Ink,
            "Square" | "Circle" | "Line" | "Polygon" | "PolyLine" => Self::Shape,
            "FreeText" => Self::FreeText,
            "Stamp" => Self::Stamp,
            _ => Self::Other,
        }
    }

    /// The string key that names it.
    pub(crate) fn label_key(self) -> &'static str {
        match self {
            Self::Note => "comments-kind-note",
            Self::Highlight => "comments-kind-highlight",
            Self::Underline => "comments-kind-underline",
            Self::Strikeout => "comments-kind-strikeout",
            Self::Ink => "comments-kind-ink",
            Self::Shape => "comments-kind-shape",
            Self::FreeText => "comments-kind-free-text",
            Self::Stamp => "comments-kind-stamp",
            Self::Other => "comments-kind-other",
        }
    }
}

/// A colour as the filter compares it: red, green, blue.
pub(crate) type Rgb = (u8, u8, u8);

/// One value of one facet: what a filter option picks.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Facet {
    /// `None` stands for a comment with no author.
    Author(Option<String>),
    /// The anchor's page, as an index into the document's page order.
    Page(usize),
    Color(Rgb),
    Kind(CommentKind),
}

/// The values picked in each facet. An empty facet restricts nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Filters {
    pub(crate) authors: BTreeSet<Option<String>>,
    pub(crate) pages: BTreeSet<usize>,
    pub(crate) colors: BTreeSet<Rgb>,
    pub(crate) kinds: BTreeSet<CommentKind>,
}

impl Filters {
    /// Whether any value is picked.
    pub(crate) fn is_active(&self) -> bool {
        self.count() > 0
    }

    /// How many values are picked, across every facet.
    pub(crate) fn count(&self) -> usize {
        self.authors.len() + self.pages.len() + self.colors.len() + self.kinds.len()
    }

    pub(crate) fn contains(&self, facet: &Facet) -> bool {
        match facet {
            Facet::Author(author) => self.authors.contains(author),
            Facet::Page(page) => self.pages.contains(page),
            Facet::Color(color) => self.colors.contains(color),
            Facet::Kind(kind) => self.kinds.contains(kind),
        }
    }

    /// Picks `facet` when `on`, unpicks it otherwise. Whether that changed
    /// anything.
    pub(crate) fn set(&mut self, facet: Facet, on: bool) -> bool {
        fn toggle<T: Ord>(set: &mut BTreeSet<T>, value: T, on: bool) -> bool {
            if on {
                set.insert(value)
            } else {
                set.remove(&value)
            }
        }
        match facet {
            Facet::Author(author) => toggle(&mut self.authors, author, on),
            Facet::Page(page) => toggle(&mut self.pages, page, on),
            Facet::Color(color) => toggle(&mut self.colors, color, on),
            Facet::Kind(kind) => toggle(&mut self.kinds, kind, on),
        }
    }

    /// Whether `model` matches every facet with a value picked.
    pub(crate) fn keeps(&self, model: &CardModel) -> bool {
        let author = self.authors.is_empty()
            || authors(model).any(|author| self.authors.contains(&author.map(str::to_string)));
        let page = self.pages.is_empty() || self.pages.contains(&model.page);
        let color = self.colors.is_empty()
            || model
                .color
                .is_some_and(|c| self.colors.contains(&(c.r, c.g, c.b)));
        let kind = self.kinds.is_empty() || self.kinds.contains(&model.kind);
        author && page && color && kind
    }

    /// Drops every picked value `present` no longer offers — its last
    /// thread deleted, another document shown — so a filter never waits
    /// on a value that cannot match. Whether anything was dropped.
    pub(crate) fn prune(&mut self, present: &Facets) -> bool {
        let before = self.count();
        self.authors
            .retain(|author| present.authors.contains(author));
        self.pages.retain(|page| present.pages.contains(page));
        self.colors.retain(|color| present.colors.contains(color));
        self.kinds.retain(|kind| present.kinds.contains(kind));
        self.count() != before
    }
}

/// The values the column's cards hold in each facet: what the filter
/// offers. Authors are in alphabetical order (folded), "no author" last;
/// pages in page order; colours by hue then lightness; kinds in
/// [`CommentKind`] order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Facets {
    pub(crate) authors: Vec<Option<String>>,
    pub(crate) pages: Vec<usize>,
    pub(crate) colors: Vec<Rgb>,
    pub(crate) kinds: Vec<CommentKind>,
}

impl Facets {
    pub(crate) fn of<'a>(models: impl IntoIterator<Item = &'a CardModel>) -> Self {
        let mut authors = BTreeSet::new();
        let mut pages = BTreeSet::new();
        let mut colors = BTreeSet::new();
        let mut kinds = BTreeSet::new();
        for model in models {
            authors.extend(authors_of(model));
            pages.insert(model.page);
            colors.extend(model.color.map(|c| (c.r, c.g, c.b)));
            kinds.insert(model.kind);
        }
        let mut authors: Vec<Option<String>> = authors.into_iter().collect();
        authors.sort_by_cached_key(|author| match author {
            Some(name) => (false, normalize(name), name.clone()),
            None => (true, String::new(), String::new()),
        });
        let mut colors: Vec<Rgb> = colors.into_iter().collect();
        colors.sort_by_key(|&color| hue_order(color));
        Self {
            authors,
            pages: pages.into_iter().collect(),
            colors,
            kinds: kinds.into_iter().collect(),
        }
    }
}

/// The authors of a card's root and replies; `None` for one with none.
fn authors(model: &CardModel) -> impl Iterator<Item = Option<&str>> {
    std::iter::once(model.author.as_deref())
        .chain(model.replies.iter().map(|reply| reply.author.as_deref()))
}

fn authors_of(model: &CardModel) -> impl Iterator<Item = Option<String>> + '_ {
    authors(model).map(|author| author.map(str::to_string))
}

/// Orders colours as a swatch row reads best: greys first by lightness,
/// then by hue, then lightness.
fn hue_order((r, g, b): Rgb) -> (bool, u16, u16) {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let lightness = u16::from(max) + u16::from(min);
    if max == min {
        return (false, 0, lightness);
    }
    let delta = f64::from(max - min);
    let [red, green, blue] = [r, g, b].map(f64::from);
    let sector = if max == r {
        ((green - blue) / delta).rem_euclid(6.0)
    } else if max == g {
        (blue - red) / delta + 2.0
    } else {
        (red - green) / delta + 4.0
    };
    (true, (sector * 60.0).round() as u16 % 360, lightness)
}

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
            kind: CommentKind::Note,
            color: None,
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

    fn on(page: usize, kind: CommentKind, color: Option<Rgb>, author: Option<&str>) -> CardModel {
        let mut model = card(author, "x", &[]);
        model.page = page;
        model.kind = kind;
        model.color = color.map(|(r, g, b)| pdf_document::Color { r, g, b });
        model
    }

    const YELLOW: Rgb = (255, 230, 0);
    const RED: Rgb = (230, 30, 30);

    #[test]
    fn subtypes_fold_into_the_kinds_a_reader_tells_apart() {
        use CommentKind::*;
        let kinds: Vec<_> = [
            "Text",
            "Highlight",
            "Squiggly",
            "StrikeOut",
            "Ink",
            "Circle",
            "PolyLine",
            "FreeText",
            "Stamp",
            "Caret",
            "",
        ]
        .map(CommentKind::of_subtype)
        .to_vec();
        assert_eq!(
            kinds,
            vec![
                Note, Highlight, Underline, Strikeout, Ink, Shape, Shape, FreeText, Stamp, Other,
                Other
            ]
        );
    }

    #[test]
    fn no_filter_keeps_every_card() {
        let filters = Filters::default();
        assert!(!filters.is_active());
        assert!(filters.keeps(&on(3, CommentKind::Ink, None, None)));
    }

    #[test]
    fn values_of_one_facet_are_alternatives() {
        let mut filters = Filters::default();
        filters.set(Facet::Page(0), true);
        filters.set(Facet::Page(2), true);
        assert!(filters.keeps(&on(0, CommentKind::Note, None, None)));
        assert!(filters.keeps(&on(2, CommentKind::Note, None, None)));
        assert!(!filters.keeps(&on(1, CommentKind::Note, None, None)));
        assert_eq!(filters.count(), 2);
    }

    #[test]
    fn every_facet_with_a_value_must_match() {
        let mut filters = Filters::default();
        filters.set(Facet::Kind(CommentKind::Highlight), true);
        filters.set(Facet::Color(YELLOW), true);
        filters.set(Facet::Author(Some("Ana".into())), true);
        let ana = Some("Ana");
        assert!(filters.keeps(&on(0, CommentKind::Highlight, Some(YELLOW), ana)));
        assert!(!filters.keeps(&on(0, CommentKind::Highlight, Some(RED), ana)));
        assert!(!filters.keeps(&on(0, CommentKind::Underline, Some(YELLOW), ana)));
        assert!(!filters.keeps(&on(0, CommentKind::Highlight, Some(YELLOW), Some("Bea"))));
    }

    #[test]
    fn a_card_without_a_colour_matches_no_colour() {
        let mut filters = Filters::default();
        filters.set(Facet::Color(YELLOW), true);
        assert!(!filters.keeps(&on(0, CommentKind::Note, None, None)));
    }

    #[test]
    fn an_author_matches_the_root_or_any_reply_and_none_is_a_value() {
        let model = card(Some("Ana"), "x", &[(Some("José"), "y"), (None, "z")]);
        for (author, kept) in [
            (Some("José"), true),
            (Some("Ana"), true),
            (None, true),
            (Some("Bea"), false),
        ] {
            let mut filters = Filters::default();
            filters.set(Facet::Author(author.map(str::to_string)), true);
            assert_eq!(filters.keeps(&model), kept, "{author:?}");
        }
    }

    #[test]
    fn setting_twice_or_unsetting_a_missing_value_changes_nothing() {
        let mut filters = Filters::default();
        assert!(filters.set(Facet::Page(1), true));
        assert!(!filters.set(Facet::Page(1), true));
        assert!(filters.contains(&Facet::Page(1)));
        assert!(filters.set(Facet::Page(1), false));
        assert!(!filters.set(Facet::Page(1), false));
        assert!(!filters.is_active());
    }

    #[test]
    fn facets_list_what_the_cards_hold_in_order() {
        let models = [
            on(2, CommentKind::Ink, Some(RED), Some("Zoe")),
            on(0, CommentKind::Highlight, Some(YELLOW), Some("álvaro")),
            on(0, CommentKind::Note, None, None),
            on(2, CommentKind::Highlight, Some(YELLOW), Some("Bea")),
            on(1, CommentKind::Note, Some((128, 128, 128)), Some("Bea")),
        ];
        let facets = Facets::of(&models);
        assert_eq!(
            facets.authors,
            vec![
                Some("álvaro".to_string()),
                Some("Bea".to_string()),
                Some("Zoe".to_string()),
                None
            ]
        );
        assert_eq!(facets.pages, vec![0, 1, 2]);
        assert_eq!(facets.colors, vec![(128, 128, 128), RED, YELLOW]);
        assert_eq!(
            facets.kinds,
            vec![CommentKind::Note, CommentKind::Highlight, CommentKind::Ink]
        );
        assert_eq!(Facets::of(&[]), Facets::default());
    }

    #[test]
    fn values_no_longer_present_drop_out() {
        let mut filters = Filters::default();
        filters.set(Facet::Author(Some("Ana".into())), true);
        filters.set(Facet::Author(Some("Bea".into())), true);
        filters.set(Facet::Page(4), true);
        filters.set(Facet::Kind(CommentKind::Ink), true);
        let facets = Facets::of(&[on(0, CommentKind::Ink, None, Some("Bea"))]);

        assert!(filters.prune(&facets));

        assert_eq!(filters.authors, BTreeSet::from([Some("Bea".to_string())]));
        assert!(filters.pages.is_empty(), "page 5 has no thread now");
        assert_eq!(filters.kinds, BTreeSet::from([CommentKind::Ink]));
        assert!(!filters.prune(&facets), "nothing left to drop");
    }
}

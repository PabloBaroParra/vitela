//! How the canvas shows a card's anchor (comments panel spec §3.2):
//! hovering or focusing a card tints its anchor, and a resolved comment's
//! anchor is drawn faded.
//!
//! The column's own state — which card is focused, which is hovered, which
//! threads are resolved — is the only source; the overlay reads it here
//! once per page paint rather than keeping a copy of its own.

use std::collections::HashSet;

use pdf_document::{AnnotationId, PageId, Rect};

use super::model::{CardKey, CardModel};

/// What the overlay needs to know about the anchors it paints.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct AnchorLook {
    /// The anchors to tint, each on its page.
    emphasised: Vec<(PageId, Rect)>,
    /// The annotations rooting a resolved thread.
    resolved: HashSet<AnnotationId>,
}

impl AnchorLook {
    /// The look of `cards`' anchors while the cards in `emphasised` are
    /// focused or hovered. `page_id` names the page a card's page index
    /// stands for; a card whose page it cannot name tints nothing.
    pub(crate) fn of<'a>(
        cards: impl IntoIterator<Item = &'a CardModel>,
        emphasised: &[Option<CardKey>],
        page_id: impl Fn(usize) -> Option<PageId>,
    ) -> Self {
        let mut look = Self::default();
        for card in cards {
            if card.resolved {
                look.resolved.extend(card.annotation);
            }
            if !emphasised.contains(&Some(card.key)) {
                continue;
            }
            if let Some(page) = page_id(card.page) {
                look.emphasised.push((page, card.rect));
            }
        }
        look
    }

    /// The anchors to tint on `page`.
    pub(crate) fn emphasised_on(&self, page: PageId) -> impl Iterator<Item = Rect> + '_ {
        self.emphasised
            .iter()
            .filter(move |(on, _)| *on == page)
            .map(|(_, rect)| *rect)
    }

    /// Whether `id` roots a resolved thread, and so is drawn faded.
    pub(crate) fn is_resolved(&self, id: AnnotationId) -> bool {
        self.resolved.contains(&id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(y: f64) -> Rect {
        Rect {
            x: 10.0,
            y,
            width: 20.0,
            height: 20.0,
        }
    }

    fn card(id: u64, page: usize, y: f64, resolved: bool) -> CardModel {
        CardModel {
            key: CardKey::Annotation(AnnotationId(id)),
            annotation: Some(AnnotationId(id)),
            page,
            rect: rect(y),
            author: None,
            date: None,
            text: String::new(),
            replies: Vec::new(),
            resolved,
            locked: false,
            text_editable: true,
            kind: super::super::filter::CommentKind::Note,
            color: None,
        }
    }

    fn file_card(page: usize, y: f64, resolved: bool) -> CardModel {
        CardModel {
            key: CardKey::File { page, ordinal: 0 },
            annotation: None,
            ..card(0, page, y, resolved)
        }
    }

    fn key(id: u64) -> Option<CardKey> {
        Some(CardKey::Annotation(AnnotationId(id)))
    }

    /// Page index `n` is `PageId(n + 10)`: a mapping that is not the identity.
    fn page_id(index: usize) -> Option<PageId> {
        Some(PageId(index as u32 + 10))
    }

    #[test]
    fn nothing_is_tinted_without_a_focused_or_hovered_card() {
        let cards = [card(1, 0, 100.0, false), card(2, 0, 300.0, false)];
        let look = AnchorLook::of(&cards, &[None, None], page_id);
        assert_eq!(look.emphasised_on(PageId(10)).count(), 0);
    }

    #[test]
    fn the_focused_cards_anchor_is_tinted_on_its_own_page() {
        let cards = [card(1, 0, 100.0, false), card(2, 1, 300.0, false)];
        let look = AnchorLook::of(&cards, &[key(2), None], page_id);
        assert_eq!(
            look.emphasised_on(PageId(11)).collect::<Vec<_>>(),
            [rect(300.0)]
        );
        assert_eq!(look.emphasised_on(PageId(10)).count(), 0);
        assert_eq!(look.emphasised_on(PageId(1)).count(), 0, "by id, not index");
    }

    #[test]
    fn a_hovered_card_tints_its_anchor_beside_the_focused_one() {
        let cards = [card(1, 0, 100.0, false), card(2, 0, 300.0, false)];
        let look = AnchorLook::of(&cards, &[key(1), key(2)], page_id);
        assert_eq!(
            look.emphasised_on(PageId(10)).collect::<Vec<_>>(),
            [rect(100.0), rect(300.0)]
        );
    }

    #[test]
    fn hovering_the_focused_card_tints_its_anchor_once() {
        let cards = [card(1, 0, 100.0, false)];
        let look = AnchorLook::of(&cards, &[key(1), key(1)], page_id);
        assert_eq!(look.emphasised_on(PageId(10)).count(), 1);
    }

    #[test]
    fn a_file_comment_is_tinted_by_its_card_key() {
        let cards = [file_card(0, 100.0, false)];
        let focused = Some(CardKey::File {
            page: 0,
            ordinal: 0,
        });
        let look = AnchorLook::of(&cards, &[focused, None], page_id);
        assert_eq!(
            look.emphasised_on(PageId(10)).collect::<Vec<_>>(),
            [rect(100.0)]
        );
    }

    #[test]
    fn a_card_whose_page_is_unknown_tints_nothing() {
        let cards = [card(1, 0, 100.0, false)];
        let look = AnchorLook::of(&cards, &[key(1), None], |_| None);
        assert_eq!(look, AnchorLook::default());
    }

    #[test]
    fn only_resolved_threads_the_model_holds_are_faded() {
        let cards = [
            card(1, 0, 100.0, true),
            card(2, 0, 300.0, false),
            file_card(0, 500.0, true),
        ];
        let look = AnchorLook::of(&cards, &[None, None], page_id);
        assert!(look.is_resolved(AnnotationId(1)));
        assert!(!look.is_resolved(AnnotationId(2)));
        assert_eq!(look.resolved.len(), 1, "a file thread has no annotation");
    }
}

//! What one card shows, read off a core [`CommentThread`] — the one place
//! the column decides which of a thread's facts reach the screen.

use pdf_document::{AnnotationId, PdfDate, Rect};
use pdf_render::{place_rect, PagePlacement, TextRect};
use pdf_save::CommentThread;

/// Which thread a card stands for, stable across rebuilds so a card's
/// widget — and the focus — can follow its thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum CardKey {
    /// A thread whose root the model holds.
    Annotation(AnnotationId),
    /// A read-only thread read straight from a file: its page and its
    /// position among that page's threads.
    File { page: usize, ordinal: usize },
}

/// One card's content and anchor.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CardModel {
    pub(crate) key: CardKey,
    /// The root's annotation, when the model holds it.
    pub(crate) annotation: Option<AnnotationId>,
    /// The anchor's page, as an index into the document's page order.
    pub(crate) page: usize,
    /// The anchor, in PDF page space.
    pub(crate) rect: Rect,
    pub(crate) author: Option<String>,
    /// When the root was written: its creation date, else its last
    /// modification.
    pub(crate) date: Option<PdfDate>,
    pub(crate) text: String,
    pub(crate) replies: usize,
    pub(crate) resolved: bool,
    pub(crate) locked: bool,
}

/// The cards for `threads`, in column order: page by page, and on each page
/// from the top down (then left to right) as the canvas draws it — turned
/// by the page's `/Rotate` when `placement` knows it, upright otherwise —
/// wherever the file listed them. The core lists a page's threads in
/// `/Annots` order, which says nothing about where they sit; a column read
/// in that order would send cards far from their anchors.
pub(crate) fn cards(
    threads: &[CommentThread],
    placement: impl Fn(usize) -> Option<PagePlacement>,
) -> Vec<CardModel> {
    let mut placed: Vec<_> = unsorted(threads)
        .into_iter()
        .map(|card| {
            // Upright and no height: the order an upright page has.
            let page = placement(card.page).unwrap_or(PagePlacement::upright(0.0, 0.0, 1.0));
            let r = card.rect;
            let rect = TextRect {
                x_pt: r.x as f32,
                y_pt: r.y as f32,
                width_pt: r.width as f32,
                height_pt: r.height as f32,
            };
            (place_rect(rect, page), card)
        })
        .collect();
    // Stable, so threads at one spot keep the file's order.
    placed.sort_by(|(a_at, a), (b_at, b)| {
        a.page
            .cmp(&b.page)
            .then(a_at.top.total_cmp(&b_at.top))
            .then(a_at.left.total_cmp(&b_at.left))
    });
    placed.into_iter().map(|(_, card)| card).collect()
}

fn unsorted(threads: &[CommentThread]) -> Vec<CardModel> {
    let mut ordinals: std::collections::HashMap<usize, usize> = Default::default();
    threads
        .iter()
        .map(|thread| {
            let root = &thread.root;
            let key = match root.annotation {
                Some(id) => CardKey::Annotation(id),
                None => {
                    let ordinal = ordinals.entry(root.page).or_default();
                    let key = CardKey::File {
                        page: root.page,
                        ordinal: *ordinal,
                    };
                    *ordinal += 1;
                    key
                }
            };
            CardModel {
                key,
                annotation: root.annotation,
                page: root.page,
                rect: root.rect,
                author: root
                    .meta
                    .author
                    .as_deref()
                    .map(str::trim)
                    .filter(|author| !author.is_empty())
                    .map(str::to_string),
                date: root.meta.created.or(root.meta.modified),
                text: root.contents.clone(),
                replies: thread.replies.len(),
                resolved: thread
                    .state
                    .as_ref()
                    .is_some_and(|state| state.status.is_resolved()),
                locked: root.meta.locked,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_document::{CommentMeta, PdfDateOffset, ReviewStatus};
    use pdf_render::PageRotation;
    use pdf_save::{ThreadComment, ThreadState};

    fn rect(y: f64) -> Rect {
        Rect {
            x: 10.0,
            y,
            width: 20.0,
            height: 20.0,
        }
    }

    fn date(day: u8) -> PdfDate {
        PdfDate {
            year: 2026,
            month: 12,
            day,
            hour: 10,
            minute: 0,
            second: 0,
            offset: PdfDateOffset::Utc,
        }
    }

    fn comment(page: usize, id: Option<u64>, text: &str, meta: CommentMeta) -> ThreadComment {
        ThreadComment {
            page,
            rect: rect(100.0),
            contents: text.to_string(),
            meta,
            annotation: id.map(AnnotationId),
        }
    }

    /// The column order of upright pages.
    fn cards(threads: &[CommentThread]) -> Vec<CardModel> {
        super::cards(threads, |_| None)
    }

    fn thread(root: ThreadComment) -> CommentThread {
        CommentThread {
            root,
            replies: Vec::new(),
            state: None,
        }
    }

    #[test]
    fn a_card_carries_its_roots_text_author_date_and_anchor() {
        let meta = CommentMeta {
            author: Some("Ana".into()),
            created: Some(date(10)),
            modified: Some(date(12)),
            ..CommentMeta::default()
        };
        let cards = cards(&[thread(comment(2, Some(5), "Check this", meta))]);
        assert_eq!(
            cards,
            vec![CardModel {
                key: CardKey::Annotation(AnnotationId(5)),
                annotation: Some(AnnotationId(5)),
                page: 2,
                rect: rect(100.0),
                author: Some("Ana".into()),
                date: Some(date(10)),
                text: "Check this".into(),
                replies: 0,
                resolved: false,
                locked: false,
            }]
        );
    }

    #[test]
    fn a_comment_only_modified_shows_that_date() {
        let meta = CommentMeta {
            modified: Some(date(12)),
            ..CommentMeta::default()
        };
        assert_eq!(
            cards(&[thread(comment(0, Some(1), "x", meta))])[0].date,
            Some(date(12))
        );
    }

    #[test]
    fn an_anonymous_undated_comment_has_neither() {
        let card = &cards(&[thread(comment(0, Some(1), "x", CommentMeta::default()))])[0];
        assert_eq!(card.author, None);
        assert_eq!(card.date, None);
    }

    #[test]
    fn a_blank_author_counts_as_none() {
        let meta = CommentMeta {
            author: Some("  ".into()),
            ..CommentMeta::default()
        };
        assert_eq!(
            cards(&[thread(comment(0, Some(1), "x", meta))])[0].author,
            None
        );
    }

    #[test]
    fn replies_are_counted_and_state_and_lock_read() {
        let mut resolved = thread(comment(
            0,
            Some(1),
            "Root",
            CommentMeta {
                locked: true,
                ..CommentMeta::default()
            },
        ));
        resolved.replies = vec![
            comment(0, Some(2), "a", CommentMeta::default()),
            comment(0, Some(3), "b", CommentMeta::default()),
        ];
        resolved.state = Some(ThreadState {
            status: ReviewStatus::Completed,
            meta: CommentMeta::default(),
            annotation: Some(AnnotationId(4)),
        });
        let mut reopened = thread(comment(0, Some(9), "Other", CommentMeta::default()));
        reopened.state = Some(ThreadState {
            status: ReviewStatus::None,
            meta: CommentMeta::default(),
            annotation: None,
        });

        let cards = cards(&[resolved, reopened]);

        assert_eq!(
            (cards[0].replies, cards[0].resolved, cards[0].locked),
            (2, true, true)
        );
        assert_eq!(
            (cards[1].replies, cards[1].resolved, cards[1].locked),
            (0, false, false)
        );
    }

    /// On a `/Rotate 180` page the lowest PDF y is drawn on top.
    #[test]
    fn a_turned_page_reads_top_down_as_it_is_drawn() {
        let mut high = thread(comment(0, Some(2), "high", CommentMeta::default()));
        high.root.rect = rect(700.0);
        let threads = [
            high,
            thread(comment(0, Some(1), "low", CommentMeta::default())),
        ];
        let order = |rotation| -> Vec<String> {
            let page = PagePlacement::upright(600.0, 800.0, 1.0);
            let page = PagePlacement { rotation, ..page };
            let cards = super::cards(&threads, |_| Some(page));
            cards.into_iter().map(|card| card.text).collect()
        };
        assert_eq!(order(PageRotation::Clockwise180), ["low", "high"]);
        assert_eq!(order(PageRotation::None), ["high", "low"]);
    }

    #[test]
    fn a_page_reads_top_down_whatever_order_the_file_listed_it_in() {
        let at = |page, id, y: f64, x: f64| {
            let mut root = comment(page, Some(id), "x", CommentMeta::default());
            root.rect = Rect {
                x,
                y,
                width: 20.0,
                height: 20.0,
            };
            thread(root)
        };
        let cards = cards(&[
            at(0, 1, 100.0, 10.0),
            at(0, 2, 700.0, 10.0),
            at(1, 3, 700.0, 10.0),
            at(0, 4, 400.0, 300.0),
            at(0, 5, 400.0, 10.0),
            at(0, 6, 400.0, 10.0),
        ]);
        let ids: Vec<u64> = cards
            .iter()
            .map(|card| card.annotation.expect("an id").0)
            .collect();
        assert_eq!(ids, vec![2, 5, 6, 4, 1, 3]);
    }

    #[test]
    fn read_only_threads_are_keyed_by_page_and_position() {
        let cards = cards(&[
            thread(comment(0, None, "a", CommentMeta::default())),
            thread(comment(0, None, "b", CommentMeta::default())),
            thread(comment(0, Some(3), "c", CommentMeta::default())),
            thread(comment(1, None, "d", CommentMeta::default())),
        ]);
        let keys: Vec<_> = cards.iter().map(|card| card.key).collect();
        assert_eq!(
            keys,
            vec![
                CardKey::File {
                    page: 0,
                    ordinal: 0
                },
                CardKey::File {
                    page: 0,
                    ordinal: 1
                },
                CardKey::Annotation(AnnotationId(3)),
                CardKey::File {
                    page: 1,
                    ordinal: 0
                },
            ]
        );
    }
}

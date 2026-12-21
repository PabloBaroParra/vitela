//! Restacking an annotation (#762 "Bring forward and send backward"): moving
//! it up or down its page's paint order, which is the order of the session's
//! [`AnnotationSet`] and so of the page's `/Annots` once saved.
//!
//! Only annotations this session drew restack, and only among each other:
//! `pdf-save` writes them after everything the file's `/Annots` already
//! lists, in set order, and a shell paints them over the page pdfium
//! rendered. An annotation the file carried keeps its place in the file's
//! own list, so it is neither restacked nor something one goes past.
//! Replies and review states paint nothing of their own.
//!
//! Forward goes past the next annotation above that overlaps it, backward
//! under the next one below; to front and to back past every one on the page.

use pdf_document::{Annotation, AnnotationId, AnnotationKind, Command, Document, Rect, Restack};

/// Why an annotation cannot be restacked the way asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestackRefusal {
    /// The session holds no annotation with this id.
    NotFound,
    /// It came with the file, whose `/Annots` keep their order.
    FromFile,
    /// It paints nothing of its own: a reply or a review state.
    NotPainted,
    /// It is a locked comment.
    Locked,
    /// Forward: no annotation above it overlaps it.
    NothingAbove,
    /// Backward: no annotation below it overlaps it.
    NothingBelow,
    /// To front: nothing is painted above it.
    AlreadyFront,
    /// To back: nothing is painted under it.
    AlreadyBack,
}

impl RestackRefusal {
    /// Whether this refuses only the direction asked, not the annotation.
    pub fn is_no_op(self) -> bool {
        matches!(
            self,
            Self::NothingAbove | Self::NothingBelow | Self::AlreadyFront | Self::AlreadyBack
        )
    }
}

impl std::fmt::Display for RestackRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotFound => "the annotation is no longer there",
            Self::FromFile => "annotations that came with the file keep their order",
            Self::NotPainted => "it paints nothing of its own",
            Self::Locked => "the comment is locked",
            Self::NothingAbove => "no annotation above it overlaps it",
            Self::NothingBelow => "no annotation below it overlaps it",
            Self::AlreadyFront => "it is already in front",
            Self::AlreadyBack => "it is already at the back",
        })
    }
}

/// The command restacking `id` to `to`, or why there is none.
pub fn restack_annotation(
    document: &Document,
    id: AnnotationId,
    to: Restack,
) -> Result<Command, RestackRefusal> {
    let set = &document.annotations;
    let from = set.position(id).ok_or(RestackRefusal::NotFound)?;
    let annotation = set.get(id).ok_or(RestackRefusal::NotFound)?;
    if document.file_annotations.contains(id)
        || matches!(annotation.kind, AnnotationKind::FileComment { .. })
    {
        return Err(RestackRefusal::FromFile);
    }
    let own = painted_box(annotation).ok_or(RestackRefusal::NotPainted)?;
    if annotation
        .kind
        .comment_meta()
        .is_some_and(|meta| meta.locked)
    {
        return Err(RestackRefusal::Locked);
    }
    // The other annotations it stacks among, with their positions.
    let others: Vec<(usize, Rect)> = set
        .iter()
        .enumerate()
        .filter(|(at, other)| {
            *at != from
                && other.page == annotation.page
                && !document.file_annotations.contains(other.id)
        })
        .filter_map(|(at, other)| painted_box(other).map(|bbox| (at, bbox)))
        .collect();
    let to_position = match to {
        Restack::Forward => others
            .iter()
            .find(|(at, bbox)| *at > from && touches(own, *bbox))
            .map(|(at, _)| *at)
            .ok_or(RestackRefusal::NothingAbove)?,
        Restack::Backward => others
            .iter()
            .rev()
            .find(|(at, bbox)| *at < from && touches(own, *bbox))
            .map(|(at, _)| *at)
            .ok_or(RestackRefusal::NothingBelow)?,
        Restack::ToFront => others
            .iter()
            .rev()
            .find(|(at, _)| *at > from)
            .map(|(at, _)| *at)
            .ok_or(RestackRefusal::AlreadyFront)?,
        Restack::ToBack => others
            .iter()
            .find(|(at, _)| *at < from)
            .map(|(at, _)| *at)
            .ok_or(RestackRefusal::AlreadyBack)?,
    };
    Ok(Command::RestackAnnotation {
        id,
        from,
        to: to_position,
    })
}

/// What each of [`Restack::ALL`] would do to `id`, in that order.
pub fn annotation_restack_offer(
    document: &Document,
    id: AnnotationId,
) -> [Result<(), RestackRefusal>; 4] {
    Restack::ALL.map(|to| restack_annotation(document, id, to).map(|_| ()))
}

/// The box an annotation paints in, or `None` for one that paints nothing.
fn painted_box(annotation: &Annotation) -> Option<Rect> {
    match &annotation.kind {
        AnnotationKind::Highlight { rect, .. }
        | AnnotationKind::Underline { rect, .. }
        | AnnotationKind::Strikeout { rect, .. }
        | AnnotationKind::Shape { rect, .. }
        | AnnotationKind::TextNote { rect, .. }
        | AnnotationKind::FreeText { rect, .. }
        | AnnotationKind::Stamp { rect, .. } => Some(*rect),
        AnnotationKind::Ink { points, .. } => {
            let (x, y) = *points.first()?;
            let (mut left, mut bottom, mut right, mut top) = (x, y, x, y);
            for &(x, y) in points {
                left = left.min(x);
                bottom = bottom.min(y);
                right = right.max(x);
                top = top.max(y);
            }
            Some(Rect {
                x: left,
                y: bottom,
                width: right - left,
                height: top - bottom,
            })
        }
        _ => None,
    }
}

/// Whether two boxes share a point, edges included.
fn touches(a: Rect, b: Rect) -> bool {
    a.x <= b.x + b.width && b.x <= a.x + a.width && a.y <= b.y + b.height && b.y <= a.y + a.height
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_document::{Color, PageId};

    const RED: Color = Color { r: 255, g: 0, b: 0 };

    fn square(id: u64, page: u32, x: f64) -> Annotation {
        crate::shape(
            AnnotationId(id),
            PageId(page),
            Rect {
                x,
                y: 10.0,
                width: 50.0,
                height: 50.0,
            },
            RED,
        )
    }

    /// Squares 1, 2 and 3 overlapping in that order on page 0, a far one (4)
    /// on it too, and one (5) on page 1.
    fn document() -> Document {
        let mut document = Document::blank();
        for annotation in [
            square(1, 0, 10.0),
            square(2, 0, 20.0),
            square(4, 0, 400.0),
            square(3, 0, 30.0),
            square(5, 1, 25.0),
        ] {
            document.annotations.insert(annotation);
        }
        document
    }

    fn order(document: &Document) -> Vec<u64> {
        document.annotations.iter().map(|a| a.id.0).collect()
    }

    fn restacked(id: u64, to: Restack) -> Vec<u64> {
        let mut document = document();
        let command = restack_annotation(&document, AnnotationId(id), to).unwrap();
        assert!(command.apply(&mut document));
        let undone = {
            let mut copy = document.clone();
            assert!(command.inverse().apply(&mut copy));
            order(&copy)
        };
        assert_eq!(undone, order(&self::document()), "undo puts it back");
        order(&document)
    }

    #[test]
    fn forward_and_backward_step_past_one_overlapping_neighbour() {
        assert_eq!(restacked(1, Restack::Forward), [2, 1, 4, 3, 5]);
        assert_eq!(restacked(3, Restack::Backward), [1, 3, 2, 4, 5]);
        // The far square overlaps nothing, so it is not the step.
        assert_eq!(restacked(2, Restack::Forward), [1, 4, 3, 2, 5]);
    }

    #[test]
    fn front_and_back_stay_on_the_page() {
        assert_eq!(restacked(1, Restack::ToFront), [2, 4, 3, 1, 5]);
        assert_eq!(restacked(3, Restack::ToBack), [3, 1, 2, 4, 5]);
    }

    #[test]
    fn what_would_change_nothing_is_refused_with_its_reason() {
        let document = document();
        assert_eq!(
            annotation_restack_offer(&document, AnnotationId(3)),
            [
                Err(RestackRefusal::NothingAbove),
                Ok(()),
                Err(RestackRefusal::AlreadyFront),
                Ok(()),
            ]
        );
        assert_eq!(
            annotation_restack_offer(&document, AnnotationId(5)),
            [
                Err(RestackRefusal::NothingAbove),
                Err(RestackRefusal::NothingBelow),
                Err(RestackRefusal::AlreadyFront),
                Err(RestackRefusal::AlreadyBack),
            ]
        );
        assert_eq!(
            restack_annotation(&document, AnnotationId(9), Restack::ToFront),
            Err(RestackRefusal::NotFound)
        );
    }

    /// A command recorded against another order does not move a neighbour.
    #[test]
    fn a_stale_restack_is_refused_on_apply() {
        let mut document = document();
        let command = Command::RestackAnnotation {
            id: AnnotationId(2),
            from: 0,
            to: 3,
        };
        assert!(!command.apply(&mut document));
        assert_eq!(order(&document), order(&self::document()));
    }

    /// Undoing a deletion puts the annotation back in its place, so the
    /// restack before it can be undone too.
    #[test]
    fn a_restack_undoes_after_a_deletion_is_undone() {
        let mut document = Document::blank();
        for id in 1..=3 {
            let area = Rect {
                x: 10.0,
                y: 10.0,
                width: 50.0,
                height: 50.0,
            };
            document
                .annotations
                .insert(crate::shape(AnnotationId(id), PageId(0), area, RED));
        }
        let mut log = pdf_document::EditLog::new();
        let front = restack_annotation(&document, AnnotationId(1), Restack::ToFront).unwrap();
        assert!(log.apply(&mut document, front));
        let removal = crate::remove_annotation(&document.annotations, AnnotationId(2)).unwrap();
        assert!(log.apply(&mut document, removal));
        assert!(log.undo(&mut document) && log.undo(&mut document));
        let order: Vec<u64> = document.annotations.iter().map(|a| a.id.0).collect();
        assert_eq!(order, [1, 2, 3]);
    }
}

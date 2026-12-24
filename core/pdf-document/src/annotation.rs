//! Annotation data model (T-011): highlight/underline/strikeout/ink/
//! text-note/shape/stamp as pure data, plus the `AnnotationSet` collection
//! that `Document` owns.
//!
//! Building the actual PDF annotation objects (content/appearance streams)
//! is `pdf-annotate`'s job (Batch 5) — this crate only models the data.

use crate::document::PageId;
use crate::metadata::PdfDate;

/// Identifies an annotation within a `Document`, independent of `PageId`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AnnotationId(pub u64);

/// Axis-aligned rectangle in PDF page-space (points, origin bottom-left).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Visible annotation opacity in whole percent. Zero would hide the edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opacity(u8);

impl Opacity {
    pub const OPAQUE: Self = Self(100);
    pub const HALF: Self = Self(50);

    pub fn from_percent(percent: u8) -> Option<Self> {
        (1..=100).contains(&percent).then_some(Self(percent))
    }

    pub fn percent(self) -> u8 {
        self.0
    }

    pub fn alpha(self) -> f64 {
        f64::from(self.0) / 100.0
    }
}

/// How a stroked annotation's line is broken up. `Solid` is the PDF default
/// and writes no dash at all; the others scale with the stroke width so a
/// thicker line keeps the same rhythm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DashPattern {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

impl DashPattern {
    pub const ALL: [Self; 3] = [Self::Solid, Self::Dashed, Self::Dotted];

    /// The on/off lengths as multiples of the stroke width, or `None` for an
    /// unbroken line. Butt caps: a dot is a square one stroke wide.
    pub fn units(self) -> Option<[u8; 2]> {
        match self {
            Self::Solid => None,
            Self::Dashed => Some([3, 3]),
            Self::Dotted => Some([1, 2]),
        }
    }
}

/// RGB color, 8 bits per channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// The `/Popup` half of a text-note annotation pair (spec "Text Note Popup
/// Linking"): carries the open/closed state and comment body. The `/Parent`
/// back-reference to the owning markup annotation is implicit — the popup
/// always lives inside `AnnotationKind::TextNote` alongside its anchor, it
/// is never a bare top-level annotation and never uses `/IRT`.
#[derive(Debug, Clone, PartialEq)]
pub struct Popup {
    pub is_open: bool,
    pub contents: String,
}

/// Who wrote a comment, when, under which unique name, and whether it is
/// locked — the metadata a comment carries beside its text (comments panel
/// spec §3.5, §4).
///
/// Every field is optional on purpose: an anonymous, undated comment is a
/// first-class comment, and a `None` here means the key is **not written**
/// (`/T`, `/CreationDate`, `/M`, `/NM`), never written empty. The dates are
/// whatever the caller passes — this crate never reads the clock (it has
/// no I/O, and `SystemTime` panics on wasm32).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommentMeta {
    /// `/T`.
    pub author: Option<String>,
    /// `/CreationDate`.
    pub created: Option<PdfDate>,
    /// `/M`.
    pub modified: Option<PdfDate>,
    /// `/NM`: the annotation's unique name within its page.
    pub name: Option<String>,
    /// `/F` bits 8 (`Locked`) and 10 (`LockedContents`), always together:
    /// protection against accidental edits and deletion, which any editor
    /// can clear on purpose (spec §9.5) — never an authorship guarantee.
    pub locked: bool,
}

/// The comment a text-markup annotation carries (`/Contents` on a
/// `/Highlight`, the Acrobat convention for "comment on selected text").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkupComment {
    pub contents: String,
    pub meta: CommentMeta,
}

/// A thread's review state (`/StateModel /Review`, PDF 32000-1 §12.5.6.3).
///
/// Vitela writes `Completed` to resolve and `None` to reopen; `Accepted`
/// and `Rejected` exist because other viewers write them, and read as
/// resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewStatus {
    None,
    Accepted,
    Rejected,
    Completed,
}

impl ReviewStatus {
    /// Whether a thread in this state shows as resolved.
    pub fn is_resolved(self) -> bool {
        self != Self::None
    }
}

/// The kind-specific data for an annotation.
///
/// `#[non_exhaustive]`: a signatures scope change is on the roadmap
/// (drawn/stamped signatures reuse `Ink`/`Stamp`, but a future cryptographic
/// signature-appearance variant may need its own case) — marking this
/// non-exhaustive costs nothing today and avoids a breaking change later.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum AnnotationKind {
    /// `comment` is `Some` for a comment on selected text: the highlight is
    /// its anchor and a thread root.
    Highlight {
        rect: Rect,
        color: Color,
        opacity: Opacity,
        comment: Option<MarkupComment>,
    },
    Underline {
        rect: Rect,
        color: Color,
        opacity: Opacity,
    },
    Strikeout {
        rect: Rect,
        color: Color,
        opacity: Opacity,
    },
    Ink {
        points: Vec<(f64, f64)>,
        color: Color,
        width_pt: std::num::NonZeroU8,
        opacity: Opacity,
        dash: DashPattern,
    },
    TextNote {
        rect: Rect,
        contents: String,
        popup: Popup,
        meta: CommentMeta,
    },
    Shape {
        rect: Rect,
        color: Color,
        width_pt: std::num::NonZeroU8,
        opacity: Opacity,
        dash: DashPattern,
    },
    /// Image-based stamp appearance (spec "Image Stamp Annotations" /
    /// "Insert Image from Bytes"). `image_bytes` holds the already-decoded
    /// source image; building the `/AP` + `/SMask` appearance stream is
    /// `pdf-annotate`'s job.
    Stamp {
        rect: Rect,
        image_bytes: Vec<u8>,
        has_alpha: bool,
    },
    /// A visible text box (`/Subtype /FreeText`). `contents` is the text the
    /// user typed, a newline separating paragraphs; the wrapping into lines is
    /// derived from `rect` and `style` by `pdf-annotate`'s layout and is
    /// never stored. Only WinAnsi text is accepted (the builder refuses the
    /// rest), so what the model holds can always be painted.
    FreeText {
        rect: Rect,
        contents: String,
        style: crate::form::TextStyle,
    },
    /// A reply in a comment thread: a hidden `/Text` with `/IRT` → `parent`
    /// and `/RT /R`. It has no geometry of its own — it is never drawn.
    Reply {
        parent: AnnotationId,
        contents: String,
        meta: CommentMeta,
    },
    /// A review-state change of the thread `parent` roots: a hidden `/Text`
    /// with `/IRT`, `/StateModel /Review` and `/State`. A thread's state is
    /// its latest one; an earlier one is history, kept so undo is a plain
    /// removal.
    ReviewState {
        parent: AnnotationId,
        status: ReviewStatus,
        meta: CommentMeta,
    },
    /// A thread root the opened file carried, lifted into the model so it
    /// can be edited like a session comment (comments panel spec §5.2). Its
    /// look is the file's own — `subtype` (`Highlight`, `Text`, `Square`,
    /// ...), `/AP`, colour, quads, popup — which the model does not hold and
    /// no overlay draws: the page render shows it from its own dictionary,
    /// and a save writes back only the comment fields that changed
    /// (`crate::FileAnnotations`). `rect` is its `/Rect`, for placing its
    /// card.
    FileComment {
        subtype: String,
        rect: Rect,
        contents: String,
        meta: CommentMeta,
    },
}

impl AnnotationKind {
    /// The annotation a reply or review state belongs to (its `/IRT`);
    /// `None` for every other kind.
    pub fn comment_parent(&self) -> Option<AnnotationId> {
        match self {
            Self::Reply { parent, .. } | Self::ReviewState { parent, .. } => Some(*parent),
            _ => None,
        }
    }

    /// The comment metadata, for a kind that is a comment: a text note, a
    /// highlight carrying a comment, a reply, a review state or a comment
    /// the file carried.
    pub fn comment_meta(&self) -> Option<&CommentMeta> {
        match self {
            Self::TextNote { meta, .. }
            | Self::Reply { meta, .. }
            | Self::ReviewState { meta, .. }
            | Self::FileComment { meta, .. } => Some(meta),
            Self::Highlight {
                comment: Some(comment),
                ..
            } => Some(&comment.meta),
            _ => None,
        }
    }

    /// [`Self::comment_meta`], mutably.
    pub fn comment_meta_mut(&mut self) -> Option<&mut CommentMeta> {
        match self {
            Self::TextNote { meta, .. }
            | Self::Reply { meta, .. }
            | Self::ReviewState { meta, .. }
            | Self::FileComment { meta, .. } => Some(meta),
            Self::Highlight {
                comment: Some(comment),
                ..
            } => Some(&mut comment.meta),
            _ => None,
        }
    }
}

/// A single annotation attached to a page.
#[derive(Debug, Clone, PartialEq)]
pub struct Annotation {
    pub id: AnnotationId,
    pub page: PageId,
    pub kind: AnnotationKind,
}

/// The collection of annotations owned by a `Document`.
///
/// Backed by a `Vec` (MVP annotation counts per document are small; O(n)
/// lookup by id is not a bottleneck) rather than a `HashMap` so ordering is
/// preserved for deterministic save output (spec "Cross-Platform Feature
/// Parity" byte-identical CI check).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AnnotationSet {
    annotations: Vec<Annotation>,
}

impl AnnotationSet {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an annotation. Does not check for duplicate ids — callers
    /// (EditLog command application) are responsible for id uniqueness.
    pub fn insert(&mut self, annotation: Annotation) {
        self.annotations.push(annotation);
    }

    /// Removes and returns the annotation with the given id, if present.
    pub fn remove(&mut self, id: AnnotationId) -> Option<Annotation> {
        let index = self.annotations.iter().position(|a| a.id == id)?;
        Some(self.annotations.remove(index))
    }

    /// Swaps in a new value for the annotation that already carries
    /// `annotation`'s id, **keeping its position**, and returns the previous
    /// value. Returns `None` and leaves the set untouched when no annotation
    /// has that id.
    ///
    /// A remove-then-insert pair would move the annotation to the end of the
    /// set, which this type's ordering guarantee (see the type doc) does not
    /// allow: it changes paint order and makes apply-then-undo stop being an
    /// identity on the set. Edits that keep an annotation's identity — move,
    /// resize, restyle — go through here.
    pub fn replace(&mut self, annotation: Annotation) -> Option<Annotation> {
        let slot = self
            .annotations
            .iter_mut()
            .find(|existing| existing.id == annotation.id)?;
        Some(std::mem::replace(slot, annotation))
    }

    /// Removes every annotation anchored to `page`, returning each one
    /// paired with the position it held, ascending.
    ///
    /// Exists because a page and what sits on it cannot be separated: an
    /// annotation whose `page` is not in `Document.pages` makes the document
    /// **unsaveable** — `pdf_save::annotations::attach_with_lifted` rejects the whole save
    /// with `InvalidSaveRequest` rather than write a dangling reference. So
    /// `Command::RemovePage` takes these with it and its inverse puts them
    /// back through [`AnnotationSet::restore`].
    ///
    /// The positions are the point. This set's order is its paint order and
    /// is asserted byte-identical across platforms (see the type doc), so an
    /// undo that appended the annotations instead of returning them to their
    /// own slots would silently restack the page.
    pub fn take_page(&mut self, page: PageId) -> Vec<(usize, Annotation)> {
        self.take_where(|annotation| annotation.page == page)
    }

    /// Removes every annotation whose id is in `ids`, paired with the
    /// position it held, ascending — [`Self::take_page`] for an arbitrary
    /// group, such as a comment thread. Ids the set does not hold are
    /// ignored.
    pub fn take(&mut self, ids: &[AnnotationId]) -> Vec<(usize, Annotation)> {
        self.take_where(|annotation| ids.contains(&annotation.id))
    }

    fn take_where(&mut self, taken_if: impl Fn(&Annotation) -> bool) -> Vec<(usize, Annotation)> {
        let mut taken = Vec::new();
        let mut position = 0;
        self.annotations.retain(|annotation| {
            let index = position;
            position += 1;
            if taken_if(annotation) {
                taken.push((index, annotation.clone()));
                false
            } else {
                true
            }
        });
        taken
    }

    /// Puts annotations captured by [`AnnotationSet::take_page`] back at the
    /// positions they were taken from.
    ///
    /// Inserting in ascending index order is what makes each slot correct as
    /// it is reached: every earlier entry is already back in place, so the
    /// vector has exactly the length its recorded index was measured
    /// against. Entries out of order, or from a set that has changed shape
    /// since, are clamped to the end rather than panicking — a command's
    /// inverse must never be able to abort the process.
    pub fn restore(&mut self, taken: Vec<(usize, Annotation)>) {
        for (index, annotation) in taken {
            let at = index.min(self.annotations.len());
            self.annotations.insert(at, annotation);
        }
    }

    /// Moves the annotation at position `from` to position `to`, shifting
    /// the ones between — a restack, since this set's order is paint order.
    /// `to` is a position in the set as it is after the move, so moving back
    /// is the same call with the two swapped. Returns `false`, changing
    /// nothing, when either is out of range.
    pub fn move_to(&mut self, from: usize, to: usize) -> bool {
        if from >= self.annotations.len() || to >= self.annotations.len() {
            return false;
        }
        let annotation = self.annotations.remove(from);
        self.annotations.insert(to, annotation);
        true
    }

    /// The position of the annotation carrying `id`, in paint order.
    pub fn position(&self, id: AnnotationId) -> Option<usize> {
        self.annotations.iter().position(|a| a.id == id)
    }

    pub fn get(&self, id: AnnotationId) -> Option<&Annotation> {
        self.annotations.iter().find(|a| a.id == id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Annotation> {
        self.annotations.iter()
    }

    pub fn len(&self) -> usize {
        self.annotations.len()
    }

    pub fn is_empty(&self) -> bool {
        self.annotations.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_annotation(id: u64) -> Annotation {
        Annotation {
            id: AnnotationId(id),
            page: PageId(0),
            kind: AnnotationKind::Highlight {
                comment: None,
                opacity: Opacity::OPAQUE,
                rect: Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 10.0,
                    height: 10.0,
                },
                color: Color {
                    r: 255,
                    g: 255,
                    b: 0,
                },
            },
        }
    }

    #[test]
    fn insert_then_get_returns_the_annotation() {
        let mut set = AnnotationSet::new();
        set.insert(sample_annotation(1));

        assert_eq!(set.len(), 1);
        assert!(set.get(AnnotationId(1)).is_some());
    }

    #[test]
    fn remove_returns_and_deletes_the_annotation() {
        let mut set = AnnotationSet::new();
        set.insert(sample_annotation(1));

        let removed = set.remove(AnnotationId(1)).expect("should be present");
        assert_eq!(removed.id, AnnotationId(1));
        assert!(set.is_empty());
        assert!(set.get(AnnotationId(1)).is_none());
    }

    #[test]
    fn remove_missing_id_returns_none() {
        let mut set = AnnotationSet::new();
        assert!(set.remove(AnnotationId(42)).is_none());
    }

    #[test]
    fn replace_keeps_the_annotation_in_place() {
        let mut set = AnnotationSet::new();
        set.insert(sample_annotation(1));
        set.insert(sample_annotation(2));
        set.insert(sample_annotation(3));
        let mut edited = sample_annotation(2);
        edited.page = PageId(7);

        let previous = set.replace(edited).expect("id 2 is present");

        assert_eq!(previous.page, PageId(0));
        assert_eq!(
            set.iter().map(|a| a.id).collect::<Vec<_>>(),
            vec![AnnotationId(1), AnnotationId(2), AnnotationId(3)],
            "an edit must not move the annotation to the end of the set"
        );
        assert_eq!(set.get(AnnotationId(2)).expect("present").page, PageId(7));
    }

    #[test]
    fn replace_missing_id_returns_none_and_adds_nothing() {
        let mut set = AnnotationSet::new();
        set.insert(sample_annotation(1));

        assert!(set.replace(sample_annotation(42)).is_none());
        assert_eq!(set.len(), 1);
    }

    fn on_page(id: u64, page: u32) -> Annotation {
        let mut annotation = sample_annotation(id);
        annotation.page = PageId(page);
        annotation
    }

    #[test]
    fn take_page_removes_only_that_page_and_records_where_each_one_sat() {
        let mut set = AnnotationSet::new();
        set.insert(on_page(1, 0));
        set.insert(on_page(2, 1));
        set.insert(on_page(3, 0));
        set.insert(on_page(4, 1));

        let taken = set.take_page(PageId(1));

        assert_eq!(
            taken.iter().map(|(at, a)| (*at, a.id)).collect::<Vec<_>>(),
            vec![(1, AnnotationId(2)), (3, AnnotationId(4))]
        );
        assert_eq!(
            set.iter().map(|a| a.id).collect::<Vec<_>>(),
            vec![AnnotationId(1), AnnotationId(3)]
        );
    }

    #[test]
    fn take_page_of_a_page_with_nothing_on_it_changes_nothing() {
        let mut set = AnnotationSet::new();
        set.insert(on_page(1, 0));

        assert!(set.take_page(PageId(9)).is_empty());
        assert_eq!(set.len(), 1);
    }

    #[test]
    fn restore_puts_every_annotation_back_at_its_original_position() {
        let mut set = AnnotationSet::new();
        set.insert(on_page(1, 0));
        set.insert(on_page(2, 1));
        set.insert(on_page(3, 0));
        set.insert(on_page(4, 1));
        let before = set.clone();

        let taken = set.take_page(PageId(1));
        set.restore(taken);

        assert_eq!(
            set, before,
            "take_page followed by restore must be an identity on the set"
        );
    }

    fn reply(id: u64, parent: u64) -> Annotation {
        Annotation {
            id: AnnotationId(id),
            page: PageId(0),
            kind: AnnotationKind::Reply {
                parent: AnnotationId(parent),
                contents: format!("reply {id}"),
                meta: CommentMeta::default(),
            },
        }
    }

    #[test]
    fn only_replies_and_review_states_name_a_comment_parent() {
        let state = AnnotationKind::ReviewState {
            parent: AnnotationId(1),
            status: ReviewStatus::Completed,
            meta: CommentMeta::default(),
        };

        assert_eq!(reply(2, 1).kind.comment_parent(), Some(AnnotationId(1)));
        assert_eq!(state.comment_parent(), Some(AnnotationId(1)));
        assert_eq!(sample_annotation(1).kind.comment_parent(), None);
    }

    #[test]
    fn a_highlight_is_a_comment_only_when_it_carries_one() {
        let mut highlight = sample_annotation(1);
        assert!(highlight.kind.comment_meta().is_none());

        if let AnnotationKind::Highlight { comment, .. } = &mut highlight.kind {
            *comment = Some(MarkupComment {
                contents: "why?".to_string(),
                meta: CommentMeta {
                    locked: true,
                    ..CommentMeta::default()
                },
            });
        }

        assert!(highlight.kind.comment_meta().expect("a comment").locked);
    }

    #[test]
    fn only_a_non_none_review_status_is_resolved() {
        assert!(!ReviewStatus::None.is_resolved());
        for status in [
            ReviewStatus::Accepted,
            ReviewStatus::Rejected,
            ReviewStatus::Completed,
        ] {
            assert!(status.is_resolved(), "{status:?}");
        }
    }

    #[test]
    fn take_removes_the_named_annotations_and_restore_puts_them_back_in_place() {
        let mut set = AnnotationSet::new();
        set.insert(sample_annotation(1));
        set.insert(reply(2, 1));
        set.insert(sample_annotation(3));
        set.insert(reply(4, 1));
        let before = set.clone();

        let taken = set.take(&[AnnotationId(4), AnnotationId(1), AnnotationId(2)]);

        assert_eq!(
            taken.iter().map(|(at, a)| (*at, a.id)).collect::<Vec<_>>(),
            vec![
                (0, AnnotationId(1)),
                (1, AnnotationId(2)),
                (3, AnnotationId(4))
            ]
        );
        assert_eq!(
            set.iter().map(|a| a.id).collect::<Vec<_>>(),
            vec![AnnotationId(3)]
        );
        set.restore(taken);
        assert_eq!(set, before);
    }

    #[test]
    fn a_free_text_annotation_keeps_its_text_and_style_through_replace() {
        use crate::form::{FontFamily, TextStyle};

        let free_text = |contents: &str| Annotation {
            id: AnnotationId(5),
            page: PageId(0),
            kind: AnnotationKind::FreeText {
                rect: Rect {
                    x: 10.0,
                    y: 20.0,
                    width: 200.0,
                    height: 50.0,
                },
                contents: contents.to_string(),
                style: TextStyle {
                    font: FontFamily::Helvetica,
                    size_pt: 12.0,
                    color: Color { r: 0, g: 0, b: 0 },
                },
            },
        };
        let mut set = AnnotationSet::new();
        set.insert(free_text("uno"));

        let previous = set.replace(free_text("dos")).expect("id 5 is present");

        assert_eq!(previous, free_text("uno"));
        assert_eq!(set.get(AnnotationId(5)), Some(&free_text("dos")));
    }
}

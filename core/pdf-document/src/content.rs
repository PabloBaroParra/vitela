//! Page-content data model (T-148) — the text runs, images and paths that live
//! *inside* a page's content stream, as opposed to annotations and form
//! fields, which are addressable objects hanging off `/Annots`/`/AcroForm`.
//!
//! Parsing a content stream to produce these values is `pdf-edit`'s job
//! (Batch 21, T-152) — this crate only models the data.
//!
//! **This model is deliberately NOT owned by `Document`/`Page`** (batch
//! decision 2): unlike `AnnotationSet`, page content is loaded lazily, the
//! first time a shell enters content-edit mode for a given page, because
//! interpreting every page's content stream at open time is wasted work for
//! the majority of sessions that never edit page content. `PageContent` is
//! therefore a *snapshot* returned by the parser, not document state.
//!
//! `Rect` is reused from [`crate::annotation`] rather than redefined: a
//! bounding box in page space means the same thing here as it does there.

use crate::annotation::Rect;
use crate::document::PageId;

/// Identifies a text run or an image **within one page's parsed content**.
///
/// Unlike [`crate::AnnotationId`], this is not a document-wide identity: page
/// content is not addressable in the PDF file (it is a byte range inside a
/// content stream), so the id is assigned by the parser and is only
/// meaningful for the `PageContent` snapshot it came from. Text runs and
/// images are numbered independently — the pair (kind, id) is what
/// disambiguates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ContentItemId(pub u64);

/// Which font machinery the run's active font uses, which is what decides
/// whether replacement text can be encoded at all.
///
/// This is metadata, not permission: per batch decision 3 a run is not
/// statically "editable" or not — a simple font may accept `café` and reject
/// `日本語`. `pdf-edit`'s encoder answers that per attempt. What this enum
/// carries is the case that cannot preserve its original font
/// (`EmbeddedComposite`, i.e. Type0/CID), because extending a subsetted CID
/// font's glyph coverage means re-subsetting it. Callers may instead choose an
/// explicit replacement-font command.
///
/// `#[non_exhaustive]`: preserving a Type0/CID font while editing remains a
/// future capability and will likely need to distinguish CID font flavours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum FontKind {
    /// One of the 14 standard fonts — never embedded, always encodable
    /// through a known simple encoding.
    Standard14,
    /// An embedded font with a simple (single-byte) `/Encoding`: WinAnsi,
    /// MacRoman, or a resolvable `/Differences` array.
    EmbeddedSimple,
    /// A composite Type0/CID font. Retyping requires explicit font substitution.
    EmbeddedComposite,
}

/// The four face toggles a content editor offers for an existing text run.
///
/// It says what the reader should *see*, not how it is painted: a bold run
/// may be painted in a bold font or in its own font with a stroked outline,
/// an italic one in an italic font or sheared. `pdf-edit` decides the method
/// when it writes the change (see `pdf_edit::restyle`).
///
/// `underline` and `strike` are only ever lines this editor draws: a line
/// the file already paints under a run is a separate path that nothing
/// relates to the run yet, so a look read from a file never has them set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TextRunLook {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
}

/// A contiguous run of text painted by one show-text operator (`Tj`/`TJ`/
/// `'`/`"`) under a single active font.
#[derive(Debug, Clone, PartialEq)]
pub struct TextRun {
    pub id: ContentItemId,
    pub page: PageId,
    /// Bounding box in page space (points, origin bottom-left) — the result
    /// of applying the text matrix and the current transformation matrix, so
    /// it is directly comparable with an annotation `Rect` and correct under
    /// page rotation.
    pub bbox: Rect,
    /// The font's key in the page's `/Resources /Font` dictionary (e.g.
    /// `F1`), which is how `pdf-edit` reaches the font to encode against.
    pub resource_font_name: String,
    pub font_kind: FontKind,
    /// The decoded text as shown on the page.
    pub text: String,
}

/// Where an image's samples live, which is also how the image is addressed.
///
/// The two forms the format gives are not variations on one thing: an
/// XObject is a shared object with a name, and an inline image is a run of
/// bytes in the middle of the content stream with neither. Collapsing them
/// into one shape — an empty name, a boolean beside the name — would make
/// every consumer carry a field that is a lie for half its values.
///
/// Deliberately **not** `#[non_exhaustive]`, unlike [`FontKind`]: the format
/// defines exactly two ways to paint an image, and a writer has to handle
/// both of them. Reserving the right to add a third would buy nothing and
/// cost `pdf-edit` the compiler error that tells it a case is unhandled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageSource {
    /// An image XObject painted by `Do`, carrying the key it is registered
    /// under in the scope's `/Resources /XObject` dictionary.
    Resource(String),
    /// A `BI … ID … EI` run: the samples sit in the content stream itself,
    /// so there is no resource, no name, and nothing another page can share.
    Inline,
}

/// An image painted onto the page — by a `Do` operator against an XObject in
/// the resources, or inline in the content stream itself.
///
/// The image *bytes* are deliberately absent: they live in the file and can
/// be large, and the only operation that needs them is
/// `Command::ReplaceImageSource`, which carries them explicitly.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageItem {
    pub id: ContentItemId,
    pub page: PageId,
    /// Bounding box in page space — the unit square mapped through the `cm`
    /// matrix in effect where the image is painted. Inline images use the
    /// same unit square as XObjects (PDF 32000-1 8.9.5.1), so this means the
    /// same thing for both.
    pub bbox: Rect,
    pub source: ImageSource,
}

impl ImageItem {
    /// The `/Resources /XObject` key this image is painted from, or `None`
    /// when its samples are inline and there is no key to give.
    pub fn resource_xobject_name(&self) -> Option<&str> {
        match &self.source {
            ImageSource::Resource(name) => Some(name),
            ImageSource::Inline => None,
        }
    }
}

/// How a path is painted — which of the painting operators ended it.
///
/// Only what a shell can see is distinguished. The fill rule (`f` vs `f*`)
/// and whether the subpath was closed first (`s`, `b`) change the bytes, not
/// whether the path is a line or a solid shape, and the writer regenerates
/// the operator from the stream rather than from this value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathPaint {
    /// `S` / `s` — an outline.
    Stroke,
    /// `f` / `F` / `f*` — a solid shape with no outline.
    Fill,
    /// `B` / `B*` / `b` / `b*` — both.
    FillAndStroke,
}

/// A vector path painted onto the page (B25 P1, T-206): everything from the
/// first construction operator (`m`, `re`, …) up to and including the
/// painting operator (`S`, `f`, `B`, …) that ends it.
///
/// This is what a table border, a rule or a shaded box is in a real file —
/// not an object, just loose `re`/`m`/`l` operators — so until it was an
/// item there was nothing to select.
///
/// A path that only clips (`W n`) is **not** one: it paints nothing, and
/// moving or deleting it would change what everything after it shows. A
/// path that clips *and* paints (`W f`) is left out for the same reason.
#[derive(Debug, Clone, PartialEq)]
pub struct PathItem {
    pub id: ContentItemId,
    pub page: PageId,
    /// Bounding box in page space of the path's geometry — every point and
    /// control point mapped through the CTM. The stroke's own width is not
    /// included: a hairline rule has a box of zero height, and a shell that
    /// hit-tests one has to pad it itself.
    pub bbox: Rect,
    pub paint: PathPaint,
}

/// Page content copied out of a page (B25 P4, T-209): what CTRL+C and CTRL+X
/// put on the content clipboard, and what a paste writes back.
///
/// **Self-contained by construction.** `pdf` is a complete one-page PDF whose
/// content is the copied operators and whose resources are deep copies of the
/// fonts, images and graphics states they name — never an object number of
/// the document it came from. That is what lets a paste land on another page,
/// where the source page's `/F1` means a different font or nothing at all, and
/// later in another document, by importing those resources the way
/// `graft_pages` imports a page's (decided by the user 2026-10-28).
///
/// The model only carries it: `pdf-edit` builds it and writes it, and nothing
/// here reads inside the bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct ContentClip {
    /// The one-page PDF holding the copied content, in the coordinates the
    /// content had on the page it was copied from.
    pub pdf: Vec<u8>,
    /// The union of the copied items' boxes, in those same coordinates — what
    /// a paste lines up with the cursor (its top-left corner is the anchor).
    pub bbox: Rect,
    /// Whether the session the content was copied from held anything that
    /// came from an encrypted PDF. `pdf` itself is plain bytes, so this is
    /// the only trace left, and a session it is pasted into must not write
    /// them to disk unasked (crash recovery).
    pub from_encrypted: bool,
}

/// Where a restack sends items in their page's paint order: the order a
/// page paints things in is the order they stack in, later on top.
///
/// For page content (`Command::RestackContent`) it is the order of the
/// operators in the page's content streams; for annotations
/// (`Command::RestackAnnotation`) the order of the page's `/Annots`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Restack {
    /// One step up: past the next item above that overlaps the selection.
    Forward,
    /// One step down: under the next item below that overlaps it.
    Backward,
    /// Above everything else on the page.
    ToFront,
    /// Under everything else on the page.
    ToBack,
}

impl Restack {
    /// In the order the menus list them.
    pub const ALL: [Restack; 4] = [
        Restack::Forward,
        Restack::Backward,
        Restack::ToFront,
        Restack::ToBack,
    ];

    /// Whether it sends items up the stack rather than down.
    pub fn is_up(self) -> bool {
        matches!(self, Restack::Forward | Restack::ToFront)
    }
}

/// A transform of page space, written `[a b c d e f]` as PDF writes one: it
/// takes `(x, y)` to `(a·x + c·y + e, b·x + d·y + f)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

/// All a new text is painted with but its font and its words, so that it can
/// be written without the text the look was taken from (#974).
#[derive(Debug, Clone, PartialEq)]
pub struct TextPaint {
    /// The operators that set its colours, spacing and graphics state.
    pub state: Vec<u8>,
    /// The `Tf` size, which the matrices may scale.
    pub font_size: f64,
    /// `Tm`, with no offset of its own.
    pub text_matrix: Affine,
    /// The `cm` it is painted under. Its offset is where the pen starts, in
    /// page space.
    pub ctm: Affine,
    /// The standard font its text is in, when the page is to be given it under
    /// the name the text goes by; `None` where the file has its font.
    pub standard_font: Option<String>,
}

impl Affine {
    /// The reflection that swaps left and right about the line `x = center`.
    pub fn mirror_x(center: f64) -> Self {
        Self {
            a: -1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: 2.0 * center,
            f: 0.0,
        }
    }

    /// The reflection that swaps top and bottom about the line `y = center`.
    pub fn mirror_y(center: f64) -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: -1.0,
            e: 0.0,
            f: 2.0 * center,
        }
    }

    /// The turn by `degrees` about `center`, counter-clockwise as page space
    /// is drawn, with its y axis up.
    ///
    /// Quarter turns are exact: the cosine of 90 degrees comes out of the
    /// library as 6e-17, which would leave an upright picture leaning by it.
    pub fn rotation(degrees: f64, center: (f64, f64)) -> Self {
        let turn = degrees.rem_euclid(360.0);
        let quarters = turn / 90.0;
        let (sin, cos) = if quarters.fract() == 0.0 {
            [(0.0, 1.0), (1.0, 0.0), (0.0, -1.0), (-1.0, 0.0)][quarters as usize % 4]
        } else {
            turn.to_radians().sin_cos()
        };
        let (x, y) = center;
        Self {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            e: x - cos * x + sin * y,
            f: y - sin * x - cos * y,
        }
    }

    /// Whether every box comes out as a box: what goes through covers exactly
    /// what its box covers after it. So it is for a mirror or a quarter turn,
    /// and not for any other turn.
    pub fn keeps_boxes(self) -> bool {
        (self.b == 0.0 && self.c == 0.0) || (self.a == 0.0 && self.d == 0.0)
    }

    /// Whether every number is finite and the plane is not collapsed onto a
    /// line or a point: what an item can be drawn through, and taken back
    /// from.
    pub fn is_invertible(self) -> bool {
        let Self { a, b, c, d, e, f } = self;
        let determinant = a * d - b * c;
        [a, b, c, d, e, f, determinant]
            .iter()
            .all(|value| value.is_finite())
            && determinant.abs() >= 1e-12
    }
}

/// How much of a picture is hidden on each of its own sides, as fractions of
/// its whole width and height ([`crate::Command::CropImage`]).
///
/// The sides are the picture's, not the page's: `top` is the top row of its
/// samples, wherever a turn or a mirror has put that on the page.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ImageCrop {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl ImageCrop {
    /// The whole picture shows.
    pub const NONE: Self = Self {
        left: 0.0,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
    };

    /// The least of a side that has to stay in sight: one hundredth. Less
    /// could hardly be found again to give the rest back. A fraction and not
    /// a length, so that what is good stays good at any size.
    pub const MIN_VISIBLE: f64 = 0.01;

    pub fn is_none(self) -> bool {
        self == Self::NONE
    }

    /// Whether every side hides a finite part of the picture, none of them
    /// less than nothing, and enough is left to see.
    pub fn is_valid(self) -> bool {
        let sides = [self.left, self.top, self.right, self.bottom];
        // Room for the last bit of a sum such as 0.1 + 0.89.
        let least = Self::MIN_VISIBLE - 1e-9;
        sides.iter().all(|side| side.is_finite() && *side >= 0.0)
            && 1.0 - self.left - self.right >= least
            && 1.0 - self.top - self.bottom >= least
    }

    /// What is left of the picture, in the unit square PDF paints it into,
    /// whose y axis points up.
    pub fn visible(self) -> Rect {
        Rect {
            x: self.left,
            y: self.bottom,
            width: 1.0 - self.left - self.right,
            height: 1.0 - self.top - self.bottom,
        }
    }
}

/// An item [`crate::Command::TransformContent`] can take through a matrix.
///
/// Text is not one yet: a run's font size, spacing and line are part of how
/// it is edited again, and none of them survives an arbitrary matrix. Not
/// `#[non_exhaustive]`, for [`ImageSource`]'s reason: whoever adds a kind
/// needs the compiler to name every place that has to handle it.
#[derive(Debug, Clone, PartialEq)]
pub enum TransformItem {
    Image(ImageItem),
    Path(PathItem),
}

impl TransformItem {
    pub fn page(&self) -> PageId {
        match self {
            TransformItem::Image(item) => item.page,
            TransformItem::Path(item) => item.page,
        }
    }
}

/// Which edge of a line of text stays where it is when its size changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineAnchor {
    #[default]
    Left,
    Center,
    Right,
}

/// Where the lines of a paragraph go in the box they share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineAlign {
    /// To this edge of it, with the spaces between words as they are but for
    /// what justifying the lines made of them.
    To(LineAnchor),
    /// From the left edge to the right one, all but the last line, by wider
    /// spaces between the words. The last stays at the left.
    Justified,
}

impl From<LineAnchor> for LineAlign {
    fn from(edge: LineAnchor) -> Self {
        Self::To(edge)
    }
}

/// Where [`crate::Command::SetTextStyle`] puts the lines of a paragraph. What
/// is `None` stays as it is.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Arrange {
    /// Where in the paragraph's own box every line goes.
    pub align: Option<LineAlign>,
    /// From one baseline to the next, in points of the page. The first line
    /// stays where it is.
    pub leading: Option<f64>,
}

/// A text as [`crate::Command::SetTextStyle`] takes it: its lines from the
/// top, each with its runs left to right. A run on its own is one line of one.
///
/// The lines are there for the size and the letter spacing: the runs of a
/// line follow one another, so one that grows pushes the rest, and the space between lines grows with
/// the letters. The colour needs none of it.
#[derive(Debug, Clone, PartialEq)]
pub struct StyledText {
    pub lines: Vec<Vec<TextRun>>,
    /// The edge its lines have in common now.
    pub anchor: LineAnchor,
}

impl StyledText {
    pub fn single(run: TextRun) -> Self {
        Self {
            lines: vec![vec![run]],
            anchor: LineAnchor::Left,
        }
    }

    pub fn runs(&self) -> impl Iterator<Item = &TextRun> {
        self.lines.iter().flatten()
    }
}

/// The parsed content of a single page: what a shell needs to hit-test and
/// edit, and nothing more.
///
/// A read-only snapshot with public fields, unlike [`crate::AnnotationSet`]:
/// nothing mutates a `PageContent` in place. Edits are recorded as
/// [`crate::Command`] values and applied to the file at save time by
/// `pdf-edit`; the shell obtains the new state by re-reading the page after
/// the save (batch decision 6).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageContent {
    pub text_runs: Vec<TextRun>,
    pub images: Vec<ImageItem>,
    /// Vector paths, in paint order. Numbered on their own, like images.
    pub paths: Vec<PathItem>,
}

impl PageContent {
    /// The text run carrying `id`, if this page has one. Backed by a linear
    /// scan, matching `AnnotationSet`: per-page item counts are small and
    /// parse order must be preserved, since it is paint order.
    pub fn text_run(&self, id: ContentItemId) -> Option<&TextRun> {
        self.text_runs.iter().find(|run| run.id == id)
    }

    /// The image carrying `id`, if this page has one.
    pub fn image(&self, id: ContentItemId) -> Option<&ImageItem> {
        self.images.iter().find(|image| image.id == id)
    }

    /// The path carrying `id`, if this page has one.
    pub fn path(&self, id: ContentItemId) -> Option<&PathItem> {
        self.paths.iter().find(|path| path.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64) -> Rect {
        Rect {
            x,
            y,
            width: 100.0,
            height: 12.0,
        }
    }

    #[test]
    fn a_mirror_is_invertible_and_a_collapsed_or_unbounded_matrix_is_not() {
        let mirror = Affine::mirror_x(50.0);
        assert!(mirror.is_invertible());
        assert!(Affine::mirror_y(50.0).is_invertible());
        assert!(!Affine { a: 0.0, ..mirror }.is_invertible());
        for bad in [f64::NAN, f64::INFINITY] {
            assert!(!Affine { a: bad, ..mirror }.is_invertible());
            assert!(!Affine { e: bad, ..mirror }.is_invertible());
        }
    }

    #[test]
    fn a_rotation_turns_about_its_center_and_quarters_are_exact() {
        let about = (50.0, 20.0);
        let at =
            |by: Affine, x: f64, y: f64| (by.a * x + by.c * y + by.e, by.b * x + by.d * y + by.f);
        // Counter-clockwise: what is right of the center goes above it.
        for (degrees, lands) in [
            (0.0, (60.0, 20.0)),
            (90.0, (50.0, 30.0)),
            (180.0, (40.0, 20.0)),
            (-90.0, (50.0, 10.0)),
            (270.0, (50.0, 10.0)),
            (450.0, (50.0, 30.0)),
            (-360.0, (60.0, 20.0)),
        ] {
            let by = Affine::rotation(degrees, about);
            assert_eq!(at(by, 60.0, 20.0), lands, "{degrees}");
            assert!(by.keeps_boxes() && by.is_invertible(), "{degrees}");
        }
        let by = Affine::rotation(30.0, about);
        let (x, y) = at(by, 60.0, 20.0);
        assert!((x - (50.0 + 75f64.sqrt())).abs() < 1e-12 && (y - 25.0).abs() < 1e-12);
        assert!(!by.keeps_boxes());
        assert!(Affine::mirror_x(3.0).keeps_boxes());
        assert!(!Affine::rotation(f64::NAN, about).is_invertible());
    }

    fn sample_text_run(id: u64) -> TextRun {
        TextRun {
            id: ContentItemId(id),
            page: PageId(0),
            bbox: rect(72.0, 700.0),
            resource_font_name: "F1".to_string(),
            font_kind: FontKind::Standard14,
            text: "Hello".to_string(),
        }
    }

    fn sample_image(id: u64) -> ImageItem {
        ImageItem {
            id: ContentItemId(id),
            page: PageId(0),
            bbox: rect(72.0, 400.0),
            source: ImageSource::Resource("Im1".to_string()),
        }
    }

    #[test]
    fn a_freshly_parsed_page_with_no_content_is_empty() {
        let content = PageContent::default();

        assert!(content.text_runs.is_empty());
        assert!(content.images.is_empty());
    }

    #[test]
    fn text_run_lookup_by_id_finds_the_run() {
        let content = PageContent {
            text_runs: vec![sample_text_run(1), sample_text_run(2)],
            images: Vec::new(),
            paths: Vec::new(),
        };

        let found = content
            .text_run(ContentItemId(2))
            .expect("id 2 was parsed on this page");
        assert_eq!(found.id, ContentItemId(2));
        assert!(content.text_run(ContentItemId(99)).is_none());
    }

    #[test]
    fn image_lookup_by_id_finds_the_image() {
        let content = PageContent {
            text_runs: Vec::new(),
            images: vec![sample_image(5)],
            paths: Vec::new(),
        };

        let found = content
            .image(ContentItemId(5))
            .expect("id 5 was parsed on this page");
        assert_eq!(found.resource_xobject_name(), Some("Im1"));
        assert!(content.image(ContentItemId(6)).is_none());
    }

    /// Ids are only unique within the page they were parsed from, so a text
    /// run and an image may legitimately share one. The two lookups must not
    /// be able to return each other's item.
    #[test]
    fn a_text_run_and_an_image_may_share_an_id_without_colliding() {
        let content = PageContent {
            text_runs: vec![sample_text_run(1)],
            images: vec![sample_image(1)],
            paths: Vec::new(),
        };

        assert_eq!(
            content.text_run(ContentItemId(1)).map(|run| &run.text),
            Some(&"Hello".to_string())
        );
        assert_eq!(
            content
                .image(ContentItemId(1))
                .and_then(|image| image.resource_xobject_name()),
            Some("Im1")
        );
    }

    /// Decision 3: whether a run can be edited depends on the replacement
    /// text, so `FontKind` is descriptive metadata, not an `editable` flag —
    /// the check lives in `pdf-edit`'s encoder. What the model must carry is
    /// enough information for that encoder to reject composite fonts.
    #[test]
    fn font_kind_distinguishes_the_composite_case_that_requires_substitution() {
        let mut run = sample_text_run(1);
        run.font_kind = FontKind::EmbeddedComposite;

        assert_ne!(run.font_kind, FontKind::EmbeddedSimple);
        assert_ne!(run.font_kind, FontKind::Standard14);
    }
}

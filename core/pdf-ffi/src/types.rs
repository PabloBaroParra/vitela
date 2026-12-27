//! FFI-facing data types (T-040): UniFFI `Record`/`Enum` shapes for the
//! command surface, plus their conversions to/from the real
//! `pdf_document`/`pdf_render`/`pdf_save` types. Kept as thin, explicit
//! mapping structs/enums rather than re-exporting the core crates' own types
//! directly — those crates are not UniFFI-aware (by design, per each
//! crate's "never depends on uniffi" boundary), and a stable FFI shape must
//! not break every time an internal core type gains a field.

use pdf_document::{
    ContentItemId, DocumentInfo, FontKind, ImageItem, ImageSource, Orientation, PageContent,
    PageId, PageSize, PathItem, PathPaint, PdfDate, PdfDateOffset, Rect, TextRun,
};

use crate::annotation_style::FfiAnnotationStyle;
use crate::form::{FfiFieldValue, FfiRadioOption, FfiTextStyle};
use crate::placement::FfiPageRotation;
use crate::text_style::FfiTextRunLook;

/// Mirrors `pdf_document::PageSize`.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum FfiPageSize {
    A4,
    Letter,
    Custom { width_pt: f64, height_pt: f64 },
}

impl From<FfiPageSize> for PageSize {
    fn from(size: FfiPageSize) -> Self {
        match size {
            FfiPageSize::A4 => PageSize::A4,
            FfiPageSize::Letter => PageSize::Letter,
            FfiPageSize::Custom {
                width_pt,
                height_pt,
            } => PageSize::Custom {
                width_pt,
                height_pt,
            },
        }
    }
}

/// Mirrors `pdf_document::Orientation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiOrientation {
    Portrait,
    Landscape,
}

impl From<FfiOrientation> for Orientation {
    fn from(orientation: FfiOrientation) -> Self {
        match orientation {
            FfiOrientation::Portrait => Orientation::Portrait,
            FfiOrientation::Landscape => Orientation::Landscape,
        }
    }
}

/// Mirrors `pdf_document::Rect` (page-space rectangle, points, origin
/// bottom-left) — distinct from `pdf_render::Rect` (a render-time clip
/// region in the same units but a different field shape); this FFI type
/// only ever crosses at the `pdf_document`/`pdf_annotate` annotation-rect
/// meaning.
/// One page's layout size in PDF points (`/Rotate`-aware — 90/270 swap the
/// axes), read from the same bytes `render_page` draws so viewers can size
/// placeholders that match the rendered output.
///
/// `rotation` is the turn that size already includes. The two travel
/// together because neither is usable alone: a shell that knows only the
/// size cannot tell an upright landscape page from a portrait one turned on
/// its side, and those need different overlay transforms (see
/// [`crate::placement`]).
///
/// `origin_x_pt`/`origin_y_pt` are the lower-left corner of the drawn box in
/// page space, which no turn moves. Content rects are measured in page space,
/// and a file may start its pages anywhere in it: a shell that takes them as
/// measured from the page's corner is off by exactly this much.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct FfiPageDimensions {
    pub width_pt: f64,
    pub height_pt: f64,
    pub rotation: FfiPageRotation,
    pub origin_x_pt: f64,
    pub origin_y_pt: f64,
}

impl From<pdf_manip::CurrentPageDimensions> for FfiPageDimensions {
    fn from(dimensions: pdf_manip::CurrentPageDimensions) -> Self {
        Self {
            width_pt: dimensions.width_pt,
            height_pt: dimensions.height_pt,
            rotation: dimensions.rotation.into(),
            origin_x_pt: dimensions.origin_x_pt,
            origin_y_pt: dimensions.origin_y_pt,
        }
    }
}

/// A page-space rectangle in PDF points with a bottom-left origin, suitable
/// for mapping directly onto a rendered page.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct FfiTextRect {
    pub x_pt: f64,
    pub y_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
}

impl From<pdf_render::TextRect> for FfiTextRect {
    fn from(rect: pdf_render::TextRect) -> Self {
        Self {
            x_pt: f64::from(rect.x_pt),
            y_pt: f64::from(rect.y_pt),
            width_pt: f64::from(rect.width_pt),
            height_pt: f64::from(rect.height_pt),
        }
    }
}

/// Extracted text from one font run, with one PDF-space rectangle per Unicode
/// scalar in `text`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiTextRun {
    pub text: String,
    pub character_bounds: Vec<FfiTextRect>,
}

impl From<pdf_render::TextRun> for FfiTextRun {
    fn from(run: pdf_render::TextRun) -> Self {
        Self {
            text: run.text,
            character_bounds: run.character_bounds.into_iter().map(Into::into).collect(),
        }
    }
}

/// One match with its 0-indexed page and one PDF-space rectangle per matched
/// character of the page, line breaks excepted. `text` is the query, whose
/// spacing may differ from the page's. Empty queries return no matches.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiSearchResult {
    pub page_index: u32,
    pub text: String,
    pub character_bounds: Vec<FfiTextRect>,
}

impl From<pdf_render::TextMatch> for FfiSearchResult {
    fn from(found: pdf_render::TextMatch) -> Self {
        Self {
            page_index: found.page_index,
            text: found.text,
            character_bounds: found.character_bounds.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct FfiRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl From<FfiRect> for Rect {
    fn from(rect: FfiRect) -> Self {
        Rect {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }
    }
}

impl From<Rect> for FfiRect {
    fn from(rect: Rect) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }
    }
}

/// Mirrors `pdf_document::Color`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct FfiColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl From<FfiColor> for pdf_document::Color {
    fn from(color: FfiColor) -> Self {
        pdf_document::Color {
            r: color.r,
            g: color.g,
            b: color.b,
        }
    }
}

impl From<pdf_document::Color> for FfiColor {
    fn from(color: pdf_document::Color) -> Self {
        Self {
            r: color.r,
            g: color.g,
            b: color.b,
        }
    }
}

/// A single point of an ink/freehand stroke (mirrors the `(f64, f64)` tuple
/// `pdf_document::AnnotationKind::Ink` stores — UniFFI records need named
/// fields, tuples don't cross the boundary directly).
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct FfiPoint {
    pub x: f64,
    pub y: f64,
}

/// A persisted annotation exposed to shells for hit testing and local preview.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiAnnotation {
    pub id: u64,
    pub page: u32,
    pub kind: FfiAnnotationKind,
    /// `None` for a kind drawn in no style of its own: notes, stamps, text
    /// boxes.
    pub style: Option<FfiAnnotationStyle>,
}

/// The editable annotation shapes supported by the cross-platform shell API.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum FfiAnnotationKind {
    Highlight {
        rect: FfiRect,
        color: FfiColor,
    },
    Underline {
        rect: FfiRect,
        color: FfiColor,
    },
    Strikeout {
        rect: FfiRect,
        color: FfiColor,
    },
    Ink {
        points: Vec<FfiPoint>,
        color: FfiColor,
    },
    Shape {
        rect: FfiRect,
        color: FfiColor,
    },
    TextNote {
        rect: FfiRect,
        contents: String,
    },
    Stamp {
        rect: FfiRect,
    },
    /// A visible text box. `lines` is the core's layout of `contents` in the
    /// box (see [`FfiFreeTextLine`]), carried in the snapshot so a shell
    /// draws from it without a call per frame.
    FreeText {
        rect: FfiRect,
        contents: String,
        font_size_pt: f64,
        lines: Vec<FfiFreeTextLine>,
    },
}

/// One laid-out line of a free-text box, in the box's own frame: origin at
/// its top-left corner, y growing downwards, in points. Shells place it
/// with the same upright-frame transform they use for stamps, so rotation
/// is handled once, by the page placement.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiFreeTextLine {
    pub text: String,
    /// Left edge of the line.
    pub x_pt: f64,
    /// Distance from the box's top edge down to this line's baseline.
    pub baseline_from_top_pt: f64,
}

/// The core's layout of a free-text box: what the saved file will paint, and
/// therefore what every shell must draw while editing.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiFreeTextLayout {
    pub font_size_pt: f64,
    pub lines: Vec<FfiFreeTextLine>,
    /// The lines do not all fit in the height. They are all returned; draw
    /// them clipped to the box.
    pub overflow: bool,
}

/// Mirrors `pdf_render::RenderOptions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Record)]
pub struct FfiRenderOptions {
    pub invert_content_colors: bool,
    /// Leaves out the annotations the page carries. Form fields stay, and so
    /// do the session's own annotations: the shell draws those, or not.
    #[uniffi(default = false)]
    pub hide_annotations: bool,
}

/// A bounded page tile in the output pixel coordinate space at the requested DPI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct FfiRenderTile {
    pub left_px: u32,
    pub top_px: u32,
    pub width_px: u32,
    pub height_px: u32,
}

impl From<FfiRenderTile> for pdf_render::Tile {
    fn from(tile: FfiRenderTile) -> Self {
        Self {
            left: tile.left_px,
            top: tile.top_px,
            width: tile.width_px,
            height: tile.height_px,
        }
    }
}

impl From<FfiRenderOptions> for pdf_render::RenderOptions {
    fn from(options: FfiRenderOptions) -> Self {
        pdf_render::RenderOptions::new()
            .with_invert_content_colors(options.invert_content_colors)
            .with_hide_annotations(options.hide_annotations)
    }
}

/// Mirrors `pdf_save::SaveIntent`: the caller's declared intent for how
/// `save`/`save_to_bytes`/`save_to_path` should treat an existing
/// `SecurityContext` (spec "Encrypted Document Save Behavior"). Choosing
/// `StripProtection` from a shell UI is exactly the "explicit, user-consented
/// removal of protection" the spec requires — see `document::save_to_bytes`,
/// which records the audit-log consent event when this variant is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Enum)]
pub enum FfiSaveIntent {
    #[default]
    Default,
    StripProtection,
}

impl From<FfiSaveIntent> for pdf_save::SaveIntent {
    fn from(intent: FfiSaveIntent) -> Self {
        match intent {
            FfiSaveIntent::Default => pdf_save::SaveIntent::Default,
            FfiSaveIntent::StripProtection => pdf_save::SaveIntent::StripProtection,
        }
    }
}

/// Whether the shell has told the user that this save will break a signature
/// the file already carries — the FFI shape of
/// `pdf_save::SignatureAcknowledgement`.
///
/// A rewrite cannot preserve a signature, so there is nothing to *offer* the
/// user except the choice. `Unacknowledged` is the default precisely so that
/// a shell which has not built that choice yet fails loudly instead of
/// destroying a signature quietly.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, uniffi::Enum)]
pub enum FfiSignatureAcknowledgement {
    #[default]
    Unacknowledged,
    ProceedAndInvalidate,
}

impl From<FfiSignatureAcknowledgement> for pdf_save::SignatureAcknowledgement {
    fn from(acknowledgement: FfiSignatureAcknowledgement) -> Self {
        match acknowledgement {
            FfiSignatureAcknowledgement::Unacknowledged => {
                pdf_save::SignatureAcknowledgement::Unacknowledged
            }
            FfiSignatureAcknowledgement::ProceedAndInvalidate => {
                pdf_save::SignatureAcknowledgement::ProceedAndInvalidate
            }
        }
    }
}

/// Mirrors `pdf_document::FontKind` (T-158): which font machinery a page
/// content text run's active font uses, which decides whether replacement
/// text can be encoded at all (Batch 21 decision 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiFontKind {
    Standard14,
    EmbeddedSimple,
    EmbeddedComposite,
}

impl From<FontKind> for FfiFontKind {
    fn from(kind: FontKind) -> Self {
        match kind {
            FontKind::Standard14 => FfiFontKind::Standard14,
            FontKind::EmbeddedSimple => FfiFontKind::EmbeddedSimple,
            FontKind::EmbeddedComposite => FfiFontKind::EmbeddedComposite,
            // `FontKind` is `#[non_exhaustive]` from this crate's
            // perspective; a future variant is conservatively treated as
            // not editable rather than failing to compile.
            _ => FfiFontKind::EmbeddedComposite,
        }
    }
}

impl From<FfiFontKind> for FontKind {
    fn from(kind: FfiFontKind) -> Self {
        match kind {
            FfiFontKind::Standard14 => FontKind::Standard14,
            FfiFontKind::EmbeddedSimple => FontKind::EmbeddedSimple,
            FfiFontKind::EmbeddedComposite => FontKind::EmbeddedComposite,
        }
    }
}

/// A text run parsed from a page's content stream (T-158) — distinct from
/// [`FfiTextRun`], which is pdfium's *extracted* text used for search/copy.
/// This one is `pdf-edit`'s model of an editable `Tj`/`TJ` operator, keyed by
/// [`ContentItemId`] rather than a render-side index.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiContentTextRun {
    pub id: u64,
    pub page: u32,
    pub bbox: FfiRect,
    pub resource_font_name: String,
    pub font_kind: FfiFontKind,
    pub text: String,
}

impl From<TextRun> for FfiContentTextRun {
    fn from(run: TextRun) -> Self {
        Self {
            id: run.id.0,
            page: run.page.0,
            bbox: run.bbox.into(),
            resource_font_name: run.resource_font_name,
            font_kind: run.font_kind.into(),
            text: run.text,
        }
    }
}

impl From<FfiContentTextRun> for TextRun {
    fn from(run: FfiContentTextRun) -> Self {
        Self {
            id: ContentItemId(run.id),
            page: PageId(run.page),
            bbox: run.bbox.into(),
            resource_font_name: run.resource_font_name,
            font_kind: run.font_kind.into(),
            text: run.text,
        }
    }
}

/// An image parsed from a page's content stream (T-158). Bytes are
/// deliberately absent, matching `pdf_document::ImageItem` — only
/// `Command::ReplaceImageSource`/`InsertImage` carry them, explicitly.
///
/// `pdf_document::ImageSource` arrives here as an **optional name**: absent
/// means the image is inline, its samples sitting in the content stream with
/// no resource to name. The two carry exactly the same information — the
/// format has two ways to paint an image and no more — and a nullable string
/// is what every binding this crate generates already speaks, where an enum
/// with a payload becomes a class hierarchy in three languages for one bit.
/// The round trip below is lossless in both directions, which is the
/// property that matters.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiContentImageItem {
    pub id: u64,
    pub page: u32,
    pub bbox: FfiRect,
    pub resource_xobject_name: Option<String>,
}

impl From<ImageItem> for FfiContentImageItem {
    fn from(item: ImageItem) -> Self {
        Self {
            id: item.id.0,
            page: item.page.0,
            bbox: item.bbox.into(),
            resource_xobject_name: match item.source {
                ImageSource::Resource(name) => Some(name),
                ImageSource::Inline => None,
            },
        }
    }
}

impl From<FfiContentImageItem> for ImageItem {
    fn from(item: FfiContentImageItem) -> Self {
        Self {
            id: ContentItemId(item.id),
            page: PageId(item.page),
            bbox: item.bbox.into(),
            source: match item.resource_xobject_name {
                Some(name) => ImageSource::Resource(name),
                None => ImageSource::Inline,
            },
        }
    }
}

/// How a path is painted — mirrors `pdf_document::PathPaint`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiPathPaint {
    Stroke,
    Fill,
    FillAndStroke,
}

impl From<PathPaint> for FfiPathPaint {
    fn from(paint: PathPaint) -> Self {
        match paint {
            PathPaint::Stroke => Self::Stroke,
            PathPaint::Fill => Self::Fill,
            PathPaint::FillAndStroke => Self::FillAndStroke,
        }
    }
}

impl From<FfiPathPaint> for PathPaint {
    fn from(paint: FfiPathPaint) -> Self {
        match paint {
            FfiPathPaint::Stroke => Self::Stroke,
            FfiPathPaint::Fill => Self::Fill,
            FfiPathPaint::FillAndStroke => Self::FillAndStroke,
        }
    }
}

/// A vector path parsed from a page's content stream (B25 T-206) — a table
/// border, a rule, a shaded box. Read with `DocumentHandle::read_page_paths`,
/// not as part of [`FfiPageContent`], so a shell that does not offer path
/// editing yet keeps the record shape it was generated against.
///
/// `bbox` covers the geometry only, not the stroke: a hairline rule has a
/// height of zero and a shell pads it to hit-test.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiContentPathItem {
    pub id: u64,
    pub page: u32,
    pub bbox: FfiRect,
    pub paint: FfiPathPaint,
}

/// Text runs that read as one piece of text — a line in one font, no more
/// than a space apart (B25 T-207), or lines stacked into a paragraph. A
/// shell selects, moves, deletes and retypes it as a unit through
/// `move_text_block`, `remove_text_block` and `retype_text_block`, each one
/// undo step.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiTextBlock {
    /// The member runs, line by line from the top and each line left to
    /// right, exactly as `read_page_content` reads them — every run of the
    /// page is in exactly one block.
    pub runs: Vec<FfiContentTextRun>,
    /// The union of the runs' boxes.
    pub bbox: FfiRect,
    /// The lines' text joined with `'\n'`; each line's runs joined left to
    /// right, with a space put back where the file left a word gap out of
    /// the text. A one-line block has no `'\n'`.
    pub text: String,
    /// The block's lines, top to bottom — one for a block that is not a
    /// paragraph.
    pub lines: Vec<FfiTextLine>,
    /// The mean baseline-to-baseline distance in points; `None` for one line.
    pub leading: Option<f64>,
    /// The edge a paragraph's lines share; `Left` for one line.
    pub alignment: FfiTextAlignment,
}

/// One line of an [`FfiTextBlock`].
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiTextLine {
    /// The member runs, left to right.
    pub runs: Vec<FfiContentTextRun>,
    /// The union of the runs' boxes.
    pub bbox: FfiRect,
    /// The line's baseline in page space, points.
    pub baseline: f64,
    /// The runs' text joined left to right.
    pub text: String,
}

/// Which edge of a paragraph's lines lines up — where a retype puts each
/// new line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiTextAlignment {
    Left,
    Center,
    Right,
}

impl From<pdf_edit::Alignment> for FfiTextAlignment {
    fn from(alignment: pdf_edit::Alignment) -> Self {
        match alignment {
            pdf_edit::Alignment::Left => Self::Left,
            pdf_edit::Alignment::Center => Self::Center,
            pdf_edit::Alignment::Right => Self::Right,
        }
    }
}

impl From<PathItem> for FfiContentPathItem {
    fn from(item: PathItem) -> Self {
        Self {
            id: item.id.0,
            page: item.page.0,
            bbox: item.bbox.into(),
            paint: item.paint.into(),
        }
    }
}

impl From<FfiContentPathItem> for PathItem {
    fn from(item: FfiContentPathItem) -> Self {
        Self {
            id: ContentItemId(item.id),
            page: PageId(item.page),
            bbox: item.bbox.into(),
            paint: item.paint.into(),
        }
    }
}

/// The parsed content of one page — the FFI shape of
/// `pdf_document::PageContent`, returned by
/// `DocumentHandle::read_page_content` (T-158). Ids are only valid against
/// the exact bytes they were parsed from; re-read after a save before
/// building a second content edit for the same page (Batch 21 decision 6).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiPageContent {
    pub text_runs: Vec<FfiContentTextRun>,
    pub images: Vec<FfiContentImageItem>,
}

impl From<PageContent> for FfiPageContent {
    fn from(content: PageContent) -> Self {
        Self {
            text_runs: content.text_runs.into_iter().map(Into::into).collect(),
            images: content.images.into_iter().map(Into::into).collect(),
        }
    }
}

/// Mirrors `pdf_document::PdfDateOffset` (T-173, Batch 22): the relationship
/// of a [`FfiPdfDate`]'s local time to UT.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiPdfDateOffset {
    Utc,
    Plus { hours: u8, minutes: u8 },
    Minus { hours: u8, minutes: u8 },
}

impl From<PdfDateOffset> for FfiPdfDateOffset {
    fn from(offset: PdfDateOffset) -> Self {
        match offset {
            PdfDateOffset::Utc => FfiPdfDateOffset::Utc,
            PdfDateOffset::Plus { hours, minutes } => FfiPdfDateOffset::Plus { hours, minutes },
            PdfDateOffset::Minus { hours, minutes } => FfiPdfDateOffset::Minus { hours, minutes },
        }
    }
}

impl From<FfiPdfDateOffset> for PdfDateOffset {
    fn from(offset: FfiPdfDateOffset) -> Self {
        match offset {
            FfiPdfDateOffset::Utc => PdfDateOffset::Utc,
            FfiPdfDateOffset::Plus { hours, minutes } => PdfDateOffset::Plus { hours, minutes },
            FfiPdfDateOffset::Minus { hours, minutes } => PdfDateOffset::Minus { hours, minutes },
        }
    }
}

/// Mirrors `pdf_document::PdfDate` (T-173, Batch 22) — a parsed
/// `/CreationDate`/`/ModDate` value, not a raw PDF date string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct FfiPdfDate {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub offset: FfiPdfDateOffset,
}

impl From<PdfDate> for FfiPdfDate {
    fn from(date: PdfDate) -> Self {
        Self {
            year: date.year,
            month: date.month,
            day: date.day,
            hour: date.hour,
            minute: date.minute,
            second: date.second,
            offset: date.offset.into(),
        }
    }
}

impl From<FfiPdfDate> for PdfDate {
    fn from(date: FfiPdfDate) -> Self {
        Self {
            year: date.year,
            month: date.month,
            day: date.day,
            hour: date.hour,
            minute: date.minute,
            second: date.second,
            offset: date.offset.into(),
        }
    }
}

/// Mirrors `pdf_document::DocumentInfo` (T-167/T-173, Batch 22) — the
/// `/Info` dict's seven standard text keys plus its two dates. `None` means
/// the key is absent from `/Info`, never "present with an empty string"
/// (batch decision 3) — a shell that clears a field must send `None`, not
/// `Some(String::new())`, unless it deliberately wants that distinct state.
#[derive(Debug, Clone, PartialEq, Eq, Default, uniffi::Record)]
pub struct FfiDocumentInfo {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    pub creator: Option<String>,
    pub producer: Option<String>,
    pub creation_date: Option<FfiPdfDate>,
    pub mod_date: Option<FfiPdfDate>,
}

impl From<DocumentInfo> for FfiDocumentInfo {
    fn from(info: DocumentInfo) -> Self {
        Self {
            title: info.title,
            author: info.author,
            subject: info.subject,
            keywords: info.keywords,
            creator: info.creator,
            producer: info.producer,
            creation_date: info.creation_date.map(Into::into),
            mod_date: info.mod_date.map(Into::into),
        }
    }
}

impl From<FfiDocumentInfo> for DocumentInfo {
    fn from(info: FfiDocumentInfo) -> Self {
        Self {
            title: info.title,
            author: info.author,
            subject: info.subject,
            keywords: info.keywords,
            creator: info.creator,
            producer: info.producer,
            creation_date: info.creation_date.map(Into::into),
            mod_date: info.mod_date.map(Into::into),
        }
    }
}

/// Mirrors `pdf_document::Watermark` — the text, look and pages of one
/// "Add watermark" action — except that `pages` are **positions**, like
/// every other `page` crossing this boundary. They are resolved to the pages
/// sitting there when the command is recorded, so the stamp stays on those
/// pages through a later reorder.
///
/// Start from [`crate::default_watermark`] so every shell's first stamp has
/// the same look; the text is painted in Helvetica and must fit WinAnsi.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiWatermark {
    pub pages: Vec<u32>,
    pub text: String,
    /// In points.
    pub font_size: f64,
    pub color: FfiColor,
    /// Fill opacity, `0.0` exclusive to `1.0` inclusive.
    pub opacity: f64,
    /// Counter-clockwise, as the reader sees the page.
    pub rotation_degrees: f64,
    pub layer: FfiWatermarkLayer,
}

/// Mirrors `pdf_document::Watermark` with a picture for its mark — the
/// "Add watermark" tool's image half. `pages` are positions, exactly as in
/// [`FfiWatermark`].
///
/// Start from [`crate::default_image_watermark`]: a picture's first look
/// (upright, half the page, behind the content) is not a text stamp's.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiImageWatermark {
    pub pages: Vec<u32>,
    /// The encoded picture, PNG or JPEG, as the user picked it.
    pub image: Vec<u8>,
    /// How much of the page the picture may cover, `0.0` exclusive to `1.0`
    /// inclusive; fitted with its aspect kept, so `1.0` touches two edges.
    pub scale: f64,
    /// Fill opacity, `0.0` exclusive to `1.0` inclusive.
    pub opacity: f64,
    /// Counter-clockwise, as the reader sees the page.
    pub rotation_degrees: f64,
    pub layer: FfiWatermarkLayer,
}

/// Mirrors `pdf_document::WatermarkLayer`: whether a stamp is painted over
/// the page's content or behind it. Behind does not show on a scanned page,
/// whose content is one opaque picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiWatermarkLayer {
    OverContent,
    UnderContent,
}

impl From<FfiWatermarkLayer> for pdf_document::WatermarkLayer {
    fn from(layer: FfiWatermarkLayer) -> Self {
        match layer {
            FfiWatermarkLayer::OverContent => Self::OverContent,
            FfiWatermarkLayer::UnderContent => Self::UnderContent,
        }
    }
}

impl From<pdf_document::WatermarkLayer> for FfiWatermarkLayer {
    fn from(layer: pdf_document::WatermarkLayer) -> Self {
        match layer {
            pdf_document::WatermarkLayer::OverContent => Self::OverContent,
            pdf_document::WatermarkLayer::UnderContent => Self::UnderContent,
        }
    }
}

/// The FFI-facing shape of `pdf_document::Command` (T-040's `apply_edit`
/// surface). One variant per real `Command`/annotation-kind combination
/// this workspace supports as of Batch 7 — `move`/`resize`/`restyle` are
/// deliberately absent (documented Batch 5 gap: not yet `EditLog` commands,
/// see `pdf-annotate::ops` module docs).
///
/// Every `page`/`index` here is a **position** in the document's current
/// page order, never a `PageId`: the boundary resolves it to the page that
/// sits there when the command is built (`DocumentState::page_id`).
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum FfiEditCommand {
    RotatePage {
        page: u32,
        delta_degrees: i32,
    },
    InsertBlankPage {
        index: u32,
        size: FfiPageSize,
        orientation: FfiOrientation,
    },
    RemovePage {
        index: u32,
    },
    /// Moves `count` contiguous pages starting at position `from` so that
    /// the first of them ends up at position `to`, keeping their internal
    /// order — `pdf_document::Command::MovePages`, one undoable step. `to`
    /// is where the block starts *after* the move, so undo is the same
    /// command with `from` and `to` swapped.
    MovePages {
        from: u32,
        count: u32,
        to: u32,
    },
    /// Removes the `count` contiguous pages starting at position `index` —
    /// one Documents-view block — as one undoable step that also takes the
    /// annotations and form fields anchored to them, so undo puts all of it
    /// back.
    RemovePages {
        index: u32,
        count: u32,
    },
    /// Turns each of the `count` contiguous pages starting at position
    /// `from` by `delta_degrees`, as one undoable step. The positions are
    /// resolved to the pages that sit there now, so the step undoes the same
    /// pages even after a later reorder.
    RotatePages {
        from: u32,
        count: u32,
        delta_degrees: i32,
    },
    AddHighlight {
        page: u32,
        rect: FfiRect,
        color: FfiColor,
    },
    AddUnderline {
        page: u32,
        rect: FfiRect,
        color: FfiColor,
    },
    AddStrikeout {
        page: u32,
        rect: FfiRect,
        color: FfiColor,
    },
    AddShape {
        page: u32,
        rect: FfiRect,
        color: FfiColor,
    },
    AddInk {
        page: u32,
        points: Vec<FfiPoint>,
        color: FfiColor,
    },
    /// `AddShape` in a style chosen beforehand, as one undo step.
    AddStyledShape {
        page: u32,
        rect: FfiRect,
        color: FfiColor,
        style: FfiAnnotationStyle,
    },
    /// `AddInk` in a style chosen beforehand, as one undo step.
    AddStyledInk {
        page: u32,
        points: Vec<FfiPoint>,
        color: FfiColor,
        style: FfiAnnotationStyle,
    },
    AddTextNote {
        page: u32,
        rect: FfiRect,
        contents: String,
    },
    /// A visible text box at `rect`. Refused for blank text, an unusable
    /// rect, or a character Helvetica (WinAnsi) cannot show
    /// ([`FfiError::EncodingGap`]).
    AddFreeText {
        page: u32,
        rect: FfiRect,
        contents: String,
    },
    /// Retypes a free-text box, under the same rules as `AddFreeText`.
    /// Setting the text it already has is accepted and records nothing.
    SetAnnotationContents {
        annotation_id: u64,
        contents: String,
    },
    RemoveAnnotation {
        annotation_id: u64,
    },
    MoveAnnotation {
        annotation_id: u64,
        dx: f64,
        dy: f64,
    },
    /// Adds a copy of an annotation, moved by `(dx, dy)`.
    DuplicateAnnotation {
        annotation_id: u64,
        dx: f64,
        dy: f64,
    },
    /// Replies to the thread `annotation_id` roots. The reply carries no
    /// author and no date.
    AddCommentReply {
        annotation_id: u64,
        contents: String,
    },
    /// Resolves the thread `annotation_id` roots, or reopens it.
    SetCommentResolved {
        annotation_id: u64,
        resolved: bool,
    },
    /// Retypes a comment: a thread's root or a reply. Its author stays.
    SetCommentText {
        annotation_id: u64,
        contents: String,
    },
    /// Removes every thread these ids root, replies included, as one step.
    /// The locked ones stay; with nothing else named it records no step.
    RemoveCommentThreads {
        annotation_ids: Vec<u64>,
    },
    /// Locks the thread `annotation_id` roots, or unlocks it. A locked
    /// thread refuses every other change.
    SetCommentLocked {
        annotation_id: u64,
        locked: bool,
    },
    ResizeAnnotation {
        annotation_id: u64,
        rect: FfiRect,
    },
    RestyleAnnotation {
        annotation_id: u64,
        color: FfiColor,
    },
    /// Opacity, and the line of a shape or an ink stroke, as one undo step.
    /// The style it already has records nothing.
    SetAnnotationStyle {
        annotation_id: u64,
        style: FfiAnnotationStyle,
    },

    // --- Page content (Batch 21, T-158) --------------------------------
    //
    // Mirror `pdf_document::Command`'s page-content variants. Each item
    // variant carries the item read from `DocumentHandle::read_page_content`
    // — no id is allocated here, unlike annotations, because the item
    // already carries the identity the parser assigned it.
    //
    // `RemoveWatermark` is deliberately absent: it exists in the core only
    // as `AddWatermark`'s inverse (undo pops the stamp from the log), and
    // `pdf-save` refuses to write a recorded one.
    ReplaceTextRunContent {
        item: FfiContentTextRun,
        after: String,
    },
    ReplaceTextRunWithInsertedFont {
        item: FfiContentTextRun,
        after: String,
    },
    InsertTextRun {
        item: FfiContentTextRun,
    },
    RemoveTextRun {
        item: FfiContentTextRun,
    },
    MoveTextRun {
        item: FfiContentTextRun,
        to: FfiRect,
    },
    /// Turns the run's bold, italic, underline or strikethrough on or off:
    /// `from` is how it looked when the toggle was pressed
    /// (`text_run_look`), `to` how it should look. Several runs as one undo
    /// step go through `restyle_text_runs`.
    RestyleTextRun {
        item: FfiContentTextRun,
        from: FfiTextRunLook,
        to: FfiTextRunLook,
    },
    InsertImage {
        item: FfiContentImageItem,
        source: Option<Vec<u8>>,
    },
    RemoveImage {
        item: FfiContentImageItem,
        source: Option<Vec<u8>>,
    },
    MoveImage {
        item: FfiContentImageItem,
        to: FfiRect,
    },
    ResizeImage {
        item: FfiContentImageItem,
        to: FfiRect,
    },
    /// Swaps the image's picture for `after`, an encoded PNG or JPEG file.
    /// Undo puts the original back exactly as the file holds it, whatever
    /// it is encoded as, so nothing about the old picture is sent.
    ReplaceImageSource {
        item: FfiContentImageItem,
        after: Vec<u8>,
    },
    /// Moves a path so its box sits at `to`'s origin; its size is kept.
    MovePath {
        item: FfiContentPathItem,
        to: FfiRect,
    },
    /// Reshapes a path so its box becomes `to`. The coordinates are
    /// rewritten, so the line width does not change.
    ResizePath {
        item: FfiContentPathItem,
        to: FfiRect,
    },
    RemovePath {
        item: FfiContentPathItem,
    },
    /// Stamps the same text on every page `watermark` names, as one undo
    /// step. Refused at record time for text Helvetica cannot show
    /// ([`FfiError::EncodingGap`](crate::FfiError::EncodingGap)), a page
    /// position out of range, or a look or page list the model refuses
    /// (blank text, a repeated page, an opacity nobody could see).
    AddWatermark {
        watermark: FfiWatermark,
    },
    /// Stamps the same picture on every page `watermark` names, as one undo
    /// step and one image object in the file. Refused at record time for
    /// bytes that are not a PNG or JPEG
    /// ([`FfiError::InvalidImage`](crate::FfiError::InvalidImage)), a page
    /// position out of range, or a look or page list the model refuses (no
    /// bytes, a scale outside `(0, 1]`, a repeated page).
    AddImageWatermark {
        watermark: FfiImageWatermark,
    },

    // --- Form fields (Batch 20, T-140) ----------------------------------
    //
    // The four `Add*` variants carry no id and no name: both are allocated
    // by `pdf_form::add_field_command` against the open document, because both have to
    // be unique across fields this session never created (see that module's
    // header). Every other variant names its field by `id` and carries only
    // the attribute it changes — the `from` half of the real
    // `MoveFormField`/`RestyleFormField`/`SetFieldValue`/`RenameFormField`
    // is resolved from the current `FormFieldSet`, the same pattern
    // `RemoveAnnotation` and `SetDocumentInfo` already use here.
    AddTextField {
        page: u32,
        rect: FfiRect,
        style: FfiTextStyle,
        multiline: bool,
        max_len: Option<u32>,
    },
    AddCheckbox {
        page: u32,
        rect: FfiRect,
        style: FfiTextStyle,
    },
    AddRadioGroup {
        page: u32,
        rect: FfiRect,
        style: FfiTextStyle,
        options: Vec<FfiRadioOption>,
    },
    /// Places a group with the core's two default options and shared layout.
    AddDefaultRadioGroup {
        page: u32,
        rect: FfiRect,
        style: FfiTextStyle,
    },
    AddDropdown {
        page: u32,
        rect: FfiRect,
        style: FfiTextStyle,
        options: Vec<String>,
        editable: bool,
    },
    RemoveFormField {
        field_id: u64,
    },
    /// Repositions a field. `MoveFormField` and `ResizeFormField` carry the
    /// same payload and mean different user intents — a drag versus a
    /// handle — exactly as the core commands they translate to do.
    MoveFormField {
        field_id: u64,
        to: FfiRect,
    },
    ResizeFormField {
        field_id: u64,
        to: FfiRect,
    },
    RestyleFormField {
        field_id: u64,
        style: FfiTextStyle,
    },
    /// Sets what the field holds — the fill half of the surface, and the one
    /// field command a document can permit on its own (see
    /// `form::is_structural_form_command`). Validated against the field's
    /// kind before it is recorded.
    SetFieldValue {
        field_id: u64,
        value: FfiFieldValue,
    },
    /// Renames a field's `/T`. Not in T-140's own list, and added anyway:
    /// the core command exists, `pdf_form::rename_field` validates it, and
    /// leaving it out would make this boundary the only place a field can be
    /// created but never named — the GTK4 shell's inspector offers it.
    RenameFormField {
        field_id: u64,
        name: String,
    },

    // --- Document metadata (Batch 22, T-173) ----------------------------
    //
    // `before` is not part of this variant: `DocumentState::build_core_command`
    // resolves it itself, from the last pending `SetDocumentInfo` if one is
    // already queued (decision 5's "last one wins") or from the file's
    // current `/Info` otherwise — a caller only ever states the value it
    // wants next.
    SetDocumentInfo {
        after: FfiDocumentInfo,
    },
}

//! Error type for content-stream parsing, encoding, editing and insertion.

use pdf_document::{ContentItemId, PageId};
use std::fmt;

/// Errors surfaced by this crate.
///
/// `#[non_exhaustive]`, matching `AnnotateError` and `pdf-document`'s
/// `Command`: preserving Type0/CID fonts while editing remains a future
/// capability and will need its own failure modes.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum EditError {
    /// The document has no page with this id.
    PageNotFound(PageId),
    /// The page has no item with this id — most often because the ids came
    /// from a *different* revision of the document. Ids are assigned by the
    /// parser in stream order and are only meaningful against the exact
    /// bytes they were parsed from (see [`crate::parse`]).
    ItemNotFound(ContentItemId),
    /// Several items on the page are indistinguishable from the one the
    /// command targets — same text, font and box, or same XObject painted at
    /// the same place — and the id no longer picks one out. Editing an
    /// arbitrary one of them would be a coin flip on the user's document, so
    /// the edit is refused instead.
    AmbiguousItem { id: ContentItemId, matches: usize },
    /// The content stream could not be tokenized. Carries what was expected
    /// and the byte offset it gave up at.
    MalformedContent { reason: String, offset: usize },
    /// The replacement text contains a character the run's font cannot
    /// represent, so the edit is refused **before** the stream is touched
    /// (batch decision 3). Reported per character rather than as a blanket
    /// "not editable", because that is what a shell needs to tell the user.
    EncodingGap {
        character: char,
        resource_font_name: String,
    },
    /// The run's font is a composite (Type0/CID) font, so it cannot be edited
    /// while preserving that font. Extending a subsetted CID font's glyph
    /// coverage means re-subsetting it; explicit font substitution is the
    /// supported alternative.
    CompositeFontNotEditable { resource_font_name: String },
    /// The caller requested explicit inserted-font substitution for a run
    /// whose font is not composite.
    FontSubstitutionNotApplicable { resource_font_name: String },
    /// The run is painted by an operator whose own side effects a
    /// reposition cannot reproduce, so moving it would change the page
    /// beyond the run being moved.
    ///
    /// Only `"` qualifies today: it sets word and character spacing for
    /// **everything that follows it** before showing its string, and
    /// [`crate::move_text_run`] rewrites the operation into a plain `Tj`
    /// preceded by a `Tm`, which would silently drop those two state
    /// changes. `Tj`, `TJ` and `'` carry no such baggage and move fine.
    TextRunNotMovable { operator: String },
    /// The font resource named by a run is missing from the page's
    /// `/Resources /Font`, or is not a font dictionary — a malformed file
    /// rather than an unsupported one.
    FontResourceMissing { resource_font_name: String },
    /// Image bytes could not be decoded as a supported format (PNG/JPEG).
    InvalidImage(String),
    /// An operation only an image XObject supports was aimed at an inline
    /// image, whose samples are bytes inside the content stream rather than
    /// a shared, named object. `operation` names what was attempted.
    ///
    /// Geometry is *not* in this category: moving, resizing and deleting an
    /// inline image are rewrites of its span, and they work.
    InlineImageNotSupported { operation: &'static str },
    /// A new resource was asked to be registered under a name the page
    /// already uses for a different object. Overwriting it would silently
    /// repaint every other operator on the page that names it.
    ResourceNameInUse { category: String, name: String },
    /// A content stream is `FlateDecode`d but does not inflate to a
    /// *complete* stream — truncated, corrupt, or not deflate data at all.
    ///
    /// The prefix that did come out is deliberately discarded rather than
    /// used: it looks like content, and writing it back after an edit would
    /// replace the page with however much of it survived.
    UndecodableContentStream { object_id: (u32, u16) },
    /// A page's content decodes to more bytes than this version will hold for
    /// one page, and decoding stopped at `object_id`.
    ///
    /// The ceiling is shared by every stream in the page's `/Contents`, not
    /// applied to each: the array can repeat a reference, so a per-stream
    /// limit multiplies by its length and bounds nothing. Distinct from
    /// [`Self::UndecodableContentStream`] because the file is not damaged —
    /// it is a refusal to allocate, and the number is ours, not the file's.
    PageContentTooLarge { object_id: (u32, u16), limit: usize },
    /// A content stream is encoded in a way this crate cannot prove it round
    /// trips: a filter other than `FlateDecode`, a chain of them, an
    /// unresolvable indirect `/Filter`, or any `/DecodeParms`.
    ///
    /// Distinct from [`Self::UndecodableContentStream`] because it says
    /// something different to whoever reads it — the file is fine, this
    /// version simply does not edit that encoding — and because the fix is
    /// different too.
    UnsupportedContentStreamFilter {
        object_id: (u32, u16),
        detail: String,
    },
    /// A form XObject invokes a form XObject invokes a form XObject, more
    /// than `limit` levels deep.
    ///
    /// The descent that reads them is recursive, and a blown stack is a
    /// process abort, not an `Err` a caller can handle — so the reader
    /// refuses the file before it can get there. The cycle guard does not
    /// cover this: a long chain of *distinct* forms never re-enters one.
    /// Neither does the content-byte budget, because a level costs the
    /// seven bytes of a `/N Do`.
    FormNestingTooDeep { limit: usize },
    /// A selection cannot be put on the content clipboard (B25 T-209): it is
    /// empty, or a member is painted somewhere this version does not copy
    /// from, such as inside a form xobject.
    ContentNotCopyable { reason: String },
    /// A clip handed to a paste is not one this crate can write: not a PDF,
    /// not one page, or content that names a resource it does not carry.
    InvalidClip(String),
    /// A restyle asked to take a style off a run that this crate can only
    /// put on: a run painted in a bold (or italic) font with no regular
    /// sibling on the page. Faking the opposite is refused rather than
    /// attempted. `style` names the one that cannot go: `bold` or `italic`.
    StyleNotRemovable { style: &'static str },
    /// A restyle cannot be written without changing more than the run: a
    /// slant for a run shown with `"`, which also sets the spacing for
    /// everything after it (see [`Self::TextRunNotMovable`]), or a stroked
    /// bold for a run whose render mode is neither fill nor fill-and-stroke
    /// (invisible OCR text would become visible).
    TextRunNotRestylable { reason: String },
    /// A restack cannot be written: a member cannot be repainted elsewhere
    /// without changing the page, or the restack would change nothing.
    NotRestackable(crate::restack::RestackRefusal),
    /// Images or shapes cannot be taken through a matrix (#946).
    NotTransformable(crate::transform::TransformRefusal),
    /// An image cannot be cropped, or not that much (#963).
    NotCroppable(crate::image_crop::CropRefusal),
    /// A text cannot be given the size or the colour asked for (#958).
    TextStyleRefused(crate::text_style::TextStyleRefusal),
    /// A run cannot be given a background colour (#1075).
    BackgroundRefused(crate::restyle::BackgroundRefusal),
    /// A structural problem reported by lopdf while reading the document.
    Lopdf(String),
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EditError::PageNotFound(page) => write!(f, "no page with id {}", page.0),
            EditError::ItemNotFound(id) => write!(
                f,
                "no content item with id {} on this page (ids are only valid \
                 against the document revision they were parsed from)",
                id.0
            ),
            EditError::AmbiguousItem { id, matches } => write!(
                f,
                "{matches} items on this page are indistinguishable from the one \
                 with id {} — the edit cannot be aimed at one of them",
                id.0
            ),
            EditError::MalformedContent { reason, offset } => {
                write!(f, "malformed content stream at byte {offset}: {reason}")
            }
            EditError::EncodingGap {
                character,
                resource_font_name,
            } => write!(
                f,
                "font {resource_font_name} cannot represent {character:?}"
            ),
            EditError::CompositeFontNotEditable { resource_font_name } => write!(
                f,
                "font {resource_font_name} is a composite (Type0/CID) font, \
                 which cannot be edited without substituting another font"
            ),
            EditError::FontSubstitutionNotApplicable { resource_font_name } => write!(
                f,
                "font {resource_font_name} is not composite, so inserted-font substitution \
                 does not apply"
            ),
            EditError::TextRunNotMovable { operator } => write!(
                f,
                "this text is painted with the {operator} operator, which also sets the \
                 spacing for the text after it — moving it would change more than the \
                 text being moved"
            ),
            EditError::FontResourceMissing { resource_font_name } => {
                write!(f, "font resource {resource_font_name} is missing")
            }
            EditError::InvalidImage(msg) => write!(f, "invalid image bytes: {msg}"),
            EditError::InlineImageNotSupported { operation } => write!(
                f,
                "{operation} is not supported for an image stored inline in the page's \
                 content stream"
            ),
            EditError::ResourceNameInUse { category, name } => write!(
                f,
                "the page already has a /{category} resource named {name}, and \
                 overwriting it would change every operator that paints it"
            ),
            EditError::UndecodableContentStream { object_id } => write!(
                f,
                "content stream {} {} does not decompress to a complete stream",
                object_id.0, object_id.1
            ),
            EditError::PageContentTooLarge { object_id, limit } => write!(
                f,
                "this page's content decodes to more than the {limit} bytes this \
                 version will hold for one page (reached at content stream {} {})",
                object_id.0, object_id.1
            ),
            EditError::UnsupportedContentStreamFilter { object_id, detail } => write!(
                f,
                "content stream {} {} is encoded in a way this version does not edit: {detail}",
                object_id.0, object_id.1
            ),
            EditError::FormNestingTooDeep { limit } => write!(
                f,
                "this page nests form xobjects more than {limit} levels deep,                  which is past what this version reads"
            ),
            EditError::ContentNotCopyable { reason } => {
                write!(f, "this selection cannot be copied: {reason}")
            }
            EditError::InvalidClip(msg) => write!(f, "the copied content cannot be pasted: {msg}"),
            EditError::StyleNotRemovable { style } => write!(
                f,
                "this text cannot be made non-{style}: its font has no plain sibling on this page"
            ),
            EditError::TextRunNotRestylable { reason } => {
                write!(f, "this text cannot be restyled: {reason}")
            }
            EditError::NotRestackable(refusal) => {
                write!(f, "this cannot be restacked: {refusal}")
            }
            EditError::TextStyleRefused(refusal) => {
                write!(f, "the text cannot be changed that way: {refusal}")
            }
            EditError::BackgroundRefused(refusal) => {
                write!(f, "this text cannot be given a background: {refusal}")
            }
            EditError::NotTransformable(refusal) => {
                write!(f, "this cannot be transformed: {refusal}")
            }
            EditError::NotCroppable(refusal) => {
                write!(f, "this image cannot be cropped that way: {refusal}")
            }
            EditError::Lopdf(msg) => write!(f, "pdf structure error: {msg}"),
        }
    }
}

impl std::error::Error for EditError {}

impl From<lopdf::Error> for EditError {
    fn from(error: lopdf::Error) -> Self {
        EditError::Lopdf(error.to_string())
    }
}

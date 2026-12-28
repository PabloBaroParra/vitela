// Domain types shared by the UI and the engine worker.

import type {
  PageContent,
  TextBlock,
  TextRunStyle,
  TextRunLookState,
  FontProgram,
  TextRunEdit,
  TextBlockEdit,
  ImageEdit,
  PathEdit,
  ContentClip,
  ContentMembers,
  SelectionEdit,
  RestackEdit,
  RestackOffer,
  CropEdit,
  CropOffer,
  FormatGiven,
  TextFormat,
  TextFormatEdit,
  TextOffer,
  TextStyleEdit,
  TransformEdit,
  TransformOffer,
} from './content.js';

// Declared in `content.ts`; re-exported here for the worker and the client.
export type {
  ContentFontKind,
  ContentRun,
  ContentImage,
  ContentPath,
  ContentItem,
  PageContent,
  TextLine,
  TextBlock,
  TextRunStyle,
  TextRunLook,
  TextRunLookState,
  FontProgramFormat,
  FontProgram,
  TextRunEdit,
  TextBlockEdit,
  ImageEdit,
  PathEdit,
  ContentClip,
  ContentMembers,
  SelectionEdit,
  RestackEdit,
  RestackOffer,
  RestackRefusal,
  RestackTo,
  ParagraphOffer,
  TextAlignment,
  CropEdit,
  CropOffer,
  CropRefusal,
  CropSides,
  TransformChange,
  TransformEdit,
  TransformOffer,
  TransformRefusal,
  FormatGiven,
  TextFormat,
  TextFormatEdit,
  TextFormatRefusal,
  TextOffer,
  TextRunOffer,
  TextStyleChange,
  TextStyleEdit,
  TextStyleRefusal,
} from './content.js';

/**
 * One page's size in PDF points as the viewer lays it out — already turned
 * by its rotation, so a `/Rotate 90` portrait page reports landscape — plus
 * that clockwise turn (0, 90, 180 or 270). Straight from the core's
 * `pageDimensions`.
 *
 * `originXPt`/`originYPt` are where the page starts in PDF space: its
 * lower-left corner before the turn, 0,0 when left out. Only the worker needs
 * them, to go between PDF space and the page as drawn; every rect and point
 * the engine takes or gives is already on the page as drawn.
 */
export interface PageSize {
  readonly widthPt: number;
  readonly heightPt: number;
  readonly rotationDegrees: number;
  readonly originXPt?: number;
  readonly originYPt?: number;
}

/** What the engine reports about a freshly opened document. */
export interface DocumentInfo {
  readonly pageCount: number;
  /** One entry per page, in page order. */
  readonly pages: readonly PageSize[];
  /**
   * Each page's identity (the core's `PageId`), in page order. It follows
   * the page through moves and removals, so per-page state such as a
   * thumbnail is kept by id, never by position.
   */
  readonly pageIds: readonly number[];
  /**
   * Whether the document lets its text be read (PDF permission bit 5, or
   * opened with the owner password). When `false` the engine refuses every
   * text read with `TextExtractionDenied`, and the UI offers neither search
   * nor selection.
   */
  readonly textExtractionAllowed: boolean;
  /**
   * Whether the document lets its pages be moved, rotated or removed (the
   * PDF document-assembly permission, or the owner password). When `false`
   * the engine refuses every page edit with `EditNotPermitted`.
   */
  readonly documentAssemblyAllowed: boolean;
  /**
   * The document's pages grouped into blocks — one per contiguous run of
   * pages from the same PDF (the core's `derive_blocks`), in page order. What
   * Organize's Documents view shows.
   */
  readonly blocks: readonly DocumentBlock[];
  /**
   * Why the document would refuse any import right now, in the reader's
   * words, or `null` when it would not (the core's `import_refusal`: the
   * modify-contents and assembly permissions, and whether its encryption
   * survives the rewrite an import forces). Asked before the file picker.
   */
  readonly importRefusal: string | null;
  /**
   * Whether the document lets annotations be added, changed or removed (PDF
   * permission bit 6, or the owner password). When `false` the engine
   * refuses every annotation edit with `EditNotPermitted`; reading the
   * annotations and comments still works.
   */
  readonly annotationEditingAllowed: boolean;
  /**
   * Whether the document lets its form fields be filled in (PDF permission
   * bit 6, the same bit annotating needs, or the owner password). When
   * `false` the engine refuses every `setFieldValue` with `EditNotPermitted`;
   * reading the fields still works.
   */
  readonly formFillAllowed: boolean;
  /**
   * Whether the document lets itself be printed (PDF permission bit 3, or
   * opened with the owner password). When `false` the engine refuses
   * `openPrintSnapshot` with `UnsupportedOperation`, and the UI keeps Print
   * off.
   */
  readonly printAllowed: boolean;
}

/** Which PDF a block's pages come from. */
export type BlockSource =
  /** The PDF the document was opened from. */
  | { readonly kind: 'base' }
  /** Inserted blank pages. */
  | { readonly kind: 'blank' }
  /**
   * A PDF added by `importPrepared`, `id` being one of its `sourceIds`; or,
   * with `copyOf`, pages `duplicatePages` copied out of the document itself.
   */
  | { readonly kind: 'imported'; readonly id: number; readonly copyOf?: CopiedSource };

/** Where the originals of duplicated pages are from: never a copy itself. */
export type CopiedSource =
  | { readonly kind: 'base' }
  | { readonly kind: 'blank' }
  | { readonly kind: 'imported'; readonly id: number };

/** One contiguous run of pages from one PDF. Positions are current until the next edit. */
export interface DocumentBlock {
  readonly source: BlockSource;
  /** 1-based, only when the PDF is split across more than one block; else `null`. */
  readonly part: number | null;
  /** Position of the block's first page. */
  readonly start: number;
  /** How many pages it holds (never zero). */
  readonly count: number;
}

/** One PDF opened as an import source, waiting for `importPrepared`. */
export interface PreparedImport {
  /** What `importPrepared` and `discardImport` name it by. */
  readonly id: number;
  /** How many pages importing it adds: every page it has. */
  readonly pageCount: number;
  /** What its pages will not bring across exactly as they are, one line each. */
  readonly warnings: readonly string[];
}

/** What duplicated pages do not have as the originals do. */
export type DuplicateNote =
  /** Links to other pages do nothing in the copy, also when those pages were duplicated with it. */
  | 'links'
  /** The accessibility tags stay with the original. */
  | 'tags'
  /** The form fields are fields of their own, renamed. */
  | 'fields';

/** The document after `duplicatePages`. */
export interface DuplicatedDocument extends EditedDocument {
  readonly notes: readonly DuplicateNote[];
}

/** The document after an import, plus the block source id of each imported PDF, in pick order. */
export interface ImportedDocument extends EditedDocument {
  readonly sourceIds: readonly number[];
}

/**
 * One page edit, recorded as one undo step. Positions are 0-based and name
 * pages as they are now. A move, rotate or remove acts on the run of `count`
 * pages starting at `from`; an insert names no run, only the position `at`
 * its one new page takes.
 */
export type PageEdit =
  /** Moves the run so its first page ends up at `to`. */
  | { readonly kind: 'move'; readonly from: number; readonly count: number; readonly to: number }
  /** Turns each page of the run clockwise by `degrees` (a multiple of 90). */
  | { readonly kind: 'rotate'; readonly from: number; readonly count: number; readonly degrees: number }
  | { readonly kind: 'remove'; readonly from: number; readonly count: number }
  /**
   * Inserts one blank A4 page so it ends up at position `at` (`pageCount`
   * appends), as the native shells do. The new page gets its own page id.
   */
  | { readonly kind: 'insertBlank'; readonly at: number; readonly orientation: PageOrientation };

/** Which way a new blank page stands. */
export type PageOrientation = 'portrait' | 'landscape';

/** The document after an edit, undo or redo, and where its history stands. */
export interface EditedDocument {
  readonly info: DocumentInfo;
  readonly canUndo: boolean;
  readonly canRedo: boolean;
  /**
   * The session's annotations as they are now, in paint order (the core's
   * snapshot). Sent with every answer because any step can change them: a
   * page move moves the annotations on it, an undo takes one away.
   */
  readonly annotations: readonly Annotation[];
  /** The id of the annotation this edit added; `null` for every other step. */
  readonly addedAnnotationId: number | null;
  /**
   * The document's form fields as they are now (what `formFields` answers).
   * Sent with every answer for the same reason as `annotations`: a fill, an
   * undo or a page move can change them.
   */
  readonly formFields: readonly FormField[];
  /**
   * Which repaint of the pages in place the history stands at: the newest
   * page-content step still applied (a watermark), 0 for the file as opened.
   * A page with the same id and turn shows the same pixels at the same
   * revision, so a viewer that keeps bitmaps by page adds it to its key: a
   * stamp, its undo and its redo paint the pages again, a page move or an
   * annotation does not. Absent from an engine that does not track it (read
   * it as 0).
   */
  readonly paintRevision?: number;
  /**
   * Which in-memory base the page-content items are read against: changes
   * when the core writes the pending content edits into a new base (a
   * checkpoint) or undo or redo steps across one. Every `PageContent` read
   * before the change is stale. Absent from an engine that does not track
   * it (read it as 0).
   */
  readonly contentBaseGeneration?: number;
  /**
   * After a `setTextStyle` edit only: its members by the ids their page has
   * for them now, each kind in the order the edit gave them; `null` when one
   * of them cannot be told.
   */
  readonly styledMembers?: ContentMembers | null;
  /** After a `restackContent` edit only: its members, the same way. */
  readonly restackedMembers?: ContentMembers | null;
  /** After a `transformContent` edit only: its members, the same way. */
  readonly transformedMembers?: ContentMembers | null;
  /** After a `cropImage` edit only: its image, the same way. */
  readonly croppedMembers?: ContentMembers | null;
  /** After a `giveTextFormat` edit only: whether it changed anything, and its members, the same way. */
  readonly formatGiven?: FormatGiven;
}

/** A colour, each channel 0-255. */
export interface Rgb {
  readonly r: number;
  readonly g: number;
  readonly b: number;
}

/**
 * A box on a page as it is drawn, in PDF points from its top-left corner
 * with the page's `/Rotate` applied: the frame `search` and `selectText`
 * answer in, so a selection's rects can be marked up as they are.
 */
export interface PageRect {
  readonly left: number;
  readonly top: number;
  readonly width: number;
  readonly height: number;
}

/** The text markup kinds: a band over, a line under, or a line through text. */
export type MarkupKind = 'highlight' | 'underline' | 'strikeout';

/** How a line is broken up: not at all, in dashes, or in dots (square, one line width long). */
export type LineDash = 'solid' | 'dashed' | 'dotted';

/** How the line of a shape or an ink stroke is drawn. */
export interface StrokeStyle {
  /** Its width in PDF points: a whole number from 1 to 255. */
  readonly widthPt: number;
  /** How opaque it is: a whole percentage from 1 to 100. */
  readonly opacityPercent: number;
  /** Its dashes and gaps grow with its width: 3 and 3 widths `dashed`, 1 and 2 `dotted`. */
  readonly dash: LineDash;
}

/**
 * One annotation edit, recorded as one undo step. Geometry is on the page as
 * drawn (see `PageRect`); `page` is a position as it is now and `id` an
 * `Annotation.id`.
 */
export type AnnotationEdit =
  /** One box of markup is one annotation: a selection over three lines is three edits. */
  | { readonly kind: 'addMarkup'; readonly page: number; readonly markup: MarkupKind; readonly rect: PageRect; readonly color: Rgb }
  /**
   * A rectangle outline. What `stroke` leaves out is the default (1 pt,
   * opaque, solid); a value outside `StrokeStyle`'s ranges rejects with
   * `UnsupportedOperation`.
   */
  | {
      readonly kind: 'addShape';
      readonly page: number;
      readonly rect: PageRect;
      readonly color: Rgb;
      readonly stroke?: Partial<StrokeStyle>;
    }
  /** One freehand stroke. `stroke`: as for `addShape`. */
  | {
      readonly kind: 'addInk';
      readonly page: number;
      readonly points: readonly PagePoint[];
      readonly color: Rgb;
      readonly stroke?: Partial<StrokeStyle>;
    }
  /** A sticky note. */
  | { readonly kind: 'addNote'; readonly page: number; readonly rect: PageRect; readonly contents: string }
  /**
   * A visible text box; rejects with `EncodingGap` for text its font cannot
   * show. What `style` leaves out is the default (black 12 pt Helvetica); a
   * value `FreeTextStyle` does not take rejects with `UnsupportedOperation`.
   * One with a `style` also rejects with `TextBoxTooNarrow` when a letter is
   * wider than `rect`, and with `TextBoxNoRoom` when the page ends before the
   * text does, however far down the box went; text that only runs past `rect`
   * is added as it is (`FreeTextLayout.overflow`).
   */
  | {
      readonly kind: 'addFreeText';
      readonly page: number;
      readonly rect: PageRect;
      readonly contents: string;
      readonly style?: Partial<FreeTextStyle>;
    }
  /**
   * An image stamp from PNG/JPEG bytes, copied to the engine (not
   * transferred: the caller keeps them to draw it). Rejects with
   * `InvalidImage` when they do not decode. Size it with `stampPlacement`.
   */
  | { readonly kind: 'addStamp'; readonly page: number; readonly rect: PageRect; readonly image: Uint8Array }
  /** Moves an annotation by (`dx`, `dy`) on the page as drawn. */
  | { readonly kind: 'moveAnnotation'; readonly id: number; readonly dx: number; readonly dy: number }
  /** Adds a copy of an annotation, moved by (`dx`, `dy`) on the page as drawn; `addedAnnotationId` is the copy's. */
  | { readonly kind: 'duplicateAnnotation'; readonly id: number; readonly dx: number; readonly dy: number }
  /** Gives an annotation a new box (ink has none). */
  | { readonly kind: 'resizeAnnotation'; readonly id: number; readonly rect: PageRect }
  /** Recolours markup, a shape or ink. */
  | { readonly kind: 'recolorAnnotation'; readonly id: number; readonly color: Rgb }
  /**
   * Changes the line of a shape or ink: what `stroke` names, the rest kept.
   * The line it already has records nothing. Rejects as `addShape` does.
   */
  | { readonly kind: 'restrokeAnnotation'; readonly id: number; readonly stroke: Partial<StrokeStyle> }
  /**
   * Changes the look of a text box: what `style` names, the rest kept. The
   * look it already has records nothing. A box whose text no longer fits grows
   * down in the same step. Rejects with `TextBoxNoRoom` when the page ends
   * first, `TextBoxTooNarrow` when a letter would be wider than the box,
   * `UnsupportedOperation` for a value `FreeTextStyle` does not take or an
   * annotation that is no text box, and `AnnotationNotFound`.
   */
  | { readonly kind: 'restyleFreeText'; readonly id: number; readonly style: Partial<FreeTextStyle> }
  /** Retypes a free-text box; the same text records nothing. */
  | { readonly kind: 'retextAnnotation'; readonly id: number; readonly contents: string }
  | { readonly kind: 'removeAnnotation'; readonly id: number }
  /**
   * What is done to a comment thread. `id` is its `CommentThread.annotationId`,
   * of a comment of the file too. Rejects with `AnnotationNotFound` for one that is
   * gone, and with `UnsupportedOperation` for a locked one. A reply has no author and no date.
   */
  | { readonly kind: 'addCommentReply'; readonly id: number; readonly contents: string }
  /** Resolves the thread, or reopens it; what it already is records nothing. */
  | { readonly kind: 'setCommentResolved'; readonly id: number; readonly resolved: boolean }
  /** Retypes the comment, whose author stays; the same text records nothing. */
  | { readonly kind: 'setCommentText'; readonly id: number; readonly contents: string }
  /** Removes the comment with its replies. */
  | { readonly kind: 'removeCommentThread'; readonly id: number };

/**
 * What a form field is filled in with. A field's kind decides which one it
 * takes: `text` for a text field, `checked` for a checkbox, `choice` for a
 * radio group (an export value) or a dropdown; `null` chooses nothing.
 */
export type FieldValue =
  | { readonly kind: 'text'; readonly text: string }
  | { readonly kind: 'checked'; readonly checked: boolean }
  | { readonly kind: 'choice'; readonly option: string | null };

/**
 * Fills form field `fieldId` (a `FormField.id`) in, recorded as one undo
 * step. Unlike an annotation edit it changes the pixels (pdfium paints the
 * field), so the engine refreshes the preview inside the same request.
 * Rejects with `EditNotPermitted`, then `FormFieldNotFound`, then
 * `UnsupportedOperation` for a value the field cannot hold (the wrong kind, a
 * choice it does not offer, text past its `maxLength`). Filling a field with
 * the value it has is still a step, as on the native shells.
 */
export interface FormEdit {
  readonly kind: 'setFieldValue';
  readonly fieldId: number;
  readonly value: FieldValue;
}

/** The kinds of form field a document can be given (the four `FormField` kinds). */
export type FormFieldKind = 'text' | 'checkbox' | 'radio' | 'dropdown';

/**
 * Creates or changes a form field rather than filling one in, recorded as
 * one undo step (T-270). Geometry is on the page as drawn (see `PageRect`):
 * the engine turns it into the page's PDF space whatever its `/Rotate`.
 * Like a fill it changes the pixels, so the engine refreshes the preview
 * inside the same request. Rejects with `EditNotPermitted` as
 * `formFieldEditingRefusal` says (asked first), then `PageIndexOutOfBounds`
 * (placing) or `FormFieldNotFound`, then `UnsupportedOperation` for a box
 * with no area or a name that is blank or another field's.
 */
export type FormAuthoringEdit =
  /**
   * Places a field of `fieldKind` on page `page`: a single-line text field,
   * an unchecked checkbox, a radio group of two buttons ("Option 1" over
   * "Option 2") stacked in the box, or a dropdown offering the same two.
   * Named `name` (trimmed) or, when `null`, after its kind (`Text_1`).
   */
  | {
      readonly kind: 'addFormField';
      readonly page: number;
      readonly fieldKind: FormFieldKind;
      readonly rect: PageRect;
      readonly name: string | null;
    }
  /** Puts the field at `rect`; a radio group's buttons go with it. */
  | { readonly kind: 'moveFormField'; readonly fieldId: number; readonly rect: PageRect }
  /** Gives the field the box `rect`; a radio group's buttons scale with it. */
  | { readonly kind: 'resizeFormField'; readonly fieldId: number; readonly rect: PageRect }
  | { readonly kind: 'renameFormField'; readonly fieldId: number; readonly name: string }
  | { readonly kind: 'removeFormField'; readonly fieldId: number };

/**
 * The text keys of the document's `/Info` (its properties, as the native
 * shells' Document properties dialog shows them). `null` is an absent key.
 */
export interface DocumentProperties {
  readonly title: string | null;
  readonly author: string | null;
  readonly subject: string | null;
  readonly keywords: string | null;
  readonly creator: string | null;
  readonly producer: string | null;
}

/**
 * Sets the document's properties as one undo step, written into `/Info` by
 * the next save (no XMP is touched, as on the native shells). A `null` or
 * empty key is removed; the creation and modification dates stay as they
 * are. The values the document already has record nothing. Rejects with
 * `EditNotPermitted` when the document withholds modification (see
 * `metadataRefusal`).
 */
export interface MetadataEdit {
  readonly kind: 'setDocumentProperties';
  readonly properties: DocumentProperties;
}

/**
 * What a watermark paints: a line of text in Helvetica (the core's grey;
 * `fontSize` in points), or a PNG or JPEG fitted, aspect kept, inside each
 * page's visible box shrunk by `scale` (`0` exclusive to `1`).
 */
export type WatermarkMark =
  | { readonly kind: 'text'; readonly text: string; readonly fontSize: number }
  | { readonly kind: 'picture'; readonly image: Uint8Array; readonly scale: number };

/**
 * Stamps the same mark on every page `pages` names (0-based positions), as
 * one undo step: page content, painted into each page's content stream by
 * the next save and shown by the pixels at once. The pages are resolved
 * once, so the stamp stays on them through a later reorder. `opacity` is
 * `0` exclusive to `1`, `rotationDegrees` counter-clockwise, `behind` paints
 * it under the page's content. Rejects with `EditNotPermitted` (or
 * `UnsupportedOperation`) as `watermarkRefusal` says, then
 * `PageIndexOutOfBounds`, `EncodingGap` for a character Helvetica cannot
 * show, `InvalidImage` for bytes that are not a picture, or
 * `UnsupportedOperation` for blank text, a repeated page or a look outside
 * the core's ranges.
 */
export interface WatermarkEdit {
  readonly kind: 'addWatermark';
  readonly pages: readonly number[];
  readonly mark: WatermarkMark;
  readonly opacity: number;
  readonly rotationDegrees: number;
  readonly behind: boolean;
}

/**
 * The looks the core starts every shell's first stamp from: a large grey
 * diagonal over the content for text, an upright half-page picture behind
 * it. Opacities and the scale are `0..1`.
 */
export interface WatermarkDefaults {
  readonly fontSize: number;
  readonly textOpacity: number;
  readonly textRotationDegrees: number;
  readonly textBehind: boolean;
  readonly pictureScale: number;
  readonly pictureOpacity: number;
  readonly pictureRotationDegrees: number;
  readonly pictureBehind: boolean;
}

/** Anything `applyEdit` records. */
export type Edit =
  | PageEdit
  | AnnotationEdit
  | FormEdit
  | FormAuthoringEdit
  | MetadataEdit
  | WatermarkEdit
  | TextRunEdit
  | TextBlockEdit
  | ImageEdit
  | PathEdit
  | SelectionEdit
  | TextStyleEdit
  | TextFormatEdit
  | RestackEdit
  | TransformEdit
  | CropEdit;

/** One laid-out line of a free-text box. */
export interface FreeTextLine {
  readonly text: string;
  /** Left edge, from the box's left edge. */
  readonly xPt: number;
  /** Baseline, down from the box's top edge. */
  readonly baselineFromTopPt: number;
}

/**
 * How a free-text box's text lays out: the layout its saved appearance has.
 * Lines are placed in the box's own frame, before the page's turn: on a page
 * drawn turned, the text turns with it (by the page's `rotationDegrees`), as
 * it will in any PDF viewer.
 */
export interface FreeTextLayout {
  readonly fontSizePt: number;
  readonly lines: readonly FreeTextLine[];
  /** The lines run past the box's height; they are all there, clip them. */
  readonly overflow: boolean;
}

interface AnnotationBase {
  /** What annotation edits name it by. */
  readonly id: number;
  /** Position of its page now. */
  readonly pageIndex: number;
}

/** The fonts a text box can have: Helvetica, Times or Courier, which no PDF has to carry. */
export type FreeTextFont = 'helvetica' | 'timesRoman' | 'courier';

/** The look of a text box's text. */
export interface FreeTextStyle {
  readonly font: FreeTextFont;
  /** In points, from 4 to 400. */
  readonly sizePt: number;
  readonly color: Rgb;
}

/** One annotation of this session, on the page as drawn. */
export type Annotation =
  | (AnnotationBase & { readonly kind: MarkupKind; readonly rect: PageRect; readonly color: Rgb })
  /** The line is drawn inside `rect`: its outer edge is the box. */
  | (AnnotationBase & { readonly kind: 'shape'; readonly rect: PageRect; readonly color: Rgb; readonly stroke: StrokeStyle })
  | (AnnotationBase & {
      readonly kind: 'ink';
      readonly points: readonly PagePoint[];
      readonly color: Rgb;
      readonly stroke: StrokeStyle;
    })
  | (AnnotationBase & { readonly kind: 'note'; readonly rect: PageRect; readonly contents: string })
  /** The engine keeps no image to hand back: the UI draws the one it added. */
  | (AnnotationBase & { readonly kind: 'stamp'; readonly rect: PageRect })
  | (AnnotationBase & {
      readonly kind: 'freeText';
      readonly rect: PageRect;
      readonly contents: string;
      readonly style: FreeTextStyle;
      readonly layout: FreeTextLayout;
    });

/**
 * One comment: a note the file carries (read-only) or one this session added.
 */
export interface Comment {
  readonly pageIndex: number;
  readonly rect: PageRect;
  readonly contents: string;
  /** The file's `/T`; null for a session note. */
  readonly author: string | null;
  /** The file's own date string, unparsed; null for a session note. */
  readonly date: string | null;
  /**
   * The core's annotation id. A comment the file carries may have one too,
   * but only an id `annotations()` lists can be selected or edited.
   */
  readonly annotationId: number | null;
}

/** One reply of a comment thread. */
export interface CommentReply {
  readonly contents: string;
  /** The file's `/T`; null when it has none, and for a session note. */
  readonly author: string | null;
  /**
   * When it was written (else last changed), as a full PDF date:
   * `D:YYYYMMDDHHmmSS` and `Z` or `+HH'mm'`. Null when the file gives no
   * date, or one that is not a PDF date, and for a session note.
   */
  readonly date: string | null;
  /**
   * The file's own date string, unparsed, as `Comment.date`: of its last
   * change, else of when it was written. To show it as precise as the file
   * is, valid or not. Null when the file gives none and for a session note.
   */
  readonly fileDate?: string | null;
}

/** What a reviewer made of a comment. */
export type ReviewStatus = 'Accepted' | 'Rejected' | 'Completed';

/** A comment with its replies, as the comments panel and a review summary list it. */
export interface CommentThread extends CommentReply {
  readonly pageIndex: number;
  readonly rect: PageRect;
  /** The PDF `/Subtype` of the annotation that carries it: `Text`, `Highlight`, `Square`... */
  readonly subtype: string;
  /** The annotation's own colour; null when it has none, as a session note. */
  readonly color: Rgb | null;
  /** Whether its latest review state settles it. */
  readonly resolved: boolean;
  /** Its latest review state; null when none was set, or it was taken back. */
  readonly status: ReviewStatus | null;
  /** As `Comment.annotationId`. The comment edits (`addCommentReply`...) name the thread by it. */
  readonly annotationId: number | null;
  /**
   * Why the thread takes none of those edits: `readOnly` (it is read straight
   * from its file: an imported PDF's), `locked`, or `certified` (the file's
   * certification keeps its comments). Null when it takes them.
   */
  readonly frozen?: 'readOnly' | 'locked' | 'certified' | null;
  /** Whether `setCommentText` can retype it: not a text box the file drew itself. */
  readonly textEditable?: boolean;
  /** In thread order: a reply to a reply comes among them. */
  readonly replies: readonly CommentReply[];
  /**
   * The entries of `comments()` that are part of it: itself, its replies, and
   * the text of its review states, which is nowhere else here. Empty for one that list does not carry.
   */
  readonly listed: readonly Pick<Comment, 'author' | 'contents'>[];
}

interface FormFieldBase {
  /** What a `setFieldValue` edit names it by. */
  readonly id: number;
  /** Position of its page now. */
  readonly pageIndex: number;
  /** Its fully qualified `/T`. */
  readonly name: string;
  /** Its widget on the page as drawn (a radio group's whole group: see `buttons`). */
  readonly rect: PageRect;
  /**
   * The opened file already had it; `false` for a field placed this
   * session (`addFormField`), the only ones the web authoring UI changes.
   */
  readonly existing: boolean;
}

/** One button of a radio group: the value it chooses, and where it is. */
export interface RadioButton {
  readonly exportValue: string;
  readonly rect: PageRect;
}

/**
 * One AcroForm field and what it holds now. Fields of other kinds (list
 * boxes, push buttons, signatures) stay in the file but are not listed.
 */
export type FormField =
  | (FormFieldBase & {
      readonly kind: 'text';
      readonly multiline: boolean;
      /** `/MaxLen` in characters; `null` when there is none. */
      readonly maxLength: number | null;
      readonly value: string;
    })
  | (FormFieldBase & { readonly kind: 'checkbox'; readonly checked: boolean })
  | (FormFieldBase & {
      readonly kind: 'radio';
      readonly buttons: readonly RadioButton[];
      /** The export value of the button on; `null` when none is. */
      readonly selected: string | null;
    })
  | (FormFieldBase & {
      /** A combo box. */
      readonly kind: 'dropdown';
      readonly options: readonly string[];
      /** Takes a value outside `options`. */
      readonly editable: boolean;
      readonly selected: string | null;
    });

/** A point on a page as it is drawn, in PDF points from its top-left corner. */
export interface PagePoint {
  readonly x: number;
  readonly y: number;
}

/**
 * Rects on a page as it is drawn, flattened: `left, top, width, height` per
 * rect, in PDF points from the page's top-left corner, with the page's
 * `/Rotate` already applied. The viewer only scales them by its zoom.
 */
export type PageRects = Float32Array;

/** How `Engine.search` matches; left out, exactly as written. */
export interface SearchOptions {
  /**
   * `false` finds a letter whatever its case: "vitela" also finds "Vitela".
   * Default `true`. An accent counts either way: "a" never finds "á".
   */
  readonly matchCase?: boolean;
}

/** One match of a search: its page and one rect per line it spans. */
export interface SearchHit {
  readonly pageIndex: number;
  readonly rects: PageRects;
}

/** Selected text on one page and the rects to paint it, one per line. */
export interface TextSelection {
  readonly text: string;
  readonly rects: PageRects;
}

/**
 * Names one open document in the engine. Every render says which document
 * it is for, so the engine can never paint a document the UI is not showing.
 */
export type DocumentHandle = number;

/** A freshly opened document: its handle and what the engine reports about it. */
export interface OpenedDocument {
  readonly handle: DocumentHandle;
  readonly info: DocumentInfo;
}

/** One rendered page: tightly packed RGBA, `width * height * 4` bytes. */
export interface RenderedPage {
  readonly width: number;
  readonly height: number;
  readonly rgba: Uint8ClampedArray;
}

/**
 * How hard a compression tries (the core's `CompressPreset`): `lossless`
 * repacks the file only, `balanced` also brings images down to 150 DPI,
 * `small` to 96 DPI. The numbers behind each are the core's.
 */
export type CompressPreset = 'lossless' | 'balanced' | 'small';

/** Why a compression could not do something, as the UI branches on it. */
export type CompressRefusalKind =
  /** The document is encrypted: no repack is possible while it stays protected. */
  | 'encryptedDocumentNotRewritable'
  /** The document is signed and the user was not asked. */
  | 'signaturesWouldBeInvalidated'
  /** A refusal this package does not model yet: show its `message`. */
  | 'other';

export interface CompressRefusal {
  readonly kind: CompressRefusalKind;
  /** The core's own words, lower-case and without a full stop. */
  readonly message: string;
}

/**
 * The two passwords of a new protection (the PDF's two roles): the one the
 * file asks for when it is opened, and the one that lifts its permissions.
 * Both are required and must differ — the core's rule.
 */
export interface ProtectionPasswords {
  readonly openPassword: string;
  readonly permissionsPassword: string;
}

/** One identity an unlocked certificate can sign as. */
export interface SigningIdentity {
  /** What `signToBytes` signs as. */
  readonly id: string;
  /** The PKCS#12 entry's alias (often a key id when the file was exported without a name). */
  readonly displayName: string;
  /** The certificate's common name: who a visible signature says signed. */
  readonly signerName: string;
}

/**
 * A `.pfx`/`.p12` certificate the engine unlocked and holds in its worker
 * until `closeSigningCertificate`: its private key never reaches the page,
 * and its password is not kept.
 */
export interface SigningCertificate {
  readonly id: number;
  /** Empty for a file that holds only certificates. */
  readonly identities: readonly SigningIdentity[];
}

/** Where a signature goes and what it says. */
export interface SignaturePlacement {
  /** The page's position in the document as it is now. */
  readonly pageIndex: number;
  /** The visible box on the page as drawn, or `null` for an invisible signature. */
  readonly rect: PageRect | null;
  /** What the visible box shows, top to bottom, in the user's language. */
  readonly lines: readonly string[];
  readonly reason?: string | null;
  readonly location?: string | null;
}

/**
 * Whether a signature still matches the bytes it covers: `valid` (the whole
 * file), `modifiedAfter` (valid over the revision it signed; the file was
 * changed afterwards by an incremental update), `invalid`, or `unsupported`
 * (a format or algorithm the core cannot check).
 */
export type SignatureStatus = 'valid' | 'modifiedAfter' | 'invalid' | 'unsupported';

/**
 * Whether a signer is vouched for by a certificate the user trusts:
 * `trusted` (a verified chain to one that keeps the path rules, valid at the
 * claimed signing time), `notTrusted` (no chain), `expired` (a chain to one,
 * but a certificate in it was outside its validity at the claimed signing
 * time, or now when the signature claims none), `signingTimeInFuture` (a
 * chain to one, but the claimed signing time is more than a day after now),
 * `rejected` (a chain to one that breaks a path rule: see
 * {@link SignerIdentityProblem}) or `unknown` (the signature is not intact,
 * or names no certificate). Offline: no revocation or timestamp service is
 * asked.
 */
export type SignerIdentity = 'trusted' | 'notTrusted' | 'expired' | 'signingTimeInFuture' | 'rejected' | 'unknown';

/**
 * The path rule a `rejected` signer's chain breaks: a CA's path length
 * limit, a critical extension the core does not understand, a signer key
 * whose usage (`keyUsage`) or purpose (`extendedKeyUsage`) does not cover
 * signing documents, or a certificate's `policyMappings` mapping a policy to
 * or from `anyPolicy` (RFC 5280 §6.1.4(a) for CAs, applied to the signer too).
 */
export type SignerIdentityProblem =
  | 'pathLengthExceeded'
  | 'unknownCriticalExtension'
  | 'signerKeyUsage'
  | 'signerExtendedKeyUsage'
  | 'policyMappingAnyPolicy';

/**
 * Where a signing time comes from: `signer`, the signer's own computer —
 * nothing independent (no timestamp authority) confirms it.
 */
export type SigningTimeSource = 'signer';

/** Why an `invalid` signature is. */
export type SignatureProblem =
  | 'malformedByteRange'
  | 'malformedSignature'
  | 'signerCertificateMissing'
  | 'digestMismatch'
  | 'signatureMismatch';

/** One digital signature a document carries. */
export interface DocumentSignature {
  /** The signature field's fully qualified name. */
  readonly fieldName: string;
  /** The page of its widget, when it has one. */
  readonly pageIndex: number | null;
  /** The signer certificate's common name, else its subject, else the signature's unverified name. */
  readonly signerName: string | null;
  readonly reason: string | null;
  readonly location: string | null;
  /** When the document says it was signed (not a trusted timestamp), in ms since the epoch. */
  readonly signedAt: number | null;
  /** Where `signedAt` comes from; `null` with no `signedAt`. */
  readonly signedAtSource: SigningTimeSource | null;
  readonly status: SignatureStatus;
  /** Why it is `invalid`; `null` for any other status. */
  readonly problem: SignatureProblem | null;
  /**
   * What an `unsupported` signature uses that the core cannot check, as an
   * English clause (it names OIDs and formats, so it is not translated);
   * `null` for any other status.
   */
  readonly unsupportedReason: string | null;
  readonly identity: SignerIdentity;
  /** The rule a `rejected` signer's chain breaks; `null` for any other identity. */
  readonly identityProblem: SignerIdentityProblem | null;
  /** The signer's certificate (DER), what "trust this signer" adds; `null` when the signature carries none. */
  readonly signerCertificate: Uint8Array | null;
}

/** Every signature of a document, as `readSignatures` checked them. */
export interface DocumentSignatures {
  /** In the order of the document's form fields. */
  readonly signatures: readonly DocumentSignature[];
  /**
   * The session has unsaved edits, which the check did not see: signatures
   * are checked against the file as opened.
   */
  readonly pendingEdits: boolean;
}

/**
 * A certificate described for a trust list (and, in the core, for a signer).
 *
 * The signatures surface keeps one shape under a name per layer; this is
 * where they meet:
 *
 * | pdf-sign (Rust)                  | pdf-wasm                 | here                   | @vitela/viewer       |
 * | -------------------------------- | ------------------------ | ---------------------- | -------------------- |
 * | `SignerCertificate`              | `CertificateDescription` | `CertificateInfo`      | `TrustedCertificate` (this plus its storage id) |
 * | `SignatureReport` list           | `SignaturesRead`         | `DocumentSignatures`   |                      |
 * | `SignatureReport`                | `SignatureEntry`         | `DocumentSignature`    |                      |
 * | `Identity::ExpiredAtSigning`     | `"expired"`              | `'expired'`            |                      |
 * | `Identity::SigningTimeInFuture`  | `"signingTimeInFuture"`  | `'signingTimeInFuture'` |                     |
 * | `Identity::Rejected(ChainProblem)` | `"rejected"` / `identityProblem` | `'rejected'` / `identityProblem` |    |
 * | `SigningTimeSource::Signer`      | `signedAtSource` `"signer"` | `signedAtSource` `'signer'` |              |
 * | `InvalidReason` / `Unsupported`  | `problem` / `unsupportedReason` | `problem` / `unsupportedReason` |  |
 */
export interface CertificateInfo {
  readonly commonName: string | null;
  /** The whole subject, `CN=…,O=…`. */
  readonly subject: string;
  /** The end of its validity, in ms since the epoch. */
  readonly notAfter: number;
  /** The certificate as canonical DER. */
  readonly der: Uint8Array;
}

/** A compressed save: the bytes and what compression did to them. */
export interface CompressedDocument {
  /** The PDF. Never larger than an ordinary save; exactly it when `reduced` is false. */
  readonly bytes: Uint8Array;
  /** Size of the ordinary save of the session (edits included), not of the opened file. */
  readonly beforeBytes: number;
  /** Size of `bytes`. */
  readonly afterBytes: number;
  /** `beforeBytes - afterBytes`, or zero. */
  readonly savedBytes: number;
  /** Whether `bytes` are strictly smaller than the ordinary save: when not, there is no smaller copy to offer. */
  readonly reduced: boolean;
  /** What could not be done, in the order the core found it. */
  readonly refusals: readonly CompressRefusal[];
}

/** A flattened copy: the bytes and what became of the annotations, over every page. */
export interface FlattenedDocument {
  /** The PDF. */
  readonly bytes: Uint8Array;
  /** Annotations that are part of the page content now. */
  readonly flattened: number;
  /** Annotations kept because they had no appearance and none could be made. */
  readonly keptWithoutAppearance: number;
  /** Annotations kept because they are hidden. */
  readonly keptHidden: number;
  /** Whether the document carries a signature, which does not verify in the copy. */
  readonly signed: boolean;
}

/**
 * One part of a split: an inclusive run of zero-based page positions and the
 * file the core names it (`report-part1.pdf`, padded to the number of parts).
 */
export interface SplitPart {
  readonly first: number;
  readonly last: number;
  readonly fileName: string;
}

/**
 * The page each image of "Images to PDF" gets: `fit` is the image itself
 * (one pixel a point, 72 dpi, scaled down whole past A4's 842 pt long
 * side), `a4` and `letter` turn to landscape for a
 * wide image and scale it to fit, centred.
 */
export type ImagePageSize = 'fit' | 'a4' | 'letter';

/** The blank border around each image on an A4 or Letter page: `small` is 20 pt. A `fit` page has none. */
export type ImageMargin = 'none' | 'small';

export interface ImagesToPdfOptions {
  readonly pageSize: ImagePageSize;
  readonly margin: ImageMargin;
}

/**
 * The most bytes one `imagesToPdf` batch may add up to, as given: mirrors
 * `INPUT_BUDGET_BYTES` in core/pdf-edit/src/images_to_pdf.rs (keep the two
 * equal). Checked before the images are read or copied into the core, so an
 * oversized batch is `tooLarge` rather than an engine out of memory.
 */
export const IMAGES_TO_PDF_INPUT_LIMIT_BYTES = 384 * 1024 * 1024;

/**
 * What `imagesToPdf` came to: the new PDF; the zero-based position of the
 * image the core could not read, with its reason in the core's words; or
 * `tooLarge`: the images add up to more than 384 MiB, or those it would
 * re-encode (PNGs, and JPEGs it cannot embed as they are) to more than
 * 512 MiB of pixels, so fewer at a time would fit. Nothing is made on either
 * refusal.
 */
export type ImagesToPdfResult =
  | { readonly kind: 'created'; readonly bytes: Uint8Array }
  | { readonly kind: 'unreadable'; readonly index: number; readonly reason: string }
  | { readonly kind: 'tooLarge' };

/** The encoding of an exported page image (the core's `ExportFormat`). JPEG has no alpha: the page is flattened onto white. */
export type ImageExportFormat = 'png' | 'jpeg';

/** An image export opened by `openImageExport`: a snapshot of the document to draw pages from. */
export type ImageExportHandle = number;

/** What `openImageExport` answers: the export, and how many pages its snapshot has. */
export interface ImageExport {
  readonly handle: ImageExportHandle;
  /**
   * The snapshot's page count: plan the export against it, not against a
   * page count read before the queued edits settled.
   */
  readonly pageCount: number;
}

/** How `Engine.renderPage` draws a page; left out, a page is drawn whole. */
export interface RenderPageOptions {
  /**
   * Leaves out the annotations the file carries, for a reading view. Form
   * fields are form data and are drawn either way. Only the picture changes:
   * the document, and what a save or an export writes, keep them.
   */
  readonly hideAnnotations?: boolean;
}

/** What the UI may ask the engine to do. */
export interface Engine {
  /**
   * Opens `bytes` (with `password` for an encrypted document). Documents
   * already open stay open: the caller closes each one it no longer shows.
   */
  open(bytes: Uint8Array, password?: string): Promise<OpenedDocument>;
  /**
   * Renders a whole page of `document` at `dpi` (72 = one pixel per PDF
   * point). Rejects (`DocumentNotFound`) once that document was closed.
   */
  renderPage(document: DocumentHandle, pageIndex: number, dpi: number, options?: RenderPageOptions): Promise<RenderedPage>;
  /** Closes `document`; closing one that is not open does nothing. */
  close(document: DocumentHandle): Promise<void>;
  /**
   * The document with every edit applied, as a complete PDF that keeps the
   * document's own encryption. A document whose signatures the save would
   * break rejects with `SignaturesWouldBeInvalidated` unless
   * `invalidateSignatures` says the user was told. Rejects with `SaveFailed`
   * when the bytes cannot be written.
   */
  saveToBytes(document: DocumentHandle, invalidateSignatures: boolean): Promise<Uint8Array>;
  /**
   * Whether `document` holds anything from an encrypted PDF: it is one (or
   * opened with a password, or restricts without one), or it has pages
   * imported from one, or content pasted from one (an undone paste counts
   * while a redo can bring it back). The core's rule. A host never writes
   * such a document's `saveToBytes` anywhere the user did not choose, such
   * as a crash-recovery copy: it would be stored there decrypted.
   */
  holdsEncryptedContent(document: DocumentHandle): Promise<boolean>;
  /**
   * Records one edit as one undo step and answers with the document as it is
   * now. Renders and text reads after it already show a page edit; an
   * annotation edit changes no pixels (the UI draws `annotations`); a fill
   * does, and renders after it already show it. Rejects with
   * `EditNotPermitted` (no assembly permission for a page edit, no annotate
   * permission for an annotation edit or a fill), `PageIndexOutOfBounds`,
   * `AnnotationNotFound`, `FormFieldNotFound`, `EncodingGap`, `InvalidImage`
   * or `UnsupportedOperation`, recording nothing.
   */
  applyEdit(document: DocumentHandle, edit: Edit): Promise<EditedDocument>;
  /** Takes back the last edit (nothing, when there is none). Same answer as `applyEdit`. */
  undo(document: DocumentHandle): Promise<EditedDocument>;
  /** Re-applies the last undone edit (nothing, when there is none). */
  redo(document: DocumentHandle): Promise<EditedDocument>;
  /**
   * Opens `bytes` as an import source (with `password` for an encrypted one)
   * and keeps it until `importPrepared` takes it or `discardImport` drops it.
   * Changes no document. Rejects with `PasswordRequired` or `WrongPassword`
   * when the source needs a password `password` is not (ask, then call
   * again), and `UnsupportedOperation` when it forbids copying its pages, has
   * none, or carries something an import cannot graft.
   */
  prepareImport(bytes: Uint8Array, password?: string): Promise<PreparedImport>;
  /** Drops a prepared source (an abandoned pick); dropping an unknown one does nothing. */
  discardImport(id: number): Promise<void>;
  /**
   * Adds every page of the prepared sources `ids`, in that order, at `index`
   * (the page count appends), as ONE undo step, and answers like `applyEdit`.
   * All or nothing: rejects with `EditNotPermitted`, `UnsupportedOperation`
   * or `PageIndexOutOfBounds` leaving every source prepared.
   */
  importPrepared(document: DocumentHandle, ids: readonly number[], index: number): Promise<ImportedDocument>;
  /**
   * Puts a copy of the `count` pages starting at `from` right after them, as
   * ONE undo step, with the unsaved edits drawn on them. Rejects with
   * `EditNotPermitted`, `PageIndexOutOfBounds`, `UnsavedPageEdits` (a
   * protected document has edits on its pages that are not saved yet) or
   * `UnsupportedOperation` (a page that cannot be copied: a signature, an
   * XFA form, layers), leaving the document as it was.
   */
  duplicatePages(document: DocumentHandle, from: number, count: number): Promise<DuplicatedDocument>;
  /**
   * Every match of `query` (the core's search), in page order: case-sensitive
   * unless `options` says otherwise. An empty query matches nothing. Rejects with `TextExtractionDenied`
   * when the document withholds its text.
   */
  search(document: DocumentHandle, query: string, options?: SearchOptions): Promise<SearchHit[]>;
  /**
   * The text between the characters nearest `anchor` and `focus` on one
   * page, in either order; empty when they meet or the page has no text.
   * Same refusal as `search`.
   */
  selectText(document: DocumentHandle, pageIndex: number, anchor: PagePoint, focus: PagePoint): Promise<TextSelection>;
  /** The word under `point`; empty on whitespace. Same refusal as `search`. */
  selectWord(document: DocumentHandle, pageIndex: number, point: PagePoint): Promise<TextSelection>;
  /** The session's annotations as they are now (what every `EditedDocument` carries). */
  annotations(document: DocumentHandle): Promise<Annotation[]>;
  /** Every comment, page by page: the file's own first, then the session's notes. Never refused for permissions. */
  comments(document: DocumentHandle): Promise<Comment[]>;
  /**
   * The same comments with the replies under what they answer, each with its
   * kind, its colour and whether it is resolved. Page by page; on a page, in
   * the file's order. Never refused for permissions: whoever takes the text
   * out of the document checks `textExtractionAllowed` first.
   */
  commentThreads(document: DocumentHandle): Promise<CommentThread[]>;
  /**
   * The document's form fields in `/Fields` order (the opened file's own
   * included, so not empty at open), each on the page as drawn: what every
   * `EditedDocument` carries. Never refused for permissions.
   */
  formFields(document: DocumentHandle): Promise<FormField[]>;
  /**
   * How `contents` lays out in a free-text box `widthPt` x `heightPt` (the
   * box's own frame): what the box will look like once added. Empty text is
   * fine; rejects with `EncodingGap` for a character its font cannot show.
   * `style`: as for `addFreeText`.
   */
  freeTextLayout(contents: string, widthPt: number, heightPt: number, style?: Partial<FreeTextStyle>): Promise<FreeTextLayout>;
  /**
   * The box the core gives an image stamp dropped or pasted at `anchor` on a
   * page: the image's own proportions, its longest side two inches, the
   * image's own top-left corner at the anchor (on a page drawn turned, the
   * box's drawn corner turned with it, as in the native shells). Pass it to
   * an `addStamp` edit. The image
   * is copied, not transferred. Rejects with `InvalidImage`.
   */
  stampPlacement(document: DocumentHandle, pageIndex: number, image: Uint8Array, anchor: PagePoint): Promise<PageRect>;
  /** Every preset a compress dialog may offer, strongest-preserving first: the core's own list. */
  compressPresets(): Promise<CompressPreset[]>;
  /**
   * Why `document` cannot be compressed, or `null` when it can (today only
   * an encrypted document: the web keeps a document's protection on every
   * save). Ask before offering to run.
   */
  compressionRefusal(document: DocumentHandle): Promise<CompressRefusal | null>;
  /**
   * Whether compressing breaks a signature the file carries: `true` for a
   * signed file even with nothing edited (a compressed save is always a full
   * rewrite), where an ordinary save would not ask. When `true`,
   * `saveCompressedToBytes` rejects with `SignaturesWouldBeInvalidated`
   * unless `invalidateSignatures` says the user agreed.
   */
  compressionInvalidatesSignatures(document: DocumentHandle): Promise<boolean>;
  /**
   * The document with every edit applied, compressed as far as `preset`
   * allows. Records no edit. A refused compression is not a rejection: it
   * answers the ordinary save with `reduced` false and the reason in
   * `refusals`. Rejects with `SignaturesWouldBeInvalidated`, `SaveFailed`,
   * or `UnsupportedOperation` for a preset the core does not have.
   */
  saveCompressedToBytes(
    document: DocumentHandle,
    preset: CompressPreset,
    invalidateSignatures: boolean,
  ): Promise<CompressedDocument>;
  /**
   * The document's properties as the next save would write them: the last
   * pending change's, else the file's own. Answers however restricted the
   * document is.
   */
  documentProperties(document: DocumentHandle): Promise<DocumentProperties>;
  /**
   * Why `document`'s properties cannot be changed, as the core's lower-case
   * clause, or `null` when they can: its permissions withhold modification
   * (the gate the native shells ask). Ask before offering to edit.
   */
  metadataRefusal(document: DocumentHandle): Promise<string | null>;
  /**
   * Why an editor of `document`'s page content cannot be offered, as the
   * core's lower-case sentence, or `null` when it can: the content edit's own
   * gate (its permissions withhold modification, or its encryption cannot
   * survive the full rewrite a content edit forces), then the text
   * permission every content read is behind.
   */
  contentEditingRefusal(document: DocumentHandle): Promise<string | null>;
  /**
   * Why `document`'s form fields cannot be created, moved, resized, renamed
   * or removed, as the core's lower-case clause, or `null` when they can
   * (the annotate and modify-contents permissions; filling may still be
   * allowed: see `formFillAllowed`). Ask before offering to add a field.
   */
  formFieldEditingRefusal(document: DocumentHandle): Promise<string | null>;
  /**
   * What page `pageIndex` paints — its text runs, images and vector paths —
   * as the reader sees it, every pending content edit laid on. Parsed on
   * every call (cache by page id, `paintRevision` and
   * `contentBaseGeneration`). Rejects with `TextExtractionDenied` or
   * `PageIndexOutOfBounds`.
   */
  readPageContent(document: DocumentHandle, pageIndex: number): Promise<PageContent>;
  /** The text blocks on a page, one line each. Same refusals as `readPageContent`. */
  readTextBlocks(document: DocumentHandle, pageIndex: number): Promise<TextBlock[]>;
  /** The text blocks on a page, stacked lines joined into paragraphs. Same refusals as `readPageContent`. */
  readParagraphBlocks(document: DocumentHandle, pageIndex: number): Promise<TextBlock[]>;
  /**
   * How run `runId` on a page looks, or `null` when the file cannot say (a
   * run only a pending insertion added). Rejects with `UnsupportedOperation`
   * for an id the page does not hold now, else as `readPageContent`.
   */
  textRunStyle(document: DocumentHandle, pageIndex: number, runId: number): Promise<TextRunStyle | null>;
  /** Each font a page declares, `/BaseFont` by resource name (raw). Same refusals as `readPageContent`. */
  pageFontFamilies(document: DocumentHandle, pageIndex: number): Promise<Record<string, string>>;
  /** The base every content read is valid against (see `EditedDocument.contentBaseGeneration`). */
  contentBaseGeneration(document: DocumentHandle): Promise<number>;
  /**
   * How run `runId` looks now — a queued restyle included — and which styles
   * can come off it: what bold / italic / underline toggles show. `null`
   * when the file cannot say. Same refusals as `textRunStyle`.
   */
  textRunLook(document: DocumentHandle, pageIndex: number, runId: number): Promise<TextRunLookState | null>;
  /**
   * The font program run `runId`'s font embeds, or `null` for one that
   * embeds none (a standard-14 font) or a run only a pending edit holds.
   * Same refusals as `textRunStyle`.
   */
  textRunFontProgram(document: DocumentHandle, pageIndex: number, runId: number): Promise<FontProgram | null>;
  /**
   * How the runs `runIds` of a page look now, every pending edit included,
   * and what of it can be changed; `null` when the page cannot say. Rejects
   * as `readPageContent`, then with `UnsupportedOperation` for no runs or an
   * id the page does not hold now.
   */
  textOffer(document: DocumentHandle, pageIndex: number, runIds: readonly number[]): Promise<TextOffer | null>;
  /**
   * The format of the runs `runIds` of a page, every pending edit included,
   * to give to other text (`giveTextFormat`). It only reads. Rejects as
   * `textOffer`, then with `FormatMixed` when nothing about them is the same
   * and `FormatUnreadable` when the page cannot say.
   */
  copyTextFormat(document: DocumentHandle, pageIndex: number, runIds: readonly number[]): Promise<TextFormat>;
  /**
   * Which ways `members` of a page can go in the order it paints things,
   * every pending edit included; `null` when the page cannot say without
   * trying. Rejects as `readPageContent`, then with `UnsupportedOperation`
   * for an empty selection or an item the page does not hold now.
   */
  restackOffer(document: DocumentHandle, pageIndex: number, members: ContentMembers): Promise<RestackOffer | null>;
  /**
   * Whether `members` of a page can be mirrored and turned, and the angle one
   * image alone is at, every pending edit included. Rejects as
   * `readPageContent`, then with `UnsupportedOperation` for an empty selection
   * or an item the page does not hold now.
   */
  transformOffer(document: DocumentHandle, pageIndex: number, members: ContentMembers): Promise<TransformOffer>;
  /**
   * Whether image `imageId` on a page can be cropped, how much of it is hidden
   * and where the whole of it is, every pending edit included. Rejects as
   * `readPageContent`, then with `UnsupportedOperation` for an image the page
   * does not hold now.
   */
  cropOffer(document: DocumentHandle, pageIndex: number, imageId: number): Promise<CropOffer>;
  /**
   * `renderPage` with nothing of image `imageId` hidden: what to show while it
   * is being cropped. No edit, and as dear as one. Rejects as `cropOffer`, and
   * where the crop could not be taken off without saving first.
   */
  renderUncropped(document: DocumentHandle, pageIndex: number, imageId: number, dpi: number, options?: RenderPageOptions): Promise<RenderedPage>;
  /**
   * Whether image `imageId` on a page could be replaced now: ask before
   * opening a file picker. Rejects with `EditNotPermitted` when the
   * document forbids content changes, or `UnsupportedOperation` for an image
   * with an unsaved edit in a session that cannot take a checkpoint, an
   * image the page does not paint now, or a picture undo could not put back;
   * else as `readPageContent`.
   */
  checkImageReplacement(document: DocumentHandle, pageIndex: number, imageId: number): Promise<void>;
  /**
   * Copies `members` of page `pageIndex` into a clip, leaving the page as it
   * is (nothing to undo); members with an unsaved edit are copied as they
   * read now. With `forCut`, asks a cut's permission — text extraction and
   * content editing, `EditNotPermitted` otherwise — instead of the copy's
   * (`TextExtractionDenied`); the cut's removal is a `removeContentSelection`
   * edit that follows. Then `PageIndexOutOfBounds`, or
   * `UnsupportedOperation` for an empty selection or an item the page does
   * not hold now.
   */
  copyContentSelection(document: DocumentHandle, pageIndex: number, members: ContentMembers, forCut?: boolean): Promise<ContentClip>;
  /** The core's starting looks for a text and a picture watermark. */
  watermarkDefaults(): Promise<WatermarkDefaults>;
  /**
   * Why no watermark can be stamped on `document`, as the core's lower-case
   * clause, or `null` when one can: its permissions withhold modification,
   * or its encryption cannot survive the rewrite a stamp forces (the gate
   * the native shells ask). Ask before offering to stamp.
   */
  watermarkRefusal(document: DocumentHandle): Promise<string | null>;
  /**
   * Why `document` cannot be protected, as the core's lower-case clause, or
   * `null` when it can (today only a document whose permissions withhold
   * modification). Ask before offering to run.
   */
  protectionRefusal(document: DocumentHandle): Promise<string | null>;
  /**
   * Whether the protected copy breaks a signature the file carries. When
   * `true`, `protectToBytes` rejects with `SignaturesWouldBeInvalidated`
   * unless `invalidateSignatures` says the user agreed.
   */
  protectionInvalidatesSignatures(document: DocumentHandle): Promise<boolean>;
  /**
   * The document with every edit applied, written under new AES-128
   * protection with every permission granted (the bytes, transferred, not
   * copied). Records no edit, and the open document's own protection does
   * not change. Rejects with `InvalidPasswords` (one is missing, or both are
   * the same: the core's sentence), `EditNotPermitted` (see
   * `protectionRefusal`), `SignaturesWouldBeInvalidated` or `SaveFailed`.
   * The engine keeps neither password.
   */
  protectToBytes(
    document: DocumentHandle,
    passwords: ProtectionPasswords,
    invalidateSignatures: boolean,
  ): Promise<Uint8Array>;
  /**
   * Whether removing `document`'s password needs its permissions password
   * typed: `true` when it was opened with its open password, or with none
   * (an empty open password); `false` when it was opened with the
   * permissions password. Only the owner may lift the protection. Rejects
   * with `UnsupportedOperation` when there is no password to remove. Ask
   * before offering to run.
   */
  unprotectionNeedsPermissionsPassword(document: DocumentHandle): Promise<boolean>;
  /**
   * Whether the unprotected copy breaks a signature the file carries (it is
   * always a full rewrite). When `true`, `unprotectToBytes` rejects with
   * `SignaturesWouldBeInvalidated` unless `invalidateSignatures` says the
   * user agreed.
   */
  unprotectionInvalidatesSignatures(document: DocumentHandle): Promise<boolean>;
  /**
   * The document with every edit applied and its encryption removed (the
   * bytes, transferred, not copied). `permissionsPassword` is what was typed
   * when `unprotectionNeedsPermissionsPassword` said so (`null` otherwise):
   * the core checks it against the document's own encryption and never
   * keeps it. Records no edit, and the open document stays protected.
   * Rejects with `UnsupportedOperation` (no password to remove),
   * `EditNotPermitted` (the permissions password is needed and none was
   * given), `WrongPassword` (it is not this document's),
   * `SignaturesWouldBeInvalidated` or `SaveFailed`.
   */
  unprotectToBytes(
    document: DocumentHandle,
    permissionsPassword: string | null,
    invalidateSignatures: boolean,
  ): Promise<Uint8Array>;
  /**
   * Unlocks the `.pfx`/`.p12` file in `bytes` with `password` (the bytes
   * are transferred, and the caller's buffer detached). The engine keeps the
   * certificate, not the password. Rejects with `WrongPassword` (which also
   * covers a file that is not PKCS#12) or `UnsupportedOperation` (the file
   * opens but cannot sign; the message says why, and asking for the password
   * again would not help).
   */
  openSigningCertificate(bytes: Uint8Array, password: string): Promise<SigningCertificate>;
  /** Drops an unlocked certificate and its keys; `false` when `id` holds nothing. */
  closeSigningCertificate(id: number): Promise<boolean>;
  /**
   * Why `document` cannot be signed, as the core's lower-case clause, or
   * `null` when it can: its permissions withhold form authoring, or it has
   * no pages. Ask before offering to sign.
   */
  signingRefusal(document: DocumentHandle): Promise<string | null>;
  /**
   * The document signed as `identityId` from certificate `certificate`, as
   * the bytes of a new file: every pending edit saved in first, then the
   * signature appended as an incremental update. Records no edit. Rejects
   * with `EditNotPermitted` (see `signingRefusal`), `PageIndexOutOfBounds`,
   * `SignaturesWouldBeInvalidated` (the pending edits would break a
   * signature the file carries: save them first, or undo them),
   * `SaveFailed`, and `UnsupportedOperation` otherwise.
   */
  signToBytes(
    document: DocumentHandle,
    certificate: number,
    identityId: string,
    placement: SignaturePlacement,
  ): Promise<Uint8Array>;
  /**
   * Every digital signature `document` carries, each checked offline: the
   * bytes it covers, and its signer against `trusted` (DER certificates the
   * user trusts; any that do not parse are ignored). Read from the file as
   * opened, so pending edits never show as a broken signature
   * (`pendingEdits` says when there are some). Rejects with
   * `UnsupportedOperation` when the file's signatures cannot be read at all.
   */
  readSignatures(document: DocumentHandle, trusted: readonly Uint8Array[]): Promise<DocumentSignatures>;
  /** The DER certificate in `der`, described for a trust list; `null` when it is not one. */
  describeCertificate(der: Uint8Array): Promise<CertificateInfo | null>;
  /** Every format an image export may write (`png`, `jpeg`): the core's own list. */
  imageExportFormats(): Promise<ImageExportFormat[]>;
  /**
   * Reads a one-based page selection (`"1-3,7"`) into ascending,
   * deduplicated zero-based positions — the core's grammar, the one every
   * shell asks. Rejects with `InvalidPageSelection`, whose message is the
   * core's sentence for the person who typed it.
   */
  parsePageSelection(input: string, totalPages: number): Promise<number[]>;
  /**
   * The file each of `pages` (zero-based) is exported under, named after the
   * document by the core: `report.pdf` page 3 of 12 as JPEG is
   * `report-03.jpg`. Always one path component.
   */
  pageImageFileNames(
    documentName: string,
    pages: readonly number[],
    totalPages: number,
    format: ImageExportFormat,
  ): Promise<string[]>;
  /**
   * The first of `pages` (zero-based, the document's current order) whose
   * whole page at `dpi` is over the raster ceiling every render enforces,
   * or `null` when all fit. Ask before an export starts, so the page is
   * named up front.
   */
  firstPageTooLargeToExport(document: DocumentHandle, pages: readonly number[], dpi: number): Promise<number | null>;
  /**
   * Starts an image export: a snapshot of what a save would write now (every
   * pending edit, annotation and fill in it; a signature is not asked about,
   * since nothing is written), which every page of the export is drawn from.
   * Records no edit. Rejects with `UnsupportedOperation` when the document
   * withholds extracting its pages. End it with `closeImageExport`.
   */
  openImageExport(document: DocumentHandle): Promise<ImageExport>;
  /**
   * One page of an export, rendered at `dpi` and encoded as `format` by the
   * core: the bytes of the image file (transferred, not copied). Rejects
   * with `DocumentNotFound` for an export that is not open,
   * `PageIndexOutOfBounds`, and `RenderFailed` for a page over the raster
   * ceiling.
   */
  exportPageImage(
    exportHandle: ImageExportHandle,
    pageIndex: number,
    dpi: number,
    format: ImageExportFormat,
  ): Promise<Uint8Array>;
  /** Ends an export, freeing its snapshot. `false` if it was not open. */
  closeImageExport(exportHandle: ImageExportHandle): Promise<boolean>;
  /**
   * Starts a print — **for printing only**, not a way to export: the same
   * snapshot as `openImageExport` (what a save would write now), drawn with
   * `exportPageImage` and ended with `closeImageExport`, but behind the
   * print permission (`DocumentInfo.printAllowed`) instead of the extraction
   * one: refused with `UnsupportedOperation` when the document withholds
   * printing. Its pages are drawn at 150 DPI at most: a finer `exportPageImage` on it is refused with
   * `UnsupportedOperation`, so a document that withholds extraction cannot
   * be drawn at export quality through it.
   */
  openPrintSnapshot(document: DocumentHandle): Promise<ImageExport>;
  /**
   * Why no page of `document` can be extracted (or split off), as the core's
   * sentence, or `null` when they can: its permissions withhold extracting
   * (`/P` bit 5, not page assembly: the open document does not change), or
   * its encryption cannot survive the rewrite a new page set needs (opened
   * with only one of its two passwords). Ask before offering to run.
   */
  extractionRefusal(document: DocumentHandle): Promise<string | null>;
  /** Whether the file as opened is signed: an extracted copy's signature no longer verifies. */
  extractSourceIsSigned(document: DocumentHandle): Promise<boolean>;
  /**
   * A new PDF of `pages` (zero-based, ascending and unique, in the
   * document's current order) with every pending edit applied, protected as
   * the source is (the bytes, transferred, not copied). Records no edit.
   * Rejects with `InvalidPageSelection` (empty, out of order),
   * `PageIndexOutOfBounds`, `UnsupportedOperation` (see
   * `extractionRefusal`) or `SaveFailed`.
   */
  extractPages(document: DocumentHandle, pages: readonly number[]): Promise<Uint8Array>;
  /**
   * Why the annotations of `document` cannot be flattened, as the core's
   * sentence, or `null` when they can: its permissions withhold changing
   * the pages or the annotations (`/P` bits 4 and 6), or its encryption
   * cannot survive the rewrite (opened with only one of its two passwords).
   * Ask before offering to run.
   */
  flattenRefusal(document: DocumentHandle): Promise<string | null>;
  /**
   * A new PDF with every pending edit applied and the annotations drawn
   * into the pages, protected as the source is (the bytes, transferred, not
   * copied). Links, form fields, attachments, redaction marks and hidden
   * annotations stay as they are. Records no edit. Rejects with
   * `EditNotPermitted` or `UnsupportedOperation` (see `flattenRefusal`), or
   * `SaveFailed`.
   */
  flattenToBytes(document: DocumentHandle): Promise<FlattenedDocument>;
  /**
   * The parts a split at `cuts` (one-based "split after page" positions,
   * `"3,7"`) makes of a document of `totalPages` named `documentName` — the
   * core's grammar and names, as on every shell. Rejects with
   * `InvalidPageSelection`, whose message is the core's sentence for the
   * person who typed it (one page, no cut, a cut after the last page).
   */
  planSplit(cuts: string, totalPages: number, documentName: string): Promise<SplitPart[]>;
  /**
   * A new PDF with one page per image of `images` (PNG or JPEG bytes,
   * transferred, not copied), in order, laid out as `options` says; no
   * document needs to be open. An image the core cannot read (`unreadable`,
   * naming its position) and a batch past the core's memory budget
   * (`tooLarge`) are outcomes, never a partial PDF. Rejects with
   * `UnsupportedOperation` (no images) or `SaveFailed`.
   */
  imagesToPdf(images: readonly Uint8Array[], options: ImagesToPdfOptions): Promise<ImagesToPdfResult>;
}

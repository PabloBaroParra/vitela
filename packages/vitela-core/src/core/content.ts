// Domain types of a page's content and its edits (B26 T-258b, T-259..T-262):
// what a page paints as the core reads it, how a run looks, the font program
// it embeds, the edits of a run, a text block, an image or a selection of
// them, and the content clipboard's clip. Re-exported by `types.ts` (the
// engine's interface uses them) and by the package entry.

import type { PagePoint, PageRect, Rgb } from './types.js';

/** How a text run's font is held: the 14 standard fonts, an embedded simple font, or a composite (CID) font. */
export type ContentFontKind = 'standard14' | 'embeddedSimple' | 'embeddedComposite';

/**
 * One run of text a page paints, as the reader sees it (every pending
 * content edit laid on). `id` is valid against the read it came from: read
 * again after an edit, or when `contentBaseGeneration` changes.
 */
export interface ContentRun {
  readonly kind: 'run';
  readonly id: number;
  readonly pageIndex: number;
  /** On the page as drawn (top-left origin, `/Rotate` applied). */
  readonly rect: PageRect;
  /** The font's key in the page's resources (`F1`); its `/BaseFont` is in `pageFontFamilies`. */
  readonly fontName: string;
  readonly fontKind: ContentFontKind;
  readonly text: string;
  /** Whether its text decoded fully, so it could be retyped (the core's rule). */
  readonly editable: boolean;
  /** Whether it exists only because of an unsaved edit: an insertion or a paste not saved yet. */
  readonly pending: boolean;
}

/** One image a page paints. */
export interface ContentImage {
  readonly kind: 'image';
  readonly id: number;
  readonly pageIndex: number;
  readonly rect: PageRect;
  /** Its samples sit in the content stream rather than in an XObject. */
  readonly inline: boolean;
  /** Whether it exists only because of an unsaved edit. */
  readonly pending: boolean;
}

/** One vector path a page paints: a rule, a border, a shaded box. */
export interface ContentPath {
  readonly kind: 'path';
  readonly id: number;
  readonly pageIndex: number;
  /** The geometry's box without the stroke's width: a hairline rule's is zero high. */
  readonly rect: PageRect;
  readonly paint: 'stroke' | 'fill' | 'fillAndStroke';
  /** Whether it exists only because of an unsaved edit. */
  readonly pending: boolean;
}

export type ContentItem = ContentRun | ContentImage | ContentPath;

/** Everything one page paints, each kind in paint order. */
export interface PageContent {
  readonly runs: readonly ContentRun[];
  readonly images: readonly ContentImage[];
  readonly paths: readonly ContentPath[];
}

/** One line of a `TextBlock`. */
export interface TextLine {
  /** The member runs' ids, left to right. */
  readonly runIds: readonly number[];
  readonly rect: PageRect;
  readonly text: string;
}

/** Runs a reader sees as one piece of text: one line, or a paragraph of stacked lines. */
export interface TextBlock {
  /** The member runs' ids, line by line from the top. */
  readonly runIds: readonly number[];
  readonly rect: PageRect;
  /** The lines' text joined with a line break. */
  readonly text: string;
  readonly lines: readonly TextLine[];
  /** The mean baseline-to-baseline distance in points; `null` for one line. */
  readonly leadingPt: number | null;
  readonly alignment: 'left' | 'center' | 'right';
}

/** How a run looks on its page (the core's reading of the file). */
export interface TextRunStyle {
  /** The font's `/BaseFont`, raw (`ABCDEF+Vera-Bold`); empty when it names none. */
  readonly baseFont: string;
  /** The size a reader sees, in points. */
  readonly fontSizePt: number;
  /** The fill colour. */
  readonly color: Rgb;
  /** Extra space after each glyph, in points. */
  readonly charSpacingPt: number;
  /** 1 is unscaled. */
  readonly horizontalScale: number;
  readonly bold: boolean;
  readonly italic: boolean;
  /** The text rendering mode: 0 fills, 2 fills and strokes (a faked bold). */
  readonly renderMode: number;
}

/**
 * The four face toggles a content editor offers for a run: what the reader
 * should see, not how it is painted (the core picks a sibling face or
 * synthesizes one when it writes the change).
 */
export interface TextRunLook {
  readonly bold: boolean;
  readonly italic: boolean;
  readonly underline: boolean;
  readonly strike: boolean;
}

/** How a run looks now (a queued restyle included), and which styles can come off it. */
export interface TextRunLookState extends TextRunLook {
  /** `false` only for a run painted in a bold font whose page has no regular sibling: un-bolding is never faked. */
  readonly canRemoveBold: boolean;
  /** The same, for italic. */
  readonly canRemoveItalic: boolean;
}

/** What kind of program a font embeds: a browser's `FontFace` takes `trueType` and `openType`. */
export type FontProgramFormat = 'trueType' | 'openType' | 'cff' | 'type1';

/** A font program the file embeds, decoded. */
export interface FontProgram {
  readonly format: FontProgramFormat;
  readonly bytes: Uint8Array;
}

/**
 * An edit of a text run a page's content read handed out (`runId`, valid
 * against that read), on page position `page`. Page content: one undo step
 * that the pixels show at once and `paintRevision` moves for. A second
 * retype or move of the same run folds into its step; an edit that changes
 * nothing (the same text, a zero move, the look the runs have) records
 * nothing. `dx, dy` are on the page as drawn (points, y down). A restyle
 * gives every run of `runIds` the look `look`, as one step. Rejects as
 * `contentEditingRefusal` says (`EditNotPermitted`, or
 * `TextExtractionDenied`), then `PageIndexOutOfBounds`,
 * `UnsupportedOperation` for a run the page does not hold now, or
 * `EncodingGap` for a character the run's font cannot show.
 */
export type TextRunEdit =
  | { readonly kind: 'retypeTextRun'; readonly page: number; readonly runId: number; readonly text: string }
  | { readonly kind: 'moveTextRun'; readonly page: number; readonly runId: number; readonly dx: number; readonly dy: number }
  | { readonly kind: 'removeTextRun'; readonly page: number; readonly runId: number }
  | { readonly kind: 'restyleTextRuns'; readonly page: number; readonly runIds: readonly number[]; readonly look: TextRunLook };

/**
 * An edit of text as a block (T-261), on page position `page`. Page content:
 * one undo step that the pixels show at once and `paintRevision` moves for.
 *
 * - `retypeTextBlock` shows `text` in place of the block made of `runIds`
 *   — a block's runs exactly as `readParagraphBlocks` lists them, valid
 *   against that read. A paragraph wraps every typed line to its width
 *   (each line break is the reader's), lines it grows painted like its own;
 *   a one-line block puts all of the text in its first run; text with
 *   nothing to show removes the block. A second retype of the same block
 *   folds into its step; the text it already shows records nothing.
 * - `insertText` paints `text`, one line, in Helvetica at `sizePt` (1–72),
 *   its top-left corner at `at` (on the page as drawn, points, y down).
 *
 * Rejects as `contentEditingRefusal` says (`EditNotPermitted`, or
 * `TextExtractionDenied`), then `PageIndexOutOfBounds`,
 * `UnsupportedOperation` for runs that are not one block now, or an
 * insertion with nothing to show, a line break or a size out of range, or
 * `EncodingGap` for a character the font cannot show.
 */
export type TextBlockEdit =
  | { readonly kind: 'retypeTextBlock'; readonly page: number; readonly runIds: readonly number[]; readonly text: string }
  | { readonly kind: 'insertText'; readonly page: number; readonly at: PagePoint; readonly text: string; readonly sizePt: number };

/**
 * An edit of an image a page's content read handed out (`imageId`, valid
 * against that read), on page position `page`, or of a new one. Page
 * content: one undo step that the pixels show at once and `paintRevision`
 * moves for. A second move or resize of the same image folds into its
 * queued edit and is still an undo step of its own; one that changes nothing (a zero move, the box it has) records nothing.
 * Geometry is on the page as drawn (points, y down): `dx, dy` a move, `rect`
 * the box a resize paints it into, `at` the top-left corner of an inserted
 * image, whose size is the core's (its own proportions, the longest side two
 * inches). `bytes` are an encoded PNG or JPEG; ask `checkImageReplacement`
 * before a replacement is chosen. Rejects as `contentEditingRefusal` says
 * (`EditNotPermitted`, or `TextExtractionDenied`), then
 * `PageIndexOutOfBounds`, `UnsupportedOperation` for an image the page does
 * not hold now or a box with no area, or `InvalidImage` for bytes that do
 * not decode.
 */
export type ImageEdit =
  | { readonly kind: 'moveImage'; readonly page: number; readonly imageId: number; readonly dx: number; readonly dy: number }
  | { readonly kind: 'resizeImage'; readonly page: number; readonly imageId: number; readonly rect: PageRect }
  | { readonly kind: 'removeImage'; readonly page: number; readonly imageId: number }
  | { readonly kind: 'replaceImage'; readonly page: number; readonly imageId: number; readonly bytes: Uint8Array }
  | { readonly kind: 'insertImage'; readonly page: number; readonly at: PagePoint; readonly bytes: Uint8Array };

/**
 * An edit of a vector path a page's content read handed out (`pathId`,
 * valid against that read), on page position `page`: a rule, a border, a
 * shaded box. Page content: one undo step that the pixels show at once and
 * `paintRevision` moves for. A second move or resize of the same path, or
 * its removal, folds into its queued edit and is still an undo step of its
 * own; one that changes nothing (a zero move,
 * the box it has) records nothing. Geometry is on the page as drawn (points,
 * y down): `dx, dy` a move, `rect` the box a resize reshapes it into. A
 * resize keeps the line width; a side the path is flat along (a rule's
 * height) stays flat whatever `rect` gives it, and one it has may not go to
 * nothing. Rejects as `contentEditingRefusal` says (`EditNotPermitted`, or
 * `TextExtractionDenied`), then `PageIndexOutOfBounds`, or
 * `UnsupportedOperation` for a path the page does not hold now or a box
 * that takes a side it has to nothing.
 */
export type PathEdit =
  | { readonly kind: 'movePath'; readonly page: number; readonly pathId: number; readonly dx: number; readonly dy: number }
  | { readonly kind: 'resizePath'; readonly page: number; readonly pathId: number; readonly rect: PageRect }
  | { readonly kind: 'removePath'; readonly page: number; readonly pathId: number };

/** The members of a selection on one page, by the ids that page's content read handed out. */
export interface ContentMembers {
  readonly runIds: readonly number[];
  readonly imageIds: readonly number[];
  readonly pathIds: readonly number[];
}

/**
 * Why some text cannot be changed as asked. Of any text: it paints nothing
 * (`invisible`), the page paints through it (`clips`), only its outline is
 * drawn (`outlineOnly`), its font draws its letters itself (`drawnGlyphs`),
 * the page draws it more than once (`drawnAgain`), it is drawn with no size at
 * all (`noSize`), its colour comes from outside it (`borrowedColor`), the
 * size asked for is none it can have (`sizeOutOfRange`), or the letter spacing
 * is not -0.2 to 1 times its size (`letterSpacingOutOfRange`).
 *
 * Of the lines of a paragraph: they are not the whole of one
 * (`notOneParagraph`), a line has other text next to it (`sharedLine`), the
 * text is drawn twice in the same place (`paintedTwice`), other text is
 * between the lines or where they would go (`inTheWay`), there is text beside
 * them as in columns, which holds their spacing (`textBeside`), they are not
 * level on the page as it is shown (`notLevel`), the page draws them as part
 * of one piece (`inForm`), they might leave the page or the area they show in
 * (`clipped`), or the line spacing asked for is not 0.9 to 2.4 times the text
 * size (`spacingOutOfRange`). Of justifying them: the spaces between their
 * words cannot be widened (`noSpaces`), a line is too short to fill the width
 * (`gapsTooWide`), or the file's own justified words cannot be put closer
 * again, so they can only stay so (`wordsPutApart`). Of another font: some
 * letters cannot be written in it (`lettersMissing`).
 *
 * `other` is a reason of the core's this version has no name for.
 */
export type TextStyleRefusal =
  | 'invisible'
  | 'clips'
  | 'outlineOnly'
  | 'drawnGlyphs'
  | 'drawnAgain'
  | 'noSize'
  | 'borrowedColor'
  | 'sizeOutOfRange'
  | 'notOneParagraph'
  | 'sharedLine'
  | 'paintedTwice'
  | 'inTheWay'
  | 'textBeside'
  | 'notLevel'
  | 'inForm'
  | 'clipped'
  | 'spacingOutOfRange'
  | 'letterSpacingOutOfRange'
  | 'noSpaces'
  | 'gapsTooWide'
  | 'wordsPutApart'
  | 'lettersMissing'
  | 'other';

/** Where the lines of a paragraph go in the box they share; justified, all but the last fill it. */
export type TextAlignment = 'left' | 'center' | 'right' | 'justified';

/** How the lines of a paragraph are arranged, and what of it can be changed (`null`: it can). */
export interface ParagraphOffer {
  /** Every alignment its lines are at already: several where they are as wide as each other. */
  readonly alignedAs: readonly TextAlignment[];
  /** From one baseline to the next in points, on average. */
  readonly leadingPt: number;
  /** Whether every line is as far below the one above as the next. */
  readonly evenlySpaced: boolean;
  /** Why its lines can be neither aligned nor spaced otherwise. */
  readonly refusal: TextStyleRefusal | null;
  /** Why they cannot be put closer or further apart, where that is all. */
  readonly spacingRefusal: TextStyleRefusal | null;
  /** Why they cannot be justified, where that is all. */
  readonly justifyRefusal: TextStyleRefusal | null;
  /** Why they can only stay justified, where that is all. */
  readonly edgeRefusal: TextStyleRefusal | null;
}

/** How one run looks now, and what of it can be changed (`null`: it can). */
export interface TextRunOffer {
  /** The size a reader sees, in points. */
  readonly sizePt: number;
  /** What is added after each letter in points; less than nothing where they are drawn together. */
  readonly letterSpacingPt: number;
  /** `null` for a colour that cannot be read (a pattern, a separation), which is not black. */
  readonly color: Rgb | null;
  /** Of the size and of the letter spacing: both change the room it takes. */
  readonly sizeRefusal: TextStyleRefusal | null;
  readonly colorRefusal: TextStyleRefusal | null;
}

/** How some text looks (`textOffer`). */
export interface TextOffer {
  /** One per run the page paints the text with: a run written in two fonts for want of a letter is two. */
  readonly runs: readonly TextRunOffer[];
  /** `null` when the runs are not exactly one paragraph of several lines. */
  readonly paragraph: ParagraphOffer | null;
}

/** What to change about texts; what is left out stays as it is. */
export interface TextStyleChange {
  /** 1–1000 points, as the reader sees them. */
  readonly sizePt?: number;
  readonly color?: Rgb;
  /**
   * What is added after each letter in points, -0.2 to 1 times the text size
   * (the one asked for with it, else the one it has). Another size alone
   * leaves it as it is.
   */
  readonly letterSpacingPt?: number;
  /** Where the lines go: only for all of one paragraph of several lines. */
  readonly alignment?: TextAlignment;
  /** From one baseline to the next in points, 0.9 to 2.4 times the text size; as `alignment`. */
  readonly leadingPt?: number;
}

/**
 * Gives every text run among `members`, on page position `page`, what
 * `change` asks for. Page content: one undo step of its own that the pixels
 * show at once and `paintRevision` moves for. Which runs are one text (a
 * line pushed along by its letters, a line spacing that grows with them) is
 * told by the core. Text that changed may be anywhere, so
 * `EditedDocument.styledMembers` says what the members are called after it;
 * the images and shapes among them are not touched, only told again.
 *
 * Rejects as `contentEditingRefusal` says (`EditNotPermitted`, or
 * `TextExtractionDenied`), then `PageIndexOutOfBounds`, or
 * `UnsupportedOperation` for members with no text, an item the page does not
 * hold now, a size or a spacing out of range or text that cannot take the change (ask
 * `textOffer` first; `textStyleRefusal` names the reason, some of which are
 * known only by trying).
 */
export interface TextStyleEdit {
  readonly kind: 'setTextStyle';
  readonly page: number;
  readonly members: ContentMembers;
  readonly change: TextStyleChange;
}

/**
 * The format of a text (`copyTextFormat`): what is the same all along it of
 * these, and nothing of the rest. Its font, its alignment and its line
 * spacing are no part of it. A plain value, of no document: keep it and give
 * it to any text (`giveTextFormat`), where what it does not say stays.
 */
export interface TextFormat {
  /** In points as the reader sees it, to two decimals. */
  readonly sizePt?: number;
  /** What is added after each letter, the same way. */
  readonly letterSpacingPt?: number;
  readonly color?: Rgb;
  readonly bold?: boolean;
  readonly italic?: boolean;
  readonly underline?: boolean;
}

/**
 * Why a format is not copied: the texts have nothing in common, or how they
 * look cannot be read. And why one is not given: that too, or the text's own
 * font is bold, or italic, and the page has no plain one to write it in.
 * Each is the `name` of the error it rejects with (`textFormatRefusal`).
 */
export type TextFormatRefusal = 'FormatMixed' | 'FormatUnreadable' | 'FormatBoldFixed' | 'FormatItalicFixed';

/**
 * Gives `format` to every text run among `members`, on page position `page`.
 * Page content: one undo step whatever changes, whole or not at all, that the
 * pixels show at once and `paintRevision` moves for. What the text has
 * already is left alone, and one that looks so in all of it records nothing.
 * `EditedDocument.formatGiven` says which it was, and what the members are
 * called after it.
 *
 * Rejects as `contentEditingRefusal` says (`EditNotPermitted`, or
 * `TextExtractionDenied`), then `PageIndexOutOfBounds`,
 * `UnsupportedOperation` for members with no text or an item the page does not
 * hold now, a `TextFormatRefusal`, or as `setTextStyle` for text that cannot
 * take the size, the letter spacing or the colour (`textStyleRefusal` names
 * the reason).
 */
export interface TextFormatEdit {
  readonly kind: 'giveTextFormat';
  readonly page: number;
  readonly members: ContentMembers;
  readonly format: TextFormat;
}

/** What a `giveTextFormat` did. */
export interface FormatGiven {
  /** Whether it is a step: not when the text looked so already. */
  readonly changed: boolean;
  /** Its members by the ids their page has for them now, each kind in the order given; `null` when one cannot be told. */
  readonly members: ContentMembers | null;
}

/**
 * Where a selection goes in the order its page paints things, later on top:
 * over the next item that overlaps it, under the next one, over everything or
 * under everything.
 */
export type RestackTo = 'forward' | 'backward' | 'toFront' | 'toBack';

/**
 * Why a selection cannot go one way: nothing over it, or under it, overlaps
 * it; it is over, or under, everything already; or, whichever way, one of its
 * items is drawn inside a form object, is part of tagged content, is cut out
 * by text, or is text shown by an operator that sets the spacing of what
 * follows. Also the `name` of the error a refused `restackContent` rejects
 * with (`restackRefusal`).
 */
export type RestackRefusal =
  | 'RestackNothingAbove'
  | 'RestackNothingBelow'
  | 'RestackAlreadyFront'
  | 'RestackAlreadyBack'
  | 'RestackInForm'
  | 'RestackMarkedContent'
  | 'RestackTextClip'
  | 'RestackSpacingOperator';

/** What each way would do (`restackOffer`): `null` where the selection can go. */
export type RestackOffer = Readonly<Record<RestackTo, RestackRefusal | null>>;

/**
 * Sends every one of `members`, on page position `page`, `to` another place
 * in the order the page paints things; they keep their order among
 * themselves, and nothing moves on the page. Page content: one undo step of
 * its own that the pixels show at once and `paintRevision` moves for.
 * `EditedDocument.restackedMembers` says what the members are called after
 * it: things that overlap cannot be told by their place.
 *
 * Rejects as `contentEditingRefusal` says (`EditNotPermitted`, or
 * `TextExtractionDenied`), then `PageIndexOutOfBounds`,
 * `UnsupportedOperation` for an empty selection or an item the page does not
 * hold now, a `RestackRefusal` (ask `restackOffer` first), or `SaveFirst`
 * for an item with an unsaved edit that only the saved file can tell from
 * another.
 */
export interface RestackEdit {
  readonly kind: 'restackContent';
  readonly page: number;
  readonly members: ContentMembers;
  readonly to: RestackTo;
}

/**
 * What is done to a selection: turned over, `horizontal` swapping its left
 * and right sides as the page is drawn and `vertical` its top and bottom, or
 * turned by so many degrees, clockwise as the page is drawn (a turn may be
 * negative, and any fraction).
 */
export type TransformChange = { readonly mirror: 'horizontal' | 'vertical' } | { readonly turn: number };

/**
 * Why a selection cannot be mirrored or turned: there is text in it; it
 * includes something its page draws in more than one place; its place cannot
 * be read; or, for a turn by anything but quarters, its exact outline cannot.
 * Also the `name` of the error a refused `transformContent` rejects with
 * (`transformRefusal`).
 */
export type TransformRefusal = 'TransformText' | 'TransformDrawnAgain' | 'TransformCollapses' | 'TransformUnmeasured';

/** What a page says of mirroring and turning a selection (`transformOffer`). */
export interface TransformOffer {
  /** `null` where it can be, or where only trying tells. */
  readonly refusal: TransformRefusal | null;
  /**
   * The angle one image alone is at, in degrees clockwise as the page is
   * drawn, over -180 and up to 180; `null` for anything else, which has none.
   * An upright image mirrored left to right is still at 0; mirrored top to
   * bottom it is at 180.
   */
  readonly angle: number | null;
  /** Whether that image's sides do not run along the page's: a `resizeImage` to other proportions would slant it. */
  readonly oblique: boolean;
}

/**
 * Mirrors or turns every one of `members`, images and shapes on page position
 * `page`, about the middle of the box they cover together. Page content: one
 * undo step of its own, never folded into another, that the pixels show at
 * once and `paintRevision` moves for. A turn by none, or by whole ones,
 * records nothing. `EditedDocument.transformedMembers` says what the members
 * are called after it: two that changed places cannot be told by them.
 *
 * Rejects as `contentEditingRefusal` says (`EditNotPermitted`, or
 * `TextExtractionDenied`), then `PageIndexOutOfBounds`,
 * `UnsupportedOperation` for an empty selection, an item the page does not
 * hold now or an angle that is not finite, a `TransformRefusal` (ask
 * `transformOffer` first), or `SaveFirst` for an item with an unsaved edit
 * that only the saved file can tell from another.
 */
export interface TransformEdit {
  readonly kind: 'transformContent';
  readonly page: number;
  readonly members: ContentMembers;
  readonly change: TransformChange;
}

/**
 * A length for each side of an image, in points along the image's own edge.
 * The sides are as the page is drawn: `left` is what is seen on the left,
 * though the page or the image is turned or mirrored.
 */
export interface CropSides {
  readonly left: number;
  readonly top: number;
  readonly right: number;
  readonly bottom: number;
}

/**
 * Why an image cannot be cropped: it is written in the page's own operators;
 * it is drawn inside a form, which the file may use in more than one place;
 * too little of it would stay in sight, or a side is no length (only of a
 * crop asked for); or its place on the page cannot be read (the last two).
 * Also the `name` of the error a refused `cropImage` rejects with
 * (`cropRefusal`).
 */
export type CropRefusal = 'CropInline' | 'CropInForm' | 'CropOutOfRange' | 'CropCollapses' | 'CropUnmeasured';

/** What a page says of cropping one of its images (`cropOffer`). */
export interface CropOffer {
  /** `null` where it can be. */
  readonly refusal: CropRefusal | null;
  /** How much of it is hidden now. */
  readonly hidden: CropSides;
  /**
   * The corners of the whole image, hidden parts included, on the page as
   * drawn: top left, top right, bottom right and bottom left as its sides are
   * called. `null` where they cannot be told.
   */
  readonly corners: readonly [PagePoint, PagePoint, PagePoint, PagePoint] | null;
  /** The part of its width, and of its height, that has to stay in sight. */
  readonly least: number;
}

/**
 * Hides `hidden` of the whole image `imageId` on page position `page`, in
 * place of what was hidden before; nothing at all shows it whole. Page
 * content: one undo step of its own that the pixels show at once and
 * `paintRevision` moves for; what is hidden already records nothing.
 * `EditedDocument.croppedMembers` says what the image is called after it.
 *
 * The hidden part stays in the file, and anyone can show it again: this is no
 * way to take something out.
 *
 * Rejects as `contentEditingRefusal` says (`EditNotPermitted`, or
 * `TextExtractionDenied`), then `PageIndexOutOfBounds`,
 * `UnsupportedOperation` for an image the page does not hold now, a
 * `CropRefusal`, or `SaveFirst` for an image with an unsaved edit that only
 * the saved file can tell from another.
 */
export interface CropEdit {
  readonly kind: 'cropImage';
  readonly page: number;
  readonly imageId: number;
  readonly hidden: CropSides;
}

/**
 * Content copied out of a page (`copyContentSelection`): a self-contained
 * one-page PDF the session holds on to, so it outlives the page — and the
 * document — it came from. Hand it back unchanged to paste it.
 */
export interface ContentClip {
  readonly pdf: Uint8Array;
  /** The copied items' box as the core keeps it: `[x, y, width, height]` in the source page's PDF points (y up). */
  readonly bbox: readonly [number, number, number, number];
  /** The same box on the source page as drawn (points, y down). */
  readonly rect: PageRect;
  /** Whether the session it came from held anything from an encrypted PDF (the core's provenance, handed back with the rest). */
  readonly fromEncrypted: boolean;
}

/**
 * An edit of several content items at once, or a paste (T-262), on page
 * position `page`. Page content: one undo step that the pixels show at once
 * and `paintRevision` moves for.
 *
 * - `moveContentSelection` shifts every member by `dx, dy` (on the page as
 *   drawn, points, y down). A second move of the same selection folds into
 *   its step; a zero move records nothing. Everything one pending paste
 *   added moves the paste itself; part of one is refused until a save.
 * - `removeContentSelection` takes every member off the page.
 * - `pasteContent` writes `clip` onto the page, its box's top-left corner at
 *   `at` (on the page as drawn, turned with the page about that corner).
 *   What it adds reads back `pending` until the document is saved.
 *
 * Rejects as `contentEditingRefusal` says (`EditNotPermitted`, or
 * `TextExtractionDenied` for a selection edit), then `PageIndexOutOfBounds`,
 * or `UnsupportedOperation` for an empty selection, an item the page does
 * not hold now, or part of a pending paste.
 */
export type SelectionEdit =
  | { readonly kind: 'moveContentSelection'; readonly page: number; readonly members: ContentMembers; readonly dx: number; readonly dy: number }
  | { readonly kind: 'removeContentSelection'; readonly page: number; readonly members: ContentMembers }
  | { readonly kind: 'pasteContent'; readonly page: number; readonly clip: ContentClip; readonly at: PagePoint };

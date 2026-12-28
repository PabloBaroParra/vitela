// Engine failures as the UI sees them. The core names every failure kind
// (core/pdf-wasm/src/error.rs) and the worker forwards that name, so the UI
// branches on `name` and shows `message` as is.

import type { CropRefusal, RestackRefusal, TextFormatRefusal, TransformRefusal } from './content.js';

/** The failure kinds the UI branches on. Others are shown generically. */
export const PASSWORD_REQUIRED = 'PasswordRequired';
export const WRONG_PASSWORD = 'WrongPassword';
export const TEXT_EXTRACTION_DENIED = 'TextExtractionDenied';
export const SIGNATURES_WOULD_BE_INVALIDATED = 'SignaturesWouldBeInvalidated';
export const EDIT_NOT_PERMITTED = 'EditNotPermitted';
/** The core cannot do this to this document (for Remove password: it has no password). */
export const UNSUPPORTED_OPERATION = 'UnsupportedOperation';
/** Free text holds a character no font of a text box can show; the message names it. */
export const ENCODING_GAP = 'EncodingGap';
/** The page ends before the text of a text box does, in the font or size asked for, however far down the box grew. */
export const TEXT_BOX_NO_ROOM = 'TextBoxNoRoom';
/** One letter of a text box, in the font or size asked for, would be wider than the box. */
export const TEXT_BOX_TOO_NARROW = 'TextBoxTooNarrow';
/** No annotation of this session has that id (removed, or undone away). */
export const ANNOTATION_NOT_FOUND = 'AnnotationNotFound';
/** A stamp's bytes are not a PNG or JPEG the engine can decode. */
export const INVALID_IMAGE = 'InvalidImage';
/** No form field of the document has that id. */
export const FORM_FIELD_NOT_FOUND = 'FormFieldNotFound';
/** A typed page selection (`"1-3,7"`) the core cannot read; the message is its sentence for the typist. */
export const INVALID_PAGE_SELECTION = 'InvalidPageSelection';

/** The two passwords of a new protection: one is missing, or both are the same; the message is the core's. */
export const INVALID_PASSWORDS = 'InvalidPasswords';
/** A protected document has unsaved edits on its pages: only once the saved file is opened can they be duplicated. */
export const UNSAVED_PAGE_EDITS = 'UnsavedPageEdits';

/** The edit names an item with an unsaved edit: only once the saved file is opened can it be told from another. */
export const SAVE_FIRST = 'SaveFirst';
/** Why the order of some content cannot be changed as asked: each reason is a kind of its own. */
export const RESTACK_REFUSALS: readonly RestackRefusal[] = [
  'RestackNothingAbove',
  'RestackNothingBelow',
  'RestackAlreadyFront',
  'RestackAlreadyBack',
  'RestackInForm',
  'RestackMarkedContent',
  'RestackTextClip',
  'RestackSpacingOperator',
];

/** `kind` as a `RestackRefusal`, or `null` for any other. */
export function restackRefusal(kind: string | null): RestackRefusal | null {
  return RESTACK_REFUSALS.find((refusal) => refusal === kind) ?? null;
}

/** Why some content cannot be mirrored or turned: each reason is a kind of its own. */
export const TRANSFORM_REFUSALS: readonly TransformRefusal[] = ['TransformText', 'TransformDrawnAgain', 'TransformCollapses', 'TransformUnmeasured'];

/** `kind` as a `TransformRefusal`, or `null` for any other. */
export function transformRefusal(kind: string | null): TransformRefusal | null {
  return TRANSFORM_REFUSALS.find((refusal) => refusal === kind) ?? null;
}

/** Why an image cannot be cropped: each reason is a kind of its own. */
export const CROP_REFUSALS: readonly CropRefusal[] = ['CropInline', 'CropInForm', 'CropOutOfRange', 'CropCollapses', 'CropUnmeasured'];

/** `kind` as a `CropRefusal`, or `null` for any other. */
export function cropRefusal(kind: string | null): CropRefusal | null {
  return CROP_REFUSALS.find((refusal) => refusal === kind) ?? null;
}

/** Why the format of a text is not copied, or given to another: each reason is a kind of its own. */
export const TEXT_FORMAT_REFUSALS: readonly TextFormatRefusal[] = ['FormatMixed', 'FormatUnreadable', 'FormatBoldFixed', 'FormatItalicFixed'];

/** `kind` as a `TextFormatRefusal`, or `null` for any other. */
export function textFormatRefusal(kind: string | null): TextFormatRefusal | null {
  return TEXT_FORMAT_REFUSALS.find((refusal) => refusal === kind) ?? null;
}

/** A failure reported by the engine, carrying the core's kind as `name`. */
export class EngineError extends Error {
  constructor(
    name: string,
    message: string,
    /** The core's own name for why, where the kind alone does not say it (`textStyleRefusal`). */
    readonly reason?: string,
  ) {
    super(message);
    this.name = name;
  }
}

/** What the core calls the reason of a failure, or `null` when it gave none. */
export function errorReason(error: unknown): string | null {
  const reason = error instanceof Error ? (error as { reason?: unknown }).reason : null;
  return typeof reason === 'string' ? reason : null;
}

/** The kind of a failure, or `null` for anything that is not an `Error`. */
export function errorKind(error: unknown): string | null {
  return error instanceof Error ? error.name : null;
}

export function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

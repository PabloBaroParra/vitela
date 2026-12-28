// The format of one text given to another, across the worker boundary: a
// format read as plain values, which can be kept and given in any document,
// and giving it, which also answers what the selection is called after it.
//
// Every rule is the core's (core/pdf-wasm/src/model/text_format.rs): what a
// format has, what of it a text takes, what refuses. This only moves the
// values across and frees what it read.

import type { FormatGiven, TextFormat, TextFormatEdit } from '../core/types.js';
import { memberIds } from './content.js';
import type { Owned } from './pageText.js';
import { members, type CoreContentMembers } from './textStyle.js';

/** core/pdf-wasm's `TextFormatEntry`: what is `undefined` it does not say. */
export interface CoreTextFormat extends Owned {
  size: number | undefined;
  letterSpacing: number | undefined;
  /** `[r, g, b]`, each 0-255. */
  readonly fill: Uint8Array | undefined;
  bold: boolean | undefined;
  italic: boolean | undefined;
  underline: boolean | undefined;
  setFill(r: number, g: number, b: number): void;
}

/** core/pdf-wasm's `FormatGivenEntry`. */
export interface CoreFormatGiven extends Owned {
  readonly changed: boolean;
  /** `undefined` (wasm-bindgen's `None`) when a member cannot be told after it. */
  takeMembers(): CoreContentMembers | undefined;
}

/** Makes a `TextFormatEntry` that says nothing yet. */
export interface CoreTextFormatEdits {
  textFormat(): CoreTextFormat;
}

/** The `Engine` methods this surface uses. */
export interface CoreTextFormats {
  copyTextFormat(doc: number, page: number, runIds: Float64Array): CoreTextFormat;
  giveTextFormat(
    doc: number,
    page: number,
    runIds: Float64Array,
    imageIds: Float64Array,
    pathIds: Float64Array,
    format: CoreTextFormat,
  ): CoreFormatGiven;
}

/** Copies a format into plain values, without what it does not say, and frees it. */
export function textFormat(entry: CoreTextFormat): TextFormat {
  try {
    const { size, letterSpacing, fill, bold, italic, underline } = entry;
    const [r = 0, g = 0, b = 0] = fill ?? [];
    return {
      ...(size !== undefined && { sizePt: size }),
      ...(letterSpacing !== undefined && { letterSpacingPt: letterSpacing }),
      ...(fill && { color: { r, g, b } }),
      ...(bold !== undefined && { bold }),
      ...(italic !== undefined && { italic }),
      ...(underline !== undefined && { underline }),
    };
  } finally {
    entry.free();
  }
}

/** Records `edit` on `document` and answers what it did. */
export function giveTextFormat(core: CoreTextFormats, edits: CoreTextFormatEdits, document: number, edit: TextFormatEdit): FormatGiven {
  const format = edits.textFormat();
  try {
    say(format, edit.format);
    const given = core.giveTextFormat(document, edit.page, ...memberIds(edit.members), format);
    try {
      return { changed: given.changed, members: members(given.takeMembers()) };
    } finally {
      given.free();
    }
  } finally {
    format.free();
  }
}

function say(entry: CoreTextFormat, { sizePt, letterSpacingPt, color, bold, italic, underline }: TextFormat): void {
  entry.size = sizePt;
  entry.letterSpacing = letterSpacingPt;
  if (color) entry.setFill(color.r, color.g, color.b);
  entry.bold = bold;
  entry.italic = italic;
  entry.underline = underline;
}

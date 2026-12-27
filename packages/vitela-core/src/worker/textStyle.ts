// The size and the colour of text already on a page, across the worker
// boundary: how some text looks and what of it can be changed, and the
// change, which also answers what the selection is called after it.
//
// Every rule is the core's (core/pdf-wasm/src/model/text_style.rs): what a
// run looks like, what refuses, which runs are one text. This only moves the
// values across and frees what it read.

import type { ContentMembers, TextOffer, TextStyleChange, TextStyleEdit, TextStyleRefusal } from '../core/types.js';
import { memberIds } from './content.js';
import type { Owned } from './pageText.js';

/** core/pdf-wasm's `TextRunOfferEntry`. */
export interface CoreTextRunOffer extends Owned {
  readonly fontSize: number;
  /** `[r, g, b]`, each 0-1; `undefined` for a colour that cannot be read. */
  readonly fillRgb: Float64Array | undefined;
  readonly sizeRefusal: string | undefined;
  readonly fillRefusal: string | undefined;
}

/** core/pdf-wasm's `TextOfferEntry`. */
export interface CoreTextOffer extends Owned {
  takeRuns(): CoreTextRunOffer[];
}

/** core/pdf-wasm's `ContentMembersEntry`. */
export interface CoreContentMembers extends Owned {
  readonly runIds: Float64Array;
  readonly imageIds: Float64Array;
  readonly pathIds: Float64Array;
}

/** core/pdf-wasm's `TextStyleRequest`: what is not set stays as it is. */
export interface CoreTextStyleRequest extends Owned {
  setSize(points: number): void;
  setFill(r: number, g: number, b: number): void;
}

/** Makes an empty `TextStyleRequest`. */
export interface CoreTextStyleEdits {
  textStyleRequest(): CoreTextStyleRequest;
}

/** The `Engine` methods this surface uses. */
export interface CoreTextStyles {
  /** `undefined` (wasm-bindgen's `None`) when the page cannot say. */
  textOffer(doc: number, page: number, runIds: Float64Array): CoreTextOffer | null | undefined;
  /** `undefined` (wasm-bindgen's `None`) when a member cannot be told after the change. */
  setTextStyle(
    doc: number,
    page: number,
    runIds: Float64Array,
    imageIds: Float64Array,
    pathIds: Float64Array,
    request: CoreTextStyleRequest,
  ): CoreContentMembers | null | undefined;
}

const REFUSALS: readonly string[] = [
  'invisible',
  'clips',
  'outlineOnly',
  'drawnGlyphs',
  'drawnAgain',
  'noSize',
  'borrowedColor',
] satisfies TextStyleRefusal[];

function refusal(code: string | undefined): TextStyleRefusal | null {
  if (code === undefined) return null;
  return REFUSALS.includes(code) ? (code as TextStyleRefusal) : 'other';
}

/** Copies an offer into plain values (colour channels 0-255), and frees it. */
export function textOffer(offer: CoreTextOffer | null | undefined): TextOffer | null {
  if (!offer) return null;
  try {
    const runs = offer.takeRuns();
    try {
      return {
        runs: runs.map(({ fontSize, fillRgb, sizeRefusal, fillRefusal }) => {
          const [r = 0, g = 0, b = 0] = Array.from(fillRgb ?? [], (channel) => Math.round(channel * 255));
          return {
            sizePt: fontSize,
            color: fillRgb ? { r, g, b } : null,
            sizeRefusal: refusal(sizeRefusal),
            colorRefusal: refusal(fillRefusal),
          };
        }),
      };
    } finally {
      for (const run of runs) run.free();
    }
  } finally {
    offer.free();
  }
}

/** Records `edit` on `document` and answers what its members are called now. */
export function setTextStyle(core: CoreTextStyles, edits: CoreTextStyleEdits, document: number, edit: TextStyleEdit): ContentMembers | null {
  const request = requestOf(edits, edit.change);
  try {
    return members(core.setTextStyle(document, edit.page, ...memberIds(edit.members), request));
  } finally {
    request.free();
  }
}

function requestOf(edits: CoreTextStyleEdits, { sizePt, color }: TextStyleChange): CoreTextStyleRequest {
  const request = edits.textStyleRequest();
  if (sizePt !== undefined) request.setSize(sizePt);
  if (color) request.setFill(color.r, color.g, color.b);
  return request;
}

/** Copies the members of a selection into plain values, and frees them. */
export function members(entry: CoreContentMembers | null | undefined): ContentMembers | null {
  if (!entry) return null;
  try {
    return { runIds: Array.from(entry.runIds), imageIds: Array.from(entry.imageIds), pathIds: Array.from(entry.pathIds) };
  } finally {
    entry.free();
  }
}

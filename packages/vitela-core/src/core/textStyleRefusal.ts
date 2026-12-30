// Why some text cannot be changed as asked, as the core names it: read off an
// offer (`textOffer`), or off the failure of a change (`setTextStyle`) for
// what is known only by trying.

import type { TextStyleRefusal } from './content.js';
import { errorReason } from './errors.js';

const REFUSALS: readonly string[] = [
  'invisible',
  'clips',
  'outlineOnly',
  'drawnGlyphs',
  'drawnAgain',
  'noSize',
  'borrowedColor',
  'sizeOutOfRange',
  'notOneParagraph',
  'sharedLine',
  'paintedTwice',
  'inTheWay',
  'textBeside',
  'notLevel',
  'inForm',
  'clipped',
  'spacingOutOfRange',
  'letterSpacingOutOfRange',
  'noSpaces',
  'gapsTooWide',
  'wordsPutApart',
  'lettersMissing',
] satisfies TextStyleRefusal[];

/** The refusal the core names `code`; one this version has no name for is `other`. */
export function refusalNamed(code: string): TextStyleRefusal {
  return REFUSALS.includes(code) ? (code as TextStyleRefusal) : 'other';
}

/** Why a `setTextStyle` was refused, or `null` when `error` is about anything else. */
export function textStyleRefusal(error: unknown): TextStyleRefusal | null {
  const reason = errorReason(error);
  return reason === null ? null : refusalNamed(reason);
}

// Why some text cannot be changed as asked, in the reader's words.

import { errorKind, textFormatRefusal, textStyleRefusal, type TextFormatRefusal, type TextStyleRefusal } from '@vitela/core';
import type { ViewerT } from '../../i18n/catalog';

const REFUSALS = {
  invisible: 'content.lookInvisible',
  clips: 'content.lookClips',
  outlineOnly: 'content.lookOutlineOnly',
  drawnGlyphs: 'content.lookDrawnGlyphs',
  drawnAgain: 'content.lookDrawnAgain',
  noSize: 'content.lookNoSize',
  borrowedColor: 'content.lookBorrowedColor',
  sizeOutOfRange: 'content.sizeInvalid',
  notOneParagraph: 'content.linesNotAParagraph',
  sharedLine: 'content.linesShared',
  paintedTwice: 'content.linesPaintedTwice',
  inTheWay: 'content.linesInTheWay',
  textBeside: 'content.linesTextBeside',
  notLevel: 'content.linesNotLevel',
  inForm: 'content.linesInForm',
  clipped: 'content.linesClipped',
  spacingOutOfRange: 'content.spacingInvalid',
  letterSpacingOutOfRange: 'content.lettersInvalid',
  noSpaces: 'content.linesNoSpaces',
  gapsTooWide: 'content.linesGapsTooWide',
  wordsPutApart: 'content.linesWordsPutApart',
  lettersMissing: 'content.lookLettersMissing',
  other: 'content.lookOther',
} as const satisfies Record<TextStyleRefusal, string>;

/** Why a format is not copied, or not given. */
const FORMAT_REFUSALS = {
  FormatMixed: 'content.formatMixed',
  FormatUnreadable: 'content.formatUnreadable',
  FormatBoldFixed: 'content.formatBoldFixed',
  FormatItalicFixed: 'content.formatItalicFixed',
} as const satisfies Record<TextFormatRefusal, string>;

export function refusalText(refusal: TextStyleRefusal, t: ViewerT): string {
  return t(REFUSALS[refusal]);
}

/** Why copying a format, or giving it, failed with `error`; `null` for no reason of its own. */
export function formatRefusalText(error: unknown, t: ViewerT): string | null {
  const refusal = textFormatRefusal(errorKind(error) ?? null);
  if (refusal) return t(FORMAT_REFUSALS[refusal]);
  const style = textStyleRefusal(error);
  // Of the value that was copied: no field was put back.
  if (style === 'sizeOutOfRange') return t('content.formatSizeOutOfRange');
  if (style === 'letterSpacingOutOfRange') return t('content.formatLettersOutOfRange');
  return style && refusalText(style, t);
}

// Why some text cannot be changed as asked, in the reader's words.

import type { TextStyleRefusal } from '@vitela/core';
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
  other: 'content.lookOther',
} as const satisfies Record<TextStyleRefusal, string>;

export function refusalText(refusal: TextStyleRefusal, t: ViewerT): string {
  return t(REFUSALS[refusal]);
}

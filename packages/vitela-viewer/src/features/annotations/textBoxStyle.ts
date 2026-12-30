// The look of a text box's text: the fonts offered, the sizes taken, the
// look a first one has, how each is drawn on the screen, and the words for a
// box that cannot hold it. Its lines are the core's (`FreeTextLayout`). Pure.

import { TEXT_BOX_NO_ROOM, TEXT_BOX_TOO_NARROW } from '@vitela/core';
import type { FreeTextFont, FreeTextStyle } from '@vitela/core';
import type { AnnotationsMessage } from './drawing';
import { colorCss } from './geometry';

/** Why the core refuses a look: the kinds of its errors, and what is said of each. */
export const TEXT_REFUSALS: Readonly<Record<string, AnnotationsMessage>> = {
  [TEXT_BOX_NO_ROOM]: 'annotations.textNoRoom',
  [TEXT_BOX_TOO_NARROW]: 'annotations.textTooNarrow',
};

/** The core's own default look, and Linux's. */
export const DEFAULT_TEXT_STYLE: FreeTextStyle = { font: 'helvetica', sizePt: 12, color: { r: 0, g: 0, b: 0 } };

/** The sizes the core takes, in points. */
export const BOX_TEXT_SIZES = { min: 4, max: 400 } as const;

/** The fonts in Linux's order, by their own names, and the faces a system may have for each. */
export const TEXT_FONTS: readonly { readonly font: FreeTextFont; readonly name: string; readonly families: string }[] = [
  { font: 'helvetica', name: 'Helvetica', families: 'Helvetica, Arial, sans-serif' },
  { font: 'timesRoman', name: 'Times Roman', families: "Times, 'Times New Roman', serif" },
  { font: 'courier', name: 'Courier', families: "Courier, 'Courier New', monospace" },
];

const known = (font: FreeTextFont) => TEXT_FONTS.find((offered) => offered.font === font) ?? TEXT_FONTS[0]!;

export function fontName(font: FreeTextFont): string {
  return known(font).name;
}

/** The style of the SVG text of a box in `style`; its size goes with its layout. */
export function textCss({ font, color }: FreeTextStyle) {
  return { fontFamily: known(font).families, fill: colorCss(color) } as const;
}

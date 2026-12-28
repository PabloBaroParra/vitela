// The layout a text box's text will have, asked of the core while it is
// typed (`freeTextLayout`: the same layout the saved appearance gets), so
// the dialog can show it — and show at once a character its font cannot
// show, which the core refuses with `EncodingGap`, or that it will refuse the
// text for want of room, as it does a new box's. Asked once typing pauses; an
// answer for text that has since changed is dropped.

import { useEffect, useState } from 'react';
import { errorMessage, TEXT_BOX_NO_ROOM, TEXT_BOX_TOO_NARROW } from '@vitela/core';
import type { Engine, FreeTextLayout, FreeTextStyle } from '@vitela/core';
import { freeTextMinSize, isBlank, type AnnotationsMessage } from './drawing';
import { TEXT_REFUSALS } from './textBoxStyle';

/** How long typing must pause before the layout is asked for. */
export const PREVIEW_DELAY_MS = 120;

export interface FreeTextPreview {
  readonly layout: FreeTextLayout | null;
  /** Why the core will not lay this text out. */
  readonly error: string | null;
  /** Why the core will not take a new box with this text, laid out as it is. */
  readonly refusal: AnnotationsMessage | null;
}

const NONE: FreeTextPreview = { layout: null, error: null, refusal: null };

export function useFreeTextPreview(
  engine: Engine,
  text: string,
  widthPt: number,
  heightPt: number,
  style: FreeTextStyle,
  /** The page left under a new box; left out, the box is there already and text may run past it. */
  roomPt?: number,
): FreeTextPreview {
  const [preview, setPreview] = useState<{ readonly text: string; readonly result: FreeTextPreview }>({ text: '', result: NONE });
  useEffect(() => {
    if (isBlank(text)) return;
    let live = true;
    const lay = async (): Promise<FreeTextPreview> => {
      const layout = await engine.freeTextLayout(text, widthPt, heightPt, style);
      const refusal = async () => {
        if (roomPt === undefined) return null;
        if (freeTextMinSize(style.sizePt).width > widthPt + 0.01) return TEXT_REFUSALS[TEXT_BOX_TOO_NARROW]!;
        if (!layout.overflow) return null;
        const { overflow } = await engine.freeTextLayout(text, widthPt, heightPt + Math.max(0, roomPt), style);
        return overflow ? TEXT_REFUSALS[TEXT_BOX_NO_ROOM]! : null;
      };
      return { layout, error: null, refusal: await refusal() };
    };
    const timer = setTimeout(() => {
      lay().then(
        (result) => live && setPreview({ text, result }),
        (error: unknown) => live && setPreview({ text, result: { ...NONE, error: errorMessage(error) } }),
      );
    }, PREVIEW_DELAY_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [engine, text, widthPt, heightPt, style, roomPt]);
  // Only an answer for the text now in the box counts.
  return preview.text === text && !isBlank(text) ? preview.result : NONE;
}

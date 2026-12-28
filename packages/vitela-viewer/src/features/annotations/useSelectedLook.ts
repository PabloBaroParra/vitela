// Changes to how the selected annotation looks: its colour, its line, the
// text of a box. Remembers a colour once the document took it, and says how
// the text of a box is once it changed. Container logic only.

import { useRef, useState } from 'react';
import { errorKind } from '@vitela/core';
import type { AnnotationEdit, FreeTextStyle, Rgb, StrokeStyle } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { recolor, restroke, restyleText, type EditBuild } from './editBuilds';
import { hexOf } from './geometry';
import { fontName, TEXT_REFUSALS } from './textBoxStyle';
import type { ChangeOptions, ChangeOutcome } from './useAnnotationEdits';

export function useSelectedLook(
  changeSelected: (build: EditBuild, options?: ChangeOptions) => Promise<ChangeOutcome>,
  remember: (color: Rgb) => void,
) {
  const t = useT();
  const [said, setSaid] = useState<{ readonly key: number; readonly text: string } | null>(null);
  const changes = useRef(0);

  /** Whether the document took it: not when refused, never asked (the viewer went away) or nothing new. */
  const make = async (build: EditBuild): Promise<boolean> => {
    const made: { edit: AnnotationEdit | null; style: FreeTextStyle | null } = { edit: null, style: null };
    const { status } = await changeSelected(
      (current, page) => {
        made.edit = build(current, page);
        if (current.kind === 'freeText' && made.edit?.kind === 'restyleFreeText') made.style = { ...current.style, ...made.edit.style };
        return made.edit;
      },
      {
        explain: (error) => {
          const refusal = TEXT_REFUSALS[errorKind(error) ?? ''];
          return refusal ? t(refusal) : null;
        },
      },
    );
    if (status !== 'changed' || !made.edit) return false;
    if (made.style) {
      const { font, sizePt, color } = made.style;
      const text = t('annotations.textRestyled', { font: fontName(font), size: sizePt, color: hexOf(color).toUpperCase() });
      setSaid({ key: ++changes.current, text });
    }
    return true;
  };

  return {
    said,
    recolor: async (color: Rgb) => {
      if (await make(recolor(color))) remember(color);
    },
    restroke: (change: Partial<StrokeStyle>) => make(restroke(change)),
    restyleText: (change: Partial<FreeTextStyle>) => make(restyleText(change)),
  };
}

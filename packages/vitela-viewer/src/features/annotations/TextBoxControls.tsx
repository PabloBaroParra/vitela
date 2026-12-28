// The font and the size of a text box's text, the same two before it is
// placed (the Draw toolbar) and once it is selected (its toolbar); its colour
// is the toolbar's own `ColorChoice`. Never disabled: a change waits for the
// one before it. Presentational, but for what is being typed (`useTextSize`).

import type { Ref } from 'react';
import type { FreeTextStyle } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { PointsField } from '../content/PointsField';
import { Choice } from './StrokeControls';
import { TEXT_FONTS } from './textBoxStyle';
import { useTextSize } from './useTextSize';

export interface TextBoxControlsProps {
  /** What the group is called. */
  readonly label: string;
  readonly style: FreeTextStyle;
  /** Asked for one thing at a time; the promise ends with the change. */
  readonly onChange: (change: Partial<FreeTextStyle>) => void | Promise<unknown>;
  /** What was typed is no size a text box takes; the field was put back. */
  readonly onInvalidSize: () => void;
  readonly root?: Ref<HTMLSpanElement>;
}

export function TextBoxControls({ label, style, onChange, onInvalidSize, root }: TextBoxControlsProps) {
  const t = useT();
  const size = useTextSize(style.sizePt, (sizePt) => onChange({ sizePt }), onInvalidSize);
  return (
    <span ref={root} className="stroke-controls text-box-look" role="group" aria-label={label}>
      <Choice
        label={t('annotations.textFont')}
        value={style.font}
        options={TEXT_FONTS.map(({ font, name }) => ({ value: font, name }))}
        onChoose={(font) => onChange({ font })}
      />
      <PointsField
        className="text-box-look__size"
        editing={{
          type: (_field, text) => size.type(text),
          commitField: size.commit,
          cancelField: size.cancel,
          step: (_field, by) => size.step(by),
        }}
        field="size"
        view={{ text: size.text, canChange: true, canStep: true }}
        caption={t('content.size')}
        name={t('annotations.textSize')}
        less={t('content.sizeDown')}
        more={t('content.sizeUp')}
      />
    </span>
  );
}

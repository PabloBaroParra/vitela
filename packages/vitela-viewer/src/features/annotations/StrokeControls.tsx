// How a line is drawn: its width, its opacity and its dash, each a choice
// among Linux's presets. The same three before drawing (the Draw
// toolbar) and for the selected shape or ink (its toolbar). A choice shows at
// once and, once its change has ended, what the line has: the old value again
// if the core refused it. Presentational.
//
// Dropdowns rather than sliders: each choice is one change, so one undo step,
// from the pointer or the keyboard alike.

import type { Ref } from 'react';
import type { LineDash, StrokeStyle } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { usePending } from '../../ui/usePending';
import { DASHES, OPACITY_PRESETS, WIDTH_PRESETS, withPreset } from './stroke';

interface StrokeControlsProps {
  /** What the group is called. */
  readonly label: string;
  readonly stroke: StrokeStyle;
  /** Asked for one thing at a time; the promise ends with the change. */
  readonly onChange: (change: Partial<StrokeStyle>) => void | Promise<unknown>;
  readonly root?: Ref<HTMLSpanElement>;
}

export function StrokeControls({ label, stroke, onChange, root }: StrokeControlsProps) {
  const t = useT();
  return (
    <span ref={root} className="stroke-controls" role="group" aria-label={label}>
      <Choice
        label={t('annotations.strokeWidth')}
        value={stroke.widthPt}
        options={withPreset(WIDTH_PRESETS, stroke.widthPt).map((width) => ({
          value: width,
          name: t('annotations.strokeWidthValue', { width }),
        }))}
        onChoose={(widthPt) => onChange({ widthPt })}
      />
      <Choice
        label={t('annotations.strokeOpacity')}
        value={stroke.opacityPercent}
        options={withPreset(OPACITY_PRESETS, stroke.opacityPercent).map((percent) => ({
          value: percent,
          name: t('annotations.strokeOpacityValue', { percent }),
        }))}
        onChoose={(opacityPercent) => onChange({ opacityPercent })}
      />
      <Choice<LineDash>
        label={t('annotations.strokeDash')}
        value={stroke.dash}
        options={DASHES.map(({ dash, label: name }) => ({ value: dash, name: t(name) }))}
        onChoose={(dash) => onChange({ dash })}
      />
    </span>
  );
}

interface ChoiceProps<T extends string | number> {
  readonly label: string;
  readonly value: T;
  readonly options: readonly { readonly value: T; readonly name: string }[];
  readonly onChoose: (value: T) => void | Promise<unknown>;
}

/** A labelled dropdown whose choice shows at once (`usePending`); the text of a box has one too. */
export function Choice<T extends string | number>({ label, value, options, onChoose }: ChoiceProps<T>) {
  const { shown, choose } = usePending(value);
  return (
    <label className="stroke-controls__choice">
      <span className="stroke-controls__label">{label}</span>
      <select
        aria-label={label}
        title={label}
        value={shown}
        onChange={(event) => {
          const chosen = options[event.currentTarget.selectedIndex]?.value;
          if (chosen !== undefined) void choose(chosen, async () => onChoose(chosen));
        }}
      >
        {options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.name}
          </option>
        ))}
      </select>
    </label>
  );
}

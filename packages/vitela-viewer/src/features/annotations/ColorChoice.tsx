// The colour of an annotation, drawn next or selected: the palette, the
// recent colours and the browser's own picker for any other. Presentational,
// but for the picker's choice on its way (`usePickedColor`).

import { useId, useLayoutEffect, useRef, type RefObject } from 'react';
import type { Rgb } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { ColorSwatch } from './ColorSwatch';
import { PALETTE } from './drawing';
import { hexOf, sameColor } from './geometry';
import { useKeepFocus } from './useKeepFocus';
import { usePickedColor } from './usePickedColor';

interface ColorChoiceProps {
  readonly label: string;
  readonly color: Rgb;
  /** The colours chosen before, newest first. */
  readonly recent: readonly Rgb[];
  /** Ends once the colour has been taken, or refused. */
  readonly onColor: (color: Rgb) => void | Promise<unknown>;
  /** What the colour is of: a picker open for one is never of another. */
  readonly subject?: number;
  /** The picker went away with its subject and had the focus. */
  readonly onPickerLost?: () => void;
}

const hexName = (color: Rgb) => hexOf(color).toUpperCase();
const NOTHING = () => {};

export function ColorChoice({ label, color, recent, onColor, subject, onPickerLost = NOTHING }: ColorChoiceProps) {
  const t = useT();
  const recentId = useId();
  const root = useRef<HTMLSpanElement>(null);
  const dropPicked = useRef(NOTHING);
  const press = (swatch: Rgb) => {
    dropPicked.current();
    void onColor(swatch);
  };
  const offered = [...PALETTE.map((swatch) => swatch.color), ...recent].some((swatch) => sameColor(swatch, color));
  return (
    <span ref={root} className="draw-toolbar__colors" role="group" aria-label={label}>
      {PALETTE.map((swatch) => (
        <ColorSwatch key={swatch.name} name={t(swatch.label)} color={swatch.color} current={color} onPress={() => press(swatch.color)} />
      ))}
      <ColorPicker key={subject} root={root} drop={dropPicked} color={color} chosen={!offered} onColor={onColor} onLost={onPickerLost} />
      {recent.length > 0 && (
        <span className="draw-recent" role="group" aria-labelledby={recentId}>
          <span id={recentId} className="draw-recent__label">
            {t('annotations.recentColors')}
          </span>
          {recent.map((swatch) => (
            <ColorSwatch
              key={hexOf(swatch)}
              name={hexName(swatch)}
              color={swatch}
              current={color}
              // It goes first once chosen: the second press of a double one would be of another.
              onPress={({ detail }) => detail < 2 && press(swatch)}
            />
          ))}
        </span>
      )}
    </span>
  );
}

interface ColorPickerProps extends Pick<ColorChoiceProps, 'color' | 'onColor'> {
  readonly root: RefObject<HTMLElement | null>;
  /** Gets what forgets a choice on its way. */
  readonly drop: RefObject<() => void>;
  /** The colour is none of the swatches': the picker is what shows it. */
  readonly chosen: boolean;
  readonly onLost: () => void;
}

/** The browser's picker. It holds its own value while the user is on it (`usePickedColor`). */
function ColorPicker({ root, drop, color, chosen, onColor, onLost }: ColorPickerProps) {
  const t = useT();
  const input = useRef<HTMLInputElement>(null);
  useKeepFocus(input, onLost);
  const picked = usePickedColor(input, root, color, onColor);
  useLayoutEffect(() => {
    drop.current = picked.drop;
  }, [drop, picked.drop]);
  const name = t('annotations.otherColor', { color: hexName(color) });
  return (
    <input
      ref={input}
      type="color"
      className="draw-picker"
      aria-label={name}
      title={name}
      data-chosen={chosen || undefined}
      defaultValue={hexOf(color)}
      onBlur={(event) => {
        if (!root.current?.contains(event.relatedTarget)) picked.left();
      }}
    />
  );
}

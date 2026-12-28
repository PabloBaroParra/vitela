// One colour to press, `aria-pressed` while it is the one in use.
// Presentational.

import type { CSSProperties, MouseEvent } from 'react';
import type { Rgb } from '@vitela/core';
import { colorCss, sameColor } from './geometry';

interface ColorSwatchProps {
  readonly name: string;
  readonly color: Rgb;
  /** The colour in use, if it is known. */
  readonly current: Rgb | null;
  /** Shown but not to be used now: it keeps the focus. */
  readonly off?: boolean;
  readonly onPress: (event: MouseEvent) => void;
}

export function ColorSwatch({ name, color, current, off = false, onPress }: ColorSwatchProps) {
  return (
    <button
      type="button"
      className="draw-color"
      aria-label={name}
      title={name}
      aria-pressed={current !== null && sameColor(current, color)}
      aria-disabled={off || undefined}
      style={{ '--swatch': colorCss(color) } as CSSProperties}
      onClick={onPress}
    />
  );
}

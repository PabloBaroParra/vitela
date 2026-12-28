// The angle field of the "Edit content" mode, pure: how an angle is written
// and read. The Linux shell's rules (`turning.rs`): degrees clockwise, two
// decimals at most, over -180 and up to 180, so that each has one way of
// being written; and any finite number is read, with either decimal sign.

import type { Locale } from '../../i18n/locale';

/** `degrees` as the field writes it. */
export function shownAngle(degrees: number, locale: Locale): string {
  let turn = (Math.round(degrees * 100) / 100) % 360;
  if (turn > 180) turn -= 360;
  else if (turn <= -180) turn += 360;
  // Never "-0".
  return new Intl.NumberFormat(locale, { maximumFractionDigits: 2, useGrouping: false }).format(turn || 0);
}

/** The degrees typed, or `null` when they are no number. */
export function parseAngle(text: string): number | null {
  const digits = text.trim().replace(/\s*°$/, '').replace('−', '-').replace(',', '.');
  if (!/^[+-]?(\d+\.?\d*|\.\d+)$/.test(digits)) return null;
  const degrees = Number(digits);
  return Number.isFinite(degrees) ? degrees : null;
}

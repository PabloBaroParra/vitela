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

/** The number typed, with either decimal sign and either minus, or `null` when it is none. */
export function parseSigned(text: string): number | null {
  const digits = text.trim().replace('−', '-').replace(',', '.');
  if (!/^[+-]?(\d+\.?\d*|\.\d+)$/.test(digits)) return null;
  const value = Number(digits);
  return Number.isFinite(value) ? value : null;
}

/** The degrees typed, or `null` when they are no number. */
export function parseAngle(text: string): number | null {
  return parseSigned(text.trim().replace(/\s*°$/, ''));
}

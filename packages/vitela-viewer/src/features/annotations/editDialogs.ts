// What the "Move to" and "Resize" dialogs' typed numbers mean: the box's
// top-left corner, and its width and height with that corner kept — in
// points on the page as drawn (from its top-left corner, the page's turn
// applied), the frame every other annotation edit of this shell uses.
// Checked here so a refusal is said in the dialog, before the core is asked:
// the box must stay on the page and keep the size floor of its kind. A
// length left as it was shown is the length itself, not its rounding, and is
// never refused: only what the user typed is checked. Pure.

import type { PageRect, PageSize } from '@vitela/core';
import type { ViewerT } from '../../i18n/catalog';
import type { Size } from './drawing';

export type MoveAnswer = { readonly left: number; readonly top: number } | { readonly error: string };
export type ResizeAnswer = Size | { readonly error: string };

/** A length as the dialogs show it: two decimals at most. */
export function formatPt(value: number): string {
  return String(Math.round(value * 100) / 100);
}

/** `text` as a number, a decimal comma accepted; `null` if it is not one. */
function parsePt(text: string): number | null {
  const trimmed = text.trim().replace(',', '.');
  if (trimmed === '') return null;
  const value = Number(trimmed);
  return Number.isFinite(value) ? value : null;
}

type Field = 'left' | 'top' | 'width' | 'height';

/** Why a field's text is not a number, and why its number is out of range: one whole sentence each. */
const REFUSALS = {
  left: ['annotations.leftNotNumber', 'annotations.leftOutOfRange'],
  top: ['annotations.topNotNumber', 'annotations.topOutOfRange'],
  width: ['annotations.widthNotNumber', 'annotations.widthOutOfRange'],
  height: ['annotations.heightNotNumber', 'annotations.heightOutOfRange'],
} as const satisfies Record<Field, readonly [string, string]>;

/** The length typed as `text` in `field` (which showed `now`), or why it cannot be used. */
function within(t: ViewerT, field: Field, text: string, now: number, min: number, max: number): number | string {
  const [notNumber, outOfRange] = REFUSALS[field];
  const value = parsePt(text);
  if (value === null) return t(notNumber);
  if (value === parsePt(formatPt(now))) return now;
  if (value < min || value > max) return t(outOfRange, { min: formatPt(min), max: formatPt(max) });
  return value;
}

/** Where the typed `left` and `top` put the top-left corner of `bounds`. */
export function parseMove(left: string, top: string, bounds: PageRect, page: PageSize, t: ViewerT): MoveAnswer {
  const x = within(t, 'left', left, bounds.left, 0, Math.max(0, page.widthPt - bounds.width));
  if (typeof x === 'string') return { error: x };
  const y = within(t, 'top', top, bounds.top, 0, Math.max(0, page.heightPt - bounds.height));
  if (typeof y === 'string') return { error: y };
  return { left: x, top: y };
}

/** The typed size of `rect`, whose top-left corner is kept; never under `floor`. */
export function parseResize(width: string, height: string, rect: PageRect, floor: Size, page: PageSize, t: ViewerT): ResizeAnswer {
  const w = within(t, 'width', width, rect.width, floor.width, Math.max(floor.width, page.widthPt - rect.left));
  if (typeof w === 'string') return { error: w };
  const h = within(t, 'height', height, rect.height, floor.height, Math.max(floor.height, page.heightPt - rect.top));
  if (typeof h === 'string') return { error: h };
  return { width: Math.max(w, floor.width), height: Math.max(h, floor.height) };
}

/** The other side of `rect`'s proportions for a typed `side`; `null` while it is not a size. */
export function proportional(text: string, side: 'width' | 'height', rect: PageRect): string | null {
  const value = parsePt(text);
  if (value === null || value <= 0) return null;
  return formatPt(side === 'width' ? (value * rect.height) / rect.width : (value * rect.width) / rect.height);
}

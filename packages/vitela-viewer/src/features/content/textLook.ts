// The size and the colour of the text selected in the "Edit content" mode,
// pure: how several runs look as one, the size a field holds, a colour as
// the browser's own picker writes it.
//
// What a run looks like, what of it can be changed and what a change does
// are the core's (`textOffer`, `setTextStyle`); how the values are shown and
// read is the Linux shell's (`text_look`).

import type { Rgb, TextRunOffer, TextStyleChange, TextStyleRefusal } from '@vitela/core';
import { sameColor } from '../annotations/geometry';

/** The sizes the core takes (`pdf_edit::TEXT_SIZES_PT`), in points. */
const MIN_SIZE_PT = 1;
const MAX_SIZE_PT = 1000;

/** How the selected text looks, and why it cannot look otherwise (`null`: it can). */
export interface TextLook {
  readonly size: number | 'mixed';
  readonly color: Rgb | 'mixed' | 'unknown';
  readonly sizeRefusal: TextStyleRefusal | null;
  readonly colorRefusal: TextStyleRefusal | null;
}

/** `runs` as one text: what they share, and the first refusal of any of them. `null` for none. */
export function lookOf(runs: readonly TextRunOffer[]): TextLook | null {
  const [first] = runs;
  if (!first) return null;
  const size = rounded(first.sizePt);
  const { color } = first;
  const sharesColor = runs.every((run) => (color && run.color ? sameColor(run.color, color) : run.color === color));
  return {
    size: runs.every((run) => rounded(run.sizePt) === size) ? size : 'mixed',
    color: sharesColor ? (color ?? 'unknown') : 'mixed',
    sizeRefusal: runs.find((run) => run.sizeRefusal)?.sizeRefusal ?? null,
    colorRefusal: runs.find((run) => run.colorRefusal)?.colorRefusal ?? null,
  };
}

/** `look` once `change` is made. */
export function changedLook(look: TextLook, { sizePt, color }: TextStyleChange): TextLook {
  return { ...look, size: sizePt ?? look.size, color: color ?? look.color };
}

/** Whether text that looks like `look` has everything `change` asks for already. */
export function sameLook(look: TextLook, { sizePt, color }: TextStyleChange): boolean {
  const same = typeof look.color === 'object' && !!color && sameColor(look.color, color);
  return (sizePt === undefined || sizePt === look.size) && (!color || same);
}

/** The size typed as `text` — a comma or a dot, `pt` or not — or `null` for what is none, or out of range. */
export function parseSize(text: string): number | null {
  const typed = /^(\d+(?:[.,]\d*)?)\s*(?:pt)?$/i.exec(text.trim())?.[1];
  if (typed === undefined) return null;
  const size = Number(typed.replace(',', '.'));
  return size >= MIN_SIZE_PT && size <= MAX_SIZE_PT ? rounded(size) : null;
}

/** `size` a step of `by` points on, within the range. */
export function stepSize(size: number, by: number): number {
  return rounded(Math.min(MAX_SIZE_PT, Math.max(MIN_SIZE_PT, size + by)));
}

/** To the two decimals it is shown with. */
function rounded(size: number): number {
  return Math.round(size * 100) / 100;
}

/** `#rrggbb`, as `<input type="color">` holds it. */
export function hexOf({ r, g, b }: Rgb): string {
  return `#${[r, g, b].map((channel) => channel.toString(16).padStart(2, '0')).join('')}`;
}

export function rgbOf(hex: string): Rgb | null {
  if (!/^#[0-9a-f]{6}$/i.test(hex)) return null;
  const channel = (from: number) => parseInt(hex.slice(from, from + 2), 16);
  return { r: channel(1), g: channel(3), b: channel(5) };
}

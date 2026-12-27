// How the text selected in the "Edit content" mode looks, pure: how several
// runs look as one, what of a change is there already, the numbers its fields
// hold, a colour as the browser's own picker writes it.
//
// What a run looks like, how the lines of a paragraph are arranged, what of it
// can be changed and what a change does are the core's (`textOffer`,
// `setTextStyle`); how the values are shown and read is the Linux shell's
// (`text_look`).

import type { ParagraphOffer, Rgb, TextAlignment, TextRunOffer, TextStyleChange, TextStyleRefusal } from '@vitela/core';
import { sameColor } from '../annotations/geometry';

/** The sizes the core takes (`pdf_edit::TEXT_SIZES_PT`), in points. */
const MIN_SIZE_PT = 1;
const MAX_SIZE_PT = 1000;
/** Which line spacings a paragraph takes goes by its size, and is the core's to say: here, more than nothing. */
const MIN_LEADING_PT = 0.01;

/** How the lines of the selected paragraph are, and why they cannot be otherwise (`null`: they can). */
export interface LinesLook {
  /** Every alignment they are at already. */
  readonly alignedAs: readonly TextAlignment[];
  /** `null` while only the core knows it: another size, asked for and not read back, scales it. */
  readonly leading: number | null;
  readonly evenlySpaced: boolean;
  /** Of going to the left, the centre or the right. */
  readonly edgeRefusal: TextStyleRefusal | null;
  readonly justifyRefusal: TextStyleRefusal | null;
  readonly spacingRefusal: TextStyleRefusal | null;
}

/** How the selected text looks, and why it cannot look otherwise (`null`: it can). */
export interface TextLook {
  readonly size: number | 'mixed';
  readonly color: Rgb | 'mixed' | 'unknown';
  readonly sizeRefusal: TextStyleRefusal | null;
  readonly colorRefusal: TextStyleRefusal | null;
  /** `null` for text that is not exactly one paragraph of several lines. */
  readonly lines: LinesLook | null;
}

/** `runs` as one text: what they share, and the first refusal of any of them. `null` for none. */
export function lookOf(runs: readonly TextRunOffer[], paragraph: ParagraphOffer | null = null): TextLook | null {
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
    lines: paragraph && linesOf(paragraph),
  };
}

function linesOf({ alignedAs, leadingPt, evenlySpaced, refusal, edgeRefusal, justifyRefusal, spacingRefusal }: ParagraphOffer): LinesLook {
  return {
    alignedAs,
    leading: rounded(leadingPt),
    evenlySpaced,
    edgeRefusal: refusal ?? edgeRefusal,
    justifyRefusal: refusal ?? justifyRefusal,
    spacingRefusal: refusal ?? spacingRefusal,
  };
}

/** Every reason something of `look` cannot be changed, each once. */
export function refusalsOf({ sizeRefusal, colorRefusal, lines }: TextLook): TextStyleRefusal[] {
  const all = [sizeRefusal, colorRefusal, lines?.spacingRefusal ?? null, lines?.justifyRefusal ?? null, lines?.edgeRefusal ?? null];
  return [...new Set(all.filter((refusal) => refusal !== null))];
}

/** `look` once `change` is made. */
export function changedLook(look: TextLook, { sizePt, color, alignment, leadingPt }: TextStyleChange): TextLook {
  const { lines } = look;
  return {
    ...look,
    size: sizePt ?? look.size,
    color: color ?? look.color,
    lines: lines && {
      ...lines,
      // Another size mostly leaves them aligned as they were, which only its read can say; how far apart it scales.
      alignedAs: alignment ? [alignment] : lines.alignedAs,
      leading: leadingPt ?? (sizePt === undefined ? lines.leading : null),
      evenlySpaced: lines.evenlySpaced || leadingPt !== undefined,
    },
  };
}

/** `look` once `changes` are made, in order; a spacing they leave unknown is so. */
export function lookAfter(look: TextLook, changes: readonly TextStyleChange[]): TextLook {
  return changes.reduce(changedLook, look);
}

/** Whether text that looks like `look` has everything `change` asks for already. */
export function sameLook(look: TextLook, { sizePt, color, alignment, leadingPt }: TextStyleChange): boolean {
  const same = typeof look.color === 'object' && !!color && sameColor(look.color, color);
  const { lines } = look;
  return (
    (sizePt === undefined || sizePt === look.size) &&
    (!color || same) &&
    (alignment === undefined || !!lines?.alignedAs.includes(alignment)) &&
    (leadingPt === undefined || (!!lines?.evenlySpaced && lines.leading === leadingPt))
  );
}

/** A number of the look that is typed in a field of its own. */
export type LookField = 'size' | 'leading';

interface FieldRule {
  /** What is typed as a value, or `null` for what is none. */
  readonly parse: (text: string) => number | null;
  /** The value a step of `by` points on. */
  readonly step: (value: number, by: number) => number;
  /** The one value the text has; `null` for several, or one not known. */
  readonly of: (look: TextLook) => number | null;
  readonly change: (value: number) => TextStyleChange;
  /** What to say of what is no value. */
  readonly invalid: 'content.sizeInvalid' | 'content.spacingInvalid';
}

export const LOOK_FIELDS: Record<LookField, FieldRule> = {
  size: {
    parse: parseSize,
    step: stepSize,
    of: ({ size }) => (size === 'mixed' ? null : size),
    change: (sizePt) => ({ sizePt }),
    invalid: 'content.sizeInvalid',
  },
  leading: {
    parse: (text) => {
      const points = parsePoints(text);
      return points !== null && points >= MIN_LEADING_PT ? points : null;
    },
    step: (leading, by) => rounded(Math.max(MIN_LEADING_PT, leading + by)),
    of: ({ lines }) => lines?.leading ?? null,
    change: (leadingPt) => ({ leadingPt }),
    invalid: 'content.spacingInvalid',
  },
};

/** The fields in the order they go in: a size scales the line spacing. */
export const FIELD_ORDER: readonly LookField[] = ['size', 'leading'];

/** The size typed as `text`, or `null` for what is none, or out of range. */
export function parseSize(text: string): number | null {
  const size = parsePoints(text);
  return size !== null && size >= MIN_SIZE_PT && size <= MAX_SIZE_PT ? size : null;
}

/** `size` a step of `by` points on, within the range. */
export function stepSize(size: number, by: number): number {
  return rounded(Math.min(MAX_SIZE_PT, Math.max(MIN_SIZE_PT, size + by)));
}

/** The points typed as `text` — a comma or a dot, `pt` or not. */
function parsePoints(text: string): number | null {
  const typed = /^(\d+(?:[.,]\d*)?)\s*(?:pt)?$/i.exec(text.trim())?.[1];
  return typed === undefined ? null : rounded(Number(typed.replace(',', '.')));
}

/** To the two decimals it is shown with. */
function rounded(points: number): number {
  return Math.round(points * 100) / 100;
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
